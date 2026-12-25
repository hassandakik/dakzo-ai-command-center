use serde::Serialize;
use std::{
    collections::{BTreeMap, HashMap, HashSet, VecDeque},
    fs, io,
    path::{Path, PathBuf},
};

const MAX_FILES: usize = 20_000;
const MAX_TOTAL_BYTES: u64 = 256 * 1024 * 1024;
const MAX_FILE_BYTES: u64 = 2 * 1024 * 1024;
const MAX_DEPTH: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct IntelligenceError {
    code: &'static str,
}
impl IntelligenceError {
    pub(crate) fn code(&self) -> &'static str {
        self.code
    }
}
type R<T> = Result<T, IntelligenceError>;
fn err(code: &'static str) -> IntelligenceError {
    IntelligenceError { code }
}

#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
pub(crate) struct ExcludedCounts {
    pub ignored: usize,
    pub secret: usize,
    pub generated: usize,
    pub binary: usize,
    pub oversized: usize,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub(crate) struct IndexedFile {
    pub path: String,
    pub bytes: u64,
    pub language: String,
    pub symbols: Vec<String>,
    pub imports: Vec<String>,
    pub dependencies: Vec<String>,
    pub dependants: Vec<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub(crate) struct Relationship {
    pub from: String,
    pub to: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub(crate) struct RepositorySummary {
    pub kind: RepositoryKind,
    pub total_files: usize,
    pub total_bytes: u64,
    pub displayed_files: usize,
    pub inventory_truncated: bool,
    pub directories: Vec<String>,
    pub languages: BTreeMap<String, usize>,
    pub files: Vec<IndexedFile>,
    pub relationships: Vec<Relationship>,
    pub excluded: ExcludedCounts,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub(crate) enum RepositoryKind {
    #[serde(rename = "JAVASCRIPT")]
    JavaScript,
    #[serde(rename = "TYPESCRIPT")]
    TypeScript,
    ReactVite,
    RustCargo,
    Tauri,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RepositoryIndex {
    pub kind: RepositoryKind,
    pub files: Vec<IndexedFile>,
    pub total_files: usize,
    pub total_bytes: u64,
    pub directories: Vec<String>,
    pub languages: BTreeMap<String, usize>,
    pub excluded: ExcludedCounts,
}
impl RepositoryIndex {
    pub(crate) fn summary(&self) -> RepositorySummary {
        const DISPLAY_LIMIT: usize = 500;
        const EDGE_LIMIT: usize = 1_000;
        let files = self
            .files
            .iter()
            .take(DISPLAY_LIMIT)
            .cloned()
            .collect::<Vec<_>>();
        let mut relationships = Vec::new();
        for file in &self.files {
            for dependency in &file.dependencies {
                if relationships.len() == EDGE_LIMIT {
                    break;
                }
                relationships.push(Relationship {
                    from: file.path.clone(),
                    to: dependency.clone(),
                })
            }
            if relationships.len() == EDGE_LIMIT {
                break;
            }
        }
        RepositorySummary {
            kind: self.kind,
            total_files: self.total_files,
            total_bytes: self.total_bytes,
            displayed_files: files.len(),
            inventory_truncated: self.total_files > files.len(),
            directories: self.directories.iter().take(500).cloned().collect(),
            languages: self.languages.clone(),
            files,
            relationships,
            excluded: self.excluded.clone(),
        }
    }
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub(crate) struct ContextSelection {
    pub files: Vec<String>,
    pub dependencies: Vec<Relationship>,
    pub budget_bytes: usize,
    pub used_bytes: usize,
    pub model_capacity_tokens: usize,
    pub truncated: bool,
}

#[derive(Clone)]
struct IgnoreRule {
    base: String,
    pattern: String,
    negated: bool,
    directory_only: bool,
}

fn normalize(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}
fn fixed_ignored_dir(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        ".git"
            | ".hg"
            | ".svn"
            | "node_modules"
            | "vendor"
            | "target"
            | "dist"
            | "build"
            | "coverage"
            | ".next"
            | ".nuxt"
            | ".cache"
            | ".venv"
            | "venv"
            | "__pycache__"
            | ".superpowers"
            | ".autonomous"
            | ".dakzo-test-temp"
    )
}
pub(crate) fn secret_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower == ".env"
        || lower.starts_with(".env.")
        || lower.ends_with(".pem")
        || lower.ends_with(".key")
        || matches!(
            lower.as_str(),
            "id_rsa"
                | "id_ed25519"
                | "credentials"
                | "credentials.json"
                | "secrets.json"
                | ".npmrc"
                | ".pypirc"
                | ".netrc"
        )
}
fn generated_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".map")
        || lower.ends_with(".min.js")
        || lower.ends_with(".min.css")
        || matches!(
            lower.as_str(),
            "package-lock.json"
                | "npm-shrinkwrap.json"
                | "yarn.lock"
                | "pnpm-lock.yaml"
                | "cargo.lock"
                | "poetry.lock"
        )
}
fn language(path: &Path) -> Option<&'static str> {
    let name = path.file_name()?.to_str()?.to_ascii_lowercase();
    if matches!(
        name.as_str(),
        "package.json" | "tsconfig.json" | "pyproject.toml" | "cargo.toml"
    ) {
        return Some("Configuration");
    }
    match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "js" | "mjs" | "cjs" => Some("JavaScript"),
        "ts" => Some("TypeScript"),
        "tsx" => Some("TSX"),
        "jsx" => Some("JSX"),
        "rs" => Some("Rust"),
        "py" => Some("Python"),
        "go" => Some("Go"),
        "java" => Some("Java"),
        "kt" | "kts" => Some("Kotlin"),
        "cs" => Some("C#"),
        "cpp" | "cc" | "cxx" => Some("C++"),
        "c" => Some("C"),
        "h" | "hpp" => Some("Header"),
        "html" => Some("HTML"),
        "css" => Some("CSS"),
        "json" => Some("JSON"),
        "toml" => Some("TOML"),
        "yaml" | "yml" => Some("YAML"),
        "md" => Some("Markdown"),
        "sql" => Some("SQL"),
        _ => None,
    }
}
fn looks_secret(bytes: &[u8]) -> bool {
    let text = String::from_utf8_lossy(bytes);
    let lower = text.to_ascii_lowercase();
    text.lines().any(|line| {
        matches!(
            line.trim(),
            "-----BEGIN PRIVATE KEY-----" | "-----BEGIN OPENSSH PRIVATE KEY-----"
        )
    })
        || ["api_key=", "apikey=", "access_token=", "client_secret="]
            .iter()
            .any(|needle| {
                lower.match_indices(needle).any(|(at, _)| {
                    let tail = lower[at + needle.len()..].trim_start_matches([' ', '\t']);
                    let candidate = match tail.chars().next() {
                        Some(quote @ ('\"' | '\'')) => tail[quote.len_utf8()..]
                            .split(quote)
                            .next()
                            .unwrap_or(""),
                        Some(_) => tail
                            .split(|character: char| {
                                character.is_whitespace()
                                    || matches!(
                                        character,
                                        ',' | ';' | ')' | ']' | '}' | '"' | '\''
                                    )
                            })
                            .next()
                            .unwrap_or(""),
                        None => "",
                    };
                    candidate.chars().count() >= 16
                        && candidate.chars().all(|character| {
                            !character.is_whitespace()
                                && !matches!(
                                    character,
                                    ','
                                        | ';'
                                        | '('
                                        | ')'
                                        | '['
                                        | ']'
                                        | '{'
                                        | '}'
                                        | '"'
                                        | '\''
                                        | '\\'
                                )
                        })
                })
            })
}
fn wildcard(pattern: &str, value: &str) -> bool {
    let p = pattern.as_bytes();
    let v = value.as_bytes();
    let (mut pi, mut vi, mut star, mut mark) = (0, 0, None, 0);
    while vi < v.len() {
        if pi < p.len() && (p[pi] == b'?' || p[pi] == v[vi]) {
            pi += 1;
            vi += 1
        } else if pi < p.len() && p[pi] == b'*' {
            star = Some(pi);
            pi += 1;
            mark = vi
        } else if let Some(s) = star {
            pi = s + 1;
            mark += 1;
            vi = mark
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == b'*' {
        pi += 1
    }
    pi == p.len()
}
fn matches_rule(rule: &IgnoreRule, path: &str, is_dir: bool) -> bool {
    if rule.directory_only && !is_dir {
        return false;
    }
    let relative = if rule.base.is_empty() {
        path
    } else if path == rule.base {
        ""
    } else if let Some(rest) = path.strip_prefix(&(rule.base.clone() + "/")) {
        rest
    } else {
        return false;
    };
    if rule.pattern.contains('/') {
        wildcard(&rule.pattern, relative)
            || is_dir
                && relative.starts_with(&(rule.pattern.trim_end_matches('/').to_owned() + "/"))
    } else {
        relative
            .split('/')
            .any(|part| wildcard(&rule.pattern, part))
    }
}
fn ignored(rules: &[IgnoreRule], path: &str, is_dir: bool) -> bool {
    let mut ignored = false;
    for rule in rules {
        if matches_rule(rule, path, is_dir) {
            ignored = !rule.negated
        }
    }
    ignored
}
fn read_rules(dir: &Path, relative_dir: &str, rules: &mut Vec<IgnoreRule>) -> R<usize> {
    let path = dir.join(".gitignore");
    if !path.is_file() {
        return Ok(0);
    }
    let text = fs::read_to_string(path).map_err(|_| err("PROJECT_READ_FAILED"))?;
    let mut count = 0;
    for raw in text.lines() {
        let mut value = raw.trim();
        if value.is_empty() || value.starts_with('#') {
            continue;
        }
        let negated = value.starts_with('!');
        if negated {
            value = &value[1..]
        }
        if value.is_empty() {
            continue;
        }
        let directory_only = value.ends_with('/');
        let pattern = value.trim_matches('/').replace("**", "*");
        rules.push(IgnoreRule {
            base: relative_dir.into(),
            pattern,
            negated,
            directory_only,
        });
        count += 1;
    }
    Ok(count)
}
fn quoted_after(line: &str, marker: &str) -> Option<String> {
    let rest = &line[line.find(marker)? + marker.len()..];
    let start = rest.find(['\'', '\"'])?;
    let quote = rest.as_bytes()[start];
    let tail = &rest[start + 1..];
    let end = tail.as_bytes().iter().position(|b| *b == quote)?;
    Some(tail[..end].to_owned())
}
fn symbols_imports(language: &str, text: &str) -> (Vec<String>, Vec<String>) {
    let mut symbols = Vec::new();
    let mut imports = Vec::new();
    for raw in text.lines() {
        let line = raw.trim();
        if matches!(language, "JavaScript" | "TypeScript" | "TSX" | "JSX") {
            for marker in [
                "export async function ",
                "export function ",
                "async function ",
                "function ",
                "export class ",
                "class ",
                "export const ",
                "export let ",
            ] {
                if let Some(rest) = line.strip_prefix(marker) {
                    let name = rest
                        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '$'))
                        .next()
                        .unwrap_or("");
                    if !name.is_empty() {
                        symbols.push(name.into())
                    }
                    break;
                }
            }
            if line.starts_with("import ") || line.starts_with("export ") && line.contains(" from ")
            {
                if let Some(value) = quoted_after(
                    line,
                    if line.contains(" from ") {
                        " from "
                    } else {
                        "import "
                    },
                ) {
                    imports.push(value)
                }
            } else if let Some(value) = quoted_after(line, "require(") {
                imports.push(value)
            }
        } else if language == "Python" {
            for marker in ["def ", "class "] {
                if let Some(rest) = line.strip_prefix(marker) {
                    let name = rest
                        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                        .next()
                        .unwrap_or("");
                    if !name.is_empty() {
                        symbols.push(name.into())
                    }
                }
            }
            if let Some(rest) = line.strip_prefix("from ") {
                if let Some(value) = rest.split_whitespace().next() {
                    imports.push(value.into())
                }
            } else if let Some(rest) = line.strip_prefix("import ") {
                if let Some(value) = rest.split([',', ' ']).next() {
                    imports.push(value.into())
                }
            }
        } else if language == "Rust" {
            for marker in [
                "pub async fn ",
                "async fn ",
                "pub(crate) fn ",
                "pub fn ",
                "fn ",
                "pub struct ",
                "struct ",
                "pub enum ",
                "enum ",
                "pub trait ",
                "trait ",
                "pub type ",
                "type ",
                "pub const ",
                "const ",
            ] {
                if let Some(rest) = line.strip_prefix(marker) {
                    let name = rest
                        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                        .next()
                        .unwrap_or("");
                    if !name.is_empty() {
                        symbols.push(name.into())
                    }
                    break;
                }
            }
            for marker in ["pub mod ", "mod "] {
                if let Some(rest) = line.strip_prefix(marker) {
                    let name = rest.trim_end_matches(';').trim();
                    if !name.is_empty()
                        && name
                            .bytes()
                            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
                    {
                        imports.push(format!("mod:{name}"));
                    }
                    break;
                }
            }
            if let Some(rest) = line.strip_prefix("use ") {
                imports.push(rest.trim_end_matches(';').into())
            } else if let Some(rest) = line.strip_prefix("pub use ") {
                imports.push(rest.trim_end_matches(';').into())
            }
        }
    }
    symbols.sort();
    symbols.dedup();
    imports.sort();
    imports.dedup();
    (symbols, imports)
}
fn resolve_import(from: &str, import: &str, paths: &HashSet<String>) -> Option<String> {
    if Path::new(from).extension().and_then(|value| value.to_str()) == Some("rs") {
        return resolve_rust_import(from, import, paths);
    }
    if !import.starts_with('.') {
        return None;
    }
    let base = Path::new(from).parent().unwrap_or_else(|| Path::new(""));
    let joined = base.join(import);
    let normalized = normalize_components(&joined)?;
    let stem = Path::new(&normalized)
        .extension()
        .and_then(|value| value.to_str())
        .filter(|extension| matches!(*extension, "js" | "mjs" | "cjs" | "jsx"))
        .and_then(|_| {
            Path::new(&normalized)
                .with_extension("")
                .to_str()
                .map(str::to_owned)
        })
        .unwrap_or_else(|| normalized.clone());
    let candidates = [
        normalized.clone(),
        format!("{stem}.js"),
        format!("{stem}.mjs"),
        format!("{stem}.cjs"),
        format!("{stem}.ts"),
        format!("{stem}.tsx"),
        format!("{stem}.jsx"),
        format!("{normalized}/index.js"),
        format!("{normalized}/index.ts"),
        format!("{normalized}/index.tsx"),
    ];
    candidates
        .into_iter()
        .find(|candidate| paths.contains(candidate))
}
fn resolve_rust_import(from: &str, import: &str, paths: &HashSet<String>) -> Option<String> {
    let source = Path::new(from);
    let parent = source.parent()?;
    if let Some(name) = import.strip_prefix("mod:") {
        let stem = source.file_stem()?.to_str()?;
        let base = if matches!(stem, "lib" | "main" | "mod") {
            parent.to_path_buf()
        } else {
            parent.join(stem)
        };
        for candidate in [
            base.join(format!("{name}.rs")),
            base.join(name).join("mod.rs"),
        ] {
            let value = normalize_components(&candidate)?;
            if paths.contains(&value) {
                return Some(value);
            }
        }
        return None;
    }
    let rest = import.strip_prefix("crate::")?;
    let crate_root = from
        .rfind("/src/")
        .map(|at| &from[..at + 4])
        .or_else(|| from.starts_with("src/").then_some("src"))?;
    let pieces = rest
        .split("::")
        .filter(|part| !part.is_empty() && *part != "self")
        .collect::<Vec<_>>();
    for length in (1..=pieces.len()).rev() {
        let joined = pieces[..length].join("/");
        for candidate in [
            format!("{crate_root}/{joined}.rs"),
            format!("{crate_root}/{joined}/mod.rs"),
        ] {
            if paths.contains(&candidate) {
                return Some(candidate);
            }
        }
    }
    None
}
fn normalize_components(path: &Path) -> Option<String> {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            std::path::Component::Normal(v) => out.push(v),
            std::path::Component::ParentDir => {
                if !out.pop() {
                    return None;
                }
            }
            std::path::Component::CurDir => {}
            _ => return None,
        }
    }
    Some(normalize(&out))
}
fn walk(
    root: &Path,
    current: &Path,
    relative_dir: &str,
    depth: usize,
    rules: &mut Vec<IgnoreRule>,
    files: &mut Vec<IndexedFile>,
    directories: &mut HashSet<String>,
    languages: &mut BTreeMap<String, usize>,
    excluded: &mut ExcludedCounts,
    total: &mut u64,
) -> R<()> {
    if depth > MAX_DEPTH {
        return Err(err("PROJECT_SCAN_LIMIT"));
    }
    let inherited = rules.len();
    let _ = read_rules(current, relative_dir, rules)?;
    let mut entries = fs::read_dir(current)
        .map_err(|_| err("PROJECT_READ_FAILED"))?
        .collect::<io::Result<Vec<_>>>()
        .map_err(|_| err("PROJECT_READ_FAILED"))?;
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let name = match entry.file_name().to_str() {
            Some(v) => v.to_owned(),
            None => {
                excluded.ignored += 1;
                continue;
            }
        };
        if name == ".gitignore" {
            continue;
        }
        let relative = if relative_dir.is_empty() {
            name.clone()
        } else {
            format!("{relative_dir}/{name}")
        };
        let meta = fs::symlink_metadata(entry.path()).map_err(|_| err("PROJECT_READ_FAILED"))?;
        if super::path_security::is_redirect(&meta) {
            excluded.ignored += 1;
            continue;
        }
        if meta.is_dir() {
            if fixed_ignored_dir(&name) || ignored(rules, &relative, true) {
                excluded.ignored += 1;
                continue;
            }
            directories.insert(relative.clone());
            walk(
                root,
                &entry.path(),
                &relative,
                depth + 1,
                rules,
                files,
                directories,
                languages,
                excluded,
                total,
            )?;
            continue;
        }
        if !meta.is_file() {
            excluded.ignored += 1;
            continue;
        }
        if ignored(rules, &relative, false) {
            excluded.ignored += 1;
            continue;
        }
        if secret_name(&name) {
            excluded.secret += 1;
            continue;
        }
        if generated_name(&name) {
            excluded.generated += 1;
            continue;
        }
        let Some(lang) = language(&entry.path()) else {
            excluded.binary += 1;
            continue;
        };
        if meta.len() > MAX_FILE_BYTES {
            excluded.oversized += 1;
            continue;
        }
        if files.len() >= MAX_FILES
            || total
                .checked_add(meta.len())
                .is_none_or(|n| n > MAX_TOTAL_BYTES)
        {
            return Err(err("PROJECT_SCAN_LIMIT"));
        }
        let bytes = fs::read(entry.path()).map_err(|_| err("PROJECT_READ_FAILED"))?;
        if bytes.contains(&0) || std::str::from_utf8(&bytes).is_err() {
            excluded.binary += 1;
            continue;
        }
        if looks_secret(&bytes) {
            excluded.secret += 1;
            continue;
        }
        let text = std::str::from_utf8(&bytes).map_err(|_| err("PROJECT_READ_FAILED"))?;
        let (symbols, imports) = symbols_imports(lang, text);
        files.push(IndexedFile {
            path: relative,
            bytes: meta.len(),
            language: lang.into(),
            symbols,
            imports,
            dependencies: Vec::new(),
            dependants: Vec::new(),
        });
        *languages.entry(lang.into()).or_default() += 1;
        *total += meta.len();
    }
    rules.truncate(inherited);
    let _ = root;
    Ok(())
}
pub(crate) fn scan(root: &Path) -> R<RepositoryIndex> {
    super::path_security::reject_redirects(root).map_err(|_| err("PROJECT_UNAVAILABLE"))?;
    let meta = fs::symlink_metadata(root).map_err(|_| err("PROJECT_UNAVAILABLE"))?;
    if !meta.is_dir() || super::path_security::is_redirect(&meta) {
        return Err(err("PROJECT_UNAVAILABLE"));
    }
    let mut files = Vec::new();
    let mut directories = HashSet::new();
    let mut languages = BTreeMap::new();
    let mut excluded = ExcludedCounts::default();
    let mut total = 0;
    let mut rules = Vec::new();
    walk(
        root,
        root,
        "",
        0,
        &mut rules,
        &mut files,
        &mut directories,
        &mut languages,
        &mut excluded,
        &mut total,
    )?;
    files.sort_by(|a, b| a.path.cmp(&b.path));
    let paths = files
        .iter()
        .map(|file| file.path.clone())
        .collect::<HashSet<_>>();
    let mut incoming: HashMap<String, Vec<String>> = HashMap::new();
    for file in &mut files {
        file.dependencies = file
            .imports
            .iter()
            .filter_map(|import| resolve_import(&file.path, import, &paths))
            .collect();
        file.dependencies.sort();
        file.dependencies.dedup();
        for dependency in &file.dependencies {
            incoming
                .entry(dependency.clone())
                .or_default()
                .push(file.path.clone())
        }
    }
    for file in &mut files {
        file.dependants = incoming.remove(&file.path).unwrap_or_default();
        file.dependants.sort();
        file.dependants.dedup()
    }
    let kind = detect_kind(&files);
    let mut directories = directories.into_iter().collect::<Vec<_>>();
    directories.sort();
    Ok(RepositoryIndex {
        kind,
        total_files: files.len(),
        total_bytes: total,
        files,
        directories,
        languages,
        excluded,
    })
}
fn detect_kind(files: &[IndexedFile]) -> RepositoryKind {
    let has = |path: &str| {
        files
            .iter()
            .any(|file| file.path.eq_ignore_ascii_case(path))
    };
    let has_name = |name: &str| {
        files.iter().any(|file| {
            file.path
                .rsplit('/')
                .next()
                .is_some_and(|value| value.eq_ignore_ascii_case(name))
        })
    };
    let tauri = has("src-tauri/Cargo.toml")
        && (has("src-tauri/tauri.conf.json") || has("src-tauri/tauri.conf.json5"));
    if tauri {
        return RepositoryKind::Tauri;
    }
    let cargo = has_name("Cargo.toml");
    let package = has_name("package.json");
    let react_vite = package
        && files
            .iter()
            .any(|file| matches!(file.language.as_str(), "TSX" | "JSX"))
        && files.iter().any(|file| {
            file.path
                .rsplit('/')
                .next()
                .is_some_and(|name| name.starts_with("vite.config."))
        });
    if react_vite {
        return RepositoryKind::ReactVite;
    }
    if cargo {
        return RepositoryKind::RustCargo;
    }
    if package
        && files
            .iter()
            .any(|file| matches!(file.language.as_str(), "TypeScript" | "TSX"))
    {
        return RepositoryKind::TypeScript;
    }
    if package {
        return RepositoryKind::JavaScript;
    }
    RepositoryKind::Unknown
}
fn terms(value: &str) -> HashSet<String> {
    value
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|v| v.len() >= 3)
        .map(str::to_ascii_lowercase)
        .collect()
}
pub(crate) fn model_capacity_tokens(model: &str) -> usize {
    let lower = model.to_ascii_lowercase();
    if lower.contains("qwen2.5-coder") {
        32_768
    } else if lower.contains("deepseek") || lower.contains("codellama") {
        16_384
    } else {
        8_192
    }
}
pub(crate) fn context_budget(model: &str) -> usize {
    model_capacity_tokens(model)
        .saturating_sub(4_096)
        .saturating_mul(3)
        .clamp(2_048, 4_800)
}
pub(crate) fn ranked_planning_paths(
    index: &RepositoryIndex,
    objective: &str,
    maximum: usize,
) -> Vec<String> {
    let wanted = terms(objective);
    let mut ranked = index
        .files
        .iter()
        .map(|file| {
            let path = file.path.to_ascii_lowercase();
            let mut score = 0usize;
            for term in &wanted {
                if path.contains(term) {
                    score += 10
                }
                if file
                    .symbols
                    .iter()
                    .any(|symbol| symbol.to_ascii_lowercase().contains(term))
                {
                    score += 8
                }
            }
            (score, file.path.clone())
        })
        .filter(|(score, _)| *score > 0)
        .collect::<Vec<_>>();
    ranked.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    if ranked.is_empty() {
        ranked = index
            .files
            .iter()
            .map(|file| {
                let stem = Path::new(&file.path)
                    .file_stem()
                    .and_then(|value| value.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                let score = if matches!(stem.as_str(), "index" | "main" | "app") {
                    2
                } else {
                    1
                };
                (score, file.path.clone())
            })
            .collect();
        ranked.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    }
    let strongest = ranked.first().map(|(score, _)| *score).unwrap_or(0);
    let seeds = ranked
        .into_iter()
        .filter(|(score, _)| strongest == 0 || score.saturating_mul(2) > strongest)
        .take(maximum)
        .map(|(_, path)| path)
        .collect::<Vec<_>>();
    let by_path = index
        .files
        .iter()
        .map(|file| (file.path.as_str(), file))
        .collect::<HashMap<_, _>>();
    let mut queue = VecDeque::from(seeds);
    let mut selected = Vec::new();
    let mut seen = HashSet::new();
    while let Some(path) = queue.pop_front() {
        if selected.len() == maximum || !seen.insert(path.clone()) {
            continue;
        }
        selected.push(path.clone());
        if let Some(file) = by_path.get(path.as_str()) {
            // Planning scope follows the bounded connected source component:
            // prerequisites and their consumers can both be required by one
            // objective even when only the entry point contains its terms.
            queue.extend(file.dependencies.iter().cloned());
            queue.extend(file.dependants.iter().cloned());
        }
    }
    selected
}
pub(crate) fn select_context(
    index: &RepositoryIndex,
    objective: &str,
    seeds: &[String],
    model: &str,
    budget_override: usize,
) -> ContextSelection {
    let budget = if budget_override == 0 {
        context_budget(model)
    } else {
        budget_override
    };
    let by_path = index
        .files
        .iter()
        .map(|file| (file.path.as_str(), file))
        .collect::<HashMap<_, _>>();
    let wanted = terms(objective);
    let mut ranked = index
        .files
        .iter()
        .map(|file| {
            let path = file.path.to_ascii_lowercase();
            let mut score = 0usize;
            for term in &wanted {
                if path.contains(term) {
                    score += 10
                }
                if file
                    .symbols
                    .iter()
                    .any(|s| s.to_ascii_lowercase().contains(term))
                {
                    score += 8
                }
            }
            if path.ends_with("package.json") {
                score += 1
            }
            (score, file.path.clone())
        })
        .filter(|(score, _)| *score > 1)
        .collect::<Vec<_>>();
    ranked.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    let mut queue = VecDeque::new();
    for seed in seeds {
        if by_path.contains_key(seed.as_str()) {
            queue.push_back(seed.clone())
        }
    }
    for (_, path) in ranked {
        queue.push_back(path)
    }
    if queue.is_empty() {
        let mut fallback = index
            .files
            .iter()
            .map(|file| {
                let name = Path::new(&file.path)
                    .file_stem()
                    .and_then(|v| v.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                let score = if file.path == "package.json" {
                    3
                } else if matches!(name.as_str(), "index" | "main" | "app") {
                    2
                } else {
                    1
                };
                (score, file.path.clone())
            })
            .collect::<Vec<_>>();
        fallback.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        for (_, path) in fallback.into_iter().take(3) {
            queue.push_back(path)
        }
    }
    let mut selected = Vec::new();
    let mut seen = HashSet::new();
    let mut used = 0usize;
    let mut truncated = false;
    while let Some(path) = queue.pop_front() {
        if !seen.insert(path.clone()) {
            continue;
        }
        let Some(file) = by_path.get(path.as_str()) else {
            continue;
        };
        let cost = file.bytes as usize + path.len() + 32;
        if used + cost > budget {
            truncated = true;
            continue;
        }
        used += cost;
        selected.push(path.clone());
        for dependency in &file.dependencies {
            queue.push_back(dependency.clone())
        }
        for dependant in &file.dependants {
            if seeds.is_empty() {
                continue;
            }
            queue.push_back(dependant.clone())
        }
    }
    let selected_set = selected.iter().cloned().collect::<HashSet<_>>();
    let mut dependencies = Vec::new();
    for path in &selected {
        if let Some(file) = by_path.get(path.as_str()) {
            for dependency in &file.dependencies {
                if selected_set.contains(dependency) {
                    dependencies.push(Relationship {
                        from: path.clone(),
                        to: dependency.clone(),
                    })
                }
            }
        }
    }
    ContextSelection {
        files: selected,
        dependencies,
        budget_bytes: budget,
        used_bytes: used,
        model_capacity_tokens: model_capacity_tokens(model),
        truncated,
    }
}
pub(crate) fn render_context(
    root: &Path,
    index: &RepositoryIndex,
    selection: &ContextSelection,
) -> R<String> {
    let mut out = format!(
        "REPOSITORY: {} files, {} bytes\nLANGUAGES: {}\nSELECTED: {} of {} files ({} / {} bytes)\n",
        index.total_files,
        index.total_bytes,
        index
            .languages
            .iter()
            .map(|(name, count)| format!("{name}={count}"))
            .collect::<Vec<_>>()
            .join(", "),
        selection.files.len(),
        index.total_files,
        selection.used_bytes,
        selection.budget_bytes
    );
    if !selection.dependencies.is_empty() {
        out.push_str("RELATIONSHIPS:\n");
        for edge in &selection.dependencies {
            out.push_str(&format!("- {} -> {}\n", edge.from, edge.to))
        }
    }
    for relative in &selection.files {
        let path = root.join(relative);
        super::path_security::reject_redirects(&path).map_err(|_| err("WORKSPACE_CHANGED_UNSAFELY"))?;
        let meta = fs::symlink_metadata(&path).map_err(|_| err("WORKSPACE_READ_FAILED"))?;
        if !meta.is_file() || super::path_security::is_redirect(&meta) || meta.len() > MAX_FILE_BYTES {
            return Err(err("WORKSPACE_CHANGED_UNSAFELY"));
        }
        let bytes = fs::read(path).map_err(|_| err("WORKSPACE_READ_FAILED"))?;
        let text = std::str::from_utf8(&bytes).map_err(|_| err("WORKSPACE_CHANGED_UNSAFELY"))?;
        out.push_str(&format!("\n--- FILE: {relative} ---\n{text}"));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::{render_context, scan, select_context, RepositoryKind};
    use std::{
        fs,
        path::{Path, PathBuf},
    };
    use uuid::Uuid;

    struct Temp(PathBuf);
    impl Temp {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!("dakzo-intelligence-{}", Uuid::new_v4()));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }
        fn path(&self) -> &Path {
            &self.0
        }
        fn write(&self, path: &str, content: &[u8]) {
            let target = self.0.join(path);
            fs::create_dir_all(target.parent().unwrap()).unwrap();
            fs::write(target, content).unwrap()
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn excludes_ignore_rules_dependencies_generated_binaries_and_secrets() {
        let t = Temp::new();
        t.write(".gitignore", b"ignored.js\ncache/\n");
        t.write("src/app.js", b"export function app(){ return 1 }\n");
        t.write("ignored.js", b"export const ignored = true\n");
        t.write("cache/data.js", b"export const cached = true\n");
        t.write(
            "node_modules/pkg/index.js",
            b"export const dependency = true\n",
        );
        t.write("dist/bundle.js", b"generated\n");
        t.write("src/app.min.js", b"generated\n");
        t.write("src/app.js.map", b"{}\n");
        t.write(".env.local", b"TOKEN=secret\n");
        t.write("credentials.json", br#"{"token":"secret"}"#);
        t.write("src/binary.js", b"text\0binary");
        let index = scan(t.path()).unwrap();
        assert_eq!(
            index
                .files
                .iter()
                .map(|f| f.path.as_str())
                .collect::<Vec<_>>(),
            vec!["src/app.js"]
        );
        assert!(index.excluded.secret >= 2);
        assert!(index.excluded.binary >= 1);
        assert!(index.excluded.generated >= 2);
        assert!(index.excluded.ignored >= 4);
    }

    #[test]
    fn source_that_defines_secret_detection_needles_is_not_itself_treated_as_a_secret() {
        assert!(!super::looks_secret(include_bytes!("intelligence.rs")));
        let t = Temp::new();
        t.write(
            "src/detector.rs",
            br#"const NEEDLES: &[&str] = &["api_key=", "apikey=", "access_token=", "client_secret="];
const PEM_HEADERS: &[&str] = &["-----BEGIN PRIVATE KEY-----", "-----BEGIN OPENSSH PRIVATE KEY-----"];"#,
        );
        t.write(
            "src/actual-secret.rs",
            b"const EXAMPLE: &str = \"api_key=\"; const VALUE: &str = \"api_key=abcdefghijklmnop\";",
        );
        t.write(
            "src/actual-private-key.pem.txt",
            b"-----BEGIN PRIVATE KEY-----\nZmFrZS1idXQtc2VjcmV0\n-----END PRIVATE KEY-----\n",
        );
        let index = scan(t.path()).unwrap();
        assert!(index.files.iter().any(|file| file.path == "src/detector.rs"));
        assert!(!index
            .files
            .iter()
            .any(|file| file.path == "src/actual-secret.rs"));
        assert!(!index
            .files
            .iter()
            .any(|file| file.path == "src/actual-private-key.pem.txt"));
    }

    #[test]
    fn identifies_languages_symbols_imports_and_resolved_relationships() {
        let t = Temp::new();
        t.write("package.json", br#"{"type":"module"}"#);
        t.write("src/catalog.js", b"export const taxRate = 0.2;\n");
        t.write("src/pricing.js",b"import { taxRate } from './catalog.js';\nexport function total(value){ return value * (1 + taxRate) }\n");
        t.write("src/summary.js",b"import { total } from './pricing.js';\nexport class OrderSummary { render(value){ return total(value) } }\n");
        let index = scan(t.path()).unwrap();
        assert_eq!(index.languages.get("JavaScript"), Some(&3));
        let pricing = index
            .files
            .iter()
            .find(|f| f.path == "src/pricing.js")
            .unwrap();
        assert!(pricing.symbols.contains(&"total".into()));
        assert_eq!(pricing.imports, vec!["./catalog.js"]);
        assert_eq!(pricing.dependencies, vec!["src/catalog.js"]);
        let catalog = index
            .files
            .iter()
            .find(|f| f.path == "src/catalog.js")
            .unwrap();
        assert_eq!(catalog.dependants, vec!["src/pricing.js"]);
    }

    #[test]
    fn inventories_more_than_the_old_disposable_limit_with_explicit_bounds() {
        let t = Temp::new();
        for n in 0..250 {
            t.write(
                &format!("src/module-{n:03}.js"),
                format!("export const value{n} = {n};\n").as_bytes(),
            )
        }
        let index = scan(t.path()).unwrap();
        assert_eq!(index.files.len(), 250);
        assert_eq!(index.total_files, 250);
        assert!(index.total_bytes > 5_000);
    }

    #[test]
    fn selects_objective_files_and_expands_dependencies_without_exceeding_budget() {
        let t = Temp::new();
        t.write("package.json", br#"{"type":"module"}"#);
        t.write("src/catalog.js", b"export const taxRate = 0.2;\n");
        t.write("src/pricing.js",b"import { taxRate } from './catalog.js';\nexport function orderTotal(value){ return value * (1 + taxRate) }\n");
        t.write("src/summary.js",b"import { orderTotal } from './pricing.js';\nexport function formatOrder(value){ return `Total: ${orderTotal(value)}` }\n");
        t.write("src/unrelated.js", &vec![b'x'; 8_000]);
        let index = scan(t.path()).unwrap();
        let selection = select_context(
            &index,
            "Fix formatted order totals",
            &["src/summary.js".into()],
            "small-model",
            2_000,
        );
        assert_eq!(
            selection.files,
            vec!["src/summary.js", "src/pricing.js", "src/catalog.js"]
        );
        assert!(selection.used_bytes <= selection.budget_bytes);
        assert!(selection
            .dependencies
            .iter()
            .any(|edge| edge.from == "src/summary.js" && edge.to == "src/pricing.js"));
        let rendered = render_context(t.path(), &index, &selection).unwrap();
        assert!(rendered.contains("FILE: src/summary.js"));
        assert!(rendered.contains("FILE: src/catalog.js"));
        assert!(!rendered.contains("FILE: src/unrelated.js"));
    }

    #[test]
    fn generic_objectives_receive_bounded_entry_point_context() {
        let t = Temp::new();
        t.write(
            "package.json",
            br#"{"type":"module","main":"src/index.js"}"#,
        );
        t.write("src/index.js", b"export function main(){ return 1 }\n");
        t.write("src/other.js", b"export const other = 2;\n");
        let index = scan(t.path()).unwrap();
        let selection = select_context(&index, "Make it better", &[], "small-model", 1_000);
        assert!(!selection.files.is_empty());
        assert!(selection.files.len() <= 3);
        assert!(selection.used_bytes <= selection.budget_bytes);
    }

    #[test]
    fn detects_javascript_typescript_vite_rust_and_tauri_repository_profiles() {
        let js = Temp::new();
        js.write("package.json", br#"{"type":"module"}"#);
        js.write("src/main.js", b"export const value = 1;\n");
        assert_eq!(scan(js.path()).unwrap().kind, RepositoryKind::JavaScript);

        let ts = Temp::new();
        ts.write("package.json", br#"{"scripts":{"test":"node --test"}}"#);
        ts.write("tsconfig.json", b"{}\n");
        ts.write("src/main.ts", b"export const value: number = 1;\n");
        assert_eq!(scan(ts.path()).unwrap().kind, RepositoryKind::TypeScript);

        let vite = Temp::new();
        vite.write(
            "package.json",
            br#"{"dependencies":{"react":"^19.0.0"},"devDependencies":{"vite":"^6.0.0"}}"#,
        );
        vite.write("vite.config.ts", b"export default {};\n");
        vite.write("src/main.tsx", b"export function App(){ return <main/> }\n");
        assert_eq!(scan(vite.path()).unwrap().kind, RepositoryKind::ReactVite);

        let rust = Temp::new();
        rust.write("Cargo.toml", b"[package]\nname='demo'\nversion='0.1.0'\n");
        rust.write("src/lib.rs", b"pub fn answer() -> u8 { 42 }\n");
        assert_eq!(scan(rust.path()).unwrap().kind, RepositoryKind::RustCargo);

        let tauri = Temp::new();
        tauri.write(
            "package.json",
            br#"{"dependencies":{"@tauri-apps/api":"^2"},"devDependencies":{"vite":"^6"}}"#,
        );
        tauri.write("src/main.tsx", b"export function App(){ return <main/> }\n");
        tauri.write(
            "src-tauri/Cargo.toml",
            b"[package]\nname='desktop'\nversion='0.1.0'\n",
        );
        tauri.write("src-tauri/tauri.conf.json", b"{}\n");
        tauri.write("src-tauri/src/main.rs", b"fn main() {}\n");
        assert_eq!(scan(tauri.path()).unwrap().kind, RepositoryKind::Tauri);
        assert_eq!(
            serde_json::to_string(&RepositoryKind::JavaScript).unwrap(),
            r#""JAVASCRIPT""#
        );
        assert_eq!(
            serde_json::to_string(&RepositoryKind::TypeScript).unwrap(),
            r#""TYPESCRIPT""#
        );
    }

    #[test]
    fn resolves_rust_modules_and_typescript_runtime_extension_imports() {
        let t = Temp::new();
        t.write("Cargo.toml", b"[package]\nname='mixed'\nversion='0.1.0'\n");
        t.write(
            "src/lib.rs",
            b"pub mod engine;\npub use crate::engine::run;\n",
        );
        t.write("src/engine.rs", b"mod state;\npub fn run() {}\n");
        t.write("src/engine/state.rs", b"pub struct State;\n");
        t.write(
            "web/main.ts",
            b"import { value } from './value.js';\nexport const result = value;\n",
        );
        t.write("web/value.ts", b"export const value: number = 42;\n");
        let index = scan(t.path()).unwrap();
        assert_eq!(
            index
                .files
                .iter()
                .find(|file| file.path == "src/lib.rs")
                .unwrap()
                .dependencies,
            vec!["src/engine.rs"]
        );
        assert_eq!(
            index
                .files
                .iter()
                .find(|file| file.path == "src/engine.rs")
                .unwrap()
                .dependencies,
            vec!["src/engine/state.rs"]
        );
        assert_eq!(
            index
                .files
                .iter()
                .find(|file| file.path == "web/main.ts")
                .unwrap()
                .dependencies,
            vec!["web/value.ts"]
        );
    }
}
