//! Looks for mistakes in the code itself: security, performance, business
//! logic, structure and quality. It follows values inside a file and between files, and runs nothing. What
//! the text alone proves is "confirmed"; what needs a person to look is
//! "suspected" and is always called that.
use super::{files, flow::{self, Flow, Value as Way}, links, redact, standards, store::R};
use serde_json::{json, Value};
use std::{collections::{BTreeMap, BTreeSet, HashMap}, path::Path};

const CODE: &[&str] = &["rs", "js", "jsx", "ts", "tsx", "mjs", "cjs", "vue", "svelte", "py", "java", "kt", "cs", "go", "rb", "php"];
const PER_RULE: usize = 25;

struct Hit { rule: &'static str, area: &'static str, level: &'static str, sure: bool, line: usize, way: String }

fn word(line: &str, all: &[&str]) -> bool { all.iter().any(|w| line.match_indices(w).any(|(i, _)| !line[..i].ends_with(|c: char| c.is_alphanumeric() || c == '_') && !line[i + w.len()..].starts_with(|c: char| c.is_alphanumeric() || c == '_'))) }
/// Text put together from a string and something variable.
fn built(l: &str) -> bool { l.contains("${") || l.contains("f\"") || l.contains("f'") || l.contains("format!(") || l.contains(".format(") || l.contains("\" +") || l.contains("' +") || l.contains("+ \"") || l.contains("+ '") || l.contains("\" .") || l.contains("% (") }
fn comment(l: &str) -> bool { ["//", "#", "*", "/*", "--", "<!--"].iter().any(|c| l.starts_with(c)) }

const GUARDS: &[&str] = &["auth", "admin(", "requireadmin", "permission", "role", "login_required", "isowner", "session", "policy", "guard"];
/// What is handed to one of these calls.
fn handed<'a>(l: &'a str, calls: &[&str]) -> Option<&'a str> { let low = l.to_lowercase(); calls.iter().find_map(|k| { let i = low.find(k)?; l.get(i + k.len()..) }) }

