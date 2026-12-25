//! Database changes written in Rails (Ruby), Django (Python) and Knex
//! (JavaScript), read as steps in their order. Nothing is run: a change that
//! is worked out while the program runs is not visible here.
use super::flow;
use std::collections::BTreeMap;

#[derive(Default, Clone, Debug, PartialEq)]
pub(super) struct Column { pub name: String, pub kind: String, pub key: bool, pub required: bool, pub to: Option<String> }
/// One change; `model` is the name the code uses for the table.
#[derive(Debug, PartialEq)]
pub(super) enum Step { Create { table: String, model: Option<String>, columns: Vec<Column> }, Gone(String), Moved(String, String), Add(String, Column), Change(String, Column), Need(String, String, bool), Lead(String, String, String), Key(String, String), Remove(String, String), Rename(String, String, String), Sql(String) }
/// Step with the line it stands on.
pub(super) type Steps = Vec<(usize, Step)>;

#[derive(PartialEq)]
pub(super) enum Way { Rails, Overview, Django, Knex }
pub(super) fn way(path: &str, text: &str) -> Option<Way> {
    let up = || ["exports.up", "function up", "const up", "async up("].iter().any(|k| text.contains(k));
    match path.rsplit_once('.')?.1 {
        "rb" if text.contains("ActiveRecord::Schema") => Some(Way::Overview),
        "rb" if text.contains("ActiveRecord::Migration") => Some(Way::Rails),
        "py" if text.contains("migrations.Migration") => Some(Way::Django),
        "js" | "ts" | "mjs" | "cjs" if text.contains(".schema") && up() => Some(Way::Knex),
        _ => None,
    }
}
fn word(c: char) -> bool { c.is_alphanumeric() || c == '_' }
/// SQL written as one fixed text.
fn sql(t: &str) -> Option<String> { let t = t.trim().trim_start_matches(['r', 'b']); let q = ["\"\"\"", "'''", "\"", "'", "`"].into_iter().find(|q| t.starts_with(q))?; Some(t[q.len()..].strip_suffix(q)?.replace(&format!("\\{q}"), q)) }
/// The parts inside the bracket that opens the text, and its whole length.
pub(super) fn inside(t: &str) -> Option<(Vec<&str>, usize)> {
    let (mut deep, mut quote, mut skip, mut from, mut out) = (0i32, None, false, 1, Vec::new());
    for (i, c) in t.char_indices() {
        if skip { skip = false; continue }
        if let Some(q) = quote { if c == '\\' { skip = true } else if c == q { quote = None } continue }
        match c {
            '\'' | '"' | '`' => quote = Some(c),
            '(' | '[' | '{' => deep += 1,
            ',' if deep == 1 => { out.push(t[from..i].trim()); from = i + 1 }
            ')' | ']' | '}' => { deep -= 1; if deep == 0 { out.push(t[from..i].trim()); out.retain(|p| !p.is_empty()); return Some((out, i + 1)) } }
            _ => {}
        }
        if deep == 0 || i > 400_000 { return None }
    }
    None
}
/// A fixed text or symbol: `'x'`, `"x"`, `:x`.
fn text(t: &str) -> Option<String> {
    let t = t.trim();
    let v = match t.chars().next()? { ':' => t[1..].trim_matches('"'), q @ ('\'' | '"' | '`') => t[1..].strip_suffix(q)?, _ => return None };
    let v = v.rsplit('.').next()?;
    (!v.is_empty() && v.len() < 100 && v.chars().all(word)).then(|| v.to_owned())
}
fn many(name: &str) -> String { if name.ends_with('y') && !name.ends_with(['a', 'e', 'o']) && !["ay", "ey", "oy", "uy"].iter().any(|e| name.ends_with(e)) { format!("{}ies", &name[..name.len() - 1]) } else if ["s", "x", "z", "ch", "sh"].iter().any(|e| name.ends_with(e)) { format!("{name}es") } else { format!("{name}s") } }
fn one(name: &str) -> String { if let Some(s) = name.strip_suffix("ies") { format!("{s}y") } else if ["sses", "xes", "ches", "shes"].iter().any(|e| name.ends_with(e)) { name[..name.len() - 2].into() } else { name.strip_suffix('s').unwrap_or(name).into() } }
fn camel(name: &str) -> String { name.split('_').map(|p| { let mut c = p.chars(); c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str()) }).collect() }
fn plain(name: &str, kind: &str) -> Column { Column { name: name.into(), kind: kind.into(), ..Column::default() } }

