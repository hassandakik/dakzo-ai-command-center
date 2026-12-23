//! Import shortcuts a project sets up for itself: `paths` and `baseUrl` of
//! tsconfig or jsconfig with `extends`, `imports` of package.json, aliases in a
//! Vite, Webpack or Svelte configuration written out as text, and packages of
//! the same workspace. Configurations are read, never run; what is computed
//! in them is left out.
use super::{files, flow};
use serde_json::Value;
use std::{cell::RefCell, collections::HashMap, path::{Path, PathBuf}, rc::Rc};

/// One shortcut: text before and after `*`, whether there is one, and the
/// places it can mean, from the project's folder.
#[derive(Debug, PartialEq)]
struct Rule { before: String, after: String, open: bool, to: Vec<String> }
#[derive(Default)]
struct Here { root: PathBuf, known: HashMap<String, Rc<Vec<Rule>>>, packages: Option<Rc<Vec<Rule>>> }
thread_local! { static HERE: RefCell<Option<Here>> = const { RefCell::new(None) }; }
/// While this lives, imports read in this thread follow the project's shortcuts.
pub(super) struct Scope(Option<Here>);
impl Drop for Scope { fn drop(&mut self) { let old = self.0.take(); HERE.with(|h| *h.borrow_mut() = old) } }
pub(super) fn of(root: &Path) -> Scope { Scope(HERE.with(|h| h.borrow_mut().replace(Here { root: root.into(), ..Default::default() }))) }

