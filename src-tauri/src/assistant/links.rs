//! Which name of one file stands for what in another file of the project, for
//! JavaScript, TypeScript and Python. Names handed on by a third file are
//! followed. What cannot be resolved for certain is left out, never guessed.
use super::{flow::{self, Flow}, standards};
use std::collections::{BTreeMap, BTreeSet};

/// File and name there; `*` is the whole file.
pub(super) type Place = (String, String);
const ENDS: &[&str] = &[".ts", ".tsx", ".js", ".jsx", ".mjs", ".cjs", ".vue", ".svelte", "/index.ts", "/index.tsx", "/index.js", "/index.mjs"];

fn plain(t: &str) -> bool { !t.is_empty() && t.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '$') }
pub(super) fn ext(path: &str) -> &str { path.rsplit_once('.').map_or("", |(_, e)| e) }
fn js(ext: &str) -> bool { ["js", "jsx", "ts", "tsx", "mjs", "cjs", "vue", "svelte"].contains(&ext) }
/// The file an import of this place means.
fn file(path: &str, to: &str, has: &dyn Fn(&str) -> bool) -> Option<String> {
    let dir = path.rsplit_once('/').map_or("", |x| x.0);
    let mut tries = Vec::new();
    if ext(path) == "py" {
        for base in [to.to_owned(), format!("src/{to}"), if dir.is_empty() { to.into() } else { format!("{dir}/{to}") }] { tries.push(format!("{base}.py")); tries.push(format!("{base}/__init__.py")) }
    } else {
        for base in [to.to_owned(), format!("src/{to}")] {
            tries.push(base.clone());
            tries.extend(ENDS.iter().map(|e| format!("{base}{e}")));
            // `./x.js` may be written as x.ts.
            if let Some(b) = base.strip_suffix(".js") { tries.push(format!("{b}.ts")); tries.push(format!("{b}.tsx")) }
        }
    }
    tries.into_iter().find(|t| t != path && has(t))
}
/// The place named by one Python import, seen from the file.
fn module(path: &str, m: &str) -> String {
    let up = m.len() - m.trim_start_matches('.').len();
    let rest = m.trim_start_matches('.').replace('.', "/");
    if up == 0 { return rest }
    let mut parts: Vec<&str> = path.split('/').collect();
    for _ in 0..up { parts.pop(); }
    if !rest.is_empty() { parts.push(&rest) }
    parts.join("/")
}
fn list(t: &str, between: &str) -> Vec<(String, String)> { t.trim().trim_matches(['{', '}', '(', ')', ' ', '\n', ';']).split(',').filter_map(|one| { let one = one.trim().trim_start_matches("type "); let (a, b) = one.split_once(between).unwrap_or((one, one)); let (a, b) = (a.trim(), b.trim()); (plain(a) && plain(b)).then(|| (a.into(), b.into())) }).collect() }