/// `add_column :users, :age, :integer, null: false` → name, values, options.
fn ruby(l: &str) -> (String, Vec<String>, BTreeMap<String, String>) {
    let l = l.split(" do ").next().unwrap_or(l).trim_end_matches(" do").trim();
    let name: String = l.chars().take_while(|c| word(*c) || *c == '.').collect();
    let rest = l[name.len()..].trim().trim_start_matches('?');
    let whole = if rest.starts_with('(') { rest.to_owned() } else { format!("({rest})") };
    let (mut values, mut options) = (Vec::new(), BTreeMap::new());
    for p in inside(&whole).map(|x| x.0).unwrap_or_default() {
        let key: String = p.chars().take_while(|c| word(*c)).collect();
        if let Some(v) = p[key.len()..].strip_prefix(':').filter(|v| !key.is_empty() && !v.starts_with(':')) { options.insert(key, v.trim().to_owned()); }
        else if let Some((k, v)) = p.split_once("=>") { options.insert(k.trim().trim_start_matches(':').into(), v.trim().into()); }
        else if let Some(v) = text(p) { values.push(v) } else { break }
    }
    (name, values, options)
}
fn lead(name: &str, o: &BTreeMap<String, String>) -> Option<String> {
    let f = o.get("foreign_key").filter(|f| *f != "false")?;
    Some(f.split_once("to_table:").and_then(|x| text(x.1.trim().trim_end_matches('}').split(',').next()?.trim())).unwrap_or_else(|| many(name)))
}
fn ruby_columns(kind: &str, names: &[String], o: &BTreeMap<String, String>) -> Vec<Column> {
    let required = o.get("null").is_some_and(|n| n == "false");
    match kind {
        "timestamps" => ["created_at", "updated_at"].iter().map(|n| Column { required: o.get("null").is_none_or(|n| n == "false"), ..plain(n, "datetime") }).collect(),
        "references" | "belongs_to" => names.iter().flat_map(|n| {
            let kind = o.get("type").and_then(|t| text(t)).unwrap_or_else(|| "bigint".into());
            let id = Column { required, to: lead(n, o), ..plain(&format!("{n}_id"), &kind) };
            if o.get("polymorphic").is_some_and(|p| p != "false") { vec![Column { required, ..plain(&format!("{n}_type"), "string") }, id] } else { vec![id] }
        }).collect(),
        "primary_key" => names.iter().take(1).map(|n| Column { key: true, required: true, ..plain(n, "bigint") }).collect(),
        "column" => names.first().zip(names.get(1)).map(|(n, k)| Column { required, ..plain(n, k) }).into_iter().collect(),
        "index" | "check_constraint" | "foreign_key" | "unique_constraint" | "exclusion_constraint" | "remove" | "rename" | "remove_index" | "change_default" | "change" | "change_null" | "remove_references" | "remove_belongs_to" | "remove_timestamps" => vec![],
        k => names.iter().map(|n| Column { required, ..plain(n, k) }).collect(),
    }
}
/// Rails: `up` and `change`; the way back is left out.
pub(super) fn rails(source: &str) -> Steps {
    let lines = flow::code("rb", source);
    let depth = |l: &str| l.len() - l.trim_start().len();
    let (mut out, mut n): (Steps, usize) = (Vec::new(), 0);
    // The table a block belongs to, its variable, and how far it is indented.
    let mut open: Option<(String, String, usize, bool)> = None;
    let mut skip: Option<usize> = None;
    while n < lines.len() {
        let (at, deep) = (n + 1, depth(&lines[n]));
        let mut l = lines[n].trim().to_owned();
        n += 1;
        while n < lines.len() && (l.ends_with(',') || l.ends_with('(')) { l.push(' '); l.push_str(lines[n].trim()); n += 1 }
        if let Some(d) = skip { if deep == d && l.starts_with("end") { skip = None } continue }
        if l == "def down" || l.starts_with("def self.down") || l.contains(".down do") { skip = Some(deep); continue }
        if let Some((table, var, d, fresh)) = &open {
            if deep <= *d && l.starts_with("end") { open = None; continue }
            let Some(rest) = l.strip_prefix(&format!("{var}.")) else { continue };
            let (table, fresh) = (table.clone(), *fresh);
            let (kind, names, o) = ruby(rest);
            match kind.as_str() {
                "remove" | "remove_columns" => out.extend(names.iter().map(|c| (at, Step::Remove(table.clone(), c.clone())))),
                "remove_references" | "remove_belongs_to" => out.extend(names.iter().map(|c| (at, Step::Remove(table.clone(), format!("{c}_id"))))),
                "remove_timestamps" => out.extend(["created_at", "updated_at"].iter().map(|c| (at, Step::Remove(table.clone(), (*c).into())))),
                "rename" => if let [a, b, ..] = &names[..] { out.push((at, Step::Rename(table, a.clone(), b.clone()))) },
                "change" => if let [c, k, ..] = &names[..] { out.push((at, Step::Change(table, Column { required: o.get("null").is_some_and(|n| n == "false"), ..plain(c, k) }))) },
                "foreign_key" => if let Some(to) = names.first() { out.push((at, Step::Lead(table, o.get("column").and_then(|c| text(c)).unwrap_or_else(|| format!("{}_id", one(to))), to.clone()))) },
                k => for c in ruby_columns(k, &names, &o) { match out.last_mut() { Some((_, Step::Create { columns, table: t, .. })) if fresh && *t == table => columns.push(c), _ => out.push((at, Step::Add(table.clone(), c))) } },
            }
            continue;
        }
        if let Some(r) = l.strip_prefix("execute").filter(|r| r.starts_with([' ', '('])) {
            if let Some((_, tag)) = r.split_once("<<") {
                let tag: String = tag.trim_start_matches(['~', '-', '"', '\'']).chars().take_while(|c| word(*c)).collect();
                let mut all = String::new();
                while n < lines.len() && lines[n].trim() != tag { all.push_str(&lines[n]); all.push('\n'); n += 1 }
                n += 1;
                out.push((at + 1, Step::Sql(all)));
            } else if let Some(t) = sql(r.trim().trim_start_matches('(').trim_end_matches(')')) { out.push((at, Step::Sql(t))) }
            continue;
        }
        let (name, v, o) = ruby(&l);
        let block = || l.rsplit_once('|').and_then(|x| x.0.rsplit_once('|')).map(|x| x.1.trim().to_owned());
        let need = o.get("null").is_some_and(|n| n == "false");
        match (name.as_str(), &v[..]) {
            ("create_table", [t, ..]) => {
                let id = o.get("primary_key").and_then(|k| text(k)).unwrap_or_else(|| "id".into());
                let columns = if o.get("id").is_some_and(|i| i == "false") { vec![] } else { vec![Column { key: true, required: true, ..plain(&id, &o.get("id").and_then(|k| text(k)).unwrap_or_else(|| "bigint".into())) }] };
                out.push((at, Step::Create { table: t.clone(), model: Some(camel(&one(t))), columns }));
                if let Some(var) = block() { open = Some((t.clone(), var, deep, true)) }
            }
            ("change_table", [t, ..]) => if let Some(var) = block() { open = Some((t.clone(), var, deep, false)) },
            ("create_join_table", [a, b, ..]) => {
                let mut two = [a.clone(), b.clone()];
                two.sort();
                let t = o.get("table_name").and_then(|t| text(t)).unwrap_or_else(|| two.join("_"));
                out.push((at, Step::Create { table: t.clone(), model: None, columns: [a, b].iter().map(|x| Column { required: true, ..plain(&format!("{}_id", one(x)), "bigint") }).collect() }));
                if let Some(var) = block() { open = Some((t, var, deep, true)) }
            }
            ("drop_table", [t, ..]) => out.push((at, Step::Gone(t.clone()))),
            ("rename_table", [a, b, ..]) => out.push((at, Step::Moved(a.clone(), b.clone()))),
            ("add_column", [t, c, k, ..]) => out.push((at, Step::Add(t.clone(), Column { required: need, ..plain(c, k) }))),
            ("add_timestamps", [t, ..]) => out.extend(ruby_columns("timestamps", &[], &o).into_iter().map(|c| (at, Step::Add(t.clone(), c)))),
            ("add_reference" | "add_belongs_to", [t, r, ..]) => out.extend(ruby_columns("references", std::slice::from_ref(r), &o).into_iter().map(|c| (at, Step::Add(t.clone(), c)))),
            ("remove_reference" | "remove_belongs_to", [t, r, ..]) => out.push((at, Step::Remove(t.clone(), format!("{r}_id")))),
            ("remove_column", [t, c, ..]) => out.push((at, Step::Remove(t.clone(), c.clone()))),
            ("remove_columns", [t, all @ ..]) => out.extend(all.iter().map(|c| (at, Step::Remove(t.clone(), c.clone())))),
            ("rename_column", [t, a, b, ..]) => out.push((at, Step::Rename(t.clone(), a.clone(), b.clone()))),
            ("change_column", [t, c, k, ..]) => out.push((at, Step::Change(t.clone(), Column { required: need, ..plain(c, k) }))),
            ("change_column_null", [t, c, ..]) => out.push((at, Step::Need(t.clone(), c.clone(), !l.contains("true")))),
            ("add_foreign_key", [t, to, ..]) => out.push((at, Step::Lead(t.clone(), o.get("column").and_then(|c| text(c)).unwrap_or_else(|| format!("{}_id", one(to))), to.clone()))),
            _ => {}
        }
    }
    out
}

