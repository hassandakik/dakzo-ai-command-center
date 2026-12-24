//! The written picture of a project that belongs to a version: how its parts
//! depend on each other, which business rules hold and where they stand, and
//! which requirement is proven by which test. It is read from the code and
//! from what the owner confirmed. Every link is followed before the files are
//! proposed; one that leads nowhere stops them.
use super::{delivery, docs, files, onboard, rules, stacks, standards, store::R, work, Assistant};
use serde_json::Value;
use std::{collections::{BTreeMap, BTreeSet}, path::Path};

pub(super) const FILES: [&str; 3] = ["docs/ARCHITECTURE.md", "docs/RULES.md", "docs/REQUIREMENTS.md"];
fn cell(t: &str) -> String { t.replace('|', "\\|").replace(['\n', '\r'], " ") }
fn safe(t: &str) -> String { t.chars().filter(|c| c.is_alphanumeric() || *c == '_').collect() }

/// Links of a text to files of the project that lead nowhere.
pub(super) fn dead(root: &Path, from: &str, text: &str) -> Vec<String> {
    text.split("](").skip(1).filter_map(|p| p.split(')').next()).filter(|l| !l.contains(':') && !l.starts_with('#')).filter(|l| {
        let (path, line) = l.split_once("#L").map_or((*l, None), |(p, n)| (p, n.parse::<usize>().ok()));
        let mut at: Vec<String> = from.split('/').map(str::to_owned).collect();
        at.pop();
        for p in path.replace("%20", " ").replace("%28", "(").replace("%29", ")").replace("%25", "%").split('/') { match p { ".." => { at.pop(); } "." | "" => {} p => at.push(p.into()) } }
        let at = at.join("/");
        !files::inside(root, &at).is_some_and(|f| f.exists()) || line.is_some_and(|n| files::read_text(root, &at).map_or(true, |t| n == 0 || t.lines().count().max(1) < n))
    }).map(str::to_owned).collect()
}

