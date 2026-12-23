//! What the data of a project looks like and which functions carry it: tables
//! from SQL files, migrations in their order, SQL inside code, and Prisma
//! models; and which functions are called from where. Everything is read from
//! the files. No database is opened.
use super::{files, joint, stacks, store::R, structure::{self, family}};
use serde_json::{json, Value};
use std::{collections::{BTreeMap, BTreeSet, HashMap}, path::Path};

#[derive(Default, Clone, Debug, PartialEq)]
struct Column { name: String, kind: String, key: bool, required: bool, to: Option<String> }
#[derive(Default, Clone, Debug)]
struct Table { path: String, line: usize, columns: Vec<Column> }
#[derive(Default)]
struct Schema { tables: BTreeMap<String, Table> }

fn word(c: char) -> bool { c.is_alphanumeric() || c == '_' || c == '$' }
/// Comments become spaces, so every place keeps its line.
fn bare(sql: &str) -> String {
    let (mut out, mut rest) = (String::with_capacity(sql.len()), sql);
    while let Some(c) = rest.chars().next() {
        let cut = if rest.starts_with("--") { rest.find('\n').unwrap_or(rest.len()) } else if rest.starts_with("/*") { rest.find("*/").map_or(rest.len(), |i| i + 2) } else { 0 };
        if cut > 0 { out.extend(rest[..cut].chars().map(|c| if c == '\n' { '\n' } else { ' ' })); rest = &rest[cut..]; continue }
        out.push(c);
        rest = &rest[c.len_utf8()..];
    }
    out
}
/// A name with or without quotes and schema, and what follows it.
fn name(t: &str) -> Option<(String, &str)> {
    let mut t = t.trim_start().trim_start_matches('\\');
    let mut last = String::new();
    loop {
        let q = t.chars().next()?;
        let close = match q { '"' | '`' => Some(q), '[' => Some(']'), _ => None };
        if let Some(c) = close { let end = t[1..].find(c)? + 1; last = t[1..end].to_owned(); t = &t[end + 1..]; }
        else { let end = t.find(|c| !word(c)).unwrap_or(t.len()); if end == 0 { return None } last = t[..end].to_owned(); t = &t[end..]; }
        match t.strip_prefix('.') { Some(r) => t = r, None => break }
    }
    (!last.is_empty() && last.len() < 100 && last.chars().all(|c| word(c) || c == ' ' || c == '-')).then_some((last, t))
}
/// The parts of a bracket at the start of the text, and its length.
fn parts(t: &str) -> Option<Vec<&str>> {
    let (mut deep, mut quote, mut from, mut out) = (0, None, 1, Vec::new());
    for (i, c) in t.char_indices() {
        if let Some(q) = quote { if c == q { quote = None } continue }
        match c { '\'' => quote = Some(c), '(' => deep += 1, ',' if deep == 1 => { out.push(&t[from..i]); from = i + 1 } ')' => { deep -= 1; if deep == 0 { out.push(&t[from..i]); return Some(out) } } _ => {} }
        if i > 200_000 { return None }
    }
    None
}
fn starts<'a>(t: &'a str, words: &[&str]) -> Option<&'a str> {
    let mut t = t.trim_start();
    for w in words { if !t.get(..w.len())?.eq_ignore_ascii_case(w) || t[w.len()..].starts_with(word) { return None } t = t[w.len()..].trim_start() }
    Some(t)
}
fn maybe<'a>(t: &'a str, words: &[&str]) -> &'a str { starts(t, words).unwrap_or(t) }
fn after<'a>(t: &'a str, words: &str) -> Option<&'a str> { let low = t.to_ascii_lowercase(); let i = low.find(words)?; Some(&t[i + words.len()..]) }
fn column(t: &str) -> Option<Column> {
    let (n, rest) = name(t)?;
    let rest = rest.split_whitespace().collect::<Vec<_>>().join(" ").replace('\\', "");
    let low = rest.to_ascii_lowercase();
    let end = [" not null", " null", " primary", " default", " references", " unique", " check", " collate", " generated", " auto", " constraint", " identity", " comment", " on "].iter().filter_map(|k| format!(" {low}").find(k)).min().unwrap_or(rest.len());
    let kind = rest[..end.min(rest.len())].trim().to_owned();
    if kind.len() > 60 || kind.starts_with(['=', ':', '{']) { return None }
    let key = low.contains("primary key");
    Some(Column { name: n, kind, key, required: key || low.contains("not null"), to: after(&rest, "references").and_then(name).map(|x| x.0) })
}
impl Schema {
    fn at(&mut self, n: &str) -> Option<&mut Table> { let k = self.tables.keys().find(|k| k.eq_ignore_ascii_case(n))?.clone(); self.tables.get_mut(&k) }
    fn rule(t: &mut Table, part: &str) -> bool {
        let part = starts(part, &["constraint"]).and_then(name).map_or(part, |x| x.1);
        if let Some(r) = starts(part, &["primary", "key"]) { for c in parts(r.trim_start_matches(|c| c != '(')).unwrap_or_default() { let c = name(c).map(|x| x.0).unwrap_or_default(); if let Some(x) = t.columns.iter_mut().find(|x| x.name.eq_ignore_ascii_case(&c)) { x.key = true; x.required = true } } return true }
        if let Some(r) = starts(part, &["foreign", "key"]) { let r = r.trim_start_matches(|c| c != '('); let to = after(r, "references").and_then(name).map(|x| x.0); for c in parts(r).unwrap_or_default() { let c = name(c).map(|x| x.0).unwrap_or_default(); if let Some(x) = t.columns.iter_mut().find(|x| x.name.eq_ignore_ascii_case(&c)) { x.to = to.clone() } } return true }
        ["unique", "check", "key", "index", "exclude", "fulltext", "spatial", "period", "like"].iter().any(|k| starts(part, &[k]).is_some_and(|r| r.starts_with('(') || *k != "key" && *k != "index" && *k != "period" && *k != "like" || r.contains('(')))
    }
    fn sql(&mut self, path: &str, text: &str) {
        let text = bare(text);
        let low = text.to_ascii_lowercase();
        let mut at = 0;
        while let Some(i) = ["create ", "alter ", "drop ", "create\n", "alter\n"].iter().filter_map(|k| low[at..].find(k)).min().map(|i| i + at) {
            at = i + 5;
            if low[..i].ends_with(word) { continue }
            let t = &text[i..];
            let line = text[..i].matches('\n').count() + 1;
            if let Some(r) = starts(t, &["create"]) {
                let r = maybe(maybe(maybe(maybe(r, &["global"]), &["temporary"]), &["temp"]), &["unlogged"]);
                let Some(r) = starts(r, &["table"]) else { continue };
                let Some((n, r)) = name(maybe(r, &["if", "not", "exists"])) else { continue };
                let r = r.trim_start_matches('\\').trim_start();
                let Some(all) = r.starts_with('(').then(|| parts(r)).flatten() else { continue };
                let mut new = Table { path: path.into(), line, columns: vec![] };
                let mut rules = Vec::new();
                for p in all { if Self::rule(&mut new.clone(), p.trim()) { rules.push(p) } else if let Some(c) = column(p) { new.columns.push(c) } }
                for p in rules { Self::rule(&mut new, p.trim()); }
                if new.columns.is_empty() { continue }
                match self.at(&n) { Some(old) => for c in new.columns { match old.columns.iter_mut().find(|x| x.name.eq_ignore_ascii_case(&c.name)) { Some(x) => *x = c, None => old.columns.push(c) } }, None => { self.tables.insert(n, new); } }
            } else if let Some(r) = starts(t, &["drop", "table"]) {
                for n in r.split(';').next().unwrap_or("").split(',') { if let Some((n, _)) = name(maybe(n, &["if", "exists"])) { self.tables.retain(|k, _| !k.eq_ignore_ascii_case(&n)) } }
            } else if let Some(r) = starts(t, &["alter", "table"]) {
                let Some((n, r)) = name(maybe(maybe(r, &["if", "exists"]), &["only"])) else { continue };
                let whole = format!("({})", r.split(';').next().unwrap_or(""));
                for p in parts(&whole).unwrap_or_default() {
                    let p = p.trim();
                    if let Some(to) = starts(p, &["rename", "to"]).and_then(name) { if let Some(k) = self.tables.keys().find(|k| k.eq_ignore_ascii_case(&n)).cloned() { if let Some(t) = self.tables.remove(&k) { self.tables.insert(to.0, t); } } continue }
                    let Some(t) = self.at(&n) else { break };
                    if let Some(r) = starts(p, &["rename"]) { if let Some((a, r)) = name(maybe(r, &["column"])) { if let Some((b, _)) = starts(r, &["to"]).and_then(name) { if let Some(c) = t.columns.iter_mut().find(|c| c.name.eq_ignore_ascii_case(&a)) { c.name = b } } } }
                    else if let Some(r) = starts(p, &["add"]) { if Self::rule(t, r) { continue } if let Some(c) = column(maybe(maybe(r, &["column"]), &["if", "not", "exists"])) { if !t.columns.iter().any(|x| x.name.eq_ignore_ascii_case(&c.name)) { t.columns.push(c) } } }
                    else if let Some(r) = starts(p, &["drop"]) { if starts(r, &["constraint"]).is_some() { continue } if let Some((c, _)) = name(maybe(maybe(r, &["column"]), &["if", "exists"])) { t.columns.retain(|x| !x.name.eq_ignore_ascii_case(&c)) } }
                    else if let Some((c, r)) = starts(p, &["alter"]).and_then(|r| name(maybe(r, &["column"]))) { if let Some(x) = t.columns.iter_mut().find(|x| x.name.eq_ignore_ascii_case(&c)) { if starts(r, &["set", "not", "null"]).is_some() { x.required = true } if starts(r, &["drop", "not", "null"]).is_some() { x.required = false } if let Some(k) = starts(r, &["type"]).or(starts(r, &["set", "data", "type"])) { x.kind = k.split(" USING").next().unwrap_or("").trim().to_owned() } } }
                }
            }
        }
    }
    fn prisma(&mut self, path: &str, text: &str) {
        let models: BTreeSet<&str> = text.lines().filter_map(|l| l.trim().strip_prefix("model ")?.split([' ', '{']).next()).collect();
        let mut open: Option<(String, Table)> = None;
        for (n, l) in text.lines().enumerate() {
            let l = l.split("//").next().unwrap_or("").trim();
            if let Some(r) = l.strip_prefix("model ") { open = Some((r.trim_end_matches('{').trim().into(), Table { path: path.into(), line: n + 1, columns: vec![] })); continue }
            let Some((called, t)) = &mut open else { continue };
            if l == "}" { if let Some((n, t)) = open.take() { self.tables.insert(n, t); } continue }
            if let Some(m) = l.strip_prefix("@@map(\"") { *called = m.split('"').next().unwrap_or("").into(); continue }
            if let Some(m) = l.strip_prefix("@@id([") { for c in m.split(']').next().unwrap_or("").split(',') { if let Some(x) = t.columns.iter_mut().find(|x| x.name == c.trim()) { x.key = true } } continue }
            let mut w = l.split_whitespace();
            let (Some(name), Some(kind)) = (w.next().filter(|n| !n.starts_with('@')), w.next()) else { continue };
            let plain = kind.trim_end_matches(['?', ']', '[']);
            if models.contains(plain) {
                // `author User @relation(fields: [authorId], …)` says where authorId leads.
                if let Some(f) = l.split_once("fields:").and_then(|x| x.1.split_once('[')).and_then(|x| x.1.split(']').next()) { for c in f.split(',') { match t.columns.iter_mut().find(|x| x.name == c.trim()) { Some(x) => x.to = Some(plain.into()), None => t.columns.push(Column { name: c.trim().into(), to: Some(plain.into()), ..Default::default() }) } } }
                continue;
            }
            let new = Column { name: name.into(), kind: kind.into(), key: l.contains("@id"), required: !kind.ends_with('?'), to: None };
            match t.columns.iter_mut().find(|x| x.name == name) { Some(x) => { let to = x.to.take(); *x = Column { to, ..new } } None => t.columns.push(new) }
        }
    }
}
/// `9_x` comes before `10_x`.
fn rank(path: &str) -> String { let mut out = String::new(); let mut digits = String::new(); for c in path.chars().chain(['\0']) { if c.is_ascii_digit() { digits.push(c); continue } if !digits.is_empty() { out.push_str(&format!("{digits:0>20}")); digits.clear() } out.push(c) } out }
fn back(path: &str) -> bool { let p = path.to_lowercase(); p.contains(".down.") || p.contains("/down/") || p.ends_with("_down.sql") || p.ends_with("/down.sql") || p.contains("rollback") }