/// `shop/migrations/0002_more.py` → `shop.0002_more`, as Django calls it.
fn called(path: &str) -> String { let (app, file) = path.rsplit_once("/migrations/").unwrap_or(("", path)); format!("{}.{}", app.rsplit('/').next().unwrap_or("").to_lowercase(), file.trim_end_matches(".py")) }
/// Puts Django's changes into the order `dependencies` and `run_before` ask
/// for; without any the order of the files stays. A change that `replaces`
/// others stands for them. Everything else keeps its place.
pub(super) fn in_order(all: Vec<(String, String)>) -> Vec<(String, String)> {
    let django = |x: &(String, String)| way(&x.0, &x.1) == Some(Way::Django);
    let own: Vec<(String, String)> = all.iter().filter(|x| django(x)).cloned().collect();
    if own.len() < 2 { return all }
    // `[('app', 'name'), …]` after a word at the beginning of a line.
    let pairs = |t: &str, what: &str| -> Vec<String> {
        let code = flow::code("py", t).join("\n");
        let Some(list) = code.match_indices(what).filter(|(i, _)| code[..*i].ends_with([' ', '\n', '\t'])).find_map(|(i, _)| code[i + what.len()..].trim_start().strip_prefix('=')?.trim_start().strip_prefix('[').map(|r| format!("[{r}"))) else { return vec![] };
        inside(&list).map(|x| x.0.iter().filter_map(|p| { let two = inside(p.starts_with('(').then_some(*p)?)?.0; Some(format!("{}.{}", text(two.first()?)?.to_lowercase(), text(two.get(1)?)?)) }).collect()).unwrap_or_default()
    };
    let names: Vec<String> = own.iter().map(|x| called(&x.0)).collect();
    // Which file a name means now, also when that one was replaced.
    let mut means: BTreeMap<String, usize> = names.iter().enumerate().map(|(n, x)| (x.clone(), n)).collect();
    let mut gone = std::collections::BTreeSet::new();
    for (n, x) in own.iter().enumerate() { for old in pairs(&x.1, "replaces") { if let Some(o) = names.iter().position(|y| *y == old).filter(|o| *o != n) { gone.insert(o); } means.insert(old, n); } }
    let find = |d: &str| means.get(d).copied().or_else(|| {
        let (app, which) = d.split_once('.')?;
        let mut of = names.iter().enumerate().filter(|(n, x)| !gone.contains(n) && x.split('.').next() == Some(app)).map(|x| x.0);
        match which { "__first__" => of.next(), "__latest__" => of.next_back(), _ => None }
    });
    let mut after: Vec<Vec<usize>> = own.iter().map(|x| pairs(&x.1, "dependencies").iter().filter_map(|d| find(d)).collect()).collect();
    for (n, x) in own.iter().enumerate() { for d in pairs(&x.1, "run_before") { if let Some(o) = find(&d) { after[o].push(n) } } }
    let (mut done, mut order) = (gone.clone(), Vec::new());
    while done.len() < own.len() {
        // In a circle, which Django would refuse, the order of the files decides.
        let Some(next) = (0..own.len()).filter(|n| !done.contains(n)).find(|n| after[*n].iter().all(|d| d == n || done.contains(d))).or_else(|| (0..own.len()).find(|n| !done.contains(n))) else { break };
        done.insert(next);
        order.push(own[next].clone());
    }
    let mut order = order.into_iter();
    all.into_iter().filter_map(|x| if django(&x) { order.next() } else { Some(x) }).collect()
}