fn read(ext: &str, text: &str, values: &Flow) -> Vec<Hit> {
    let mut out: Vec<Hit> = Vec::new();
    let lines: Vec<&str> = text.lines().collect();
    // A guard set up for everything that follows.
    let guarded = values.lines.iter().position(|l| { let l = l.to_lowercase(); l.contains(".use(") && GUARDS.iter().any(|k| l.contains(k)) });
    let all = text.to_lowercase();
    // Loops still open at a line, by their indentation.
    let mut loops: Vec<usize> = Vec::new();
    let mut skip = usize::MAX;
    for (n, raw) in lines.iter().enumerate() {
        let (l, indent) = (raw.trim(), raw.len() - raw.trim_start().len());
        if l.is_empty() { continue }
        // Test code in a Rust file is left out.
        if l == "#[cfg(test)]" { skip = indent; continue }
        if skip != usize::MAX { if indent == skip && l.starts_with('}') { skip = usize::MAX } continue }
        if comment(l) || values.lines[n].trim().is_empty() { continue }
        let l = values.lines[n].trim();
        while loops.last().is_some_and(|i| indent <= *i) { loops.pop(); }
        let low = l.to_lowercase();
        let mut found: Vec<Hit> = Vec::new();
        let sql = ["select ", "insert into ", "update ", "delete from "].iter().any(|k| low.contains(&format!("\"{k}")) || low.contains(&format!("'{k}")) || low.contains(&format!("`{k}")));
        let user = flow::outside(&low).is_some();
        // Where the dangerous part comes from decides: written out here is no
        // mistake, from outside is one, anything else stays suspected.
        let mut follow = |rule: &'static str, level: &'static str, part: &str| match values.of(n, part) { Way::Fixed => {} v => found.push(Hit { rule, area: "security", level, sure: matches!(v, Way::Outside(_)), line: n + 1, way: match v { Way::Outside(w) => w, _ => String::new() } }) };
        if sql && !low.contains("params!") {
            let start = ["\"", "'", "`"].iter().flat_map(|q| ["select ", "insert into ", "update ", "delete from "].iter().filter_map(|k| low.find(&format!("{q}{k}"))).collect::<Vec<_>>()).min().unwrap_or(0);
            let start = l[..start].rfind(|c: char| !c.is_alphanumeric() && c != '!').map_or(0, |i| if l[..start].ends_with("format!(") { i.saturating_sub(7) } else { i + 1 });
            let whole = values.statement(n, l.get(start..).unwrap_or(l));
            let part = if whole.starts_with("format!(") { whole.as_str() } else { flow::first(&whole, false) };
            if built(part) || part.contains('+') { follow("sql", "high", part) }
        }
        if let Some(part) = handed(l, &["execsync(", "exec(", "os.system(", "shell_exec(", "popen("]).filter(|_| !low.contains("regex") && !low.contains(".exec(") || low.contains("child_process")) { let whole = values.statement(n, part); let part = flow::first(&whole, false); if built(part) || matches!(values.of(n, part), Way::Outside(_)) { follow("command", "high", part) } }
        else if low.contains("shell=true") { let whole = values.statement(n, l.split_once('(').map_or(l, |x| x.1)); follow("command", "high", flow::first(&whole, false)) }
        if word(&low, &["eval"]) || l.contains("new Function(") { if let Some(part) = handed(l, &["eval(", "new function("]) { let whole = values.statement(n, part); follow("eval", "high", flow::first(&whole, true)) } }
        if let Some(part) = handed(l, &[".innerhtml =", "dangerouslysetinnerhtml", "v-html=", "document.write("]) { let whole = values.statement(n, part.trim_start_matches("={{__html:").trim_start_matches("={{ __html:")); follow("html", "medium", flow::first(&whole, false).trim_matches(['"', '\'']).trim_start_matches('=')) }
        if low.contains("pickle.loads(") || low.contains("yaml.load(") && !low.contains("safe") || low.contains("unserialize(") { if let Some(part) = handed(l, &["pickle.loads(", "yaml.load(", "unserialize("]) { follow("unpack", "medium", flow::first(part, false)) } }
        out.append(&mut found);
        let mut add = |rule, area, level, sure| out.push(Hit { rule, area, level, sure, line: n + 1, way: String::new() });
        if ["rejectunauthorized: false", "rejectunauthorized:false", "verify=false", "danger_accept_invalid_certs(true)", "insecureskipverify: true", "curlopt_ssl_verifypeer, false"].iter().any(|k| low.contains(k)) { add("tls", "security", "high", true) }
        if (low.contains("md5") || low.contains("sha1")) && (low.contains("password") || low.contains("passwd")) { add("hash", "security", "high", true) }
        if ["math.random(", "random.random(", "random.randint(", "rand()"].iter().any(|k| low.contains(k)) && ["token", "password", "secret", "session", "otp"].iter().any(|k| low.contains(k)) { add("random", "security", "high", true) }
        if low.contains("app.run(") && low.contains("debug=true") { add("debug", "security", "medium", true) }
        if low.contains("access-control-allow-origin") && low.contains('*') || low.contains("cors({ origin: '*'") { add("cors", "security", "low", false) }

        let route = ["app.delete(", "router.delete(", "app.post('/admin", "app.post(\"/admin", "app.get('/admin", "app.get(\"/admin", "methods=[\"delete\"]", "methods=['delete']", "@app.delete(", "@router.delete("].iter().any(|k| low.contains(k));
        if route {
            let near = lines[n.saturating_sub(3)..(n + 8).min(lines.len())].join(" ").to_lowercase();
            // The check may stand in a function of this file that the route names.
            let inside = values.calls(n).into_iter().chain((n + 1..(n + 3).min(lines.len())).filter(|m| values.starts(*m)).flat_map(|m| values.calls(m))).filter_map(|f| values.body(f)).map(|b| b.to_lowercase()).collect::<String>();
            if guarded.is_none_or(|g| g > n) && !GUARDS.iter().any(|k| near.contains(k) || inside.contains(k)) { add("access", "business", "high", false) }
        }
        for name in ["amount", "price", "quantity", "discount", "refund"] {
            if user && word(&low, &[name]) && !all.lines().any(|x| x.contains(name) && (x.contains('<') || x.contains('>') || x.contains("max(") || x.contains("min(") || x.contains("validate") || x.contains("schema"))) { add("amount", "business", "medium", false); break }
        }
        if (low.contains("parsefloat(") || low.contains("float(") || low.contains(": f64") || low.contains(": f32") || low.contains("double ")) && ["price", "amount", "total", "balance", "invoice"].iter().any(|w| low.contains(w)) { add("money", "business", "medium", false) }

        let asking = |t: &str| ["await fetch(", ".query(", ".execute(", ".findone(", ".findunique(", ".findall(", "requests.get(", "axios.", "cursor.execute(", ".query_row("].iter().any(|k| t.contains(k));
        // The question may stand in a function of this file that the loop calls.
        let asks = asking(&low) || !loops.is_empty() && !values.starts(n) && values.calls(n).into_iter().filter_map(|f| values.body(f)).any(|b| asking(&b.to_lowercase()));
        if asks && !loops.is_empty() { add("query_loop", "performance", "medium", false) }
        if ["readfilesync(", "writefilesync(", "execsync("].iter().any(|k| low.contains(k)) && (all.contains("express") || all.contains("createserver(")) && indent > 0 { add("sync", "performance", "low", false) }
        if low.contains("select * from") { add("select_all", "performance", "low", false) }

        let one_line = |k: &str| low.contains(k) && low[low.find(k).unwrap_or(0)..].replace(' ', "").contains("{}");
        if one_line("catch") || low.starts_with("except") && (low.ends_with(": pass") || lines.get(n + 1).is_some_and(|x| x.trim() == "pass")) || low.contains("catch") && low.ends_with('{') && lines.get(n + 1).is_some_and(|x| x.trim() == "}") { add("swallowed", "quality", "medium", true) }

        let starts = ["for ", "for(", "while ", "while("].iter().any(|k| low.starts_with(k)) || low.contains(".foreach(") || low.contains(".map(async");
        if starts && (l.ends_with(['{', ':', '(']) || ext == "rb") { loops.push(indent) }
    }
    out
}

