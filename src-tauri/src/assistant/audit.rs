//! Looks for mistakes in the code itself: security, performance, business
//! logic, structure and quality. It reads line by line and runs nothing. What
//! the text alone proves is "confirmed"; what needs a person to look is
//! "suspected" and is always called that.
use super::{files, redact, standards, store::R};
use serde_json::{json, Value};
use std::{collections::{BTreeMap, BTreeSet, HashMap}, path::Path};

const CODE: &[&str] = &["rs", "js", "jsx", "ts", "tsx", "mjs", "cjs", "vue", "svelte", "py", "java", "kt", "cs", "go", "rb", "php"];
const PER_RULE: usize = 25;

struct Hit { rule: &'static str, area: &'static str, level: &'static str, sure: bool, line: usize }

fn word(line: &str, all: &[&str]) -> bool { all.iter().any(|w| line.match_indices(w).any(|(i, _)| !line[..i].ends_with(|c: char| c.is_alphanumeric() || c == '_') && !line[i + w.len()..].starts_with(|c: char| c.is_alphanumeric() || c == '_'))) }
/// The value comes from outside: a request, a form or a command line.
fn outside(l: &str) -> bool { ["req.body", "req.query", "req.params", "request.args", "request.form", "request.json", "request.get", "$_get", "$_post", "$_request", "params[", "searchparams.get", "input(", "sys.argv", "process.argv"].iter().any(|k| l.contains(k)) }
/// Text put together from a string and something variable.
fn built(l: &str) -> bool { l.contains("${") || l.contains("f\"") || l.contains("f'") || l.contains("format!(") || l.contains(".format(") || l.contains("\" +") || l.contains("' +") || l.contains("+ \"") || l.contains("+ '") || l.contains("\" .") || l.contains("% (") }
fn comment(l: &str) -> bool { ["//", "#", "*", "/*", "--", "<!--"].iter().any(|c| l.starts_with(c)) }

fn read(ext: &str, text: &str) -> Vec<Hit> {
    let mut out: Vec<Hit> = Vec::new();
    let lines: Vec<&str> = text.lines().collect();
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
        if comment(l) { continue }
        while loops.last().is_some_and(|i| indent <= *i) { loops.pop(); }
        let low = l.to_lowercase();
        let mut add = |rule, area, level, sure| out.push(Hit { rule, area, level, sure, line: n + 1 });
        let sql = ["select ", "insert into ", "update ", "delete from "].iter().any(|k| low.contains(&format!("\"{k}")) || low.contains(&format!("'{k}")) || low.contains(&format!("`{k}")));
        let user = outside(&low);
        if sql && built(l) && !low.contains("params!") { add("sql", "security", "high", user) }
        if ["exec(", "execsync(", "os.system(", "shell=true", "shell_exec(", "popen("].iter().any(|k| low.contains(k)) && !low.contains("regex") && !low.contains(".exec(") && (built(l) || user || low.contains("shell=true")) { add("command", "security", "high", user) }
        if word(&low, &["eval"]) && low.contains("eval(") || l.contains("new Function(") { add("eval", "security", "high", user) }
        if (low.contains(".innerhtml =") || low.contains("dangerouslysetinnerhtml") || low.contains("v-html=") || low.contains("document.write(")) && !low.contains("= ''") && !low.contains("= \"\"") { add("html", "security", "medium", user) }
        if ["rejectunauthorized: false", "rejectunauthorized:false", "verify=false", "danger_accept_invalid_certs(true)", "insecureskipverify: true", "curlopt_ssl_verifypeer, false"].iter().any(|k| low.contains(k)) { add("tls", "security", "high", true) }
        if (low.contains("md5") || low.contains("sha1")) && (low.contains("password") || low.contains("passwd")) { add("hash", "security", "high", true) }
        if ["math.random(", "random.random(", "random.randint(", "rand()"].iter().any(|k| low.contains(k)) && ["token", "password", "secret", "session", "otp"].iter().any(|k| low.contains(k)) { add("random", "security", "high", true) }
        if low.contains("pickle.loads(") || low.contains("yaml.load(") && !low.contains("safe") || low.contains("unserialize(") { add("unpack", "security", "medium", user) }
        if low.contains("app.run(") && low.contains("debug=true") { add("debug", "security", "medium", true) }
        if low.contains("access-control-allow-origin") && low.contains('*') || low.contains("cors({ origin: '*'") { add("cors", "security", "low", false) }

        let route = ["app.delete(", "router.delete(", "app.post('/admin", "app.post(\"/admin", "app.get('/admin", "app.get(\"/admin", "methods=[\"delete\"]", "methods=['delete']", "@app.delete(", "@router.delete("].iter().any(|k| low.contains(k));
        if route { let near = lines[n.saturating_sub(3)..(n + 8).min(lines.len())].join(" ").to_lowercase(); if !["auth", "admin(", "requireadmin", "permission", "role", "login_required", "isowner", "session", "policy", "guard"].iter().any(|k| near.contains(k)) { add("access", "business", "high", false) } }
        for name in ["amount", "price", "quantity", "discount", "refund"] {
            if user && word(&low, &[name]) && !all.lines().any(|x| x.contains(name) && (x.contains('<') || x.contains('>') || x.contains("max(") || x.contains("min(") || x.contains("validate") || x.contains("schema"))) { add("amount", "business", "medium", false); break }
        }
        if (low.contains("parsefloat(") || low.contains("float(") || low.contains(": f64") || low.contains(": f32") || low.contains("double ")) && ["price", "amount", "total", "balance", "invoice"].iter().any(|w| low.contains(w)) { add("money", "business", "medium", false) }

        let asks = ["await fetch(", ".query(", ".execute(", ".findone(", ".findunique(", ".findall(", "requests.get(", "axios.", "cursor.execute(", ".query_row("].iter().any(|k| low.contains(k));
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
    let mut add = |rule: &'static str, area: &str, level: &str, sure: bool, path: &str, line: Option<usize>, note: &str| {
        let c = counts.entry(rule).or_default();
        *c += 1;
        if *c <= PER_RULE { out.push(json!({"key":files::sha(format!("audit_{rule}\n{path}\n{note}").as_bytes())[..24],"kind":format!("audit_{rule}"),"area":area,"certainty":if sure { "confirmed" } else { "suspected" },"level":level,"path":path,"line":line,"note":note,"link":null})) }
    };
    let mut uses: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (path, text) in &texts {
        if stop() { return Err("CANCELLED") }
        let ext = path.rsplit_once('.').map_or("", |(_, e)| e);
        let lines: Vec<&str> = text.lines().collect();
        for h in read(ext, text) { add(h.rule, h.area, h.level, h.sure, path, Some(h.line), &redact::redact(&files::clip(lines[h.line - 1].trim(), 160))) }
        let mut mine = BTreeSet::new();
        for l in &lines {
            // Only paths relative to the file are certain enough for a circle.
            if !["js", "jsx", "ts", "tsx", "mjs", "cjs", "vue", "svelte"].contains(&ext) || !(l.contains("'.") || l.contains("\".")) || l.trim_start().starts_with("import type") { continue }
            let Some(to) = standards::import(path, l) else { continue };
            let bare = to.trim_end_matches(".js").to_owned();
            if let Some(found) = [to.clone(), format!("{bare}.ts"), format!("{bare}.tsx"), format!("{to}.js"), format!("{to}.jsx"), format!("{to}.mjs"), format!("{to}.vue"), format!("{to}/index.ts"), format!("{to}/index.tsx"), format!("{to}/index.js")].into_iter().find(|p| texts.contains_key(p)) { mine.insert(found); }
        }
        uses.insert(path.clone(), mine);
    }
    for group in circles(&uses) { add("circle", "architecture", "medium", true, &group[0], None, &group.iter().take(8).cloned().collect::<Vec<_>>().join(" → ")) }
    for r in confirmed {
        let (path, quote) = (r["path"].as_str().unwrap_or(""), r["text"].as_str().unwrap_or(""));
        let there = files::read_text(root, path).is_ok_and(|t| t.contains(quote.split('\n').next().unwrap_or(quote)));
        if !there { add("rule_gone", "business", "high", true, path, None, quote) }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rules(ext: &str, text: &str) -> Vec<(&'static str, usize, bool)> { read(ext, text).iter().map(|h| (h.rule, h.line, h.sure)).collect() }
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
    fn circles_and_lost_business_rules_are_confirmed_from_the_files() {
        let root = std::env::temp_dir().join(format!("dakzo-audit-{}", super::super::store::id()));
        std::fs::create_dir_all(root.join("src")).unwrap();
        for (p, t) in [("a.ts", "import {b} from './b';\nexport const a = 1;\n"), ("b.ts", "import {c} from './c';\n"), ("c.ts", "import {a} from './a.js';\n// Orders above 100 need a second signature.\n"), ("d.ts", "import {a} from './a';\n")] { std::fs::write(root.join("src").join(p), t).unwrap() }
        let rule = |t: &str| json!({"path":"src/c.ts","text":t});
        let found = scan(&root, &[rule("Orders above 100 need a second signature."), rule("Orders are free on Sundays.")], &super::super::stacks::built_in(), &|| false).unwrap();
        assert_eq!(found.iter().map(|f| (f["kind"].as_str().unwrap(), f["certainty"].as_str().unwrap(), f["note"].as_str().unwrap())).collect::<Vec<_>>(), [("audit_circle", "confirmed", "src/a.ts → src/b.ts → src/c.ts"), ("audit_rule_gone", "confirmed", "Orders are free on Sundays.")]);
        let _ = std::fs::remove_dir_all(root);
    }
}