/// Django: `names` keeps which table a model has.
pub(super) fn django(path: &str, source: &str, names: &mut BTreeMap<String, String>) -> Steps {
    let source = flow::code("py", source).join("\n");
    let app = path.split("/migrations/").next().and_then(|p| p.rsplit('/').next()).unwrap_or("").to_lowercase();
    let mut out: Steps = Vec::new();
    // Named values, and the unnamed ones in their order.
    fn args<'a>(all: &[&'a str]) -> (Vec<&'a str>, BTreeMap<&'a str, &'a str>) { let (mut free, mut by) = (vec![], BTreeMap::new()); for a in all { match a.split_once('=').filter(|(k, _)| k.trim().chars().all(word)) { Some((k, v)) => { by.insert(k.trim(), v.trim()); } None => free.push(*a) } } (free, by) }
    let table = |names: &BTreeMap<String, String>, model: &str| { let key = if model.contains('.') { model.to_lowercase() } else { format!("{app}.{}", model.to_lowercase()) }; names.get(&key).cloned().unwrap_or_else(|| key.replace('.', "_")) };
    // The column, or what stands between two tables.
    let field = |names: &BTreeMap<String, String>, name: &str, model: &str, t: &str| -> Option<Result<Column, (Vec<Column>, Option<String>)>> {
        let i = t.find('(')?;
        let kind = t[..i].rsplit('.').next()?.trim();
        let (free, by) = args(&inside(&t[i..])?.0);
        let to = || by.get("to").copied().or(free.first().copied()).map(|m| if m.contains("AUTH_USER_MODEL") { "auth_user".to_owned() } else { let m = m.trim_matches(['\'', '"']); if m == "self" { table(names, model) } else { table(names, m) } });
        if kind == "ManyToManyField" { if by.contains_key("through") { return None } let to = to()?; let own = table(names, model); let far = by.get("to").copied().or(free.first().copied())?.trim_matches(['\'', '"']).rsplit('.').next()?.to_lowercase(); let far = if far.contains("auth_user_model") { "user".to_owned() } else { far }; let mine = model.to_lowercase(); return Some(Err((vec![Column { key: true, required: true, ..plain("id", "AutoField") }, Column { required: true, to: Some(own), ..plain(&format!("{mine}_id"), "ForeignKey") }, Column { required: true, to: Some(to), ..plain(&format!("{far}_id"), "ForeignKey") }], by.get("db_table").and_then(|t| text(t))))) }
        let leads = kind == "ForeignKey" || kind == "OneToOneField";
        let name = by.get("db_column").and_then(|c| text(c)).unwrap_or_else(|| if leads { format!("{name}_id") } else { name.to_owned() });
        Some(Ok(Column { key: by.get("primary_key") == Some(&"True"), required: by.get("null") != Some(&"True"), to: leads.then(to).flatten(), ..plain(&name, kind) }))
    };
    let mut at = 0;
    while let Some(i) = source[at..].find("migrations.").map(|i| i + at) {
        at = i + 11;
        let op: String = source[at..].chars().take_while(|c| word(*c)).collect();
        let rest = &source[at + op.len()..];
        if !rest.starts_with('(') { continue }
        let Some((all, len)) = inside(rest) else { continue };
        // The parts of these hold further operations.
        if op == "SeparateDatabaseAndState" { continue }
        at += op.len() + len;
        let line = source[..i].matches('\n').count() + 1;
        let (free, by) = args(&all);
        let get = |k: &str, n: usize| by.get(k).copied().or(free.get(n).copied());
        let named = |k: &str, n: usize| get(k, n).and_then(text);
        match op.as_str() {
            "CreateModel" => {
                let Some(model) = named("name", 0) else { continue };
                let own = get("options", 2).and_then(inside).and_then(|(o, _)| o.iter().find_map(|p| p.split_once(':').filter(|(k, _)| text(k).as_deref() == Some("db_table")).and_then(|(_, v)| text(v))));
                let t = own.unwrap_or_else(|| format!("{app}_{}", model.to_lowercase()));
                names.insert(format!("{app}.{}", model.to_lowercase()), t.clone());
                let (mut columns, mut more) = (Vec::new(), Vec::new());
                for f in get("fields", 1).and_then(inside).map(|x| x.0).unwrap_or_default() {
                    let Some((two, _)) = inside(f).filter(|x| x.0.len() == 2) else { continue };
                    let Some(n) = text(two[0]) else { continue };
                    match field(names, &n, &model, two[1]) { Some(Ok(c)) => columns.push(c), Some(Err((c, own))) => more.push((line, Step::Create { table: own.unwrap_or_else(|| format!("{t}_{n}")), model: None, columns: c })), None => {} }
                }
                out.push((line, Step::Create { table: t, model: Some(model), columns }));
                out.extend(more);
            }
            "RunSQL" => { let all = get("sql", 0).unwrap_or(""); if all.starts_with('[') { out.extend(inside(all).map(|x| x.0).unwrap_or_default().into_iter().filter_map(sql).map(|t| (line, Step::Sql(t)))) } else if let Some(t) = sql(all) { out.push((line, Step::Sql(t))) } },
            "DeleteModel" => if let Some(m) = named("name", 0) { out.push((line, Step::Gone(table(names, &m)))) },
            "RenameModel" => if let (Some(a), Some(b)) = (named("old_name", 0), named("new_name", 1)) {
                let old = table(names, &a);
                // A table with a name of its own keeps it.
                let new = if old == format!("{app}_{}", a.to_lowercase()) { format!("{app}_{}", b.to_lowercase()) } else { old.clone() };
                names.insert(format!("{app}.{}", b.to_lowercase()), new.clone());
                if new != old { out.push((line, Step::Moved(old, new))) }
            },
            "AlterModelTable" => if let (Some(m), Some(t)) = (named("name", 0), named("table", 1)) { let old = table(names, &m); names.insert(format!("{app}.{}", m.to_lowercase()), t.clone()); out.push((line, Step::Moved(old, t))) },
            "AddField" | "AlterField" => if let (Some(m), Some(n), Some(f)) = (named("model_name", 0), named("name", 1), get("field", 2)) {
                let t = table(names, &m);
                match field(names, &n, &m, f) { Some(Ok(c)) => out.push((line, if op == "AddField" { Step::Add(t, c) } else { Step::Change(t, c) })), Some(Err((columns, own))) if op == "AddField" => out.push((line, Step::Create { table: own.unwrap_or_else(|| format!("{t}_{n}")), model: None, columns })), _ => {} }
            },
            "RemoveField" => if let (Some(m), Some(n)) = (named("model_name", 0), named("name", 1)) { let t = table(names, &m); out.push((line, Step::Gone(format!("{t}_{n}")))); out.push((line, Step::Remove(t.clone(), format!("{n}_id")))); out.push((line, Step::Remove(t, n))) },
            "RenameField" => if let (Some(m), Some(a), Some(b)) = (named("model_name", 0), named("old_name", 1), named("new_name", 2)) { let t = table(names, &m); out.push((line, Step::Rename(t.clone(), format!("{a}_id"), format!("{b}_id")))); out.push((line, Step::Rename(t, a, b))) },
            _ => {}
        }
    }
    out
}

