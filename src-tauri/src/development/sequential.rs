use super::{
    intelligence::RepositoryIndex,
    provider::{EditResponse, PlanResponse},
    workspace::{TestFile, TestResult, WorkspaceError},
};
use serde::Serialize;
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::Path,
};

const MAX_EXECUTION_TASKS: usize = 60;
const MAX_BATCH_TASKS: usize = 5;
const MAX_PROMPT_BYTES: usize = 5 * 1024;
const MAX_RETRY_PROMPT_BYTES: usize = 6 * 1024;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub(crate) struct ExecutionTask {
    pub id: String,
    pub title: String,
    pub target: String,
    pub dependencies: Vec<String>,
    pub prerequisites: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ReferenceFile {
    pub path: String,
    pub content: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub(crate) struct TestAssertion {
    pub test: String,
    pub assertion: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub(crate) struct FailureDiagnostic {
    pub test: String,
    pub expected: String,
    pub actual: String,
    pub details: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TestObservation {
    pub passed: u32,
    pub passing_names: HashSet<String>,
    pub failures: Vec<FailureDiagnostic>,
}

fn editable_language(language: &str) -> bool {
    !matches!(
        language,
        "Configuration" | "JSON" | "TOML" | "YAML" | "Markdown"
    )
}

pub(crate) fn eligible_source_paths(
    index: &RepositoryIndex,
    protected: &HashSet<String>,
) -> Vec<String> {
    index
        .files
        .iter()
        .filter(|file| {
            editable_language(&file.language)
                && !protected.contains(&file.path.to_ascii_lowercase())
        })
        .map(|file| file.path.clone())
        .collect()
}

pub(crate) fn read_only_reference_paths(
    index: &RepositoryIndex,
    protected: &HashSet<String>,
) -> Vec<String> {
    index
        .files
        .iter()
        .filter(|file| {
            !protected.contains(&file.path.to_ascii_lowercase())
                && !editable_language(&file.language)
        })
        .map(|file| file.path.clone())
        .collect()
}
pub(crate) fn authorized_new_source_roots(index: &RepositoryIndex) -> Vec<String> {
    let mut roots = index
        .files
        .iter()
        .filter(|file| editable_language(&file.language))
        .filter_map(|file| {
            file.path
                .rsplit_once('/')
                .map(|(parent, _)| parent.to_owned())
        })
        .filter(|parent| {
            !parent.split('/').any(|part| {
                matches!(
                    part.to_ascii_lowercase().as_str(),
                    "test" | "tests" | "__tests__"
                )
            })
        })
        .collect::<Vec<_>>();
    roots.sort();
    roots.dedup();
    roots.into_iter().take(20).collect()
}
fn valid_new_source(path: &str, authorized_roots: &HashSet<String>) -> bool {
    if path.contains(['\\', '\0'])
        || path.starts_with('/')
        || path
            .split('/')
            .any(|part| part.is_empty() || matches!(part, "." | ".."))
    {
        return false;
    }
    let Some((parent, name)) = path.rsplit_once('/') else {
        return false;
    };
    if !authorized_roots.contains(parent) {
        return false;
    }
    let lower = name.to_ascii_lowercase();
    !lower.contains(".test.")
        && !lower.contains(".spec.")
        && matches!(
            Path::new(name)
                .extension()
                .and_then(|value| value.to_str())
                .map(|value| value.to_ascii_lowercase())
                .as_deref(),
            Some("rs" | "ts" | "tsx" | "js" | "jsx" | "mjs" | "cjs")
        )
}

pub(crate) fn validate_new_source_target(
    index: &RepositoryIndex,
    path: &str,
    authorized_roots: &HashSet<String>,
) -> Result<(), &'static str> {
    if index
        .files
        .iter()
        .any(|file| file.path.eq_ignore_ascii_case(path))
    {
        return Err("PLAN_CREATE_TARGET_EXISTS");
    }
    if !valid_new_source(path, authorized_roots) {
        return Err("PLAN_CREATE_TARGET_REJECTED");
    }
    Ok(())
}

pub(crate) fn execution_tasks(
    plan: &PlanResponse,
    index: &RepositoryIndex,
    protected: &HashSet<String>,
) -> Result<Vec<ExecutionTask>, &'static str> {
    let indexed = index
        .files
        .iter()
        .map(|file| (file.path.to_ascii_lowercase(), file))
        .collect::<HashMap<_, _>>();
    let mut groups = HashMap::<String, Vec<String>>::new();
    let mut seen = HashSet::new();
    let mut count = 0usize;
    let authorized_roots = authorized_new_source_roots(index)
        .into_iter()
        .collect::<HashSet<_>>();
    for task in &plan.tasks {
        if task.files.is_empty() && task.create_files.is_empty() {
            return Err("PLAN_TASK_FILES_EMPTY");
        }
        let mut targets = Vec::new();
        for requested in task.files.iter().chain(&task.create_files) {
            let key = requested.to_ascii_lowercase();
            let creating = task
                .create_files
                .iter()
                .any(|path| path.eq_ignore_ascii_case(requested));
            if creating {
                validate_new_source_target(index, requested, &authorized_roots)?;
            } else {
                let file = indexed.get(&key).ok_or("PLAN_TARGET_NOT_INDEXED")?;
                if protected.contains(&key) {
                    return Err("PLAN_TARGET_PROTECTED");
                }
                if !editable_language(&file.language) {
                    return Err("PLAN_TARGET_NOT_SOURCE");
                }
            }
            if !seen.insert(key) {
                return Err("PLAN_TARGET_DUPLICATE");
            }
            count += 1;
            if count > MAX_EXECUTION_TASKS {
                return Err("PLAN_TASK_LIMIT");
            }
            targets.push(if creating {
                requested.clone()
            } else {
                indexed
                    .get(&requested.to_ascii_lowercase())
                    .unwrap()
                    .path
                    .clone()
            });
        }
        groups.insert(task.id.clone(), targets);
    }
    let mut output = Vec::new();
    for task in &plan.tasks {
        let targets = groups.get(&task.id).ok_or("PLAN_TASK_INVALID")?;
        for (index, target) in targets.iter().enumerate() {
            let mut dependencies = Vec::new();
            let mut visited = HashSet::new();
            fn expand(
                id: &str,
                plan: &PlanResponse,
                groups: &HashMap<String, Vec<String>>,
                visited: &mut HashSet<String>,
                out: &mut Vec<String>,
            ) {
                let Some(task) = plan.tasks.iter().find(|task| task.id == id) else {
                    return;
                };
                for dependency in &task.dependencies {
                    expand(dependency, plan, groups, visited, out);
                    if let Some(paths) = groups.get(dependency) {
                        for path in paths {
                            if visited.insert(path.to_ascii_lowercase()) {
                                out.push(path.clone())
                            }
                        }
                    }
                }
            }
            expand(&task.id, plan, &groups, &mut visited, &mut dependencies);
            if let Some(file) = indexed.get(&target.to_ascii_lowercase()) {
                for path in &file.dependencies {
                    let key = path.to_ascii_lowercase();
                    if !protected.contains(&key) && visited.insert(key) {
                        dependencies.push(path.clone())
                    }
                }
            }
            output.push(ExecutionTask {
                id: if targets.len() == 1 {
                    task.id.clone()
                } else {
                    format!("{}-{}", task.id, index + 1)
                },
                title: task.title.clone(),
                target: target.clone(),
                dependencies,
                prerequisites: Vec::new(),
            });
        }
    }
    let target_index = output
        .iter()
        .enumerate()
        .map(|(position, task)| (task.target.to_ascii_lowercase(), position))
        .collect::<HashMap<_, _>>();
    let mut reachable = vec![vec![false; output.len()]; output.len()];
    for (position, task) in output.iter().enumerate() {
        let Some(file) = indexed.get(&task.target.to_ascii_lowercase()) else {
            continue;
        };
        let mut pending = file
            .dependencies
            .iter()
            .map(|path| path.to_ascii_lowercase())
            .collect::<Vec<_>>();
        let mut traversed = HashSet::new();
        while let Some(dependency) = pending.pop() {
            if !traversed.insert(dependency.clone()) {
                continue;
            }
            if let Some(target) = target_index.get(&dependency) {
                reachable[position][*target] = true
            }
            if let Some(indexed_dependency) = indexed.get(&dependency) {
                pending.extend(
                    indexed_dependency
                        .dependencies
                        .iter()
                        .map(|path| path.to_ascii_lowercase()),
                )
            }
        }
    }
    for middle in 0..output.len() {
        for from in 0..output.len() {
            if reachable[from][middle] {
                for to in 0..output.len() {
                    if reachable[middle][to] {
                        reachable[from][to] = true
                    }
                }
            }
        }
    }
    let mut component = vec![usize::MAX; output.len()];
    for position in 0..output.len() {
        if component[position] != usize::MAX {
            continue;
        }
        component[position] = position;
        for peer in position + 1..output.len() {
            if reachable[position][peer] && reachable[peer][position] {
                component[peer] = position
            }
        }
    }
    for from in 0..output.len() {
        let mut prerequisites = HashSet::new();
        for dependency in 0..output.len() {
            if component[from] != component[dependency] && reachable[from][dependency] {
                for member in 0..output.len() {
                    if component[member] == component[dependency] {
                        prerequisites.insert(output[member].target.to_ascii_lowercase());
                    }
                }
            }
        }
        output[from].prerequisites = output
            .iter()
            .filter(|task| prerequisites.contains(&task.target.to_ascii_lowercase()))
            .map(|task| task.target.clone())
            .collect();
    }
    for task in &plan.tasks {
        let Some(targets) = groups.get(&task.id) else {
            return Err("PLAN_TASK_INVALID");
        };
        for dependency_id in &task.dependencies {
            let Some(dependency_targets) = groups.get(dependency_id) else {
                return Err("PLAN_DEPENDENCY_INVALID");
            };
            for target in targets {
                for dependency in dependency_targets {
                    let from = *target_index
                        .get(&target.to_ascii_lowercase())
                        .ok_or("PLAN_TASK_INVALID")?;
                    let to = *target_index
                        .get(&dependency.to_ascii_lowercase())
                        .ok_or("PLAN_TASK_INVALID")?;
                    if component[from] == component[to] {
                        continue;
                    }
                    if reachable[to][from] {
                        return Err("PLAN_DEPENDENCY_CONFLICT");
                    }
                    if !output[from]
                        .prerequisites
                        .iter()
                        .any(|path| path.eq_ignore_ascii_case(dependency))
                    {
                        output[from].prerequisites.push(dependency.clone())
                    }
                }
            }
        }
    }
    Ok(output)
}

pub(crate) fn execution_batches(tasks: &[ExecutionTask]) -> Vec<Vec<String>> {
    tasks
        .chunks(MAX_BATCH_TASKS)
        .map(|batch| batch.iter().map(|task| task.id.clone()).collect())
        .collect()
}

pub(crate) fn dependency_conflict_evidence(
    plan: &PlanResponse,
    index: &RepositoryIndex,
) -> Option<String> {
    let graph = index
        .files
        .iter()
        .map(|file| {
            (
                file.path.to_ascii_lowercase(),
                file.dependencies
                    .iter()
                    .map(|path| path.to_ascii_lowercase())
                    .collect::<Vec<_>>(),
            )
        })
        .collect::<HashMap<_, _>>();
    let reaches = |start: &str, goal: &str| {
        let mut pending = vec![start.to_ascii_lowercase()];
        let mut seen = HashSet::new();
        let goal = goal.to_ascii_lowercase();
        while let Some(path) = pending.pop() {
            if path == goal {
                return true;
            }
            if !seen.insert(path.clone()) {
                continue;
            }
            if let Some(next) = graph.get(&path) {
                pending.extend(next.iter().cloned())
            }
        }
        false
    };
    for task in &plan.tasks {
        for dependency_id in &task.dependencies {
            let dependency = plan
                .tasks
                .iter()
                .find(|candidate| candidate.id == *dependency_id)?;
            for target in &task.files {
                for prerequisite in &dependency.files {
                    if reaches(prerequisite, target) && !reaches(target, prerequisite) {
                        return Some(format!("model edge {} -> {} requires {} after {}; repository imports require {} before {}",task.id,dependency.id,target,prerequisite,target,prerequisite));
                    }
                }
            }
        }
    }
    None
}

fn read_utf8(path: &Path, code: &'static str) -> Result<String, WorkspaceError> {
    let bytes = fs::read(path).map_err(|_| WorkspaceError::new(code))?;
    String::from_utf8(bytes).map_err(|_| WorkspaceError::new("WORKSPACE_UTF8_REJECTED"))
}

pub(crate) fn read_references(
    root: &Path,
    paths: &[String],
) -> Result<Vec<ReferenceFile>, WorkspaceError> {
    paths
        .iter()
        .map(|path| {
            Ok(ReferenceFile {
                path: path.clone(),
                content: read_utf8(&root.join(path), "WORKSPACE_READ_FAILED")?,
            })
        })
        .collect()
}

fn quoted_name(line: &str) -> String {
    let Some(start) = line.find(['\'', '"']) else {
        return "unnamed test".into();
    };
    let quote = line.as_bytes()[start];
    let tail = &line[start + 1..];
    let Some(end) = tail.as_bytes().iter().position(|byte| *byte == quote) else {
        return "unnamed test".into();
    };
    tail[..end].to_owned()
}

pub(crate) fn applicable_assertions(
    root: &Path,
    tests: &[TestFile],
    symbols: &[String],
) -> Result<Vec<TestAssertion>, WorkspaceError> {
    let mut assertions = Vec::new();
    for test in tests {
        let text = read_utf8(&root.join(&test.path), "TEST_MANIFEST_CHANGED")?;
        let mut block = String::new();
        let mut name = String::new();
        let mut balance = 0isize;
        let mut active = false;
        for line in text.lines() {
            if !active && (line.contains("test(") || line.contains("it(")) {
                active = true;
                name = quoted_name(line);
                block.clear();
                balance = 0;
            }
            if active {
                block.push_str(line);
                block.push('\n');
                balance += line.matches('{').count() as isize - line.matches('}').count() as isize;
                if balance <= 0 && line.contains(");") {
                    if symbols.iter().any(|symbol| block.contains(symbol)) && assertions.len() < 8 {
                        let assertion = block.chars().take(1_200).collect();
                        assertions.push(TestAssertion {
                            test: name.clone(),
                            assertion,
                        });
                    }
                    active = false;
                }
            }
        }
    }
    Ok(assertions)
}

fn compact(value: &str, max: usize) -> String {
    value
        .chars()
        .filter(|character| *character != '\0')
        .take(max)
        .collect()
}
fn json_text(value: Option<&serde_json::Value>) -> String {
    match value {
        None => String::new(),
        Some(serde_json::Value::String(value)) => compact(value, 300),
        Some(value) => compact(&value.to_string(), 300),
    }
}
fn unused_declared_inputs(source: &str) -> Vec<String> {
    let Some(function) = source.find("function ") else {
        return Vec::new();
    };
    let tail = &source[function..];
    let Some(open) = tail.find('(') else {
        return Vec::new();
    };
    let Some(close_offset) = tail[open + 1..].find(')') else {
        return Vec::new();
    };
    let close = open + 1 + close_offset;
    let body = &tail[close + 1..];
    let body_identifiers = body
        .split(|character: char| !(character.is_ascii_alphanumeric() || character == '_'))
        .filter(|token| !token.is_empty())
        .collect::<HashSet<_>>();
    tail[open + 1..close]
        .split(',')
        .filter_map(|raw| {
            let name = raw.trim().split([':', '=']).next()?.trim();
            if !name.is_empty()
                && name.bytes().enumerate().all(|(index, byte)| {
                    byte == b'_'
                        || byte.is_ascii_alphabetic()
                        || (index > 0 && byte.is_ascii_digit())
                })
                && !body_identifiers.contains(name)
            {
                Some(name.to_owned())
            } else {
                None
            }
        })
        .take(8)
        .collect()
}

/// Where a text begins to differ from the expected one, and where it ends to.
fn text_clue(actual: &str, expected: &str) -> String {
    let (a, b): (Vec<char>, Vec<char>) = (actual.chars().collect(), expected.chars().collect());
    let head = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let tail = a[head..].iter().rev().zip(b[head..].iter().rev()).take_while(|(x, y)| x == y).count();
    let (wrong, right): (String, String) = (a[head..a.len() - tail].iter().collect(), b[head..b.len() - tail].iter().collect());
    // Two texts that share nothing say nothing by their difference.
    if head + tail < 3 || wrong == right || wrong.chars().count() > 60 || right.chars().count() > 60 { return String::new() }
    let before: String = a[head.saturating_sub(12)..head].iter().collect();
    match (wrong.is_empty(), right.is_empty()) {
        (true, _) => format!("\n  TEXT DIFFERENCE: everything else is already right; after \"{before}\" the text \"{right}\" is missing."),
        (_, true) => format!("\n  TEXT DIFFERENCE: everything else is already right; after \"{before}\" the text \"{wrong}\" is too much."),
        _ => format!("\n  TEXT DIFFERENCE: everything else is already right; after \"{before}\" write \"{right}\" instead of \"{wrong}\"."),
    }
}
#[allow(clippy::too_many_arguments)]
pub(crate) fn task_prompt(
    objective: &str,
    task: &ExecutionTask,
    ordinal: usize,
    total: usize,
    current: &str,
    references: &[ReferenceFile],
    assertions: &[TestAssertion],
    diagnostics: &[FailureDiagnostic],
) -> Result<String, &'static str> {
    let references = if references.is_empty() {
        "(none)".into()
    } else {
        references
            .iter()
            .map(|file| {
                format!(
                    "--- READ-ONLY FILE: {} ---\n{}",
                    file.path,
                    compact(&file.content, 300)
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    let diagnostic_directive = if diagnostics.is_empty() {
        "No structured failing value was supplied.".into()
    } else {
        diagnostics.iter().take(3).map(|item|{
        let assertion=assertions.iter().find(|assertion|assertion.test==item.test).map(|assertion|compact(&assertion.assertion,400)).unwrap_or_else(||"(see immutable assertions above)".into());
        let numeric_clue=match (item.expected.parse::<f64>(),item.actual.parse::<f64>()){
            (Ok(expected),Ok(actual)) if actual!=0.0&&expected.is_finite()&&actual.is_finite()=>format!("\n  NUMERIC RELATIONSHIP: expected / actual = {:.6}; compare this factor with the assertion inputs.",expected/actual),_=>text_clue(&item.actual,&item.expected)
        };
        format!("- FAILURE: {}\n  IMMUTABLE ASSERTION: {}\n  CURRENT ACTUAL: [{}]\n  REQUIRED EXPECTED: [{}]{}",item.test,assertion,item.actual,item.expected,numeric_clue)
    }).collect::<Vec<_>>().join("\n")
    };
    let unused_inputs = unused_declared_inputs(current);
    let source_clue = if unused_inputs.is_empty() {
        "(none detected)".into()
    } else {
        format!("Declared function inputs absent from the current function body: {}. Use the assertion and expected/actual evidence to decide whether they must affect the corrected behavior.",unused_inputs.join(", "))
    };
    let mut prioritized_assertions = Vec::new();
    for diagnostic in diagnostics {
        if let Some(assertion) = assertions
            .iter()
            .find(|assertion| assertion.test == diagnostic.test)
        {
            prioritized_assertions.push(assertion);
        }
    }
    for assertion in assertions {
        if !prioritized_assertions.iter().any(|selected| {
            selected.test == assertion.test && selected.assertion == assertion.assertion
        }) {
            prioritized_assertions.push(assertion);
        }
    }
    let assertions = if prioritized_assertions.is_empty() {
        "(none selected for this target)".into()
    } else {
        prioritized_assertions
            .into_iter()
            .take(3)
            .map(|assertion| {
                format!(
                    "- {}: {}",
                    compact(&assertion.test, 120),
                    compact(&assertion.assertion, 360)
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    let diagnostics = if diagnostics.is_empty() {
        "(none; this is the initial implementation request)".into()
    } else {
        serde_json::to_string(diagnostics).map_err(|_| "TASK_PROMPT_SERIALIZATION_FAILED")?
    };
    let mut excerpt_center = None;
    let (source_label, mut source, instruction) = if current.is_empty() {
        ("AUTHORIZED NEW SOURCE TARGET (FILE DOES NOT EXIST)","(absent)".to_owned(),"Return operation create_file with the complete new source content. No other operation is authorized.".to_owned())
    } else if current.len() <= 2_400 {
        ("COMPLETE CURRENT UTF-8 CONTENT OF AUTHORIZED TARGET",current.to_owned(),"Return append_text only to add a new top-level declaration; otherwise return replace_exact or a legacy complete replacement. The selected exact anchor must occur once.".to_owned())
    } else {
        let mut center = current.len() / 2;
        for token in
            task.title
                .split(|ch: char| !ch.is_ascii_alphanumeric() && ch != '_')
                .chain(assertions.lines().flat_map(|line| {
                    line.split(|ch: char| !ch.is_ascii_alphanumeric() && ch != '_')
                }))
                .filter(|token| token.len() >= 4)
        {
            if let Some(found) = current.find(token) {
                center = found;
                break;
            }
        }
        excerpt_center = Some(center);
        let mut start = center.saturating_sub(1_200);
        while start > 0 && !current.is_char_boundary(start) {
            start -= 1
        }
        let mut end = (start + 2_400).min(current.len());
        while end > start && !current.is_char_boundary(end) {
            end -= 1
        }
        ("BOUNDED CURRENT SOURCE EXCERPT (TARGET IS TOO LARGE FOR FULL REPLACEMENT)",format!("[bytes {start}..{end} of {}]\n{}",current.len(),&current[start..end]),"Return append_text only to add a new top-level declaration; otherwise return operation replace_exact. Copy an exact unique anchor from this excerpt and provide its replacement; never return the full file.".to_owned())
    };
    let render = |source: &str| format!("OWNER OBJECTIVE (READ-ONLY REQUIREMENT)\n{objective}\n\nCURRENT TASK {ordinal} OF {total}\nID: {}\nOBJECTIVE: {}\nDEPENDENCY TARGETS ALREADY PROCESSED: {}\n\nEDITABLE SOURCE FILE (ONLY AUTHORIZED PATH)\n{}\nNo other path is editable. {instruction}\n\n{source_label}\n--- BEGIN {} ---\n{source}\n--- END {} ---\n\nREAD-ONLY REFERENCE DEPENDENCIES\n{references}\n\nREAD-ONLY IMMUTABLE TEST ASSERTIONS\n{assertions}\n\nCOMPACT FAILING TEST DIAGNOSTICS\n{diagnostics}\n\nREQUIRED BEHAVIOR CHANGE\n{diagnostic_directive}\n\nSTATIC CURRENT-SOURCE CLUE\n{source_clue}\nTrace actual values through the current source and dependencies, then make one targeted source change. Preserve passing behavior. Do not edit tests, manifests, build scripts, test configuration, references, or any path except the authorized target. Missing or ambiguous exact anchors are rejected.",task.id,task.title,if task.dependencies.is_empty(){"(none)".into()}else{task.dependencies.join(", ")},task.target,task.target,task.target);
    let mut prompt = render(&source);
    if let Some(center) = excerpt_center {
        if prompt.len() > MAX_PROMPT_BYTES {
            let overflow = prompt.len() - MAX_PROMPT_BYTES;
            let excerpt_bytes = 2_400usize.saturating_sub(overflow + 32).max(400);
            let mut start = center.saturating_sub(excerpt_bytes / 2);
            while start > 0 && !current.is_char_boundary(start) {
                start -= 1
            }
            let mut end = (start + excerpt_bytes).min(current.len());
            while end > start && !current.is_char_boundary(end) {
                end -= 1
            }
            source = format!(
                "[bytes {start}..{end} of {}]\n{}",
                current.len(),
                &current[start..end]
            );
            prompt = render(&source);
        }
    }
    if prompt.len() > MAX_PROMPT_BYTES {
        return Err("TASK_PROMPT_LIMIT");
    }
    Ok(prompt)
}

pub(crate) fn recovery_task_prompt(
    objective: &str,
    task: &ExecutionTask,
    current: &str,
    references: &[ReferenceFile],
    assertions: &[TestAssertion],
    diagnostics: &[FailureDiagnostic],
) -> Result<String, &'static str> {
    repair_task_prompt(
        objective,
        task,
        current,
        references,
        assertions,
        diagnostics,
    )
}

fn repair_task_prompt(
    objective: &str,
    task: &ExecutionTask,
    current: &str,
    references: &[ReferenceFile],
    assertions: &[TestAssertion],
    diagnostics: &[FailureDiagnostic],
) -> Result<String, &'static str> {
    let references = references
        .iter()
        .map(|file| format!("--- {} ---\n{}", file.path, compact(&file.content, 180)))
        .collect::<Vec<_>>()
        .join("\n");
    let assertions = assertions
        .iter()
        .take(3)
        .map(|item| format!("- {}: {}", item.test, compact(&item.assertion, 450)))
        .collect::<Vec<_>>()
        .join("\n");
    let failures = diagnostics
        .iter()
        .take(3)
        .map(|item| {
            format!(
                "- {}\n  expected: {}\n  actual: {}\n  details: {}",
                item.test,
                item.expected,
                item.actual,
                compact(&item.details, 220)
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    let prompt=format!("OWNER OBJECTIVE (READ-ONLY)\n{}\n\nEDITABLE SOURCE FILE (ONLY AUTHORIZED PATH)\n{}\n\nCOMPLETE CURRENT UTF-8 CONTENT OF AUTHORIZED TARGET\n--- BEGIN {} ---\n{}\n--- END {} ---\n\nCOMPACT READ-ONLY DEPENDENCY BEHAVIOR\n{}\n\nIMMUTABLE ASSERTIONS RELEVANT TO THIS TARGET\n{}\n\nCONCRETE FAILURE VALUES\n{}\n\nRepair only the authorized target. Trace the assertion's concrete inputs through each intermediate expression and the dependency return values. Compare that trace with expected versus actual, identify the arithmetic stage or operation order that creates the difference, and change that expression while preserving passing behavior. Return one complete replacement file exactly once; do not append a second declaration, repeat the current module, edit tests, or include any other path.",compact(objective,500),task.target,task.target,current,task.target,if references.is_empty(){"(none)"}else{&references},if assertions.is_empty(){"(none)"}else{&assertions},failures);
    if prompt.len() > MAX_PROMPT_BYTES {
        return Err("TASK_PROMPT_LIMIT");
    }
    Ok(prompt)
}

pub(crate) fn retry_feedback_prompt(
    prompt: &str,
    test_output: &str,
) -> Result<String, &'static str> {
    let lines = test_output.lines().collect::<Vec<_>>();
    let mut focused = lines
        .iter()
        .filter(|line| {
            serde_json::from_str::<serde_json::Value>(line)
                .ok()
                .and_then(|value| {
                    value
                        .get("type")
                        .and_then(serde_json::Value::as_str)
                        .map(|kind| matches!(kind, "test:fail" | "test:summary"))
                })
                .unwrap_or(false)
                || line.contains("SyntaxError")
                || line.contains("ReferenceError")
                || line.contains("TypeError")
        })
        .copied()
        .take(12)
        .collect::<Vec<_>>();
    if focused.is_empty() {
        focused.extend(lines.iter().take(4).copied());
        focused.extend(lines.iter().skip(lines.len().saturating_sub(4)).copied());
    }
    let raw = focused.join("\n");
    let fixed="\n\nPREVIOUS CONTINUATION ATTEMPT FAILED INDEPENDENT COMPILATION OR TESTING (READ-ONLY EVIDENCE)\n\nReturn a corrected complete replacement file exactly once. Do not append a second copy of an existing declaration or module.";
    let allowance = MAX_RETRY_PROMPT_BYTES.saturating_sub(prompt.len() + fixed.len());
    let evidence = compact(&raw, allowance.min(800));
    let retry=format!("{prompt}\n\nPREVIOUS CONTINUATION ATTEMPT FAILED INDEPENDENT COMPILATION OR TESTING (READ-ONLY EVIDENCE)\n{evidence}\nReturn a corrected complete replacement file exactly once. Do not append a second copy of an existing declaration or module.");
    if retry.len() > MAX_RETRY_PROMPT_BYTES {
        return Err("TASK_PROMPT_LIMIT");
    }
    Ok(retry)
}

/// What the model changed last time and what came of it. Asked the same
/// question with the same source, a model gives the same wrong answer again.
pub(crate) fn taken_back_note(
    before: &str,
    after: &str,
    failures: &[FailureDiagnostic],
) -> String {
    let (old, new): (Vec<&str>, Vec<&str>) = (before.lines().collect(), after.lines().collect());
    let head = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
    let tail = old[head..].iter().rev().zip(new[head..].iter().rev()).take_while(|(a, b)| a == b).count();
    let part = |lines: &[&str]| {
        let text = lines.join("\n");
        if text.trim().is_empty() { "(nothing)".into() } else { compact(&text, 500) }
    };
    let failed = failures.iter().take(3).map(|item| {
        let values = if item.actual.is_empty() && item.expected.is_empty() { String::new() } else { format!(" (actual {}, expected {})", item.actual, item.expected) };
        format!("- {}{values} {}", item.test, compact(&item.details, 200))
    }).collect::<Vec<_>>().join("\n");
    format!("LINES BEFORE IT\n{}\nLINES YOU WROTE INSTEAD\n{}\nTESTS THAT FAILED WITH IT\n{}", part(&old[head..old.len() - tail]), part(&new[head..new.len() - tail]), if failed.is_empty() { "(the file could not be loaded)".into() } else { failed })
}
pub(crate) fn taken_back_prompt(prompt: &str, note: &str) -> String {
    let label = "\n\nYOUR PREVIOUS CHANGE BROKE SOMETHING AND WAS TAKEN BACK (READ-ONLY EVIDENCE)\n";
    let end = "\nThe source above is without that change. Do not write the same lines again; make a different, correct change.";
    let allowance = MAX_RETRY_PROMPT_BYTES.saturating_sub(prompt.len() + label.len() + end.len());
    if allowance < 100 { return prompt.into() }
    format!("{prompt}{label}{}{end}", compact(note, allowance.min(1_600)))
}

pub(crate) fn diagnosis_context_prompt(
    prompt: &str,
    diagnosis: &str,
) -> Result<String, &'static str> {
    let label = "\n\nMODEL ROOT-CAUSE DIAGNOSIS (READ-ONLY; USE IT TO PRODUCE THE REPLACEMENT)\n";
    let allowance = MAX_RETRY_PROMPT_BYTES.saturating_sub(prompt.len() + label.len());
    let value = format!("{prompt}{label}{}", compact(diagnosis, allowance.min(700)));
    if value.len() > MAX_RETRY_PROMPT_BYTES {
        return Err("TASK_PROMPT_LIMIT");
    }
    Ok(value)
}

/// A few lines sent as if they were the whole file: nothing the file defines is
/// in them. Small models do this, and it would wipe out the rest of the file.
fn fragment(current: &str, new: &str) -> bool {
    let is_word = |c: char| c.is_alphanumeric() || c == '_' || c == '$';
    let words = |text: &str| text.split(|c| !is_word(c)).filter(|w| !w.is_empty()).map(str::to_owned).collect::<Vec<_>>();
    let mut names = Vec::new();
    for line in current.lines().filter(|l| l.starts_with(char::is_alphabetic)) {
        let line = words(line);
        let Some(at) = line.iter().position(|w| ["function", "class", "const", "let", "interface", "enum", "def", "fn", "struct", "trait", "func"].contains(&w.as_str())) else { continue };
        if line[..at].iter().any(|w| !["export", "default", "async", "abstract", "declare", "pub", "crate", "super", "unsafe"].contains(&w.as_str())) { continue }
        names.extend(line.get(at + 1).cloned());
    }
    let new: HashSet<String> = words(new).into_iter().collect();
    !names.is_empty() && !names.iter().any(|n| new.contains(n))
}
pub(crate) fn validate_task_edit(
    root: &Path,
    target: &str,
    current: &[u8],
    edits: &EditResponse,
    protected: &HashSet<String>,
) -> Result<(), WorkspaceError> {
    super::workspace::validate_change_paths_protected(&edits.changes, protected)?;
    if edits.changes.len() != 1 || edits.changes[0].path() != target {
        return Err(WorkspaceError::new("UNAUTHORIZED_TARGET_PATH"));
    }
    super::workspace::validate_changes_protected(root, &edits.changes, protected)?;
    match &edits.changes[0] {
        super::provider::FileChange::Legacy(value) if value.content.as_bytes() == current => {
            Err(WorkspaceError::new("NO_OP_REPLACEMENT"))
        }
        super::provider::FileChange::Legacy(value) if fragment(&String::from_utf8_lossy(current), &value.content) => {
            Err(WorkspaceError::new("REPLACEMENT_IS_A_FRAGMENT"))
        }
        super::provider::FileChange::Targeted(super::provider::TargetedChange::ReplaceExact {
            exact,
            replacement,
            ..
        }) if exact == replacement => Err(WorkspaceError::new("NO_OP_REPLACEMENT")),
        _ => Ok(()),
    }
}

pub(crate) fn observe(result: &TestResult) -> TestObservation {
    let mut passing_names = HashSet::new();
    let mut failures = Vec::new();
    for line in result.output.lines() {
        let Ok(value) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        let kind = value
            .get("type")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("");
        let name = value
            .pointer("/data/name")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("unnamed test");
        if kind == "test:pass" {
            passing_names.insert(compact(name, 200));
            continue;
        }
        if kind != "test:fail" || failures.len() >= 8 {
            continue;
        }
        let error = value.pointer("/data/details/error");
        let cause = error.and_then(|item| item.get("cause"));
        let field = |name: &str| {
            cause
                .and_then(|item| item.get(name))
                .or_else(|| error.and_then(|item| item.get(name)))
        };
        let message = field("message")
            .and_then(serde_json::Value::as_str)
            .or_else(|| field("error").and_then(serde_json::Value::as_str))
            .or_else(|| field("code").and_then(serde_json::Value::as_str))
            .unwrap_or("test assertion failed");
        let operator = field("operator")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("");
        let details = if operator.is_empty() {
            compact(message, 500)
        } else {
            compact(&format!("{message}; operator={operator}"), 500)
        };
        failures.push(FailureDiagnostic {
            test: compact(name, 200),
            expected: json_text(field("expected")),
            actual: json_text(field("actual")),
            details,
        });
    }
    TestObservation {
        passed: result.evidence.passed,
        passing_names,
        failures,
    }
}

pub(crate) fn regressed(before: &TestObservation, after: &TestObservation) -> bool {
    if !before.passing_names.is_empty() && !after.passing_names.is_empty() {
        !before.passing_names.is_subset(&after.passing_names)
    } else {
        after.passed < before.passed
    }
}

pub(crate) fn relevant_diagnostics(
    assertions: &[TestAssertion],
    observation: &TestObservation,
    result: &TestResult,
) -> Vec<FailureDiagnostic> {
    let assertion_names = assertions
        .iter()
        .map(|item| item.test.as_str())
        .collect::<HashSet<_>>();
    let selected = observation
        .failures
        .iter()
        .filter(|failure| {
            assertion_names.is_empty() || assertion_names.contains(failure.test.as_str())
        })
        .cloned()
        .collect::<Vec<_>>();
    if !selected.is_empty() {
        return selected;
    }
    if !observation.failures.is_empty() {
        return observation.failures.clone();
    }
    vec![FailureDiagnostic{
        test:"immutable test suite".into(),expected:format!("{} passing tests",result.evidence.tests),
        actual:format!("{} passing tests; {} failing tests",result.evidence.passed,result.evidence.failed),
        details:"The current contained test checkpoint is red; structured expected/actual assertion fields were unavailable in its reporter output.".into()
    }]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::development::{intelligence, provider, workspace};
    use std::{fs, path::PathBuf};
    use uuid::Uuid;

    struct Temp(PathBuf);
    impl Temp {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!("dakzo-sequential-{}", Uuid::new_v4()));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }
        fn path(&self) -> &Path {
            &self.0
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn fixture() -> (Temp, RepositoryIndex, workspace::TestSpec) {
        let temp = Temp::new();
        fs::create_dir_all(temp.path().join("src")).unwrap();
        fs::create_dir_all(temp.path().join("test")).unwrap();
        fs::write(temp.path().join("package.json"), "{\"type\":\"module\"}\n").unwrap();
        fs::write(
            temp.path().join("src/catalog.js"),
            "export function getProduct(id) { return id; }\n",
        )
        .unwrap();
        fs::write(temp.path().join("src/pricing.js"),"import { getProduct } from './catalog.js';\nexport function total() { return getProduct('x'); }\n").unwrap();
        fs::write(temp.path().join("test/order.test.js"),"import test from 'node:test';\nimport assert from 'node:assert/strict';\nimport { getProduct } from '../src/catalog.js';\ntest('catalog lookup', () => {\n  assert.equal(getProduct('KEYBOARD'), 'keyboard');\n});\n").unwrap();
        let inspection = workspace::inspect_project(temp.path()).unwrap();
        let index = intelligence::scan(temp.path()).unwrap();
        (temp, index, inspection.test)
    }

    #[test]
    fn splits_plan_into_dependency_ordered_one_file_tasks() {
        let (_temp, index, test) = fixture();
        let plan=provider::parse_plan(r#"{"summary":"ordered","tasks":[{"id":"catalog","title":"Catalog","files":["src/catalog.js"],"dependencies":[]},{"id":"pricing","title":"Pricing","files":["src/pricing.js"],"dependencies":["catalog"]}]}"#).unwrap();
        let protected = test
            .files
            .iter()
            .map(|file| file.path.to_ascii_lowercase())
            .collect();
        let tasks = execution_tasks(&plan, &index, &protected).unwrap();
        assert_eq!(
            tasks,
            vec![
                ExecutionTask {
                    id: "catalog".into(),
                    title: "Catalog".into(),
                    target: "src/catalog.js".into(),
                    dependencies: vec![],
                    prerequisites: vec![]
                },
                ExecutionTask {
                    id: "pricing".into(),
                    title: "Pricing".into(),
                    target: "src/pricing.js".into(),
                    dependencies: vec!["src/catalog.js".into()],
                    prerequisites: vec!["src/catalog.js".into()]
                }
            ]
        );
    }

    #[test]
    fn rejects_model_order_that_opposes_repository_import_prerequisites() {
        let (_temp, index, test) = fixture();
        let protected = test
            .files
            .iter()
            .map(|file| file.path.to_ascii_lowercase())
            .collect();
        let plan=provider::parse_plan(r#"{"summary":"conflicting order","tasks":[{"id":"pricing","title":"Pricing","files":["src/pricing.js"],"dependencies":[]},{"id":"catalog","title":"Catalog","files":["src/catalog.js"],"dependencies":["pricing"]}]}"#).unwrap();
        assert_eq!(
            execution_tasks(&plan, &index, &protected),
            Err("PLAN_DEPENDENCY_CONFLICT")
        );
    }

    #[test]
    fn collapses_genuine_repository_dependency_cycles_for_safe_execution() {
        let (temp, _, test) = fixture();
        fs::write(temp.path().join("src/catalog.js"),"import { total } from './pricing.js';\nexport function getProduct(id) { return total(id); }\n").unwrap();
        fs::write(temp.path().join("src/pricing.js"),"import { getProduct } from './catalog.js';\nexport function total(id) { return getProduct(id); }\n").unwrap();
        let index = intelligence::scan(temp.path()).unwrap();
        let protected = test
            .files
            .iter()
            .map(|file| file.path.to_ascii_lowercase())
            .collect();
        let plan=provider::parse_plan(r#"{"summary":"mutual imports","tasks":[{"id":"catalog","title":"Catalog","files":["src/catalog.js"],"dependencies":[]},{"id":"pricing","title":"Pricing","files":["src/pricing.js"],"dependencies":[]}]}"#).unwrap();
        let tasks = execution_tasks(&plan, &index, &protected).unwrap();
        let target_ids = tasks
            .iter()
            .map(|task| (task.target.as_str(), task.id.as_str()))
            .collect::<HashMap<_, _>>();
        let durable = tasks
            .iter()
            .map(|task| {
                let prerequisites = task
                    .prerequisites
                    .iter()
                    .filter_map(|path| target_ids.get(path.as_str()).copied());
                crate::development::autonomous::DurableTask::queued(
                    &task.id,
                    &task.title,
                    &task.target,
                    prerequisites,
                    1,
                )
            })
            .collect::<Vec<_>>();
        assert!(crate::development::autonomous::Scheduler::new(&durable).is_ok());
    }

    #[test]
    fn follows_repository_prerequisites_through_unplanned_import_bridges() {
        let (temp, _, test) = fixture();
        fs::write(
            temp.path().join("src/bridge.js"),
            "import { base } from './base.js';\nexport const bridged = base;\n",
        )
        .unwrap();
        fs::write(temp.path().join("src/base.js"), "export const base = 1;\n").unwrap();
        fs::write(temp.path().join("src/catalog.js"),"import { bridged } from './bridge.js';\nexport function getProduct() { return bridged; }\n").unwrap();
        let index = intelligence::scan(temp.path()).unwrap();
        let protected = test
            .files
            .iter()
            .map(|file| file.path.to_ascii_lowercase())
            .collect();
        let plan=provider::parse_plan(r#"{"summary":"bridge","tasks":[{"id":"catalog","title":"Catalog","files":["src/catalog.js"],"dependencies":[]},{"id":"base","title":"Base","files":["src/base.js"],"dependencies":[]}]}"#).unwrap();
        let tasks = execution_tasks(&plan, &index, &protected).unwrap();
        let catalog = tasks.iter().find(|task| task.id == "catalog").unwrap();
        assert_eq!(catalog.prerequisites, vec!["src/base.js"]);
    }

    #[test]
    fn collapses_repository_cycles_that_cross_unplanned_import_bridges() {
        let (temp, _, test) = fixture();
        fs::write(
            temp.path().join("src/bridge.js"),
            "import { base } from './base.js';\nexport const bridged = base;\n",
        )
        .unwrap();
        fs::write(
            temp.path().join("src/base.js"),
            "import { getProduct } from './catalog.js';\nexport const base = getProduct;\n",
        )
        .unwrap();
        fs::write(temp.path().join("src/catalog.js"),"import { bridged } from './bridge.js';\nexport function getProduct() { return bridged; }\n").unwrap();
        let index = intelligence::scan(temp.path()).unwrap();
        let protected = test
            .files
            .iter()
            .map(|file| file.path.to_ascii_lowercase())
            .collect();
        let plan=provider::parse_plan(r#"{"summary":"bridged cycle","tasks":[{"id":"catalog","title":"Catalog","files":["src/catalog.js"],"dependencies":[]},{"id":"base","title":"Base","files":["src/base.js"],"dependencies":["catalog"]}]}"#).unwrap();
        let tasks = execution_tasks(&plan, &index, &protected).unwrap();
        assert!(tasks.iter().all(|task| task.prerequisites.is_empty()));
        assert!(dependency_conflict_evidence(&plan, &index).is_none());
    }

    #[test]
    fn rejects_non_source_duplicate_protected_and_unbounded_plan_targets() {
        let (_temp, index, test) = fixture();
        let protected = test
            .files
            .iter()
            .map(|file| file.path.to_ascii_lowercase())
            .collect();
        for (raw, code) in [
            (
                r#"{"summary":"test","tasks":[{"id":"x","title":"x","files":["test/order.test.js"],"dependencies":[]}]}"#,
                "PLAN_TARGET_PROTECTED",
            ),
            (
                r#"{"summary":"config","tasks":[{"id":"x","title":"x","files":["package.json"],"dependencies":[]}]}"#,
                "PLAN_TARGET_NOT_SOURCE",
            ),
            (
                r#"{"summary":"unknown","tasks":[{"id":"x","title":"x","files":["src/missing.js"],"dependencies":[]}]}"#,
                "PLAN_TARGET_NOT_INDEXED",
            ),
            (
                r#"{"summary":"duplicate","tasks":[{"id":"x","title":"x","files":["src/catalog.js"],"dependencies":[]},{"id":"y","title":"y","files":["src/catalog.js"],"dependencies":[]}]}"#,
                "PLAN_TARGET_DUPLICATE",
            ),
        ] {
            assert_eq!(
                execution_tasks(&provider::parse_plan(raw).unwrap(), &index, &protected),
                Err(code)
            );
        }
    }

    #[test]
    fn accepts_project_plans_above_five_targets_and_partitions_only_the_execution_batch() {
        let (temp, _, test) = fixture();
        for name in ["a", "b", "c", "d", "e"] {
            let path = format!("src/{name}.js");
            fs::write(
                temp.path().join(&path),
                format!("export const {name} = 0;\n"),
            )
            .unwrap();
        }
        let index = intelligence::scan(temp.path()).unwrap();
        let protected = test
            .files
            .iter()
            .map(|file| file.path.to_ascii_lowercase())
            .collect();
        let plan=provider::parse_plan(r#"{"summary":"seven files","tasks":[{"id":"foundation","title":"Foundation","files":["src/a.js","src/b.js","src/c.js","src/d.js","src/e.js"],"dependencies":[]},{"id":"features","title":"Features","files":["src/catalog.js","src/pricing.js"],"dependencies":["foundation"]}]}"#).unwrap();
        let tasks = execution_tasks(&plan, &index, &protected).unwrap();
        assert_eq!(tasks.len(), 7);
        let batches = execution_batches(&tasks);
        assert_eq!(batches.iter().map(Vec::len).collect::<Vec<_>>(), vec![5, 2]);
    }

    #[test]
    fn scheduler_accepts_only_new_source_files_below_existing_source_roots() {
        let (temp, index, test) = fixture();
        let protected = test
            .files
            .iter()
            .map(|file| file.path.to_ascii_lowercase())
            .collect();
        let plan=provider::parse_plan(r#"{"summary":"new helper","tasks":[{"id":"helper","title":"Create helper","files":[],"create_files":["src/helper.js"],"dependencies":[]}]}"#).unwrap();
        let tasks = execution_tasks(&plan, &index, &protected).unwrap();
        assert_eq!(tasks[0].target, "src/helper.js");
        assert!(!temp.path().join("src/helper.js").exists());
        let rejected=provider::parse_plan(r#"{"summary":"bad","tasks":[{"id":"bad","title":"Bad","files":[],"create_files":["tests/new.test.js"],"dependencies":[]}]}"#).unwrap();
        assert_eq!(
            execution_tasks(&rejected, &index, &protected),
            Err("PLAN_CREATE_TARGET_REJECTED")
        );
    }

    #[test]
    fn prompt_names_one_editable_target_and_marks_dependencies_and_assertions_read_only() {
        let (temp, index, test) = fixture();
        let task = ExecutionTask {
            id: "pricing".into(),
            title: "Pricing".into(),
            target: "src/pricing.js".into(),
            dependencies: vec!["src/catalog.js".into()],
            prerequisites: vec!["src/catalog.js".into()],
        };
        let current = fs::read_to_string(temp.path().join(&task.target)).unwrap();
        let references = read_references(temp.path(), &task.dependencies).unwrap();
        let symbols = index
            .files
            .iter()
            .find(|file| file.path == task.target)
            .unwrap()
            .symbols
            .clone();
        let assertions = applicable_assertions(temp.path(), &test.files, &symbols).unwrap();
        let prompt = task_prompt(
            "Fix café pricing",
            &task,
            2,
            2,
            &current,
            &references,
            &assertions,
            &[],
        )
        .unwrap();
        assert!(prompt.len() <= 6 * 1024);
        assert!(prompt.contains("EDITABLE SOURCE FILE (ONLY AUTHORIZED PATH)\nsrc/pricing.js"));
        assert!(prompt.contains("COMPLETE CURRENT UTF-8 CONTENT") && prompt.contains(&current));
        assert!(
            prompt.contains("READ-ONLY REFERENCE DEPENDENCIES")
                && prompt.contains("src/catalog.js")
        );
        assert!(prompt.contains("READ-ONLY IMMUTABLE TEST ASSERTIONS"));
        assert_eq!(
            prompt
                .matches("EDITABLE SOURCE FILE (ONLY AUTHORIZED PATH)")
                .count(),
            1
        );
    }

    #[test]
    fn oversized_complete_target_uses_a_bounded_exact_match_excerpt() {
        let task = ExecutionTask {
            id: "x".into(),
            title: "x".into(),
            target: "src/x.js".into(),
            dependencies: vec![],
            prerequisites: vec![],
        };
        let prompt = task_prompt(
            "objective",
            &task,
            1,
            1,
            &"x".repeat(6 * 1024),
            &[],
            &[],
            &[],
        )
        .unwrap();
        assert!(
            prompt.contains("BOUNDED CURRENT SOURCE EXCERPT")
                && prompt.contains("replace_exact")
                && prompt.contains("append_text")
        );
        assert!(prompt.len() <= MAX_PROMPT_BYTES);
    }

    #[test]
    fn large_target_prompt_reserves_space_for_the_authorized_objective() {
        let task = ExecutionTask {
            id: "1".into(),
            title: "Implement verificationPlatformNotice function".into(),
            target: "src/development.ts".into(),
            dependencies: vec![],
            prerequisites: vec![],
        };
        let source = format!(
            "{}\nexport function existingBoundary(){{ return ''; }}\n{}",
            "x".repeat(2_000),
            "y".repeat(2_000)
        );
        let objective = "In src/development.ts, implement and export verificationPlatformNotice(profile: string): string. Return exactly 'Linux verification does not verify Windows-specific Rust/Tauri behavior.' for TAURI and CARGO (case-insensitive), and return an empty string for other profiles. Make the smallest targeted source edit required by the immutable acceptance test; do not change tests, manifests, configuration, build scripts, or dependencies.";

        let assertions = (0..8)
            .map(|index| TestAssertion {
                test: format!("existing development behavior {index}"),
                assertion: format!(
                    "assert.equal(developmentControl{index}('READY', true, '{}'), true);",
                    "bounded-read-only-context-".repeat(20)
                ),
            })
            .collect::<Vec<_>>();
        let diagnostics = vec![FailureDiagnostic {
            test: "reports the Linux verification boundary for mixed desktop repositories".into(),
            expected: "function".into(),
            actual: "undefined".into(),
            details: "verificationPlatformNotice export is absent".into(),
        }];

        let prompt = task_prompt(
            objective,
            &task,
            1,
            1,
            &source,
            &[],
            &assertions,
            &diagnostics,
        )
            .expect("the authorized objective, immutable assertion, and a useful exact-match excerpt must fit together");

        assert!(prompt.len() <= MAX_PROMPT_BYTES);
        assert!(prompt.contains("export function existingBoundary()"));
        assert!(prompt.contains("replace_exact"));
    }

    #[test]
    fn task_prompt_compacts_large_read_only_dependencies_while_preserving_failure_evidence() {
        let task = ExecutionTask {
            id: "total".into(),
            title: "Compose total".into(),
            target: "src/total.js".into(),
            dependencies: (0..5)
                .map(|index| format!("src/dependency-{index}.js"))
                .collect(),
            prerequisites: vec![],
        };
        let references = (0..5)
            .map(|index| ReferenceFile {
                path: format!("src/dependency-{index}.js"),
                content: format!("export const value{index} = {};\n", "x".repeat(900)),
            })
            .collect::<Vec<_>>();
        let assertions = vec![TestAssertion {
            test: "order total".into(),
            assertion: "assert.equal(orderTotal(50, 2, 'gold', 'EU'), 108);".into(),
        }];
        let diagnostics = vec![FailureDiagnostic {
            test: "order total".into(),
            expected: "108".into(),
            actual: "110".into(),
            details: "strictEqual".into(),
        }];
        let prompt = recovery_task_prompt(
            "compose discounted tax total",
            &task,
            "export function orderTotal(){return 110;}\n",
            &references,
            &assertions,
            &diagnostics,
        )
        .unwrap();
        assert!(prompt.len() < 4 * 1024);
        assert!(prompt.contains("expected: 108") && prompt.contains("actual: 110"));
        assert!(prompt.contains("src/dependency-4.js"));
    }

    #[test]
    fn large_targets_use_bounded_excerpts_and_require_targeted_operations() {
        let task = ExecutionTask {
            id: "large".into(),
            title: "Repair calculateTotal".into(),
            target: "src/large.ts".into(),
            dependencies: vec![],
            prerequisites: vec![],
        };
        let source = format!(
            "{}\nfunction calculateTotal() {{ return oldValue; }}\n{}",
            "x".repeat(50_000),
            "y".repeat(50_000)
        );
        let prompt = task_prompt(
            "repair total",
            &task,
            1,
            1,
            &source,
            &[],
            &[TestAssertion {
                test: "total".into(),
                assertion: "calculateTotal() === 42".into(),
            }],
            &[],
        )
        .unwrap();
        assert!(prompt.len() <= MAX_PROMPT_BYTES);
        assert!(prompt.contains("BOUNDED CURRENT SOURCE EXCERPT"));
        assert!(prompt.contains("replace_exact"));
        assert!(!prompt.contains(&"x".repeat(10_000)));
    }

    #[test]
    fn a_change_that_was_taken_back_is_shown_so_that_it_is_not_written_again() {
        let before = "a\nreturn price * (1 - discount);\n}\n";
        let failure = FailureDiagnostic { test: "totals".into(), expected: "144".into(), actual: "NaN".into(), details: "strictEqual".into() };
        let note = taken_back_note(before, "a\nreturn price * quantity * discount;\n}\n", &[failure]);
        assert_eq!(note, "LINES BEFORE IT\nreturn price * (1 - discount);\nLINES YOU WROTE INSTEAD\nreturn price * quantity * discount;\nTESTS THAT FAILED WITH IT\n- totals (actual NaN, expected 144) strictEqual");
        assert!(taken_back_note("a\n", "a\nb\n", &[]).contains("LINES BEFORE IT\n(nothing)\nLINES YOU WROTE INSTEAD\nb\n"));
        let prompt = taken_back_prompt("task", &note);
        assert!(prompt.starts_with("task\n\nYOUR PREVIOUS CHANGE") && prompt.ends_with("make a different, correct change."));
        assert!(taken_back_prompt(&"x".repeat(5 * 1024), &"y".repeat(9_000)).len() <= MAX_RETRY_PROMPT_BYTES);
        assert_eq!(taken_back_prompt(&"x".repeat(MAX_RETRY_PROMPT_BYTES), &note).len(), MAX_RETRY_PROMPT_BYTES);
    }

    #[test]
    fn retry_prompt_adds_bounded_compilation_feedback() {
        let prompt = "x".repeat(5 * 1024);
        let output = format!(
            "{}\nSyntaxError: Identifier 'orderTotal' has already been declared",
            "irrelevant\n".repeat(100)
        );
        let retry = retry_feedback_prompt(&prompt, &output).unwrap();
        assert!(retry.len() <= 6 * 1024);
        assert!(retry.contains("SyntaxError"));
        assert!(retry.contains("Do not append a second copy"));
    }

    #[test]
    fn retry_prompt_prioritizes_concrete_independent_failure_values() {
        let passes = (0..40)
            .map(|index| format!(r#"{{"type":"test:pass","data":{{"name":"pass {index}"}}}}"#))
            .collect::<Vec<_>>()
            .join("\n");
        let failed = r#"{"type":"test:fail","data":{"name":"order total composes subtotal discount tax and shipping","details":{"error":{"cause":{"actual":118,"expected":108,"operator":"strictEqual"}}}}}"#;
        let output = format!(
            "{passes}\n{failed}\n{{\"type\":\"test:summary\",\"data\":{{\"success\":false}}}}"
        );
        let retry = retry_feedback_prompt("repair", &output).unwrap();
        assert!(retry.contains("\"actual\":118") && retry.contains("\"expected\":108"));
        assert!(!retry.contains("pass 39"));
    }

    #[test]
    fn the_one_place_where_a_text_differs_is_named() {
        assert_eq!(text_clue("Keyboard: $144.00", "Keyboard — $144.00"), "\n  TEXT DIFFERENCE: everything else is already right; after \"Keyboard\" write \" —\" instead of \":\".");
        assert!(text_clue("3 item", "3 items").contains("the text \"s\" is missing") && text_clue("a  b c", "a b c").contains("is too much"));
        assert_eq!((text_clue("yes", "no"), text_clue("", "Hello"), text_clue("same", "same")), Default::default());
    }

    #[test]
    fn a_few_lines_do_not_replace_a_whole_file() {
        let (temp, _, _) = fixture();
        let current = fs::read(temp.path().join("src/pricing.js")).unwrap();
        let check = |content: &str| {
            let edits = provider::parse_edits(&serde_json::json!({"summary":"x","changes":[{"path":"src/pricing.js","content":content}]}).to_string()).unwrap();
            validate_task_edit(temp.path(), "src/pricing.js", &current, &edits, &HashSet::new()).map_err(|error| error.code())
        };
        // What a small model really sent.
        assert_eq!(check("  quantity: number,\n"), Err("REPLACEMENT_IS_A_FRAGMENT"));
        assert_eq!(check("  return price * quantity * (1 - discount);\n"), Err("REPLACEMENT_IS_A_FRAGMENT"));
        assert_eq!(check("export const total = (price, quantity, discount) => price * quantity * (1 - discount);\n"), Ok(()));
        assert!(provider::correction_instruction("REPLACEMENT_IS_A_FRAGMENT").contains("replace_exact"));
        // One of several names may go; a file that defines nothing says nothing.
        assert!(!fragment("fn a() {}\npub(crate) fn b() {}\n", "pub(crate) fn b() {}\n") && fragment("async def a():\n    pass\n", "    return 1\n") && !fragment("{ \"a\": 1 }\n", "{}\n"));
    }

    #[test]
    fn edit_validation_rejects_unauthorized_and_noop_replacements() {
        let (temp, _, test) = fixture();
        let current = fs::read(temp.path().join("src/catalog.js")).unwrap();
        let protected = test
            .files
            .iter()
            .map(|file| file.path.to_ascii_lowercase())
            .collect();
        let noop=provider::parse_edits(&serde_json::json!({"summary":"noop","changes":[{"path":"src/catalog.js","content":String::from_utf8(current.clone()).unwrap()}]}).to_string()).unwrap();
        assert_eq!(
            validate_task_edit(temp.path(), "src/catalog.js", &current, &noop, &protected)
                .unwrap_err()
                .code(),
            "NO_OP_REPLACEMENT"
        );
        let wrong = provider::parse_edits(
            r#"{"summary":"wrong","changes":[{"path":"src/pricing.js","content":"changed\n"}]}"#,
        )
        .unwrap();
        assert_eq!(
            validate_task_edit(temp.path(), "src/catalog.js", &current, &wrong, &protected)
                .unwrap_err()
                .code(),
            "UNAUTHORIZED_TARGET_PATH"
        );
        let missing = provider::parse_edits(
            r#"{"summary":"missing","changes":[{"path":"src/not-present.js","content":"changed\n"}]}"#,
        )
        .unwrap();
        assert_eq!(
            validate_task_edit(temp.path(), "src/catalog.js", &current, &missing, &protected)
                .unwrap_err()
                .code(),
            "UNAUTHORIZED_TARGET_PATH"
        );
        let wrong_case=provider::parse_edits(r#"{"summary":"wrong case","changes":[{"path":"SRC/CATALOG.JS","content":"changed\n"}]}"#).unwrap();
        assert_eq!(
            validate_task_edit(
                temp.path(),
                "src/catalog.js",
                &current,
                &wrong_case,
                &protected
            )
            .unwrap_err()
            .code(),
            "UNAUTHORIZED_TARGET_PATH"
        );
    }

    #[test]
    fn extracts_compact_expected_actual_diagnostics_and_detects_named_regressions() {
        let output=[
            serde_json::json!({"type":"test:pass","data":{"name":"catalog lookup","details":{"type":"test"},"file":"/workspace/test.js","line":1}}).to_string(),
            serde_json::json!({"type":"test:fail","data":{"name":"pricing total","details":{"type":"test","error":{"message":"Expected values to be strictly equal","expected":144,"actual":72,"operator":"strictEqual"}},"file":"/workspace/test.js","line":2}}).to_string(),
        ].join("\n");
        let result = workspace::TestResult {
            passed: false,
            cancelled: false,
            timed_out: false,
            output,
            evidence: workspace::TestEvidence {
                tests: 2,
                passed: 1,
                failed: 1,
                skipped: 0,
                todo: 0,
                cancelled: 0,
                exit_code: 1,
            },
            isolation: super::super::isolation::IsolationEvidence {
                mechanism: String::new(),
                wsl_distribution: String::new(),
                linux_user: String::new(),
                podman_version: String::new(),
                rootless: false,
                image_reference: String::new(),
                image_id: String::new(),
                image_digest: String::new(),
                node_version: String::new(),
                project_staged_in_linux: false,
                project_read_only: false,
                tests_read_only: false,
                writable_tmpfs: false,
                network_disabled: false,
                capabilities_dropped: false,
                no_new_privileges: false,
                environment_sanitized: false,
                memory_limit_bytes: 0,
                cpu_limit_nanos: 0,
                pids_limit: 0,
                container_cleanup_verified: false,
                linux_stage_cleanup_verified: false,
            },
        };
        let after = observe(&result);
        assert_eq!(
            after.failures[0],
            FailureDiagnostic {
                test: "pricing total".into(),
                expected: "144".into(),
                actual: "72".into(),
                details: "Expected values to be strictly equal; operator=strictEqual".into()
            }
        );
        let before = TestObservation {
            passed: 1,
            passing_names: HashSet::from(["existing behavior".into()]),
            failures: vec![],
        };
        assert!(regressed(&before, &after));
        assert!(!regressed(
            &TestObservation {
                passed: 0,
                passing_names: HashSet::new(),
                failures: vec![]
            },
            &after
        ));
    }

    #[test]
    fn extracts_assertion_diagnostics_from_actual_node_reporter_cause_shape() {
        let output=serde_json::json!({"type":"test:fail","data":{"name":"discounted quantity total","details":{"type":"test","error":{"failureType":"testCodeFailure","error":"Expected values to be strictly equal:\n\n72 !== 144\n","code":"ERR_TEST_FAILURE","cause":{"generatedMessage":true,"code":"ERR_ASSERTION","actual":72,"expected":144,"operator":"strictEqual"}}},"file":"/workspace/test/order.test.js","line":14}}).to_string();
        let mut result = workspace::TestResult {
            passed: false,
            cancelled: false,
            timed_out: false,
            output,
            evidence: workspace::TestEvidence {
                tests: 1,
                passed: 0,
                failed: 1,
                skipped: 0,
                todo: 0,
                cancelled: 0,
                exit_code: 1,
            },
            isolation: super::super::isolation::IsolationEvidence {
                mechanism: String::new(),
                wsl_distribution: String::new(),
                linux_user: String::new(),
                podman_version: String::new(),
                rootless: false,
                image_reference: String::new(),
                image_id: String::new(),
                image_digest: String::new(),
                node_version: String::new(),
                project_staged_in_linux: false,
                project_read_only: false,
                tests_read_only: false,
                writable_tmpfs: false,
                network_disabled: false,
                capabilities_dropped: false,
                no_new_privileges: false,
                environment_sanitized: false,
                memory_limit_bytes: 0,
                cpu_limit_nanos: 0,
                pids_limit: 0,
                container_cleanup_verified: false,
                linux_stage_cleanup_verified: false,
            },
        };
        let observation = observe(&result);
        assert_eq!(observation.failures.len(), 1);
        let failure = &observation.failures[0];
        assert_eq!(failure.test, "discounted quantity total");
        assert_eq!(failure.expected, "144");
        assert_eq!(failure.actual, "72");
        assert!(
            failure.details.contains("72 !== 144")
                && failure.details.contains("operator=strictEqual")
        );
        result.output=serde_json::json!({"type":"test:fail","data":{"name":"direct fallback","details":{"error":{"message":"direct error","expected":"yes","actual":"no","operator":"strictEqual"}}}}).to_string();
        let fallback = observe(&result);
        assert_eq!(fallback.failures[0].expected, "yes");
        assert_eq!(fallback.failures[0].actual, "no");
        assert_eq!(
            fallback.failures[0].details,
            "direct error; operator=strictEqual"
        );
    }

    #[test]
    fn selects_task_failures_and_preserves_aggregate_red_evidence() {
        let result = workspace::TestResult {
            passed: false,
            cancelled: false,
            timed_out: false,
            output: String::new(),
            evidence: workspace::TestEvidence {
                tests: 3,
                passed: 1,
                failed: 2,
                skipped: 0,
                todo: 0,
                cancelled: 0,
                exit_code: 1,
            },
            isolation: super::super::isolation::IsolationEvidence {
                mechanism: String::new(),
                wsl_distribution: String::new(),
                linux_user: String::new(),
                podman_version: String::new(),
                rootless: false,
                image_reference: String::new(),
                image_id: String::new(),
                image_digest: String::new(),
                node_version: String::new(),
                project_staged_in_linux: false,
                project_read_only: false,
                tests_read_only: false,
                writable_tmpfs: false,
                network_disabled: false,
                capabilities_dropped: false,
                no_new_privileges: false,
                environment_sanitized: false,
                memory_limit_bytes: 0,
                cpu_limit_nanos: 0,
                pids_limit: 0,
                container_cleanup_verified: false,
                linux_stage_cleanup_verified: false,
            },
        };
        let observation = TestObservation {
            passed: 1,
            passing_names: HashSet::new(),
            failures: vec![
                FailureDiagnostic {
                    test: "pricing total".into(),
                    expected: "144".into(),
                    actual: "72".into(),
                    details: "strictEqual".into(),
                },
                FailureDiagnostic {
                    test: "summary".into(),
                    expected: "$144.00".into(),
                    actual: "72".into(),
                    details: "strictEqual".into(),
                },
            ],
        };
        let diagnostics = relevant_diagnostics(
            &[TestAssertion {
                test: "pricing total".into(),
                assertion: "assert.equal(lineTotal(80, 2, 0.1), 144);".into(),
            }],
            &observation,
            &result,
        );
        assert_eq!(diagnostics, vec![observation.failures[0].clone()]);
        let fallback = relevant_diagnostics(
            &[],
            &TestObservation {
                passed: 1,
                passing_names: HashSet::new(),
                failures: Vec::new(),
            },
            &result,
        );
        assert_eq!(fallback[0].expected, "3 passing tests");
        assert_eq!(fallback[0].actual, "1 passing tests; 2 failing tests");
    }
}