/// Files that import each other in a circle, each circle once.
fn circles(uses: &BTreeMap<String, BTreeSet<String>>) -> Vec<Vec<String>> {
    // Tarjan's algorithm with its own stack, so deep chains cannot overflow.
    let names: Vec<&String> = uses.keys().collect();
    let at: HashMap<&String, usize> = names.iter().enumerate().map(|(i, n)| (*n, i)).collect();
    let next: Vec<Vec<usize>> = names.iter().map(|n| uses[*n].iter().filter_map(|t| at.get(t).copied()).collect()).collect();
    let (mut index, mut low, mut on, mut stack, mut count, mut out) = (vec![usize::MAX; names.len()], vec![0; names.len()], vec![false; names.len()], Vec::new(), 0, Vec::new());
    for start in 0..names.len() {
        if index[start] != usize::MAX { continue }
        let mut work = vec![(start, 0)];
        while let Some((v, i)) = work.pop() {
            if i == 0 { index[v] = count; low[v] = count; count += 1; stack.push(v); on[v] = true }
            if let Some(&w) = next[v].get(i) {
                work.push((v, i + 1));
                if index[w] == usize::MAX { work.push((w, 0)) } else if on[w] { low[v] = low[v].min(index[w]) }
                continue;
            }
            if low[v] == index[v] {
                let mut group = Vec::new();
                while let Some(w) = stack.pop() { on[w] = false; group.push(names[w].clone()); if w == v { break } }
                if group.len() > 1 || next[v].contains(&v) { group.sort(); out.push(group) }
            }
            if let Some(&(parent, _)) = work.last() { low[parent] = low[parent].min(low[v]) }
        }
    }
    out
}