const WORDS: &[&str] = &["from ", "join ", "into ", "update ", "table ", "exists "];
/// Tables with their columns, and where the code uses them.
pub(super) fn tables(root: &Path, adapters: &[stacks::Stack], stop: &dyn Fn() -> bool) -> R<Vec<Value>> {
    let (mut sql, mut prisma, mut code): (Vec<(String, String)>, Vec<(String, String)>, Vec<(String, String)>) = Default::default();
    files::each_text(root, stop, &mut |path, text| {
        if stacks::is_test(adapters, path) { return }
        if path.ends_with(".sql") { if !back(path) { sql.push((path.into(), text.into())) } }
        else if path.ends_with(".prisma") { prisma.push((path.into(), text.into())) }
        else if !path.ends_with(".md") {
            let own = if path.ends_with(".rs") { text.find("#[cfg(test)]").map_or(text, |i| &text[..i]) } else { text };
            let low = own.to_ascii_lowercase();
            if WORDS.iter().any(|w| low.contains(w)) || low.contains("prisma") { code.push((path.into(), own.into())) }
        }
    })?;
    sql.sort_by_key(|x| rank(&x.0));
    code.sort();
    let mut s = Schema::default();
    for (p, t) in &sql { s.sql(p, t) }
    for (p, t) in &prisma { s.prisma(p, t) }
    for (p, t) in &code { if t.to_ascii_lowercase().contains("create table") { s.sql(p, t) } }
    let lows: Vec<(&String, String)> = code.iter().map(|(p, t)| (p, t.to_ascii_lowercase())).collect();
    Ok(s.tables.iter().take(200).map(|(n, t)| {
        let low = n.to_ascii_lowercase();
        let model = { let mut c = n.chars(); c.next().map_or(String::new(), |f| format!("prisma.{}{}.", f.to_lowercase(), c.as_str())).to_ascii_lowercase() };
        let used: Vec<&String> = lows.iter().filter(|(_, x)| WORDS.iter().any(|w| ["", "\"", "`"].iter().any(|q| x.match_indices(&format!("{w}{q}{low}")).any(|(i, m)| !x[i + m.len()..].starts_with(word)))) || x.contains(&model)).map(|x| x.0).take(12).collect();
        json!({"name":n,"path":t.path,"line":t.line,"used":used,"columns":t.columns.iter().take(80).map(|c| json!({"name":c.name,"type":c.kind,"key":c.key,"required":c.required,"to":c.to})).collect::<Vec<_>>()})
    }).collect())
}
/// Functions of the project and which other functions call them, the most
/// called first. A call counts when it leads there by name and import.
pub(super) fn calls(root: &Path, adapters: &[stacks::Stack], stop: &dyn Fn() -> bool) -> R<Vec<Value>> {
    let code = structure::read(root, stop)?;
    let known = joint::read(root, adapters)?;
    let mut by: HashMap<&str, Vec<usize>> = HashMap::new();
    for (n, u) in code.units.iter().enumerate() { by.entry(u.name.as_str()).or_default().push(n) }
    let mut texts: HashMap<&str, String> = HashMap::new();
    let mut back: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
    for (n, u) in code.units.iter().enumerate() {
        if stop() { return Err("CANCELLED") }
        let text = texts.entry(u.path.as_str()).or_insert_with(|| files::read_text(root, &u.path).unwrap_or_default());
        let body = structure::cut(text, u);
        let none = vec![];
        let from = known.imports.get(&u.path).unwrap_or(&none);
        for (i, _) in body.match_indices('(') {
            let start = body[..i].rfind(|c| !word(c)).map_or(0, |x| x + body[x..].chars().next().map_or(1, char::len_utf8));
            let called = &body[start..i];
            let Some(all) = by.get(called) else { continue };
            // `x.save(` is a method of something else, unless x names the file.
            let own = !body[..start].ends_with('.');
            let hits: Vec<usize> = all.iter().copied().filter(|v| { let v = &code.units[*v]; if v.path == u.path { return own && v.name != u.name } let near = u.ext == "go" && v.ext == "go" && u.path.rsplit_once('/').map(|x| x.0) == v.path.rsplit_once('/').map(|x| x.0); family(&v.ext) == family(&u.ext) && (near || from.iter().any(|t| joint::means(t, &v.path)) || u.ext == "rs" && body[..start].ends_with(&format!("{}::", v.path.rsplit('/').next().unwrap_or("").trim_end_matches(".rs")))) }).collect();
            // A function of the same file wins over an imported one of that name.
            let pick = hits.iter().find(|v| code.units[**v].path == u.path).or(if hits.len() == 1 { hits.first() } else { None });
            if let Some(v) = pick { back.entry(*v).or_default().insert(n); }
        }
    }
    let mut all: Vec<_> = back.into_iter().collect();
    all.sort_by_key(|(v, by)| (std::cmp::Reverse(by.len()), code.units[*v].path.clone(), code.units[*v].line));
    Ok(all.into_iter().take(60).map(|(v, by)| { let u = &code.units[v]; json!({"name":u.name,"path":u.path,"line":u.line,"count":by.len(),"by":by.iter().take(8).map(|n| { let c = &code.units[*n]; json!({"name":c.name,"path":c.path,"line":c.line}) }).collect::<Vec<_>>()}) }).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn shown(s: &Schema) -> Vec<String> { s.tables.iter().map(|(n, t)| format!("{n}: {}", t.columns.iter().map(|c| format!("{} {}{}{}{}", c.name, c.kind, if c.key { " key" } else { "" }, if c.required { "!" } else { "" }, c.to.as_ref().map_or(String::new(), |t| format!(" >{t}")))).collect::<Vec<_>>().join(", "))).collect() }
    #[test]
    fn tables_are_read_from_migrations_in_their_order() {
        let mut s = Schema::default();
        s.sql("1.sql", "-- CREATE TABLE no (x INT);\nCREATE TABLE IF NOT EXISTS public.\"users\" (\n  id SERIAL PRIMARY KEY,\n  name VARCHAR(20) NOT NULL DEFAULT 'a,b)',\n  team INT REFERENCES teams(id) ON DELETE CASCADE,\n  CHECK (name <> '')\n);\ncreate table teams (id int, code text, primary key (id));\nCREATE TABLE gone (a INT);\n");
        s.sql("2.sql", "ALTER TABLE users ADD COLUMN mail TEXT NOT NULL, DROP COLUMN name;\nALTER TABLE users RENAME COLUMN team TO team_id;\nALTER TABLE teams ADD CONSTRAINT x FOREIGN KEY (code) REFERENCES codes (id);\nDROP TABLE IF EXISTS gone;\nALTER TABLE teams RENAME TO groups;\nCREATE INDEX a ON users(mail);\n");
        assert_eq!(shown(&s), ["groups: id int key!, code text >codes", "users: id SERIAL key!, team_id INT >teams, mail TEXT!"]);
        assert_eq!((s.tables["users"].line, s.tables["users"].path.as_str()), (2, "1.sql"));
        assert!(rank("m/9_a.sql") < rank("m/10_a.sql") && back("m/1.down.sql"));
    }
    #[test]
    fn prisma_models_show_keys_and_where_they_lead() {
        let mut s = Schema::default();
        s.prisma("p", "enum Role { A }\nmodel User {\n  id Int @id @default(autoincrement())\n  mail String? // x\n  posts Post[]\n}\nmodel Post {\n  id Int @id\n  author User @relation(fields: [authorId], references: [id])\n  authorId Int\n  @@map(\"posts\")\n}\n");
        assert_eq!(shown(&s), ["User: id Int key!, mail String?", "posts: id Int key!, authorId Int! >User"]);
    }
    #[test]
    fn code_that_uses_tables_and_functions_that_are_called_are_named() {
        let root = std::env::temp_dir().join(format!("dakzo-schema-{}", super::super::store::id()));
        for (p, t) in [("db/2_more.sql", "ALTER TABLE orders ADD note TEXT;"), ("db/1_start.sql", "CREATE TABLE orders (id INT PRIMARY KEY);"), ("src/db.rs", "pub fn open() {\n    run(\"CREATE TABLE IF NOT EXISTS log(id INTEGER PRIMARY KEY, text TEXT NOT NULL);\n     SELECT 1\");\n}\n"), ("src/a.js", "import {load} from './b.js';\nexport function page() {\n  return load();\n}\nfunction list() {\n  return load().x.load();\n}\n"), ("src/b.js", "export function load() {\n  return db.query('SELECT * FROM orders');\n}\n"), ("src/c.js", "function load() {\n  return 1;\n}\nfunction own() {\n  return load();\n}\n")] { let f = root.join(p); std::fs::create_dir_all(f.parent().unwrap()).unwrap(); std::fs::write(f, t).unwrap() }
        let t = tables(&root, &stacks::built_in(), &|| false).unwrap();
        assert_eq!(t.iter().map(|t| (t["name"].as_str().unwrap(), t["columns"].as_array().unwrap().len(), t["used"].clone())).collect::<Vec<_>>(), [("log", 2, json!(["src/db.rs"])), ("orders", 2, json!(["src/b.js"]))]);
        let c = calls(&root, &stacks::built_in(), &|| false).unwrap();
        assert_eq!(c.iter().map(|c| (c["name"].as_str().unwrap(), c["path"].as_str().unwrap(), c["count"].as_u64().unwrap())).collect::<Vec<_>>(), [("load", "src/b.js", 2), ("load", "src/c.js", 1)]);
        let _ = std::fs::remove_dir_all(root);
    }
}