/// What a file takes from others (name here → place) and what it hands on
/// (name for others → place).
#[derive(Default)]
struct Names { types: BTreeMap<String, Place>, taken: BTreeMap<String, Place>, passed: BTreeMap<String, Place>, all: Vec<String>, main: Option<String> }
fn names(path: &str, f: &Flow, has: &dyn Fn(&str) -> bool) -> Names {
    let (e, mut out) = (ext(path), Names::default());
    for (n, l) in f.lines.iter().enumerate() {
        let t = l.trim();
        if e == "py" {
            if let Some((m, what)) = t.strip_prefix("from ").and_then(|r| r.split_once(" import ")) {
                let base = module(path, m.trim());
                for (a, b) in list(&f.statement(n, what), " as ") {
                    // `from app import db` names a file, `from app.db import find` a function.
                    if let Some(at) = file(path, &if base.is_empty() { a.clone() } else { format!("{base}/{a}") }, has) { out.taken.insert(b, (at, "*".into())); }
                    else if let Some(at) = file(path, &base, has) { out.taken.insert(b, (at, a)); }
                }
            } else if let Some(r) = t.strip_prefix("import ") {
                for (a, b) in r.split(',').filter_map(|x| x.split_once(" as ")).map(|(a, b)| (a.trim(), b.trim())).chain(r.split(',').map(str::trim).filter(|x| plain(x)).map(|x| (x, x))) { if let Some(at) = file(path, &module(path, a), has) { out.taken.insert(b.into(), (at, "*".into())); } }
                // `import app.base`: used by its whole name.
                for a in r.split(',').map(str::trim).filter(|x| x.contains('.') && x.split('.').all(plain)) { if let Some(at) = file(path, &module(path, a), has) { out.taken.insert(a.into(), (at, "*".into())); } }
            }
            continue;
        }
        if !js(e) { break }
        let begins = ["import ", "import{", "export {", "export{", "export *"].iter().any(|k| t.starts_with(k));
        if begins && !t.starts_with("import(") {
            let mut whole = t.to_owned();
            for more in f.lines.iter().skip(n + 1).take(40) { if whole.contains(" from ") || whole.contains("} from") || whole.ends_with(';') || whole.contains('}') { break } whole.push(' '); whole.push_str(more.trim()) }
            let Some((left, right)) = whole.rsplit_once("from") else {
                for (a, b) in whole.strip_prefix("export").filter(|r| r.trim_start().starts_with('{')).map(|r| list(r, " as ")).unwrap_or_default() { if a != b { out.passed.insert(b, (path.into(), a)); } }
                continue;
            };
            let Some(at) = standards::import(path, &format!("import x from {}", right.trim())).and_then(|to| file(path, &to, has)) else { continue };
            if let Some(r) = left.strip_prefix("export") {
                if r.trim().starts_with('*') { match r.split_once(" as ") { Some((_, b)) => { out.passed.insert(b.trim().into(), (at, "*".into())); } None => out.all.push(at) } }
                else { for (a, b) in list(r, " as ") { out.passed.insert(b, (at.clone(), a)); } }
                continue;
            }
            let left = left.trim_start_matches("import").trim();
            // Types are kept apart: no value comes this way.
            if let Some(r) = left.strip_prefix("type ") { for (a, b) in list(r, " as ") { out.types.insert(b, (at.clone(), a)); } continue }
            let (main, rest) = match left.find(['{', '*']) { Some(i) => (left[..i].trim().trim_end_matches(',').trim(), &left[i..]), None => (left, "") };
            if plain(main) { out.taken.insert(main.into(), (at.clone(), "default".into())); }
            if let Some((_, b)) = rest.strip_prefix('*').and_then(|r| r.split_once("as ")) { out.taken.insert(b.trim().into(), (at, "*".into())); } else { for (a, b) in list(rest, " as ") { out.taken.insert(b, (at.clone(), a)); } }
        } else if let Some((left, _)) = t.split_once("require(").filter(|(l, r)| l.trim_end().ends_with('=') && r.trim_end_matches([';', ' ']).ends_with(')')) {
            let Some(at) = standards::import(path, t).and_then(|to| file(path, &to, has)) else { continue };
            let left = left.trim().trim_end_matches('=').trim().trim_start_matches("const ").trim_start_matches("let ").trim_start_matches("var ").trim();
            if plain(left) { out.taken.insert(left.into(), (at, "*".into())); } else if left.starts_with('{') { for (a, b) in list(left, ":") { out.taken.insert(b, (at.clone(), a)); } }
        } else if let Some(r) = t.strip_prefix("export default ").or_else(|| t.strip_prefix("module.exports =").filter(|r| !r.trim().starts_with('{'))) {
            let r = r.trim().trim_start_matches("async ").trim_start_matches("function").trim_start_matches("abstract ").trim_start_matches("class ").trim();
            // An object made here and handed on: its class is what counts.
            if let Some(c) = r.strip_prefix("new ") { let c: String = c.chars().take_while(|c| c.is_alphanumeric() || *c == '_' || *c == '$').collect(); out.main = Some(format!("new {c}")); continue }
            let name: String = r.chars().take_while(|c| c.is_alphanumeric() || *c == '_' || *c == '$').collect();
            if plain(&name) { out.main = Some(name) }
        }
    }
    out
}