/// `confirmed` are the business rules the owner confirmed in the profile.
pub(super) fn scan(root: &Path, confirmed: &[Value], tests: &[super::stacks::Stack], stop: &dyn Fn() -> bool) -> R<Vec<Value>> {
    let mut texts: BTreeMap<String, String> = BTreeMap::new();
    let mut total = 0usize;
    files::walk(root, stop, &mut |path, full, size| {
        let ext = path.rsplit_once('.').map_or("", |(_, e)| e);
        if size > files::MAX_READ || !CODE.contains(&ext) || path.contains(".min.") || super::stacks::is_test(tests, path) || path.starts_with("tests/") || path.starts_with("test/") { return true }
        if let Some(t) = std::fs::read(full).ok().and_then(|b| String::from_utf8(b).ok()) { total += t.len(); texts.insert(path.into(), t); }
        total < 48 << 20
    })?;
    let mut counts: HashMap<&str, usize> = HashMap::new();
    let mut out = Vec::new();
    let mut add = |rule: &'static str, area: &str, level: &str, sure: bool, path: &str, line: Option<usize>, note: &str, way: &str| {
        let c = counts.entry(rule).or_default();
        *c += 1;
        if *c <= PER_RULE { out.push(json!({"key":files::sha(format!("audit_{rule}\n{path}\n{note}").as_bytes())[..24],"kind":format!("audit_{rule}"),"area":area,"certainty":if sure { "confirmed" } else { "suspected" },"level":level,"path":path,"line":line,"note":note,"way":if way.is_empty() { Value::Null } else { redact::redact(&files::clip(way, 300)).into() },"link":null})) }
    };
    let _shortcuts = super::aliases::of(root);
    let mut uses: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut flows = BTreeMap::new();
    for (path, text) in &texts { if stop() { return Err("CANCELLED") } flows.insert(path.clone(), Flow::read(links::ext(path), text)); }
    links::connect(&mut flows);
    for (path, text) in &texts {
        if stop() { return Err("CANCELLED") }
        let ext = path.rsplit_once('.').map_or("", |(_, e)| e);
        let lines: Vec<&str> = text.lines().collect();
        for h in read(ext, text, &flows[path]) { add(h.rule, h.area, h.level, h.sure, path, Some(h.line), &redact::redact(&files::clip(lines[h.line - 1].trim(), 160)), &h.way) }
        let mut mine = BTreeSet::new();
        for l in &lines {
            // Only paths relative to the file and shortcuts that lead to a file are certain enough for a circle.
            if !["js", "jsx", "ts", "tsx", "mjs", "cjs", "vue", "svelte"].contains(&ext) || l.trim_start().starts_with("import type") { continue }
            let Some(to) = (if l.contains("'.") || l.contains("\".") { standards::import(path, l) } else { standards::target(path, l).and_then(|t| super::aliases::place(path, t)) }) else { continue };
            let bare = to.trim_end_matches(".js").to_owned();
            if let Some(found) = [to.clone(), format!("{bare}.ts"), format!("{bare}.tsx"), format!("{to}.js"), format!("{to}.jsx"), format!("{to}.mjs"), format!("{to}.vue"), format!("{to}/index.ts"), format!("{to}/index.tsx"), format!("{to}/index.js")].into_iter().find(|p| texts.contains_key(p)) { mine.insert(found); }
        }
        uses.insert(path.clone(), mine);
    }
    for group in circles(&uses) { add("circle", "architecture", "medium", true, &group[0], None, &group.iter().take(8).cloned().collect::<Vec<_>>().join(" → "), "") }
    for r in confirmed {
        let (path, quote) = (r["path"].as_str().unwrap_or(""), r["text"].as_str().unwrap_or(""));
        let there = files::read_text(root, path).is_ok_and(|t| t.contains(quote.split('\n').next().unwrap_or(quote)));
        if !there { add("rule_gone", "business", "high", true, path, None, quote, "") }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rules(ext: &str, text: &str) -> Vec<(&'static str, usize, bool)> { read(ext, text, &Flow::read(ext, text)).iter().map(|h| (h.rule, h.line, h.sure)).collect() }
    #[test]
    fn seeded_mistakes_are_found_and_labelled_by_what_the_text_proves() {
        assert_eq!(rules("js", "db.query(\"SELECT * FROM users WHERE id=\" + req.query.id);\ndb.query(\"SELECT id FROM users WHERE id=\" + id);\ndb.query('SELECT id FROM users WHERE id=?', [id]);\n"), [("sql", 1, true), ("select_all", 1, false), ("sql", 2, false)]);
        assert_eq!(rules("py", "os.system('rm ' + name)\nrequests.get(url, verify=False)\nh = md5(password)\ntry:\n    x()\nexcept Exception:\n    pass\n"), [("command", 1, false), ("tls", 2, true), ("hash", 3, true), ("swallowed", 6, true)]);
        assert_eq!(rules("js", "const token = Math.random();\nconst x = Math.random();\ntry { a() } catch {}\nel.innerHTML = name;\n"), [("random", 1, true), ("swallowed", 3, true), ("html", 4, false)]);
        assert_eq!(rules("js", "for (const o of orders) {\n  const c = await db.query('x');\n}\nconst d = await db.query('x');\n"), [("query_loop", 2, false)]);
        assert_eq!(rules("js", "app.delete('/orders/:id', (q, r) => remove(q));\nconst pay = req.body.amount;\nconst price = parseFloat(text);\n"), [("access", 1, false), ("amount", 2, false), ("money", 3, false)]);
        assert_eq!(rules("js", "app.delete('/orders/:id', requireAdmin, remove);\nconst amount = req.body.amount;\nif (amount > 0 && amount < 1000) pay(amount);\n"), []);
        assert_eq!(rules("js", "// eval(x)\nconst m = /a/.exec(text + '');\nmedieval('x');\n"), []);
        assert_eq!(rules("rs", "fn a() {}\n#[cfg(test)]\nmod tests {\n    fn t() { eval(x) }\n}\nfn b() { eval(x) }\n"), [("eval", 6, false)]);
    }
    #[test]
    fn a_followed_value_settles_what_a_single_line_cannot() {
        let way = |ext: &str, t: &str| read(ext, t, &Flow::read(ext, t)).into_iter().map(|h| (h.rule, h.line, h.sure, h.way)).collect::<Vec<_>>();
        assert_eq!(way("js", "const id = req.query.id;\nconst q = \"SELECT a FROM t WHERE id=\" + id;\ndb.query(q);\n"), [("sql", 2, true, "req.query.id → id (1)".into())]);
        assert_eq!(way("js", "const TABLE = 'orders';\ndb.query(`SELECT a FROM ${TABLE} WHERE id=?`, [req.query.id]);\n"), []);
        assert_eq!(way("js", "db.query('SELECT a FROM t ' +\n  'WHERE id=' + req.params.id);\n").len(), 1);
        assert_eq!(way("js", "function run(cmd) {\n  exec(cmd);\n}\nrun('ls ' + req.body.dir);\n"), [("command", 2, true, "req.body.dir (4) → cmd (1)".into())]);
        assert_eq!(way("py", "def go(n):\n    os.system('rm ' + str(int(n)))\n"), []);
        assert_eq!(way("js", "const BANNER = '<b>Hi</b>';\nel.innerHTML = BANNER;\neval('1+1');\n"), []);
        assert_eq!(rules("js", "const mine = (q, r, next) => q.user.role === 'boss' ? next() : r.end();\napp.delete('/a', mine, gone);\n"), []);
        assert_eq!(rules("js", "router.use(requireAuth);\nrouter.delete('/a', gone);\n"), []);
        assert_eq!(rules("js", "async function load(id) {\n  return db.query('x', [id]);\n}\nfor (const o of orders) {\n  await load(o);\n}\n"), [("query_loop", 5, false)]);
        assert_eq!(rules("js", "/*\neval(x)\n*/\n"), []);
    }
    #[test]
    fn circles_and_lost_business_rules_are_confirmed_from_the_files() {
        let root = std::env::temp_dir().join(format!("dakzo-audit-{}", super::super::store::id()));
        std::fs::create_dir_all(root.join("src")).unwrap();
        for (p, t) in [("a.ts", "import {b} from './b';\nexport const a = 1;\n"), ("b.ts", "import {c} from './c';\n"), ("c.ts", "import {a} from './a.js';\n// Orders above 100 need a second signature.\n"), ("d.ts", "import {a} from './a';\n")] { std::fs::write(root.join("src").join(p), t).unwrap() }
        let rule = |t: &str| json!({"path":"src/c.ts","text":t});
        let found = scan(&root, &[rule("Orders above 100 need a second signature."), rule("Orders are free on Sundays.")], &super::super::stacks::built_in(), &|| false).unwrap();
        assert_eq!(found.iter().map(|f| (f["kind"].as_str().unwrap(), f["certainty"].as_str().unwrap(), f["note"].as_str().unwrap())).collect::<Vec<_>>(), [("audit_circle", "confirmed", "src/a.ts → src/b.ts → src/c.ts"), ("audit_rule_gone", "confirmed", "Orders are free on Sundays.")]);
        let _ = std::fs::remove_dir_all(root);
    }
    #[test]
    fn weak_places_reached_from_another_file_are_confirmed() {
        let root = std::env::temp_dir().join(format!("dakzo-audit-far-{}", super::super::store::id()));
        std::fs::create_dir_all(root.join("src")).unwrap();
        for (p, t) in [
            ("src/web.js", "import { find } from './names.js';\nimport * as help from './help.js';\napp.get('/x', (req, res) => {\n  find(req.query.id);\n  db.query(`SELECT * FROM a WHERE n = ${help.table()}`);\n});\n"),
            ("src/names.js", "export { find } from './db.js';\n"),
            ("src/db.js", "export function find(id) {\n  return db.query(`SELECT * FROM a WHERE id = ${id}`);\n}\nexport function other(id) {\n  return db.query(`SELECT * FROM a WHERE id = ${id}`);\n}\n"),
            ("src/help.js", "export const table = () => 'users';\n"),
        ] { std::fs::write(root.join(p), t).unwrap() }
        let found = scan(&root, &[], &super::super::stacks::built_in(), &|| false).unwrap();
        let of = |path: &str| found.iter().filter(|f| f["path"] == path && f["kind"] == "audit_sql").map(|f| (f["line"].as_u64().unwrap(), f["certainty"].as_str().unwrap().to_owned(), f.to_string().contains("src/web.js: req.query.id (4)"))).collect::<Vec<_>>();
        assert_eq!(of("src/db.js"), [(2, "confirmed".to_owned(), true), (5, "suspected".to_owned(), false)], "{found:?}");
        assert!(of("src/web.js").is_empty(), "a fixed text of another file is no danger: {found:?}");
        let _ = std::fs::remove_dir_all(root);
    }
    #[test]
    fn a_weak_place_behind_a_shortcut_and_a_class_is_confirmed() {
        let dir = std::env::temp_dir().join(format!("audit-{}", super::super::store::id()));
        for (p, t) in [("tsconfig.json", "{\n  // short names\n  \"compilerOptions\": { \"paths\": { \"@data/*\": [\"./src/data/*\"] } },\n}"),
            ("src/web/users.ts", "import { Users } from '@data/users';\nconst users = new Users();\nexport const show = (req, res) => res.json(users.find(req.query.id));\n"),
            ("src/data/users.ts", "import { show } from '../web/users';\nexport class Users {\n  find(id: string) {\n    return this.db.query(`SELECT name FROM users WHERE id=${id}`);\n  }\n  one(id: string) {\n    return this.db.query(`SELECT name FROM users WHERE id=${id}`);\n  }\n}\n")] {
            let f = dir.join(p); std::fs::create_dir_all(f.parent().unwrap()).unwrap(); std::fs::write(f, t).unwrap();
        }
        let v = scan(&dir, &[], &[], &|| false).unwrap();
        let of = |kind: &str| v.iter().filter(|f| f["kind"] == kind).map(|f| format!("{} {}:{}", f["certainty"].as_str().unwrap(), f["path"].as_str().unwrap(), f["line"])).collect::<Vec<_>>();
        assert_eq!(of("audit_sql"), ["confirmed src/data/users.ts:4", "suspected src/data/users.ts:7"], "{v:#?}");
        assert_eq!(of("audit_circle").len(), 1, "a circle through the shortcut");
        // A border between folders holds for the shortcut too.
        let rule: super::standards::Rule = serde_json::from_value(json!({"kind":"boundary","files":"src/web/**","value":"src/data/**"})).unwrap();
        let (found, _) = standards::check(&dir, &[rule], &|| false).unwrap();
        assert!(found.iter().any(|f| f.path == "src/web/users.ts" && f.line == 1), "{}", standards::listed(&found));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