/// `.string('name').notNullable()` → each call with its values.
fn chain(mut t: &str) -> Vec<(String, Vec<&str>)> {
    let mut out = Vec::new();
    while let Some(r) = t.trim_start().strip_prefix('.') {
        let name: String = r.trim_start().chars().take_while(|c| word(*c)).collect();
        let r = r.trim_start()[name.len()..].trim_start();
        let Some((args, len)) = r.starts_with('(').then(|| inside(r)).flatten() else { break };
        out.push((name, args));
        t = &r[len..];
    }
    out
}
/// The part that goes forward; the way back is left out.
fn forward(source: &str) -> (usize, String) {
    let text = flow::code("js", source).join("\n");
    let find = |w: &str| [format!("exports.{w}"), format!("function {w}"), format!("const {w}"), format!("async {w}(")].iter().filter_map(|k| text.match_indices(k.as_str()).find(|(i, _)| !text[i + k.len()..].starts_with(word)).map(|x| x.0)).min();
    let Some(from) = find("up") else { return (0, String::new()) };
    let to = find("down").filter(|d| *d > from).unwrap_or(text.len());
    (text[..from].matches('\n').count(), text[from..to].to_owned())
}
pub(super) fn knex(source: &str) -> Steps {
    let (base, up) = forward(source);
    let mut out: Steps = Vec::new();
    let mut at = 0;
    const OPS: &[&str] = &["createTable", "createTableIfNotExists", "alterTable", "table", "dropTable", "dropTableIfExists", "renameTable"];
    while let Some(i) = up[at..].find('.').map(|i| i + at) {
        at = i + 1;
        let op: String = up[at..].chars().take_while(|c| word(*c)).collect();
        let rest = &up[at + op.len()..];
        if op == "raw" { if let Some(t) = inside(rest).and_then(|x| sql(x.0.first()?)) { out.push((base + up[..i].matches('\n').count() + 1, Step::Sql(t))) } continue }
        if !OPS.contains(&op.as_str()) || !rest.starts_with('(') { continue }
        let Some((all, len)) = inside(rest) else { continue };
        let start = at + op.len();
        at = start + len;
        let line = base + up[..i].matches('\n').count() + 1;
        let Some(table) = all.first().and_then(|a| text(a)) else { continue };
        match op.as_str() { "dropTable" | "dropTableIfExists" => { out.push((line, Step::Gone(table))); continue } "renameTable" => { if let Some(b) = all.get(1).and_then(|b| text(b)) { out.push((line, Step::Moved(table, b))) } continue } _ => {} }
        let Some(body) = all.iter().skip(1).find(|a| a.contains('{') && (a.contains("=>") || a.starts_with("function") || a.starts_with("async"))) else { continue };
        let var: String = body.trim_start_matches("async").trim_start().trim_start_matches("function").trim_start().trim_start_matches('(').trim_start().chars().take_while(|c| word(*c)).collect();
        if var.is_empty() { continue }
        let fresh = op.starts_with("create");
        let (mut columns, mut later): (Vec<Column>, Vec<(usize, Step)>) = (Vec::new(), Vec::new());
        let shift = body.as_ptr() as usize - up.as_ptr() as usize;
        for (j, _) in body.match_indices(var.as_str()) {
            if body[..j].ends_with(|c: char| word(c) || c == '.') || !body[j + var.len()..].trim_start().starts_with('.') { continue }
            let line = base + up[..shift + j].matches('\n').count() + 1;
            let calls = chain(&body[j + var.len()..]);
            let Some((kind, args)) = calls.first() else { continue };
            let list = || args.iter().flat_map(|a| if a.starts_with('[') { inside(a).map(|x| x.0).unwrap_or_default() } else { vec![*a] }).filter_map(text).collect::<Vec<_>>();
            let has = |n: &str| calls.iter().any(|c| c.0 == n);
            let value = |n: &str| calls.iter().find(|c| c.0 == n).and_then(|c| c.1.first().copied());
            // `.references('id').inTable('teams')` or `.references('teams.id')`.
            let to = value("inTable").and_then(text).or_else(|| value("references").and_then(|r| r.trim_matches(['\'', '"', '`']).rsplit_once('.').map(|x| x.0.to_owned())));
            let names = list();
            let t = table.clone();
            match kind.as_str() {
                "dropColumn" | "dropColumns" => later.extend(names.into_iter().map(|n| (line, Step::Remove(t.clone(), n)))),
                "dropTimestamps" => later.extend(["created_at", "updated_at"].iter().map(|n| (line, Step::Remove(t.clone(), (*n).into())))),
                "renameColumn" => if let [a, b, ..] = &names[..] { later.push((line, Step::Rename(t, a.clone(), b.clone()))) },
                "primary" => later.extend(names.into_iter().map(|n| (line, Step::Key(t.clone(), n)))),
                "foreign" => if let Some(to) = to { later.extend(names.into_iter().map(|n| (line, Step::Lead(t.clone(), n, to.clone())))) },
                "setNullable" | "dropNullable" => later.extend(names.into_iter().map(|n| (line, Step::Need(t.clone(), n, kind == "dropNullable")))),
                "timestamps" => for n in ["created_at", "updated_at"] { let c = Column { required: args.get(1) == Some(&"true"), ..plain(n, "timestamp") }; if fresh { columns.push(c) } else { later.push((line, Step::Add(t.clone(), c))) } },
                "unique" | "index" | "dropIndex" | "dropUnique" | "dropForeign" | "dropPrimary" | "comment" | "engine" | "charset" | "collate" | "inherits" | "check" | "queryContext" => {}
                k => {
                    let grows = ["increments", "bigincrements", "bigIncrements"].contains(&k);
                    let Some(name) = args.first().and_then(|a| text(a)).or_else(|| (grows && args.is_empty()).then(|| "id".into())) else { continue };
                    let key = grows || has("primary");
                    let kind = if k == "specificType" { args.get(1).map_or("specificType".into(), |a| a.trim_matches(['\'', '"', '`']).to_owned()) } else { k.to_owned() };
                    let c = Column { name, kind, key, required: key || has("notNullable") || has("notNull"), to };
                    if has("alter") { later.push((line, Step::Change(t, c))) } else if fresh { columns.push(c) } else { later.push((line, Step::Add(t, c))) }
                }
            }
        }
        if fresh { out.push((line, Step::Create { table, model: None, columns })) }
        out.extend(later);
    }
    out
}