pub(super) struct Links { files: BTreeMap<String, Names> }
impl Links {
    pub(super) fn read(flows: &BTreeMap<String, Flow>) -> Self {
        let has = |p: &str| flows.contains_key(p);
        Self { files: flows.iter().map(|(p, f)| (p.clone(), names(p, f, &has))).collect() }
    }
    /// Follows a name to the file that defines it.
    pub(super) fn end(&self, place: &Place) -> Place {
        let (mut at, mut seen) = (place.clone(), BTreeSet::new());
        while seen.insert(at.clone()) {
            let Some(f) = self.files.get(&at.0) else { break };
            if at.1 == "default" { if let Some(m) = &f.main { at = (at.0, m.clone()); continue } }
            if let Some(next) = f.passed.get(&at.1).or_else(|| f.taken.get(&at.1)) { at = next.clone(); continue }
            // `models.Base`, where `models` is a whole file.
            if let Some((a, b)) = at.1.rsplit_once('.').filter(|(a, _)| f.taken.contains_key(*a)) { let whole = self.end(&(at.0.clone(), a.into())); if whole.1 == "*" { at = (whole.0, b.into()); continue } }
            break;
        }
        at
    }
    /// Files that hand everything of theirs on, for a name found nowhere else.
    fn through(&self, place: &Place, defines: &dyn Fn(&Place) -> bool) -> Option<Place> {
        let end = self.end(place);
        if defines(&end) { return Some(end) }
        let (mut walk, mut seen, mut hits) = (vec![end.0.clone()], BTreeSet::new(), BTreeSet::new());
        while let Some(f) = walk.pop() { if !seen.insert(f.clone()) { continue } for a in self.files.get(&f).into_iter().flat_map(|n| &n.all) { let p = self.end(&(a.clone(), end.1.clone())); if defines(&p) { hits.insert(p); } walk.push(a.clone()) } }
        if hits.len() == 1 { hits.pop_first() } else { None }
    }
    /// The methods of a class with the file that defines each, also those of
    /// classes it extends in other files.
    fn methods(&self, (file, class): &Place, flows: &BTreeMap<String, Flow>, deep: usize) -> BTreeMap<String, Place> {
        let mut out = BTreeMap::new();
        let Some(f) = flows.get(file) else { return out };
        let Some((own, parent)) = f.methods(class) else {
            // Taken in from another file before it was used here.
            let far = self.above(file, class, flows).unwrap_or_else(|| self.end(&(file.clone(), class.clone())));
            return if deep < 5 && far.0 != *file { self.methods(&(far.0.clone(), flows.get(&far.0).and_then(|f| f.class_of(&far.1)).unwrap_or(far.1)), flows, deep + 1) } else { out };
        };
        if let Some(p) = parent.filter(|_| deep < 5) { out = self.methods(&(file.clone(), p.to_owned()), flows, deep + 1) }
        for m in own { out.insert(m.into(), (file.clone(), format!("{class}$${m}"))); }
        out
    }
    /// The file and class a class extends.
    fn above(&self, file: &str, parent: &str, flows: &BTreeMap<String, Flow>) -> Option<Place> {
        if flows.get(file)?.methods(parent).is_some() { return Some((file.into(), parent.into())) }
        let far = self.through(&(file.to_owned(), parent.to_owned()), &|p| flows.get(&p.0).is_some_and(|f| f.class_of(&p.1).is_some()))?;
        Some((far.0.clone(), flows.get(&far.0)?.class_of(&far.1)?))
    }
    /// Functions a file can call that are defined elsewhere: `find`, or
    /// `db.find` for a whole file taken in as `db`.
    pub(super) fn functions(&self, path: &str, flows: &BTreeMap<String, Flow>) -> BTreeMap<String, Place> {
        let defines = |p: &Place| flows.get(&p.0).is_some_and(|f| f.open(&p.1) || f.class_of(&p.1).is_some() || f.keeps(&p.1).is_some());
        let open = |p: &Place| flows.get(&p.0).is_some_and(|f| f.open(&p.1));
        let mut out = BTreeMap::new();
        let (Some(names), Some(me)) = (self.files.get(path), flows.get(path)) else { return out };
        for (here, place) in &names.taken {
            if place.1 != "*" { if let Some(p) = self.through(place, &defines) { if p.1 != "*" {
                match flows.get(&p.0).and_then(|f| f.class_of(&p.1)) {
                    Some(class) => for (m, at) in self.methods(&(p.0.clone(), class), flows, 0) { if flows.get(&at.0).is_some_and(|f| f.open(&at.1)) { out.insert(format!("{here}.{m}"), at); } },
                    // A list or an object that keeps functions.
                    None => match flows.get(&p.0).and_then(|f| f.keeps(&p.1)) {
                        Some(all) => for (key, what) in all { if let Some(at) = self.through(&(p.0.clone(), what.to_owned()), &open) { out.entry(format!("{here}.{key}")).or_insert(at); } },
                        None => { out.insert(here.clone(), p); }
                    },
                }
                continue;
            } } if self.end(place).1 != "*" { continue } }
            let at = self.end(place);
            for l in &me.lines { for (i, _) in l.match_indices(&format!("{here}.")) {
                if l[..i].ends_with(|c: char| c.is_alphanumeric() || c == '_' || c == '$' || c == '.') { continue }
                let rest = &l[i + here.len() + 1..];
                let name: String = rest.chars().take_while(|c| c.is_alphanumeric() || *c == '_' || *c == '$').collect();
                if let Some((file, class)) = self.through(&(at.0.clone(), name.clone()), &|p| flows.get(&p.0).is_some_and(|f| f.class_of(&p.1).is_some())).and_then(|p| Some((p.0.clone(), flows.get(&p.0)?.class_of(&p.1)?))) {
                    for (m, at) in self.methods(&(file, class), flows, 0) { if open(&at) { out.insert(format!("{here}.{name}.{m}"), at); } }
                    continue;
                }
                if rest[name.len()..].starts_with(['(', ')', ',', ';']) || rest.len() == name.len() { if let Some(p) = self.through(&(at.0.clone(), name.clone()), &defines) { if flows.get(&p.0).is_some_and(|f| f.open(&p.1)) { out.insert(format!("{here}.{name}"), p); } } }
            } }
        }
        out
    }
    /// Where a type used in a file is described.
    pub(super) fn typed(&self, path: &str, name: &str) -> Option<Place> { let f = self.files.get(path)?; f.types.get(name).or_else(|| f.taken.get(name)).map(|p| self.end(p)) }
    /// Where the names of a file come from in the end, with the first step.
    pub(super) fn origins(&self, path: &str) -> Vec<(String, Place, Place)> { self.files.get(path).into_iter().flat_map(|n| &n.taken).map(|(here, p)| (here.clone(), p.clone(), self.end(p))).collect() }
}

