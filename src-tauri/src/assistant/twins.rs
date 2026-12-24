//! Functions that exist twice, word for word. DAKZO offers to keep one and
//! let the other file use it, one pair at a time and only where the text
//! itself shows that both do the same: everything the function mentions must
//! mean the same thing in both files. The owner approves the change, and the
//! same tests must pass before and after it.
use super::{delivery, files, fixer, proposals, structure::{self, about, family, Code, Unit}, store::R, Assistant};
use serde_json::{json, Value};
use std::{collections::{BTreeMap, BTreeSet}, path::Path};

fn word(c: char) -> bool { c.is_alphanumeric() || c == '_' || c == '$' }
fn words(t: &str) -> impl Iterator<Item = &str> { t.split(|c| !word(c)).filter(|w| !w.is_empty() && !w.starts_with(|c: char| c.is_ascii_digit())) }
fn dir(p: &str) -> &str { p.rsplit_once('/').map_or("", |x| x.0) }

/// Which file an import leads to; names of installed packages stay as they are.
fn target(all: &BTreeMap<String, String>, from: &str, to: &str, py: bool) -> String {
    let there = |p: String| all.contains_key(&p).then_some(p);
    if py {
        let up = to.len() - to.trim_start_matches('.').len();
        let mut base = if up == 0 { String::new() } else { dir(from).to_owned() };
        for _ in 1..up { base = dir(&base).to_owned() }
        let rest = to.trim_start_matches('.').replace('.', "/");
        let join = |d: &str| if d.is_empty() { rest.clone() } else { format!("{d}/{rest}") };
        let near = if up == 0 { vec![join(""), join(dir(from))] } else { vec![join(&base)] };
        return near.iter().flat_map(|n| [format!("{n}.py"), format!("{n}/__init__.py")]).find_map(there).unwrap_or_else(|| to.to_owned());
    }
    if !to.starts_with('.') { return to.to_owned() }
    let Some(base) = fixer::place(from, to) else { return to.to_owned() };
    let stem = base.rsplit_once('.').filter(|(_, e)| ["js", "jsx", "mjs"].contains(e)).map(|x| x.0.to_owned());
    std::iter::once(base.clone()).chain(["ts", "tsx", "js", "jsx", "mjs"].iter().map(|e| format!("{base}.{e}"))).chain(["ts", "js", "tsx"].iter().map(|e| format!("{base}/index.{e}"))).chain(stem.into_iter().flat_map(|s| [format!("{s}.ts"), format!("{s}.tsx")])).find_map(there).unwrap_or(base)
}
/// What every name of a file stands for: `own`, or where it comes from.
struct Names { bound: BTreeMap<String, String>, imports: BTreeSet<String>, first_import: Option<usize>, ways: Vec<(String, String)> }
fn names(all: &BTreeMap<String, String>, path: &str, text: &str) -> Names {
    let py = path.ends_with(".py");
    let mut n = Names { bound: BTreeMap::new(), imports: BTreeSet::new(), first_import: None, ways: vec![] };
    let lines: Vec<&str> = text.lines().collect();
    let mut at = 0;
    while at < lines.len() {
        let (line, start) = (lines[at], at);
        at += 1;
        let l = line.trim();
        let import = if py { l.starts_with("import ") || l.starts_with("from ") && l.contains(" import") } else { line.starts_with("import ") || line.starts_with("import{") || line.starts_with("export ") && l.contains(" from ") };
        if import {
            let mut whole = l.to_owned();
            while at < lines.len() && at - start < 60 && (if py { whole.contains('(') && !whole.contains(')') || whole.ends_with('\\') } else { !whole.contains('\'') && !whole.contains('"') }) { whole.push(' '); whole.push_str(lines[at].trim()); at += 1 }
            if n.first_import.is_none() && !line.starts_with([' ', '\t']) && !l.starts_with("from __future__") && !l.starts_with("export") { n.first_import = Some(start) }
            let whole = whole.split(" #").next().unwrap_or("").to_owned();
            let mut put = |local: &str, to: &str, original: &str| { if !local.is_empty() { n.bound.insert(local.to_owned(), format!("{to}\n{original}")); } };
            if py {
                if let Some(r) = whole.strip_prefix("import ") {
                    for one in r.split(',') { let one = one.trim(); let (m, local) = one.split_once(" as ").unwrap_or((one, one.split('.').next().unwrap_or(""))); let to = target(all, path, m.trim(), true); put(local.trim(), &to, "*"); n.imports.insert(to); }
                } else if let Some((m, r)) = whole[5..].split_once(" import") {
                    let to = target(all, path, m.trim(), true);
                    if !m.trim().starts_with('.') { n.ways.push((to.clone(), m.trim().to_owned())) }
                    for one in r.trim().trim_matches(['(', ')', '\\']).split(',') { let one = one.trim().trim_matches(['(', ')', '\\', ' ']); let (o, local) = one.split_once(" as ").unwrap_or((one, one)); put(local.trim(), &to, o.trim()); }
                    n.imports.insert(to);
                }
            } else {
                let Some(q) = whole.rfind(['\'', '"']).and_then(|e| whole[..e].rfind(['\'', '"']).map(|s| whole[s + 1..e].to_owned())) else { continue };
                let to = target(all, path, &q, false);
                n.imports.insert(to.clone());
                if !whole.starts_with("import") { continue }
                let head = whole[6..].split(" from").next().unwrap_or("").trim().trim_start_matches("type ").to_owned();
                let (outside, inside) = head.split_once('{').map_or((head.as_str(), ""), |(a, b)| (a, b.split('}').next().unwrap_or("")));
                for one in outside.split(',').map(str::trim).filter(|o| !o.is_empty() && !o.starts_with(['\'', '"'])) { match one.strip_prefix("* as ") { Some(l) => put(l.trim(), &to, "*"), None => put(one, &to, "default") } }
                for one in inside.split(',').map(|o| o.trim().trim_start_matches("type ")) { let (o, local) = one.split_once(" as ").unwrap_or((one, one)); put(local.trim(), &to, o.trim()); }
            }
            continue;
        }
        if line.starts_with([' ', '\t', '}', ')']) { continue }
        let mut own = |t: &str| for w in words(t) { n.bound.insert(w.to_owned(), "own".into()); };
        if py {
            if let Some(r) = l.trim_start_matches("async ").strip_prefix("def ").or(l.strip_prefix("class ")) { own(r.split(['(', ':']).next().unwrap_or("")) }
            else if let Some((left, _)) = l.split_once('=') { own(left.split(':').next().unwrap_or("")) }
        } else {
            let mut r = l;
            while let Some(x) = ["export ", "default ", "async ", "declare ", "abstract "].iter().find_map(|p| r.strip_prefix(p)) { r = x }
            if let Some(x) = ["const ", "let ", "var "].iter().find_map(|p| r.strip_prefix(p)) { own(if x.starts_with(['{', '[']) { x.split('=').next().unwrap_or("") } else { x.split(['=', ':', ';']).next().unwrap_or("") }) }
            else if let Some(x) = ["function*", "function", "class ", "type ", "interface ", "enum "].iter().find_map(|p| r.strip_prefix(p)) { own(x.trim().split(|c| !word(c)).next().unwrap_or("")) }
        }
    }
    n
}
/// The function as it stands, without its own name and what makes it public.
fn body(text: &str, u: &Unit) -> String {
    // A method stands further in than a function; that makes no difference.
    let deep = text.lines().nth(u.line - 1).map_or(0, |l| l.len() - l.trim_start().len());
    let t = text.lines().skip(u.line - 1).take(u.to + 1 - u.line).map(|l| l.get(deep..).unwrap_or(l.trim_start()).trim_end()).collect::<Vec<_>>().join("\n");
    let name = super::native::bare(&u.ext, &u.name);
    let t = t.strip_prefix("export ").unwrap_or(&t);
    let t = if u.ext == "rs" { ["pub ", "pub(crate) ", "pub(super) "].iter().find_map(|p| t.strip_prefix(p)).unwrap_or(t) } else { t };
    let (mut out, mut rest) = (String::new(), t);
    while let Some(i) = rest.find(name) {
        let end = i + name.len();
        let whole = !rest[..i].ends_with(word) && !rest[end..].starts_with(word);
        out.push_str(&rest[..i]); out.push_str(if whole { "\0" } else { name }); rest = &rest[end..];
    }
    out + rest
}
pub(super) struct Twin { pub keep: Unit, pub copy: Unit, pub problem: Option<&'static str>, tests: Vec<String> }
fn texts(root: &Path, stop: &dyn Fn() -> bool) -> R<BTreeMap<String, String>> {
    let mut out = BTreeMap::new();
    files::each_text(root, stop, &mut |p, t| { if ["js", "py", "rs", "go"].contains(&family(p.rsplit_once('.').map_or("", |x| x.1))) { out.insert(p.to_owned(), t.to_owned()); } })?;
    // The name of a Go module stands in a file of its own.
    let folders: BTreeSet<String> = out.keys().filter(|p| p.ends_with(".go")).flat_map(|p| { let mut all = vec![]; let mut d = dir(p); loop { all.push(d.to_owned()); if d.is_empty() { break } d = dir(d) } all }).collect();
    for d in folders { let p = if d.is_empty() { "go.mod".into() } else { format!("{d}/go.mod") }; if let Ok(t) = files::read_text(root, &p) { out.insert(p, t); } }
    Ok(out)
}
fn reaches(all: &BTreeMap<String, String>, from: &str, to: &str) -> bool {
    let (mut seen, mut open) = (BTreeSet::new(), vec![from.to_owned()]);
    while let Some(p) = open.pop() { if p == to { return true } if seen.insert(p.clone()) { if let Some(t) = all.get(&p) { open.extend(names(all, &p, t).imports) } } }
    false
}
/// Both files after the change, or why the two cannot be shown to be the same.
pub(super) fn joined(all: &BTreeMap<String, String>, keep: &Unit, copy: &Unit) -> R<(Option<String>, String)> {
    let (a, b) = (all.get(&keep.path).ok_or("NOT_FOUND")?, all.get(&copy.path).ok_or("NOT_FOUND")?);
    if a.contains('\r') || b.contains('\r') { return Err("TWIN_NO_WAY") }
    match family(&keep.ext) { "rs" => return super::native::rust(all, keep, copy), "go" => return super::native::go(all, keep, copy), _ => {} }
    let py = family(&keep.ext) == "py";
    let (na, nb) = (names(all, &keep.path, a), names(all, &copy.path, b));
    let text = body(a, keep);
    if ["this", "arguments", "__dirname", "__filename", "import.meta", "__file__", "__name__", "globals", "global", "super", "require", "eval", "exec"].iter().any(|w| if w.contains('.') { text.contains(w) } else { words(&text).any(|x| x == *w) }) { return Err("TWIN_OWN_FILE") }
    for w in words(&text) { let (x, y) = (na.bound.get(w), nb.bound.get(w)); if x != y || x.is_some_and(|x| x == "own") { return Err("TWIN_OTHER_MEANING") } }
    let (la, lb): (Vec<&str>, Vec<&str>) = (a.lines().collect(), b.lines().collect());
    let marked = |l: &[&str], u: &Unit| u.from > 1 && (l[u.from - 2].trim_start().starts_with('@') || l[u.line.saturating_sub(2)].trim_start().starts_with('@'));
    if marked(&la, keep) || marked(&lb, copy) { return Err("TWIN_OWN_FILE") }
    if !py && [a, b].iter().any(|t| t.contains("module.exports") || t.contains("require(") || t.lines().any(|l| l.starts_with("exports."))) { return Err("TWIN_NO_WAY") }
    if reaches(all, &keep.path, &copy.path) { return Err("TWIN_CIRCLE") }
    let name = if keep.name == copy.name { keep.name.clone() } else { format!("{} as {}", keep.name, copy.name) };
    let (line, kept) = if py {
        let stem = keep.path.rsplit('/').next().unwrap_or("").trim_end_matches(".py");
        let module = if dir(&keep.path) == dir(&copy.path) { let pack = if dir(&keep.path).is_empty() { "__init__.py".to_owned() } else { format!("{}/__init__.py", dir(&keep.path)) }; if all.contains_key(&pack) { format!(".{stem}") } else { stem.to_owned() } }
            // Only a way that already works somewhere in the project is used.
            else { all.iter().filter(|(p, _)| p.ends_with(".py")).find_map(|(p, t)| names(all, p, t).ways.into_iter().find(|w| w.0 == keep.path && dir(p) != dir(&keep.path)).map(|w| w.1)).ok_or("TWIN_NO_WAY")? };
        (format!("from {module} import {name}"), None)
    } else {
        let to = fixer::relative(&copy.path, &keep.path);
        // The ending is written the way the file writes its other imports.
        let bare = !nb.imports.is_empty() && !b.lines().any(|l| l.contains(" from './") && [".js'", ".ts'", ".mjs'", ".tsx'"].iter().any(|e| l.contains(e))) && b.lines().any(|l| l.contains(" from './") || l.contains(" from \"./") || l.contains(" from '../"));
        let to = if bare || keep.ext.starts_with("ts") && !b.contains(&format!(".{}'", keep.ext)) { to.rsplit_once('.').map_or(to.clone(), |x| x.0.to_owned()) } else { to };
        let head = la[keep.line - 1];
        let kept = (!head.starts_with("export ") && !la.iter().any(|l| l.starts_with("export {") && words(l).any(|w| w == keep.name))).then(|| { let mut l: Vec<String> = la.iter().map(|x| x.to_string()).collect(); l[keep.line - 1] = format!("export {head}"); l.join("\n") + if a.ends_with('\n') { "\n" } else { "" } });
        (format!("import {{ {name} }} from '{}';", if to.starts_with("../") { to } else { format!("./{to}") }), kept)
    };
    let public = !py && lb[copy.line - 1].starts_with("export ");
    let mut out: Vec<String> = lb.iter().map(|l| l.to_string()).collect();
    let instead: Vec<String> = if public { vec![format!("export {{ {} }};", copy.name)] } else { vec![] };
    out.splice(copy.from - 1..copy.to, instead);
    if out.get(copy.from.wrapping_sub(2)).is_some_and(|l| l.is_empty()) && out.get(copy.from - 1).is_some_and(|l| l.is_empty()) && !public { out.remove(copy.from - 1); }
    match nb.first_import { Some(i) if i < copy.from - 1 => out.insert(i, line), _ if py => out.insert(copy.from - 1, line), _ => out.insert(usize::from(lb.first().is_some_and(|l| l.starts_with("#!") || l.starts_with("'use ") || l.starts_with("\"use "))), line) }
    while out.last().is_some_and(|l| l.is_empty()) { out.pop(); }
    Ok((kept, out.join("\n") + "\n"))
}
pub(super) fn find(root: &Path, code: &Code, stop: &dyn Fn() -> bool) -> R<Vec<Twin>> {
    let all = texts(root, stop)?;
    let mut same: BTreeMap<(String, String), Vec<&Unit>> = BTreeMap::new();
    let mut methods: Vec<Unit> = all.iter().filter(|(p, _)| !super::unused::tested(p)).flat_map(|(p, t)| super::native::methods(p, t)).filter(|u| u.to + 1 - u.line >= 4).collect();
    // Two of one name in one file, such as for two kinds of `T`, are not told apart.
    let mut often: BTreeMap<(String, String), usize> = BTreeMap::new();
    for u in &methods { *often.entry((u.path.clone(), u.name.clone())).or_default() += 1 }
    methods.retain(|u| often[&(u.path.clone(), u.name.clone())] == 1);
    for u in &mut methods { u.tests = code.mention(&u.ext, super::native::bare(&u.ext, &u.name)) }
    for u in &methods { if let Some(o) = super::native::owner(&u.ext, &all[&u.path], u) { same.entry((u.ext.clone(), super::native::alike(&u.ext, &all, &u.path, &body(&all[&u.path], u), &o))).or_default().push(u) } }
    for u in code.units.iter().filter(|u| ["js", "py", "rs", "go"].contains(&family(&u.ext)) && u.to + 1 - u.line >= 4) { if let Some(t) = all.get(&u.path) { same.entry((u.ext.clone(), body(t, u))).or_default().push(u) } }
    let mut out = Vec::new();
    for mut g in same.into_values().filter(|g| g.len() > 1) {
        // The one others can reach already, in the shorter place, stays.
        g.sort_by_key(|u| (!u.reachable, u.name.contains(['.', ':']), u.ext == "go" && !super::native::bare("go", &u.name).starts_with(char::is_uppercase), u.path.matches('/').count(), u.path.len(), u.path.clone(), u.line));
        for copy in &g[1..] {
            if stop() { return Err("CANCELLED") }
            if copy.path == g[0].path && !["rs", "go"].contains(&copy.ext.as_str()) { continue }
            let tests: BTreeSet<String> = g[0].tests.iter().chain(&copy.tests).cloned().collect();
            let problem = joined(&all, g[0], copy).err().or(tests.is_empty().then_some("REFACTOR_NEEDS_TEST"));
            out.push(Twin { keep: g[0].clone(), copy: (*copy).clone(), problem, tests: tests.into_iter().collect() });
        }
        if out.len() >= 30 { break }
    }
    out.sort_by_key(|t| (t.problem.is_some(), std::cmp::Reverse(t.keep.to - t.keep.line)));
    Ok(out)
}
pub(super) fn show(t: &Twin) -> Value { json!({"keep":{"path":t.keep.path,"name":t.keep.name,"line":t.keep.line},"copy":{"path":t.copy.path,"name":t.copy.name,"line":t.copy.line},"lines":t.keep.to + 1 - t.keep.line,"problem":t.problem,"tests":t.tests}) }

impl Assistant {
    /// Prepares joining one pair. The tests of either function passed before.
    pub(super) fn join_twins(&self, project: &str, path: &str, name: &str, report: &str) -> R<Value> {
        (self.inner.fence)()?;
        let root = self.project_root(project)?;
        let stop = || (self.inner.fence)().is_err();
        let t = find(&root, &structure::read(&root, &stop)?, &stop)?.into_iter().find(|t| t.copy.path == path && t.copy.name == name).ok_or("NOT_FOUND")?;
        if let Some(p) = t.problem { return Err(p) }
        let since = [&t.keep.path, &t.copy.path].into_iter().chain(&t.tests).map(|p| structure::changed(&root, p)).max().unwrap_or(0);
        let before = delivery::names(&root, &report.trim().replace('\\', "/"), since)?;
        let (kept, new) = joined(&texts(&root, &stop)?, &t.keep, &t.copy)?;
        let mut changes = vec![(t.copy.path.clone(), Some(new))];
        if let Some(k) = kept { changes.insert(0, (t.keep.path.clone(), Some(k))) }
        let id = proposals::propose(&self.inner, project, "refactor", &format!("Join the copies of {}", t.copy.name), &json!([{"fact":"twin_keep","value":format!("{} · {}:{}", t.keep.name, t.keep.path, t.keep.line)},{"fact":"twin_copy","value":format!("{} · {}:{}", t.copy.name, t.copy.path, t.copy.line)},{"fact":"refactor_tests","value":format!("{} · {}", before.len(), t.tests.join(", "))}]), changes)?;
        about(&*self.inner.db()?, &id, &json!({"path":t.copy.path,"name":t.copy.name,"before":before}))?;
        Ok(json!({"id":id}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::services::Bench;
    #[test]
    fn copied_functions_are_joined_one_at_a_time_when_everything_means_the_same() {
        let b = Bench::new();
        let root = b.dir.join("project");
        let put = |p: &str, t: &str| { let f = root.join(p); std::fs::create_dir_all(f.parent().unwrap()).unwrap(); std::fs::write(f, t).unwrap() };
        let read = |p: &str| std::fs::read_to_string(root.join(p)).unwrap();
        let round = |n: &str| format!("function {n}(value) {{\n  const cut = floor(value * 100);\n  if (cut < 0) return 0;\n  return cut / 100;\n}}\n");
        put("src/math.js", &format!("import {{ floor }} from './low.js';\n\n{}\nexport const other = 1;\n", round("toCents")));
        put("src/low.js", "export const floor = Math.floor;\n");
        put("src/shop/cart.js", &format!("import {{ floor }} from '../low.js';\n\n// Same again.\nexport {}\nexport const sum = list => cents(list.length);\n", round("cents")));
        // The same text, but `floor` is something else here.
        put("src/other.js", &format!("const floor = x => x;\nexport {}", round("rounded")));
        // Would import in a circle.
        put("src/low2.js", "x\n");
        put("tests/cart.test.js", "import {cents} from '../src/shop/cart.js';\nimport {toCents} from '../src/math.js';\nimport {rounded} from '../src/other.js';\ntest('cents', () => assert(cents(1) && toCents(1) && rounded(1)));\n");
        let list = || b.a.structure(&b.project).unwrap()["twins"].clone();
        let l = list();
        assert_eq!(l.as_array().unwrap().iter().map(|t| (t["keep"]["path"].as_str().unwrap(), t["copy"]["path"].as_str().unwrap(), t["problem"].as_str())).collect::<Vec<_>>(), [("src/other.js", "src/shop/cart.js", Some("TWIN_OTHER_MEANING")), ("src/other.js", "src/math.js", Some("TWIN_OTHER_MEANING"))]);
        std::fs::remove_file(root.join("src/other.js")).unwrap();
        let l = list();
        assert_eq!((l[0]["keep"]["path"].as_str(), l[0]["copy"]["path"].as_str(), l[0]["problem"].as_str()), (Some("src/shop/cart.js"), Some("src/math.js"), None), "{l}");
        assert_eq!(b.a.join_twins(&b.project, "src/math.js", "toCents", "r.xml").err(), Some("FILE_NOT_FOUND"));
        std::thread::sleep(std::time::Duration::from_millis(20));
        let passed = "<testsuite><testcase name=\"cents\"/></testsuite>";
        put("r.xml", passed);
        let id = b.a.join_twins(&b.project, "src/math.js", "toCents", "r.xml").unwrap()["id"].as_str().unwrap().to_owned();
        assert!(read("src/math.js").contains("const cut"), "nothing changes before the approval");
        b.a.decide_proposal(&id, true, false).unwrap();
        assert_eq!(read("src/math.js"), "import { cents as toCents } from './shop/cart.js';\nimport { floor } from './low.js';\n\nexport const other = 1;\n");
        assert_eq!(list(), json!([]));
        std::thread::sleep(std::time::Duration::from_millis(20));
        put("r.xml", passed);
        b.call(json!({"op":"work","request":{"do":"check_proposal","id":id,"report":"r.xml"}})).unwrap();
        assert_eq!(b.a.structure(&b.project).unwrap()["drafts"][0]["state"], "verified");
        b.a.undo_proposal(&id).unwrap();
        assert!(read("src/math.js").contains("const cut"));
    }
    #[test]
    fn python_copies_and_the_reasons_against_joining() {
        let f = |n: &str| format!("def {n}(rows):\n    out = []\n    for r in rows:\n        out.append(clean(r))\n    return out\n");
        let go = |files: &[(&str, String)], keep: &str, copy: &str| {
            let all: BTreeMap<String, String> = files.iter().map(|(p, t)| (p.to_string(), t.clone())).collect();
            let u = |p: &str| structure::functions(p, &all[p]).into_iter().find(|u| u.name.starts_with("load")).unwrap();
            joined(&all, &u(keep), &u(copy))
        };
        let a = ("app/a.py", format!("from app.tools import clean\n\n\n{}", f("load")));
        let c = ("app/c.py", format!("\"\"\"Doc\"\"\"\nimport os\nfrom app.tools import clean\n\n\n{}\n\nprint(load_all([]))\n", f("load_all")));
        let tools = ("app/tools.py", "def clean(x):\n    return x\n".to_owned());
        assert_eq!(go(&[a.clone(), c.clone(), tools.clone()], "app/a.py", "app/c.py"), Ok((None, "\"\"\"Doc\"\"\"\nfrom a import load as load_all\nimport os\nfrom app.tools import clean\n\n\n\nprint(load_all([]))\n".into())));
        assert!(go(&[a.clone(), c.clone(), tools.clone(), ("app/__init__.py", String::new())], "app/a.py", "app/c.py").unwrap().1.contains("from .a import load as load_all"));
        let far = ("jobs/c.py", c.1.clone());
        assert_eq!(go(&[a.clone(), far.clone(), tools.clone()], "app/a.py", "jobs/c.py"), Err("TWIN_NO_WAY"));
        assert!(go(&[a.clone(), far, tools.clone(), ("main.py", "from app.a import load\n".into())], "app/a.py", "jobs/c.py").unwrap().1.contains("from app.a import load as load_all"));
        // The kept file would need the other one.
        assert_eq!(go(&[a.clone(), c.clone(), ("app/tools.py", "from app.c import x\ndef clean(x):\n    return x\n".into())], "app/a.py", "app/c.py"), Err("TWIN_CIRCLE"));
        assert_eq!(go(&[a, ("app/c.py", c.1.replace("from app.tools import clean", "clean = str")), tools], "app/a.py", "app/c.py"), Err("TWIN_OTHER_MEANING"));
    }
}
