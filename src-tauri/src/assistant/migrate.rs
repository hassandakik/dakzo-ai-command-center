//! Tries a database migration and its way back on a throwaway database with
//! sample rows: SQLite in memory, or a PostgreSQL server made for the moment.
//! It has no way to open a database file or a server that already exists, so
//! it cannot touch real data.
use super::{files, postgres, store::R};
use rusqlite::{hooks::{AuthAction, AuthContext, Authorization}, types::ValueRef, Connection};
use std::{collections::BTreeMap, path::Path, time::{Duration, Instant}};

const LONGEST: Duration = Duration::from_secs(20);

pub(super) struct Plan { pub schema: Vec<String>, pub up: String, pub down: String, pub sample: String }
pub(super) struct Report { pub ok: bool, pub text: String }

/// One direction of a file that holds both, as goose and dbmate write them.
fn section(text: &str, down: bool) -> Option<String> {
    let marker = |l: &str| { let l = l.trim().to_ascii_lowercase(); let l = l.strip_prefix("--")?.trim().to_owned(); match l.split_whitespace().collect::<Vec<_>>().as_slice() { ["+goose", "up"] | ["migrate:up", ..] => Some(false), ["+goose", "down"] | ["migrate:down", ..] => Some(true), _ => None } };
    if !text.lines().any(|l| marker(l).is_some()) { return (!down).then(|| text.to_owned()) }
    let (mut on, mut out, mut found) = (None, String::new(), false);
    for l in text.lines() {
        if let Some(m) = marker(l) { on = Some(m); found |= m == down; continue }
        if on == Some(down) { out.push_str(l); out.push('\n') }
    }
    found.then_some(out)
}
pub(super) fn load(root: &Path, schema: &[String], up: &str, down: &str, sample: &str) -> R<Plan> {
    let read = |p: &str| files::read_text(root, p);
    let first = read(up)?;
    // The way back may be in its own file or in a section of the same one.
    let back = if down.is_empty() { section(&first, true).unwrap_or_default() } else { let t = read(down)?; section(&t, true).unwrap_or(t) };
    let schema = schema.iter().take(200).map(|p| read(p).map(|t| section(&t, false).unwrap_or_default())).collect::<R<Vec<_>>>()?;
    Ok(Plan { schema, up: section(&first, false).unwrap_or_default(), down: back, sample: sample.to_owned() })
}

