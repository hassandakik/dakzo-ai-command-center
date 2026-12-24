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
            let far = self.end(&(file.clone(), class.clone()));
            return if deep < 5 && far.0 != *file { self.methods(&(far.0.clone(), flows.get(&far.0).and_then(|f| f.class_of(&far.1)).unwrap_or(far.1)), flows, deep + 1) } else { out };
        };
        if let Some(p) = parent.filter(|_| deep < 5) { out = self.methods(&(file.clone(), p.to_owned()), flows, deep + 1) }
        for m in own { out.insert(m.into(), (file.clone(), format!("{class}$${m}"))); }
        out
    }
    /// Functions a file can call that are defined elsewhere: `find`, or
    /// `db.find` for a whole file taken in as `db`.
    pub(super) fn functions(&self, path: &str, flows: &BTreeMap<String, Flow>) -> BTreeMap<String, Place> {
        let defines = |p: &Place| flows.get(&p.0).is_some_and(|f| f.open(&p.1) || f.class_of(&p.1).is_some());
        let mut out = BTreeMap::new();
        let (Some(names), Some(me)) = (self.files.get(path), flows.get(path)) else { return out };
        for (here, place) in &names.taken {
            if place.1 != "*" { if let Some(p) = self.through(place, &defines) { if p.1 != "*" {
                match flows.get(&p.0).and_then(|f| f.class_of(&p.1)) {
                    Some(class) => for (m, at) in self.methods(&(p.0.clone(), class), flows, 0) { if flows.get(&at.0).is_some_and(|f| f.open(&at.1)) { out.insert(format!("{here}.{m}"), at); } },
                    None => { out.insert(here.clone(), p); }
                }
                continue;
            } } if self.end(place).1 != "*" { continue } }
            let at = self.end(place);
            for l in &me.lines { for (i, _) in l.match_indices(&format!("{here}.")) {
                if l[..i].ends_with(|c: char| c.is_alphanumeric() || c == '_' || c == '$' || c == '.') { continue }
                let rest = &l[i + here.len() + 1..];
                let name: String = rest.chars().take_while(|c| c.is_alphanumeric() || *c == '_' || *c == '$').collect();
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
    for p in known.keys() { if let Some(f) = flows.get_mut(p) { f.ready() } }
    // Three rounds, as within one file.
    for _ in 0..3 {
        let (mut given, mut back): (BTreeMap<String, Vec<(String, usize, flow::Value)>>, Vec<(String, String, flow::Value)>) = Default::default();
        for (path, all) in &known {
            let f = &flows[path];
            for (here, at) in all {
                let sign = |v: flow::Value, file: &str| match v { flow::Value::Outside(t) => flow::Value::Outside(if t.contains(": ") { t } else { format!("{file}: {t}") }), v => v };
                back.push((path.clone(), here.clone(), sign(flows[&at.0].gives(&at.1), &at.0)));
                for (n, args) in f.handed(here) { for (i, a) in args.iter().enumerate() { given.entry(at.0.clone()).or_default().push((at.1.clone(), i, sign(f.of(n, a), path))) } }
            }
        }
        let mut moved = false;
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
    fn what_a_class_stores_is_followed_from_the_file_that_makes_it() {
        let mut f = all(&[
            ("web.ts", "import { Store } from './store.js';\nconst s = new Store(req.query.id);\ns.go();\n"),
            ("store.ts", "export class Store {\n  constructor(private id: string) {}\n  go() {\n    run(this.id);\n  }\n}\n"),
        ]);
        connect(&mut f);
        assert_eq!(f["store.ts"].of(3, "this.id"), flow::Value::Outside("web.ts: req.query.id (2) → id → this.id (2)".into()));
    }
}