/// `a/b` and `../c` as one path inside the project; nothing if it leaves it.
fn join(dir: &str, to: &str) -> Option<String> {
    let mut parts: Vec<&str> = if to.starts_with('/') { vec![] } else { dir.split('/').filter(|p| !p.is_empty()).collect() };
    for p in to.split('/') { match p { "" | "." => {} ".." => { parts.pop()?; } p => parts.push(p) } }
    Some(parts.join("/"))
}
fn text(root: &Path, path: &str) -> Option<String> {
    let full = files::inside(root, path)?;
    // A link could lead out of the project.
    if std::fs::symlink_metadata(&full).ok().filter(|m| m.is_file() && m.len() < 1 << 20).is_none() { return None }
    std::fs::read_to_string(full).ok()
}
/// These files may hold comments and a comma at the end.
fn loose(t: &str) -> Option<Value> {
    if let Ok(v) = serde_json::from_str(t.trim_start_matches('\u{feff}')) { return Some(v) }
    let clean = flow::code("js", t.trim_start_matches('\u{feff}')).join("\n");
    let (mut out, mut quote, mut skip) = (String::new(), false, false);
    for c in clean.chars() {
        if quote { if skip { skip = false } else if c == '\\' { skip = true } else if c == '"' { quote = false } out.push(c); continue }
        if c == '"' { quote = true }
        if c == '}' || c == ']' { let end = out.trim_end().len(); if out[..end].ends_with(',') { out.truncate(end - 1) } }
        out.push(c);
    }
    serde_json::from_str(&out).ok()
}
fn rule(from: &str, to: Vec<String>) -> Rule { let (before, after, open) = match from.split_once('*') { Some((a, b)) => (a, b, true), None => (from, "", false) }; Rule { before: before.into(), after: after.into(), open, to } }
/// The rules of one tsconfig. What it extends counts where it says nothing.
fn typed(root: &Path, path: &str, depth: usize) -> Option<Vec<Rule>> {
    if depth > 6 { return None }
    let v = loose(&text(root, path)?)?;
    let dir = path.rsplit_once('/').map_or("", |x| x.0);
    let o = &v["compilerOptions"];
    let base = o["baseUrl"].as_str().and_then(|b| join(dir, b));
    let mut out = Vec::new();
    for (from, to) in o["paths"].as_object().into_iter().flatten() {
        let to: Vec<String> = to.as_array().into_iter().flatten().filter_map(|t| join(base.as_deref().unwrap_or(dir), t.as_str()?)).collect();
        if !to.is_empty() { out.push(rule(from, to)) }
    }
    if let Some(b) = &base { out.push(rule("*", vec![if b.is_empty() { "*".into() } else { format!("{b}/*") }])) }
    if !out.is_empty() { return Some(out) }
    let named = |v: &Value| -> Vec<String> { match v { Value::String(s) => vec![s.clone()], Value::Array(a) => a.iter().filter_map(|x| x.as_str().or_else(|| x["path"].as_str()).map(str::to_owned)).collect(), _ => vec![] } };
    named(&v["extends"]).into_iter().rev().chain(named(&v["references"])).filter(|e| e.starts_with('.')).find_map(|e| {
        let at = join(dir, &e)?;
        [at.clone(), format!("{at}.json"), join(&at, "tsconfig.json")?].iter().find_map(|p| typed(root, p, depth + 1))
    })
}
/// `'@': path.resolve(__dirname, './src')` and the like, only when the place
/// is written out.
fn bundled(dir: &str, t: &str) -> Vec<Rule> {
    let lines = flow::code("js", t);
    let Some(from) = lines.iter().position(|l| l.contains("alias")) else { return vec![] };
    let mut out = Vec::new();
    for l in lines[from..].iter().take(60) {
        let l = l.split_once("alias").map_or(l.as_str(), |x| x.1.trim_start_matches([':', ' ', '{', '[']));
        // Every second part stands in quotes.
        let marks: Vec<&str> = l.split(['\'', '"', '`']).collect();
        let quoted: Vec<&str> = marks.iter().skip(1).step_by(2).copied().collect();
        let bare = l.split(':').next().unwrap_or("").trim();
        let (key, place) = match quoted.len() {
            0 => { if l.trim() == "}" || l.trim() == "}," || l.trim() == "]," { break } continue }
            1 if !bare.is_empty() && bare.chars().all(|c| c.is_alphanumeric() || "_$".contains(c)) => (bare, quoted[0]),
            1 => continue,
            _ => (quoted[0], *quoted.last().unwrap_or(&"")),
        };
        if !(place.starts_with(['.', '/']) || l.contains("__dirname") || l.contains("import.meta")) || place.contains('$') { continue }
        let Some(to) = join(dir, &if place.starts_with('/') { format!("{dir}{place}") } else { place.to_owned() }) else { continue };
        let key = key.trim_end_matches('/');
        if key.is_empty() { continue }
        out.push(rule(key, vec![to.clone()]));
        out.push(rule(&format!("{key}/*"), vec![format!("{to}/*")]));
    }
    out
}
impl Here {
    fn rules(&mut self, dir: &str) -> Rc<Vec<Rule>> {
        if let Some(r) = self.known.get(dir) { return r.clone() }
        let at = |f: &str| if dir.is_empty() { f.to_owned() } else { format!("{dir}/{f}") };
        let mut out = ["tsconfig.json", "jsconfig.json", "tsconfig.app.json"].iter().find_map(|f| typed(&self.root, &at(f), 0)).unwrap_or_default();
        for f in ["vite.config.ts", "vite.config.js", "vite.config.mts", "vite.config.mjs", "webpack.config.js", "svelte.config.js"] {
            let Some(t) = text(&self.root, &at(f)) else { continue };
            out.extend(bundled(dir, &t));
            if f.starts_with("svelte") { out.push(rule("$lib/*", vec![at("src/lib/*")])); out.push(rule("$lib", vec![at("src/lib")])) }
        }
        let own = text(&self.root, &at("package.json")).and_then(|t| serde_json::from_str::<Value>(&t).ok()).unwrap_or_default();
        for (from, to) in own["imports"].as_object().into_iter().flatten().filter(|(k, _)| k.starts_with('#')) {
            let to = to.as_str().or_else(|| to["default"].as_str()).or_else(|| to["import"].as_str());
            if let Some(to) = to.filter(|t| t.starts_with('.')).and_then(|t| join(dir, t)) { out.push(rule(from, vec![to])) }
        }
        // The longest beginning is the closest description.
        out.sort_by_key(|r| (r.open, std::cmp::Reverse(r.before.len())));
        let out = Rc::new(out);
        self.known.insert(dir.into(), out.clone());
        out
    }
    /// Packages of the same workspace by their names.
    fn packages(&mut self) -> Rc<Vec<Rule>> {
        if let Some(p) = &self.packages { return p.clone() }
        let own = text(&self.root, "package.json").and_then(|t| serde_json::from_str::<Value>(&t).ok()).unwrap_or_default();
        let list = own["workspaces"].as_array().or_else(|| own["workspaces"]["packages"].as_array()).cloned().unwrap_or_default();
        let mut wanted: Vec<String> = list.iter().filter_map(|v| v.as_str().map(str::to_owned)).collect();
        if let Some(t) = text(&self.root, "pnpm-workspace.yaml") { wanted.extend(t.lines().skip_while(|l| !l.starts_with("packages:")).skip(1).take_while(|l| l.trim().starts_with('-') || l.trim().is_empty()).map(|l| l.trim().trim_start_matches('-').trim().trim_matches(['"', '\'']).to_owned())) }
        let mut dirs = Vec::new();
        for w in wanted.iter().filter(|w| !w.is_empty() && !w.starts_with('!')).take(40) {
            let w = w.trim_start_matches("./").trim_end_matches('/');
            match w.trim_end_matches("/**").strip_suffix("/*").or_else(|| w.strip_suffix("/**")) {
                Some(up) => dirs.extend(files::inside(&self.root, up).and_then(|d| std::fs::read_dir(d).ok()).into_iter().flatten().flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).filter_map(|e| Some(format!("{up}/{}", e.file_name().to_str()?))).take(300)),
                None => dirs.push(w.to_owned()),
            }
        }
        let mut out = Vec::new();
        for d in dirs.iter().filter(|d| join("", d).as_ref() == Some(d)) {
            let Some(v) = text(&self.root, &format!("{d}/package.json")).and_then(|t| serde_json::from_str::<Value>(&t).ok()) else { continue };
            let Some(name) = v["name"].as_str().filter(|n| !n.is_empty()) else { continue };
            let mut to = vec![format!("{d}/src/index"), format!("{d}/index")];
            for k in ["source", "main", "module"] { if let Some(p) = v[k].as_str().and_then(|p| join(d, p)) { to.push(p) } }
            out.push(rule(name, to));
            out.push(rule(&format!("{name}/*"), vec![format!("{d}/*"), format!("{d}/src/*")]));
        }
        let out = Rc::new(out);
        self.packages = Some(out.clone());
        out
    }
    fn there(&self, p: &str) -> bool {
        let is = |p: &str| files::inside(&self.root, p).is_some_and(|f| f.is_file());
        ["", ".ts", ".tsx", ".js", ".jsx", ".mjs", ".cjs", ".vue", ".svelte", "/index.ts", "/index.tsx", "/index.js", "/index.mjs"].iter().any(|e| is(&format!("{p}{e}")))
            || p.strip_suffix(".js").is_some_and(|b| [".ts", ".tsx"].iter().any(|e| is(&format!("{b}{e}"))))
    }
    fn place(&mut self, path: &str, target: &str) -> Option<String> {
        let mut dir = path.rsplit_once('/').map_or("", |x| x.0).to_owned();
        let mut sets = Vec::new();
        loop { sets.push(self.rules(&dir)); if dir.is_empty() { break } dir = dir.rsplit_once('/').map_or(String::new(), |x| x.0.to_owned()) }
        sets.push(self.packages());
        for r in sets.iter().flat_map(|s| s.iter()) {
            let Some(rest) = (if r.open { target.strip_prefix(r.before.as_str()).and_then(|x| x.strip_suffix(r.after.as_str())) } else { (target == r.before).then_some("") }) else { continue };
            // A package from outside may have the same beginning: only a file that is there counts.
            if let Some(p) = r.to.iter().filter_map(|t| join("", &t.replace('*', rest))).find(|p| self.there(p)) { return Some(p) }
        }
        None
    }
}
/// The place in the project an import means, if a shortcut leads to a file.
pub(super) fn place(path: &str, target: &str) -> Option<String> { HERE.with(|h| h.borrow_mut().as_mut()?.place(path, target)) }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shortcuts_of_every_kind_lead_to_the_file_they_mean() {
        let dir = std::env::temp_dir().join(format!("aliases-{}", super::super::store::id()));
        let put = |p: &str, t: &str| { let f = dir.join(p); std::fs::create_dir_all(f.parent().unwrap()).unwrap(); std::fs::write(f, t).unwrap() };
        put("tsconfig.base.json", "{\n // shared\n \"compilerOptions\": {\"baseUrl\": \".\", \"paths\": {\"@db/*\": [\"gone/*\", \"src/data/*\"], \"@/*\": [\"src/*\"], \"config\": [\"src/config.ts\"],},},\n}");
        put("tsconfig.json", r#"{"extends":"./tsconfig.base"}"#);
        put("apps/web/tsconfig.json", r#"{"files":[],"references":[{"path":"./tsconfig.app.json"}]}"#);
        put("apps/web/tsconfig.app.json", r##"{"compilerOptions":{"paths":{"~ui/*":["./ui/*"],"out/*":["../../../*"]}}}"##);
        put("package.json", r##"{"workspaces":["packages/*"],"imports":{"#log":"./src/log.js"}}"##);
        put("packages/money/package.json", r#"{"name":"@shop/money","main":"dist/x.js"}"#);
        put("vite.config.ts", "export default {\n resolve: { alias: {\n  '$parts': path.resolve(__dirname, './src/parts'),\n  other: `${computed}/x`,\n  '@w': fileURLToPath(new URL('./src/w', import.meta.url)),\n } }\n}");
        for f in ["src/data/users.ts", "src/data/index.ts", "src/config.ts", "src/log.js", "src/parts/a.vue", "src/w/index.js", "apps/web/ui/button.tsx", "packages/money/src/index.ts", "packages/money/src/round.ts"] { put(f, "") }
        let at = |p: &str, t: &str| place(p, t).unwrap_or_default();
        assert_eq!(at("src/a.ts", "@db/users"), "", "outside of a scope nothing is known");
        {
            let _here = of(&dir);
            let all: Vec<String> = ["@db/users", "@/data", "config", "#log", "$parts/a.vue", "@w", "src/data/users.js", "@shop/money", "@shop/money/round", "react", "@db/none"].iter().map(|t| at("src/a.ts", t)).collect();
            assert_eq!(all, ["src/data/users", "src/data", "src/config.ts", "src/log.js", "src/parts/a.vue", "src/w", "src/data/users.js", "packages/money/src/index", "packages/money/src/round", "", ""]);
            assert_eq!((at("apps/web/main.tsx", "~ui/button"), at("src/a.ts", "~ui/button"), at("apps/web/main.tsx", "out/etc/passwd")), ("apps/web/ui/button".into(), String::new(), String::new()));
            { let _other = of(&dir.join("apps")); assert_eq!(at("web/main.tsx", "@db/users"), "") }
            assert_eq!(at("src/a.ts", "@db/users"), "src/data/users", "the outer project counts again");
        }
        assert_eq!(at("src/a.ts", "@db/users"), "");
        // Neither a workspace nor a shortcut names another computer or drive.
        put("package.json", r##"{"workspaces":["//evil/share/*","\\\\evil\\share\\*","C:/x"],"imports":{"#a":"./\\\\evil\\share\\a.js","#b":"./C:/a.js"}}"##);
        { let _here = of(&dir); assert_eq!((at("src/a.ts", "#a"), at("src/a.ts", "#b"), at("src/a.ts", "\\\\evil\\share\\a")), Default::default()) }
        std::fs::remove_dir_all(dir).unwrap();
    }
}