#[must_use]
fn guard(on: bool, c: &Connection) -> bool {
    // Files, other databases, extensions and safety settings stay out of reach.
    if !on { return c.authorizer(None::<fn(AuthContext<'_>) -> Authorization>).is_ok() }
    c.authorizer(Some(|a: AuthContext<'_>| match a.action {
        AuthAction::Attach { .. } | AuthAction::Detach { .. } => Authorization::Deny,
        AuthAction::Pragma { pragma_name, .. } if !["foreign_keys", "defer_foreign_keys", "user_version", "legacy_alter_table", "foreign_key_check", "integrity_check", "table_info", "table_xinfo", "index_list", "index_info"].contains(&pragma_name.to_ascii_lowercase().as_str()) => Authorization::Deny,
        AuthAction::Function { function_name } if function_name.eq_ignore_ascii_case("load_extension") => Authorization::Deny,
        _ => Authorization::Allow,
    })).is_ok()
}
#[derive(PartialEq, Default, Clone)]
pub(super) struct Table { pub columns: BTreeMap<String, String>, pub rows: usize, pub values: BTreeMap<String, String> }
#[derive(PartialEq, Default, Clone)]
pub(super) struct State { pub tables: BTreeMap<String, Table>, pub other: BTreeMap<String, String> }
/// Where a rehearsal happens: SQLite in memory or a throwaway server.
pub(super) trait Ground {
    fn name(&self) -> String;
    /// Said with every script that fails: what may be missing only here.
    fn hint(&self) -> &'static str;
    /// The inner error is the database's own; the outer one ends the rehearsal.
    fn run(&mut self, sql: &str) -> R<Result<(), String>>;
    fn open(&self) -> bool;
    fn undo(&mut self) -> R<()>;
    fn look(&mut self) -> R<State>;
    fn broken(&mut self) -> R<Vec<String>>;
}
fn quoted(name: &str) -> String { format!("\"{}\"", name.replace('"', "\"\"")) }
fn state(c: &Connection) -> rusqlite::Result<State> {
    let mut s = State::default();
    let mut q = c.prepare("SELECT type,name,COALESCE(sql,'') FROM sqlite_master WHERE name NOT LIKE 'sqlite_%'")?;
    let all: Vec<(String, String, String)> = q.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<Result<_, _>>()?;
    for (kind, name, sql) in all {
        if kind != "table" { s.other.insert(format!("{kind} {name}"), sql.split_whitespace().collect::<Vec<_>>().join(" ").replace('"', "").to_lowercase()); continue }
        let mut t = Table::default();
        let mut q = c.prepare("SELECT name,type||' '||\"notnull\"||' '||COALESCE(dflt_value,'')||' '||pk FROM pragma_table_info(?1)")?;
        for col in q.query_map([&name], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? { let (n, d) = col?; t.columns.insert(n, d.to_lowercase()); }
        t.rows = c.query_row(&format!("SELECT count(*) FROM {}", quoted(&name)), [], |r| r.get(0))?;
        for col in t.columns.keys() {
            let mut q = c.prepare(&format!("SELECT {} FROM {}", quoted(col), quoted(&name)))?;
            let mut values = q.query_map([], |r| Ok(match r.get_ref(0)? { ValueRef::Null => "n".into(), ValueRef::Integer(v) => format!("i{v}"), ValueRef::Real(v) => format!("r{v}"), ValueRef::Text(v) => format!("t{}", String::from_utf8_lossy(v)), ValueRef::Blob(v) => format!("b{}", files::sha(v)) }))?.collect::<Result<Vec<String>, _>>()?;
            values.sort();
            t.values.insert(col.clone(), files::sha(values.join("\0").as_bytes()));
        }
        s.tables.insert(name, t);
    }
    Ok(s)
}
/// What differs, in short lines. `lost` holds only what could be missed data.
fn compare(a: &State, b: &State) -> (Vec<String>, Vec<String>) {
    let (mut all, mut lost) = (Vec::new(), Vec::new());
    for (n, t) in &a.tables {
        let Some(u) = b.tables.get(n) else { all.push(format!("table {n} removed")); if t.rows > 0 { lost.push(format!("table {n} with {} row(s) is gone", t.rows)) } continue };
        if t.rows != u.rows { let l = format!("{n}: {} row(s) became {}", t.rows, u.rows); if u.rows < t.rows { lost.push(l.clone()) } all.push(l) }
        for (c, d) in &t.columns {
            match u.columns.get(c) {
                None => { all.push(format!("{n}.{c} removed")); if t.rows > 0 { lost.push(format!("the values of {n}.{c} are gone")) } }
                Some(e) if e != d => all.push(format!("{n}.{c} is defined differently")),
                Some(_) if t.rows == u.rows && t.values.get(c) != u.values.get(c) => all.push(format!("values of {n}.{c} changed")),
                _ => {}
            }
        }
        for c in u.columns.keys().filter(|c| !t.columns.contains_key(*c)) { all.push(format!("{n}.{c} added")) }
    }
    for n in b.tables.keys().filter(|n| !a.tables.contains_key(*n)) { all.push(format!("table {n} added")) }
    for (n, d) in &a.other { match b.other.get(n) { None => all.push(format!("{n} removed")), Some(e) if e != d => all.push(format!("{n} changed")), _ => {} } }
    for n in b.other.keys().filter(|n| !a.other.contains_key(*n)) { all.push(format!("{n} added")) }
    (all, lost)
}
fn broken(c: &Connection) -> rusqlite::Result<Vec<String>> {
    let mut out = Vec::new();
    let mut q = c.prepare("PRAGMA foreign_key_check")?;
    let bad = q.query_map([], |r| r.get::<_, String>(0))?.collect::<Result<Vec<_>, _>>()?;
    if !bad.is_empty() { out.push(format!("{} row(s) point to rows that do not exist, first in {}", bad.len(), bad[0])) }
    let whole: String = c.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
    if whole != "ok" { out.push(files::clip(&whole, 300)) }
    Ok(out)
}

struct Small(Connection);
impl Ground for Small {
    fn name(&self) -> String { "SQLite database".into() }
    fn hint(&self) -> &'static str { "The test uses SQLite, so SQL written for another database can fail here without being wrong." }
    fn run(&mut self, sql: &str) -> R<Result<(), String>> {
        if !guard(true, &self.0) { return Ok(Err("The test could not be shielded.".to_owned())) }
        let r = self.0.execute_batch(sql);
        let _ = guard(false, &self.0);
        Ok(r.map_err(|e| files::clip(&e.to_string(), 400)))
    }
    fn open(&self) -> bool { !self.0.is_autocommit() }
    fn undo(&mut self) -> R<()> { let _ = self.0.execute_batch("ROLLBACK"); Ok(()) }
    fn look(&mut self) -> R<State> { state(&self.0).map_err(|_| "MIGRATION_TEST_FAILED") }
    fn broken(&mut self) -> R<Vec<String>> { broken(&self.0).map_err(|_| "MIGRATION_TEST_FAILED") }
}
fn small(stop: impl Fn() -> bool + Send + 'static) -> R<Small> {
    let bad = "MIGRATION_TEST_FAILED";
    let c = Connection::open_in_memory().map_err(|_| bad)?;
    let began = Instant::now();
    c.execute_batch("PRAGMA foreign_keys=ON; PRAGMA max_page_count=50000; PRAGMA temp_store=MEMORY").map_err(|_| bad)?;
    c.progress_handler(10_000, Some(move || stop() || began.elapsed() > LONGEST)).map_err(|_| bad)?;
    Ok(Small(c))
}
/// Scripts written for PostgreSQL go to a real server if its programs are
/// installed here; all others, and all without them, to SQLite.
pub(super) fn rehearse(plan: &Plan, stop: impl Fn() -> bool + Send + 'static) -> R<Report> {
    let meant = plan.schema.iter().chain([&plan.up, &plan.down]).any(|t| postgres::meant(t));
    if meant && postgres::installed().is_some() { return rehearse_on(&mut postgres::real(stop)?, plan) }
    let mut r = rehearse_on(&mut small(stop)?, plan)?;
    if meant { r.text.push_str("\nThis looks like SQL for PostgreSQL. No PostgreSQL is installed on this computer; with it, the test would run on a real throwaway server.") }
    Ok(r)
}
pub(super) fn rehearse_here(plan: &Plan, stop: impl Fn() -> bool + Send + 'static) -> R<Report> { rehearse_on(&mut small(stop)?, plan) }
pub(super) fn rehearse_on(g: &mut dyn Ground, plan: &Plan) -> R<Report> {
    let done = |ok: bool, text: String| Ok(Report { ok, text });
    let (dialect, name) = (g.hint(), g.name());
    for (n, sql) in plan.schema.iter().enumerate() { if let Err(e) = g.run(sql)? { return done(false, format!("The current schema (file {}) could not be created: {e}\n{dialect}", n + 1)) } }
    if let Err(e) = g.run(&plan.sample)? { return done(false, format!("The sample rows could not be added: {e}")) }
    if g.open() { g.undo()?; return done(false, "The current schema or the sample rows open a transaction and never commit it.".into()) }
    let before = g.look()?;
    let rows: usize = before.tables.values().map(|t| t.rows).sum();
    let mut out = format!("Started with {} table(s) and {rows} sample row(s).\n", before.tables.len());
    if let Err(e) = g.run(&plan.up)? {
        if g.open() { g.undo()? }
        let half = g.look()? != before;
        return done(false, format!("{out}The migration failed: {e}\n{}\n{dialect}", if half { "It stopped halfway and left changes behind. Put it in one transaction." } else { "Nothing was left behind." }));
    }
    if g.open() { g.undo()?; return done(false, format!("{out}The migration opens a transaction and never commits it.")) }
    let after = g.look()?;
    let (changes, lost) = compare(&before, &after);
    let mut problems: Vec<String> = lost.into_iter().map(|l| format!("Data is lost: {l}.")).collect();
    problems.extend(g.broken()?);
    out.push_str(&format!("Changes: {}.\n", if changes.is_empty() { "none".into() } else { changes.join("; ") }));
    if changes.is_empty() { problems.push("The migration changes nothing.".into()) }
    if rows == 0 { problems.push("There were no sample rows, so lost data would not be noticed.".into()) }
    if plan.down.trim().is_empty() { problems.push("There is no way back to test.".into()) }
    else if let Err(e) = g.run(&plan.down)? { problems.push(format!("The way back failed: {e}")); if g.open() { g.undo()? } }
    else if g.open() { g.undo()?; problems.push("The way back opens a transaction and never commits it.".into()) }
    else {
        let (left, _) = compare(&before, &g.look()?);
        if left.is_empty() { out.push_str("The way back restored the same tables and rows.\n") } else { problems.push(format!("The way back does not restore everything: {}.", left.join("; "))) }
        problems.extend(g.broken()?);
        if let Err(e) = g.run(&plan.up)? { problems.push(format!("Applying it again after the way back failed: {e}")) }
    }
    let ok = problems.is_empty();
    done(ok, if ok { format!("{out}Passed on a throwaway {name}. No real database was used.") } else { format!("{out}Problems:\n- {}\nTried on a throwaway {name}. No real database was used.", problems.join("\n- ")) })
}

/// One table as it is now.
pub(super) struct Seen { pub name: String, pub rows: usize, pub columns: Vec<String> }
/// Rebuilds a database in memory from its scripts and runs one more. The last
/// one happens completely or not at all, and may not leave broken links.
pub(super) fn replay(log: &[String], more: &str) -> R<Vec<Seen>> {
    let bad = "MIGRATION_TEST_FAILED";
    let c = Connection::open_in_memory().map_err(|_| bad)?;
    let began = Instant::now();
    c.execute_batch("PRAGMA foreign_keys=ON; PRAGMA max_page_count=50000; PRAGMA temp_store=MEMORY").map_err(|_| bad)?;
    c.progress_handler(10_000, Some(move || began.elapsed() > LONGEST)).map_err(|_| bad)?;
    if !guard(true, &c) { return Err(bad) }
    for sql in log.iter().map(String::as_str).chain([more]) { c.execute_batch(sql).map_err(|_| "STAGING_SCRIPT_FAILED")?; if !c.is_autocommit() { return Err("STAGING_SCRIPT_FAILED") } }
    let _ = guard(false, &c);
    if !broken(&c).map_err(|_| bad)?.is_empty() { return Err("STAGING_SCRIPT_FAILED") }
    Ok(seen(state(&c).map_err(|_| bad)?))
}
pub(super) fn seen(s: State) -> Vec<Seen> { s.tables.into_iter().map(|(name, t)| Seen { name, rows: t.rows, columns: t.columns.into_keys().collect() }).collect() }

#[cfg(test)]
mod tests {
    use super::*;
    const SCHEMA: &str = "CREATE TABLE people(id INTEGER PRIMARY KEY, name TEXT NOT NULL); CREATE TABLE orders(id INTEGER PRIMARY KEY, person INTEGER REFERENCES people(id));";
    const ROWS: &str = "INSERT INTO people VALUES(1,'Ana'),(2,'Omar'); INSERT INTO orders VALUES(1,1);";
    fn test(up: &str, down: &str) -> Report { rehearse_on(&mut small(|| false).unwrap(), &Plan { schema: vec![SCHEMA.into()], up: up.into(), down: down.into(), sample: ROWS.into() }).unwrap() }
    #[test]
    fn a_sound_migration_passes_both_ways() {
        let r = test("ALTER TABLE people ADD COLUMN mail TEXT; CREATE INDEX by_mail ON people(mail);", "DROP INDEX by_mail; ALTER TABLE people DROP COLUMN mail;");
        assert!(r.ok && r.text.contains("people.mail added") && r.text.contains("index by_mail added") && r.text.contains("restored the same"), "{}", r.text);
    }
    #[test]
    fn lost_data_broken_links_and_a_missing_way_back_are_reported() {
        let has = |r: Report, what: &str| assert!(!r.ok && r.text.contains(what), "{what}: {}", r.text);
        has(test("ALTER TABLE people DROP COLUMN name;", "ALTER TABLE people ADD COLUMN name TEXT NOT NULL DEFAULT '';"), "values of people.name are gone");
        has(test("ALTER TABLE people DROP COLUMN name;", "ALTER TABLE people ADD COLUMN name TEXT NOT NULL DEFAULT '';"), "does not restore everything");
        has(test("PRAGMA foreign_keys=OFF; DELETE FROM people WHERE id=1;", "INSERT INTO people VALUES(1,'Ana');"), "point to rows that do not exist");
        has(test("ALTER TABLE people ADD COLUMN a TEXT;", ""), "no way back");
        has(test("ALTER TABLE people ADD COLUMN a TEXT; ALTER TABLE nobody ADD COLUMN b TEXT;", ""), "stopped halfway");
        has(test("BEGIN; ALTER TABLE people ADD COLUMN a TEXT; ALTER TABLE nobody ADD COLUMN b TEXT; COMMIT;", ""), "Nothing was left behind");
        has(test("ALTER TABLE people ADD COLUMN a SERIAL REFERENCES;", ""), "another database");
    }
    #[test]
    fn a_script_cannot_reach_files_or_run_forever() {
        let file = std::env::temp_dir().join(format!("dakzo-{}.db", super::super::store::id()));
        for sql in [format!("ATTACH '{}' AS x; CREATE TABLE x.t(a);", file.display()), format!("VACUUM INTO '{}';", file.display()), "SELECT load_extension('x');".into(), "PRAGMA writable_schema=ON;".into(), "PRAGMA max_page_count=999999;".into()] {
            let r = test(&sql, "");
            assert!(!r.ok && r.text.contains("migration failed"), "{sql}: {}", r.text);
        }
        assert!(!file.exists());
        let r = rehearse(&Plan { schema: vec![], up: "WITH RECURSIVE n(x) AS (SELECT 1 UNION ALL SELECT x+1 FROM n) SELECT count(*) FROM n;".into(), down: String::new(), sample: String::new() }, || true).unwrap();
        assert!(!r.ok && r.text.contains("interrupted"), "{}", r.text);
    }
    #[test]
    fn both_directions_can_share_a_file() {
        let t = "-- migrate:up\nA;\n-- migrate:down\nB;\n";
        assert_eq!((section(t, false).unwrap(), section(t, true).unwrap()), ("A;\n".into(), "B;\n".into()));
        assert_eq!((section("-- +goose Up\nA;\n", true), section("A;", false), section("A;", true)), (None, Some("A;".into()), None));
    }
}