/// Follows values between files: what one file hands to a function of
/// another, and what that function gives back.
pub(super) fn connect(flows: &mut BTreeMap<String, Flow>) {
    let links = Links::read(flows);
    let known: BTreeMap<String, BTreeMap<String, Place>> = flows.keys().map(|p| (p.clone(), links.functions(p, flows))).filter(|(_, k)| !k.is_empty()).collect();
    let bodies: Vec<(String, String, String)> = known.iter().flat_map(|(p, all)| all.iter().map(move |(here, at)| (p, here, at))).filter_map(|(p, here, at)| Some((p.clone(), here.clone(), flows[&at.0].body(&at.1)?))).collect();
    for (p, here, body) in bodies { if let Some(f) = flows.get_mut(&p) { f.far_bodies.insert(here, body); } }
    // Classes and those that extend them in another file.
    let up: BTreeMap<Place, Place> = flows.iter().flat_map(|(p, f)| f.extended().into_iter().filter_map(|(c, parent)| Some(((p.clone(), c.to_owned()), links.above(p, parent?, flows)?))).collect::<Vec<_>>()).collect();
    let above = |c: &Place| { let mut out = Vec::new(); let mut at = up.get(c); while let Some(p) = at.filter(|p| !out.contains(*p) && *p != c) { out.push(p.clone()); at = up.get(p) } out };
    // For each class those of other files that share its fields.
    let mut kin: BTreeMap<Place, BTreeSet<Place>> = BTreeMap::new();
    let mut below: BTreeMap<Place, BTreeSet<Place>> = BTreeMap::new();
    for c in up.keys() { for a in above(c) { if a.0 != c.0 { kin.entry(c.clone()).or_default().insert(a.clone()); kin.entry(a.clone()).or_default().insert(c.clone()); below.entry(a).or_default().insert(c.clone()); } } }
    let methods: Vec<(Place, Vec<(String, String, Vec<String>)>)> = below.iter().map(|(a, all)| (a.clone(), all.iter().map(|(p, c)| (p.clone(), c.clone(), flows[p].methods(c).map_or(vec![], |m| m.0.into_iter().map(str::to_owned).collect()))).collect())).collect();
    for ((p, c), all) in methods { if let Some(f) = flows.get_mut(&p) { f.far_kin.insert(c, all); } }
    let sign = |v: flow::Value, file: &str| match v { flow::Value::Outside(t) => flow::Value::Outside(if t.contains(": ") { t } else { format!("{file}: {t}") }), v => v };
    // Only the names of the fields for now; nothing is certain about them.
    let fields: BTreeMap<Place, Vec<(Place, String)>> = kin.iter().map(|(c, all)| (c.clone(), all.iter().flat_map(|k| flows[&k.0].fields_of(&k.1).into_iter().map(move |f| (k.clone(), f.to_owned()))).collect())).collect();
    for ((p, c), all) in &fields { if let Some(f) = flows.get_mut(p) { for (_, name) in all { f.far_fields.insert((c.clone(), name.clone()), flow::Value::Unknown); } } }
    let touched: BTreeSet<&String> = known.keys().chain(kin.keys().map(|k| &k.0)).collect();
    for p in &touched { if let Some(f) = flows.get_mut(*p) { f.ready() } }
    // Until nothing new is found; a few rounds, as within one file.
    for _ in 0..5 {
        let (mut given, mut back): (BTreeMap<String, Vec<(String, usize, flow::Value)>>, Vec<(String, String, flow::Value)>) = Default::default();
        let mut held: BTreeMap<String, BTreeMap<(String, usize), BTreeSet<String>>> = BTreeMap::new();
        for (path, all) in &known {
            let f = &flows[path];
            for (here, at) in all {
                back.push((path.clone(), here.clone(), sign(flows[&at.0].gives(&at.1), &at.0)));
                for (n, args) in f.handed(here) { for (i, a) in args.iter().enumerate() { given.entry(at.0.clone()).or_default().push((at.1.clone(), i, sign(f.of(n, a), path))) } }
            }
            // Functions handed over as values, called in the other file.
            for (to, i, what) in f.hands_on() {
                let Some(at) = all.get(to) else { continue };
                let what = if what.starts_with('@') { what.clone() } else { let (file, name) = all.get(&what.replace("$$", ".")).cloned().unwrap_or((path.clone(), what.clone())); format!("@{file}\n{name}") };
                let what = what.strip_prefix(&format!("@{}\n", at.0)).map(str::to_owned).unwrap_or(what);
                held.entry(at.0.clone()).or_default().entry((at.1.clone(), *i)).or_default().insert(what);
            }
        }
        for (path, f) in flows.iter() { for (file, name, n, args) in f.sent() { for (i, a) in args.iter().enumerate() { given.entry(file.to_owned()).or_default().push((name.to_owned(), i, sign(f.of(n, a), path))) } } }
        let mut stored: BTreeMap<String, BTreeMap<(String, String), flow::Value>> = BTreeMap::new();
        for ((p, c), all) in &fields { for (k, name) in all {
            let v = sign(flows[&k.0].field_here(&k.1, name), &k.0);
            let e = stored.entry(p.clone()).or_default().entry((c.clone(), name.clone())).or_insert_with(|| v.clone());
            // One nobody knows makes the whole field uncertain, as in one file.
            if v == flow::Value::Unknown || *e == flow::Value::Fixed { *e = v }
        } }
        let mut moved = false;
        for (path, all) in held { if let Some(f) = flows.get_mut(&path) { if f.far_held != all { f.far_held = all; f.again(); moved = true } } }
        for (path, all) in stored { if let Some(f) = flows.get_mut(&path) { if f.far_fields != all { f.far_fields = all; f.again(); moved = true } } }
        for (path, here, v) in back { if let Some(f) = flows.get_mut(&path) { moved |= f.learn(here, v) } }
        for (path, all) in given { if let Some(f) = flows.get_mut(&path) { moved |= f.receive(all) } }
        if !moved { break }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn all(files: &[(&str, &str)]) -> BTreeMap<String, Flow> { files.iter().map(|(p, t)| ((*p).to_owned(), Flow::read(ext(p), t))).collect() }
    #[test]
    fn names_are_followed_to_the_file_that_defines_them() {
        let f = all(&[
            ("src/a.js", "import {\n  find as look,\n  other\n} from './shared';\nimport go from './go.js';\nimport * as db from './db.js';\nimport express from 'express';\nconst { put } = require('./db');\nlook(1); db.put(2); db.gone(3);\n"),
            ("src/shared/index.js", "export { find } from '../db.js';\nexport * from '../more';\n"),
            ("src/db.js", "export function find(q) {\n  return q;\n}\nexport const put = (v) => v;\n"),
            ("src/more.ts", "export function other() {\n  return 1;\n}\n"),
            ("src/go.js", "export default function start(x) {\n  return x;\n}\n"),
            ("app/view.py", "from .store import load as get\nfrom app import store\nimport os\nget(1)\nstore.load(2)\n"), ("app/store.py", "def load(n):\n    return n\n"),
        ]);
        let l = Links::read(&f);
        let of = |p: &str| l.functions(p, &f).into_iter().map(|(a, (b, c))| format!("{a}={b}#{c}")).collect::<Vec<_>>();
        assert_eq!(of("src/a.js"), ["db.put=src/db.js#put", "go=src/go.js#start", "look=src/db.js#find", "other=src/more.ts#other", "put=src/db.js#put"]);
        assert_eq!(of("app/view.py"), ["get=app/store.py#load", "store.load=app/store.py#load"]);
        // A circle of names ends.
        let f = all(&[("a.js", "export { x } from './b.js';\nimport { x } from './b.js';\n"), ("b.js", "export { x } from './a.js';\n")]);
        assert!(Links::read(&f).functions("a.js", &f).is_empty());
    }
    #[test]
    fn values_are_followed_from_one_file_into_another() {
        let mut f = all(&[
            ("web.js", "import { find } from './db.js';\nimport * as help from './help.js';\nfind(req.query.id);\nconst n = help.who();\nrun(n);\nrun(help.fixed());\nsafe(req.body.x);\n"),
            ("db.js", "import { deep } from './deep.js';\nexport function find(id) {\n  run(id);\n  deep(id);\n}\nexport function unused(id) {\n  run(id);\n}\n"),
            ("deep.js", "export function deep(v) {\n  run(v);\n}\n"),
            ("help.js", "export const who = () => req.query.name;\nexport const fixed = () => 'x';\n"),
        ]);
        connect(&mut f);
        let out = |s: &str| flow::Value::Outside(s.into());
        assert_eq!(f["db.js"].of(2, "id"), out("web.js: req.query.id (3) → id (2)"));
        assert_eq!(f["deep.js"].of(1, "v"), out("web.js: req.query.id (3) → id (2) → v (1)"));
        assert_eq!(f["db.js"].of(6, "id"), flow::Value::Unknown);
        assert_eq!(f["web.js"].of(4, "n"), out("help.js: req.query.name (1) → who() → n (4)"));
        assert_eq!(f["web.js"].of(5, "help.fixed()"), flow::Value::Fixed);
    }
    #[test]
    fn methods_are_followed_into_the_file_of_their_class() {
        let mut f = all(&[
            ("web.ts", "import { Store } from './store.js';\nimport shared, { users } from './all.js';\nconst s = new Store();\ns.find(req.query.id);\nshared.find(req.query.a);\nusers.list(req.query.b);\nconst n = users.who();\nrun(n);\n"),
            ("store.ts", "import { Base } from './base.js';\nexport class Store extends Base {\n  find(id: string) {\n    this.ask(id);\n  }\n}\n"),
            ("base.ts", "export abstract class Base {\n  ask(q) {\n    run(q);\n  }\n}\n"),
            ("all.ts", "import { Store } from './store.js';\nexport default new Store();\nexport const users = new Users();\nclass Users {\n  list(p) {\n    run(p);\n  }\n  who() {\n    return req.query.name;\n  }\n}\n"),
        ]);
        connect(&mut f);
        let out = |s: &str| flow::Value::Outside(s.into());
        assert_eq!(f["store.ts"].of(3, "id"), out("web.ts: req.query.id (4) → id (3)"));
        assert_eq!(f["base.ts"].of(2, "q"), out("web.ts: req.query.id (4) → id (3) → q (2)"));
        assert_eq!(f["all.ts"].of(5, "p"), out("web.ts: req.query.b (6) → p (5)"));
        assert_eq!(f["web.ts"].of(7, "n"), out("all.ts: req.query.name (9) → Users.who() → n (7)"));
        let l = Links::read(&f);
        assert_eq!(l.functions("web.ts", &f)["shared.find"], ("store.ts".to_owned(), "Store$$find".to_owned()));
    }
    #[test]
    fn classes_that_extend_one_of_another_file_share_its_fields() {
        let out = |s: &str| flow::Value::Outside(s.into());
        let base = "export class Base {\n  constructor(word) {\n    this.word = word;\n  }\n  start(q) {\n    this.write(q);\n  }\n  show() {\n    run(this.more);\n  }\n}\n";
        let child = "import { Base } from './base.js';\nexport class Search extends Base {\n  constructor(word) {\n    super(word);\n    this.more = req.body.more;\n  }\n  go() {\n    run(this.word);\n  }\n  write(line) {\n    run(line);\n  }\n}\n";
        let web = "import { Search } from './search.js';\nconst s = new Search(req.query.q);\ns.go();\ns.start(req.query.line);\n";
        let read = |base: &str, child: &str| { let mut f = all(&[("web.js", web), ("base.js", base), ("search.js", child)]); connect(&mut f); f };
        let f = read(base, child);
        // Stored by the class above, used in the one that extends it, and the other way round.
        assert_eq!(f["search.js"].of(7, "this.word"), out("web.js: req.query.q (2) → word (3) → word (2) → this.word (3)"));
        assert_eq!(f["base.js"].of(8, "this.more"), out("search.js: req.body.more → this.more (5)"));
        // Called above, written below.
        assert_eq!(f["search.js"].of(10, "line"), out("web.js: req.query.line (4) → q (5) → line (10)"));
        // Looked at in the other file, or replaced there: not certain.
        assert_eq!(read(&base.replace("    this.word = word;", "    if (!OK.test(word)) throw 1;\n    this.word = word;"), child)["search.js"].of(7, "this.word"), flow::Value::Unknown);
        assert_eq!(read(&base.replace("  show() {", "  write(line) {\n    run(line);\n  }\n  show() {"), child)["base.js"].of(9, "line"), flow::Value::Unknown);
        let f = { let mut f = all(&[("app/base.py", "class Base:\n    def __init__(self, word):\n        self._word = word\n        self._t = 'x'\n\n    def go(self):\n        run(self._t)\n"), ("app/web.py", "from .base import Base as Up\n\nclass Page(Up):\n    def show(self):\n        run(self._word)\n\nPage(request.args['q']).show()\n")]); connect(&mut f); f };
        assert_eq!(f["app/web.py"].of(4, "self._word"), out("app/web.py: request.args['q'] (7) → word (2) → self._word (3)"));
        assert_eq!(f["app/base.py"].of(6, "self._t"), flow::Value::Unknown);
    }
    #[test]
    fn functions_handed_to_another_file_are_followed() {
        let out = |s: &str| flow::Value::Outside(s.into());
        let mut f = all(&[
            ("web.js", "import { each } from './each.js';\nimport { save } from './save.js';\nfunction go(v) {\n  run(v);\n}\neach(req.query.a, go);\neach(req.query.b, save);\nreq.query.c.forEach((x) => each(x, (y) => {\n  run(y);\n}));\n"),
            ("each.js", "export function each(x, fn) {\n  fn(x);\n}\n"),
            ("save.js", "export function save(v) {\n  run(v);\n}\n"),
        ]);
        connect(&mut f);
        for (file, line, name) in [("web.js", 3, "v"), ("save.js", 1, "v")] { assert_eq!(f[file].of(line, name), out(&format!("web.js: req.query.a (6) → x (1) → v ({})", if file == "web.js" { 3 } else { 1 })), "{file}") }
        assert!(matches!(f["web.js"].of(8, "y"), flow::Value::Outside(_)));
        let mut f = all(&[("a.js", "import { save } from './save.js';\nreq.body.list.map(save);\n"), ("save.js", "export function save(v) {\n  run(v);\n}\n")]);
        connect(&mut f);
        assert_eq!(f["save.js"].of(1, "v"), out("a.js: req.body.list (2) → v (1)"));
    }
    #[test]
    fn lists_objects_and_classes_of_a_package_are_followed_between_files() {
        let out = |s: &str| flow::Value::Outside(s.into());
        let mut f = all(&[
            ("web.js", "import { routes, steps } from './routes.js';\nroutes.save(req.query.a);\nroutes[kind](req.query.b);\nfor (const s of steps) s(req.query.c);\n"),
            ("routes.js", "import { save } from './save.js';\nexport const routes = {\n  save,\n  show(w) {\n    run(w);\n  },\n};\nfunction one(x) {\n  run(x);\n}\nexport const steps = [one];\n"),
            ("save.js", "export function save(v) {\n  run(v);\n}\n"),
        ]);
        connect(&mut f);
        assert_eq!([f["save.js"].of(1, "v"), f["routes.js"].of(4, "w"), f["routes.js"].of(8, "x")], [out("web.js: req.query.a (2) → v (1)"), out("web.js: req.query.b (3) → w (4)"), out("web.js: req.query.c (4) → x (8)")]);
        // Extended by a dotted name, in both languages and in both ways to import.
        let base = "class Base:\n    def __init__(self, word):\n        self._word = word\n\n    def ask(self, q):\n        run(q)\n\n    def go(self):\n        self.write(request.args['w'])\n";
        for (import, name) in [("from app import base", "base"), ("import app.base", "app.base"), ("import app.base as b", "b")] {
            let mut f = all(&[("app/base.py", base), ("app/web.py", &format!("{import}\n\nclass Page({name}.Base):\n    def show(self):\n        run(self._word)\n        self.ask(request.args['a'])\n\n    def write(self, line):\n        run(line)\n\nPage(request.args['q']).show()\n"))]);
            connect(&mut f);
            assert_eq!(f["app/web.py"].of(4, "self._word"), out("app/web.py: request.args['q'] (11) → word (2) → self._word (3)"), "{import}");
            assert_eq!(f["app/base.py"].of(5, "q"), out("app/web.py: request.args['a'] (6) → q (5)"), "{import}");
            assert_eq!(f["app/web.py"].of(8, "line"), out("app/base.py: request.args['w'] (9) → line (8)"), "{import}");
        }
        let mut f = all(&[
            ("models.js", "export class Base {\n  constructor(id) {\n    this.id = id;\n  }\n  ask(q) {\n    run(q);\n  }\n}\n"), ("index.js", "export * as models from './models.js';\n"),
            ("web.js", "import * as models from './models.js';\nclass Page extends models.Base {\n  constructor(id) {\n    super(id);\n  }\n  show() {\n    run(this.id);\n  }\n}\nnew Page(req.query.q).show();\nconst b = new models.Base(1);\nb.ask(req.query.a);\n"),
            ("two.js", "import { models } from './index.js';\nclass Two extends models.Base {\n  show() {\n    this.id = req.body.id;\n  }\n}\n"),
        ]);
        connect(&mut f);
        assert_eq!(f["web.js"].of(6, "this.id"), out("web.js: req.query.q (10) → id (3) → id (2) → this.id (3)"));
        assert_eq!(f["models.js"].of(5, "q"), out("web.js: req.query.a (12) → q (5)"));
        assert!(f["models.js"].far_kin["Base"].iter().any(|k| k.0 == "two.js" && k.1 == "Two"));
    }
    #[test]
    fn what_a_class_stores_is_followed_from_the_file_that_makes_it() {
        let mut f = all(&[
            ("web.ts", "import { Store } from './store.js';\nconst s = new Store(req.query.id);\ns.go();\n"),
            ("store.ts", "export class Store {\n  constructor(private id: string) {}\n  go() {\n    run(this.id);\n  }\n}\n"),
        ]);
        connect(&mut f);
        assert_eq!(f["store.ts"].of(3, "this.id"), flow::Value::Outside("web.ts: req.query.id (2) → id → this.id (2)".into()));
    }
}