fn architecture(p: &Value, first: &BTreeMap<String, String>) -> String {
    let list = |k: &str| p[k].as_array().cloned().unwrap_or_default();
    let named = |part: &str| first.get(part).map_or_else(|| format!("`{part}`"), |f| docs::link(FILES[0], f, 1).replacen(&format!("[{f}:1]"), &format!("[{part}]"), 1));
    let (parts, uses) = (list("parts"), list("uses"));
    let mut out = String::from("\n## Parts\n\n| Part | Files | Lines | Uses |\n| --- | --- | --- | --- |\n");
    for x in &parts {
        let name = x["name"].as_str().unwrap_or("");
        let to: Vec<String> = uses.iter().filter(|u| u["from"] == name).map(|u| format!("{} ({})", u["to"].as_str().unwrap_or(""), u["count"])).collect();
        out.push_str(&format!("| {} | {} | {} | {} |\n", named(name), x["files"], x["lines"], if to.is_empty() { "-".into() } else { cell(&to.join(", ")) }));
    }
    if !uses.is_empty() {
        let id: BTreeMap<&str, usize> = parts.iter().enumerate().filter_map(|(n, x)| Some((x["name"].as_str()?, n))).collect();
        out.push_str("\n## Map\n\n```mermaid\nflowchart LR\n");
        for (name, n) in &id { out.push_str(&format!("  p{n}[\"{}\"]\n", name.replace(['"', '[', ']'], ""))) }
        for u in &uses { if let (Some(a), Some(b)) = (id.get(u["from"].as_str().unwrap_or("")), id.get(u["to"].as_str().unwrap_or(""))) { out.push_str(&format!("  p{a} --> p{b}\n")) } }
        out.push_str("```\n");
    }
    let tables = list("tables");
    if !tables.is_empty() {
        out.push_str("\n## Data\n\n| Table | Columns | Leads to | Used in |\n| --- | --- | --- | --- |\n");
        for x in &tables {
            let columns = x["columns"].as_array().cloned().unwrap_or_default();
            let show: Vec<String> = columns.iter().map(|c| format!("{}{}{}", c["name"].as_str().unwrap_or(""), match c["type"].as_str() { Some(t) if !t.is_empty() => format!(" {t}"), _ => String::new() }, if c["key"] == true { " (key)" } else { "" })).collect();
            let to: BTreeSet<&str> = columns.iter().filter_map(|c| c["to"].as_str()).collect();
            let used: Vec<String> = x["used"].as_array().into_iter().flatten().filter_map(Value::as_str).map(|f| docs::link(FILES[0], f, 1)).collect();
            let (name, at) = (x["name"].as_str().unwrap_or(""), docs::link(FILES[0], x["path"].as_str().unwrap_or(""), x["line"].as_u64().unwrap_or(1) as usize));
            out.push_str(&format!("| {}, {at} | {} | {} | {} |\n", cell(name), cell(&show.join(", ")), if to.is_empty() { "-".into() } else { cell(&to.into_iter().collect::<Vec<_>>().join(", ")) }, if used.is_empty() { "-".into() } else { used.join(", ") }));
        }
        let links: BTreeSet<String> = tables.iter().flat_map(|x| x["columns"].as_array().into_iter().flatten().filter_map(|c| Some(format!("  {} }}o--|| {} : \"{}\"\n", safe(x["name"].as_str()?), safe(c["to"].as_str()?), safe(c["name"].as_str()?)))).collect::<Vec<_>>()).collect();
        if !links.is_empty() { out.push_str(&format!("\n```mermaid\nerDiagram\n{}```\n", links.into_iter().collect::<String>())) }
    }
    let calls = list("calls");
    if !calls.is_empty() {
        out.push_str("\n## Functions others build on\n\n| Function | Called by |\n| --- | --- |\n");
        let at = |x: &Value| format!("{} {}", x["name"].as_str().unwrap_or(""), docs::link(FILES[0], x["path"].as_str().unwrap_or(""), x["line"].as_u64().unwrap_or(1) as usize));
        for x in calls.iter().take(30) { let by: Vec<String> = x["by"].as_array().into_iter().flatten().take(5).map(at).collect(); let more = x["count"].as_u64().unwrap_or(0) as usize - by.len().min(x["count"].as_u64().unwrap_or(0) as usize); out.push_str(&format!("| {} | {}{} |\n", at(x), by.join(", "), if more > 0 { format!(" and {more} more") } else { String::new() })) }
    }
    // Two parts that need each other cannot be changed alone.
    let pairs: BTreeSet<(&str, &str)> = uses.iter().filter_map(|u| Some((u["from"].as_str()?, u["to"].as_str()?))).collect();
    let both: Vec<String> = pairs.iter().filter(|(a, b)| a < b && pairs.contains(&(*b, *a))).map(|(a, b)| format!("- `{a}` and `{b}` need each other.\n")).collect();
    if !both.is_empty() { out.push_str(&format!("\n## Mutual dependencies\n\n{}", both.concat())) }
    let starts: String = list("entries").iter().filter_map(Value::as_str).map(|e| format!("- {}\n", docs::link(FILES[0], e, 1))).collect();
    if !starts.is_empty() { out.push_str(&format!("\n## Where it starts\n\n{starts}")) }
    let tests: String = p["tests"]["files"].as_array().into_iter().flatten().filter_map(Value::as_str).map(|e| format!("- {}\n", docs::link(FILES[0], e, 1))).collect();
    out.push_str(&format!("\n## Tests\n\n{}", if tests.is_empty() { "No test files were found.\n".into() } else { tests }));
    let packs: String = list("packages").iter().filter_map(|x| Some(format!("- {}: {} packages\n", docs::link(FILES[0], x["file"].as_str()?, 1), x["count"]))).collect();
    if !packs.is_empty() { out.push_str(&format!("\n## Packages\n\n{packs}")) }
    out.push_str("\nDependencies are read from import lines, calls from the names in the code, and tables from SQL files, migrations (SQL, Rails, Django, Knex) and Prisma models. Calls that are built while the program runs are not visible here, and no database was opened.\n");
    out
}
impl Assistant {
    /// The three documents with their marked part replaced.
    pub(super) fn maps(&self, project: &str, root: &Path, adapters: &[stacks::Stack], version: &str, day: &str) -> R<Vec<(String, String)>> {
        let p = onboard::profile(root, adapters, &|| false)?;
        let short = p["revision"].as_str().map(|r| r[..r.len().min(10)].to_owned());
        let head = format!("Version {version}, {day}{}. Written by DAKZO; changes between the marks are replaced.\n", short.map(|s| format!(", read at commit {s}")).unwrap_or_default());
        // The first file of a part stands for it; test names lead to their line.
        let mut first: BTreeMap<String, String> = BTreeMap::new();
        let mut all: Vec<(String, Vec<String>)> = Vec::new();
        let names: Vec<String> = p["parts"].as_array().into_iter().flatten().filter_map(|x| x["name"].as_str().map(str::to_owned)).collect();
        files::each_text(root, &|| false, &mut |path, text| {
            if let Some(n) = names.iter().filter(|n| n.as_str() == "." && !path.contains('/') || path.starts_with(&format!("{n}/"))).max_by_key(|n| n.len()) { first.entry(n.clone()).and_modify(|f| if path < f.as_str() { *f = path.to_owned() }).or_insert_with(|| path.to_owned()); }
            if stacks::is_test(adapters, path) || text.contains("#[cfg(test)]") { all.push((path.into(), text.lines().map(|l| l.to_ascii_lowercase()).collect())) }
        })?;
        all.sort();
        let db = self.inner.db()?;
        let (kept, protected, style) = (work::data(&db, project, "profile")?, rules::of(&db, project)?, standards::of(&db, project)?);
        let needs = delivery::register(&db, project)?;
        drop(db);
        let here = |path: &str| root.join(path).is_file();

        let mut book = String::new();
        // A confirmed rule is looked up again: the line may have moved.
        let mut lines = String::new();
        for r in kept["confirmed"].as_array().into_iter().flatten() {
            let (path, quote) = (r["path"].as_str().unwrap_or(""), r["text"].as_str().unwrap_or(""));
            let now = files::read_text(root, path).ok().and_then(|t| t.lines().position(|l| l.contains(quote) || !quote.is_empty() && onboard::quoted(l).as_deref() == Some(quote)));
            lines.push_str(&match now { Some(n) => format!("- `{}` ({})\n", quote.replace('`', "'"), docs::link(FILES[1], path, n + 1)), None => format!("- `{}`: no longer found in `{path}`. Check it.\n", quote.replace('`', "'")) });
        }
        if !lines.is_empty() { book.push_str(&format!("\n## Confirmed by the owner\n\n{lines}")) }
        let guarded: String = protected.iter().map(|r| format!("- {}: {}\n", if here(&r.path) { docs::link(FILES[1], &r.path, 1) } else { format!("`{}`", r.path) }, cell(&r.text))).collect();
        if !guarded.is_empty() { book.push_str(&format!("\n## Protected files\n\n{guarded}")) }
        let wanted: String = needs.iter().filter(|r| r["rule"] == true && r["retired"] != true).map(|r| format!("- [{0}](REQUIREMENTS.md): {1}\n", r["id"].as_str().unwrap_or(""), cell(r["text"].as_str().unwrap_or("")))).collect();
        if !wanted.is_empty() { book.push_str(&format!("\n## Business rules among the requirements\n\n{wanted}")) }
        // A forbidden word may not be written here either, only that there is one.
        let style: String = style.iter().map(|r| { let l = format!("- `{}`: {} {}\n", r.files, r.kind.replace('_', " "), cell(&r.value)); if standards::of_file(std::slice::from_ref(r), FILES[1], &l).is_empty() { l } else { format!("- `{}`: {} (the value is kept in DAKZO)\n", r.files, r.kind.replace('_', " ")) } }).collect();
        if !style.is_empty() { book.push_str(&format!("\n## Coding standards\n\n{style}")) }
        if book.is_empty() { book.push_str("\nThe owner has not confirmed any rule yet.\n") }

        let mut register = String::from("\n| Number | Requirement | Kind | Last result | Tests |\n| --- | --- | --- | --- | --- |\n");
        for r in &needs {
            let id = r["id"].as_str().unwrap_or("");
            let (a, b) = (id.to_ascii_lowercase(), id.to_ascii_lowercase().replace('-', "_"));
            let found: Vec<String> = all.iter().flat_map(|(path, text)| text.iter().enumerate().filter(|(_, l)| [&a, &b].iter().any(|k| l.match_indices(k.as_str()).any(|(at, _)| !l[at + k.len()..].starts_with(|c: char| c.is_ascii_digit())))).map(|(n, _)| docs::link(FILES[2], path, n + 1)).collect::<Vec<_>>()).take(5).collect();
            register.push_str(&format!("| {id} | {} | {} | {} | {} |\n", cell(r["text"].as_str().unwrap_or("")), if r["retired"] == true { "withdrawn" } else if r["rule"] == true { "business rule" } else { "function" }, r["result"].as_str().unwrap_or("untested"), if found.is_empty() { "-".into() } else { found.join(", ") }));
        }
        if needs.is_empty() { register = "\nNo requirement is recorded for this project.\n".into() }
        register.push_str("\nThe result is the one of the last test report DAKZO read, not a new test run.\n");

        let mut out = Vec::new();
        for ((path, title), text) in FILES.iter().zip(["Architecture", "Rules", "Requirements"]).zip([architecture(&p, &first), book, register]) {
            let whole = docs::place(docs::old(root, path)?.as_deref(), title, &safe(&title.to_lowercase()), &super::redact::redact(&format!("{head}{text}")))?;
            let part = docs::marked(&whole, &safe(&title.to_lowercase())).unwrap_or("");
            // The two documents name each other and may both be new.
            if dead(root, path, part).iter().any(|l| l != "REQUIREMENTS.md") { return Err("DOCS_LINK_BROKEN") }
            out.push(((*path).to_owned(), whole));
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::services::Bench;
    use serde_json::json;
    #[test]
    fn architecture_rules_and_requirements_are_written_for_a_version_with_links_that_lead_somewhere() {
        let b = Bench::new();
        let root = b.dir.join("project");
        let write = |p: &str, t: &str| { std::fs::create_dir_all(root.join(p).parent().unwrap()).unwrap(); std::fs::write(root.join(p), t).unwrap() };
        let read = |p: &str| std::fs::read_to_string(root.join(p)).unwrap();
        let ask = |v: Value| b.call(json!({"op":"work","request":v}));
        write("package.json", "{\"version\":\"1.0.0\",\"dependencies\":{\"list\":\"1.0.0\"}}");
        write("src/ui/page.js", "import {total} from '../shop/cart.js';\nexport const page = () => total([]);\n");
        write("src/shop/cart.js", "import {page} from '../ui/page.js';\n// The price of an order must never be negative.\nexport const total = items => 0;\n");
        write("db/1.sql", "CREATE TABLE orders (id INT PRIMARY KEY, buyer INT REFERENCES buyers(id));\nCREATE TABLE buyers (id INT);\n"); write("src/shop/db.js", "import {total} from './cart.js';\nexport function save() {\n  db.query('INSERT INTO orders VALUES(?)', [sum()]);\n}\nfunction sum() {\n  return total([]);\n}\n");
        write("test/cart.test.js", "\ntest('REQ-001 adds prices', () => {});\ntest('REQ-0011 other', () => {});\n");
        b.call(json!({"op":"services","request":{"do":"delivery","project_id":b.project,"work":{"step":"require","id":null,"text":"Prices | are added","rule":true}}})).unwrap();
        ask(json!({"do":"save_standards","project_id":b.project,"rules":[{"kind":"forbidden","files":"**","value":"console.log"}]})).unwrap();
        ask(json!({"do":"make_profile","project_id":b.project})).unwrap();
        let profile = ask(json!({"do":"profile","project_id":b.project})).unwrap();
        let rule = profile["profile"]["rules"].as_array().or(profile["rules"].as_array()).unwrap().iter().find(|r| r["path"] == "src/shop/cart.js").unwrap()["id"].clone();
        ask(json!({"do":"judge_rule","project_id":b.project,"id":rule,"real":true})).unwrap();
        // The rule moves before the documents are written.
        write("src/shop/cart.js", "import {page} from '../ui/page.js';\n\n\n// The price of an order must never be negative.\nexport const total = items => 0;\n");
        let docs = |v: &str| { let id = ask(json!({"do":"write_docs","project_id":b.project,"version":v})).unwrap()["id"].clone(); ask(json!({"do":"decide_proposal","id":id,"approve":true,"without_review":true})).unwrap(); };
        docs("1.0.0");
        let (map, rules, needs) = (read(FILES[0]), read(FILES[1]), read(FILES[2]));
        assert!(map.contains("Version 1.0.0") && map.contains("| [src/shop](../src/shop/cart.js#L1) | 2 | 12 | src/ui (1) |") && map.contains("`src/shop` and `src/ui` need each other") && map.contains("flowchart LR"), "{map}");
        assert!(map.contains("| orders, [db/1.sql:1](../db/1.sql#L1) | id INT (key), buyer INT | buyers | [src/shop/db.js:1](../src/shop/db.js#L1) |") && map.contains("orders }o--|| buyers : \"buyer\""), "{map}");
        assert!(map.contains("| sum [src/shop/db.js:5](../src/shop/db.js#L5) | save [src/shop/db.js:2](../src/shop/db.js#L2) |"), "{map}");
        assert!(rules.contains("[src/shop/cart.js:4](../src/shop/cart.js#L4)") && rules.contains("[REQ-001](REQUIREMENTS.md): Prices \\| are added"), "{rules}");
        assert!(rules.contains("forbidden (the value is kept") && !rules.contains("console.log"));
        assert!(needs.contains("| REQ-001 | Prices \\| are added | business rule | untested | [test/cart.test.js:2](../test/cart.test.js#L2) |"), "{needs}");
        for f in FILES { assert_eq!(dead(&root, f, &read(f)), Vec::<String>::new(), "{f}") }
        write("src/a (1) 5%.js", "");
        assert_eq!(dead(&root, "docs/A.md", &docs::link("docs/A.md", "src/a (1) 5%.js", 1)), Vec::<String>::new());
        assert_eq!(dead(&root, "docs/A.md", "[a](../src/shop/cart.js#L99) [b](gone.md) [c](https://example.com/x)"), ["../src/shop/cart.js#L99", "gone.md"]);
        // The next version replaces only the marked part.
        write(FILES[0], &format!("Mine\n\n{map}"));
        docs("1.1.0");
        let map = read(FILES[0]);
        assert!(map.starts_with("Mine") && map.contains("Version 1.1.0") && !map.contains("Version 1.0.0"));
    }
}
