//! Opens DAKZO again when its saved chat file is damaged: copies out whatever
//! can still be read, goes back to a backup, or starts empty. The damaged file
//! is always kept beside the new one, and nothing happens without the owner.
use super::{lock, vault, store::{self, R}, upkeep, Assistant};
use rusqlite::{types::Value as Cell, Connection, OpenFlags};
use serde_json::{json, Value};
use std::{collections::HashSet, path::{Path, PathBuf}};

const FAILED: &str = "RESCUE_FAILED";
fn beside(p: &Path, end: &str) -> PathBuf { PathBuf::from(format!("{}{end}", p.display())) }
fn names(db: &Connection, sql: &str) -> R<Vec<String>> {
    let mut q = db.prepare(sql).map_err(|_| FAILED)?;
    let all = q.query_map([], |r| r.get(0)).map_err(|_| FAILED)?.collect::<Result<_, _>>().map_err(|_| FAILED);
    all
}

/// Copies one table from both ends, so that a damaged place in the middle
/// costs only what lies in it. Says whether everything could be read.
fn copy_table(reopen: &dyn Fn() -> R<Connection>, new: &Connection, table: &str) -> R<bool> {
    let columns = names(new, &format!("SELECT name FROM pragma_table_info('{table}') ORDER BY cid"))?;
    let (list, marks) = (columns.join(","), vec!["?"; columns.len()].join(","));
    let mut put = new.prepare(&format!("INSERT OR IGNORE INTO {table}({list}) VALUES({marks})")).map_err(|_| FAILED)?;
    let mut seen = HashSet::new();
    let mut whole = true;
    for order in ["ASC", "DESC"] {
        // An encrypted file gives nothing more after its first damaged page, so each way opens it again.
        let old = reopen()?;
        // Not through an index: the rows themselves are what counts.
        let Ok(mut q) = old.prepare(&format!("SELECT rowid,{list} FROM {table} NOT INDEXED ORDER BY rowid {order}")) else { return Ok(false) };
        let Ok(mut rows) = q.query([]) else { return Ok(false) };
        let broken = loop {
            let r = match rows.next() { Ok(Some(r)) => r, Ok(None) => break false, Err(_) => break true };
            let Ok(id) = r.get::<_, i64>(0) else { whole = false; continue };
            if !seen.insert(id) { break true }
            let cells: Result<Vec<Cell>, _> = (1..=columns.len()).map(|i| r.get(i)).collect();
            // A row that does not fit the rules of its table is damaged as well.
            if !cells.is_ok_and(|c| put.execute(rusqlite::params_from_iter(c)).is_ok_and(|n| n == 1)) { whole = false }
        };
        if !broken { break }
        whole = false;
    }
    Ok(whole)
}
/// Rows that point to something lost lose the link, or go if they need it.
fn join_up(db: &Connection) -> R<bool> {
    let run = |sql: &str| db.execute(sql, []).map_err(|_| FAILED);
    // Messages outlive the entry of their chat.
    let made = run("INSERT INTO conversations(id,title,created_ms,updated_ms) SELECT conversation_id,'Recovered chat',MIN(created_ms),MAX(created_ms) FROM messages WHERE conversation_id NOT IN(SELECT id FROM conversations) GROUP BY conversation_id")?;
    let mut whole = made == 0;
    for _ in 0..50 {
        let lost: Vec<(String, i64, i64)> = {
            let mut q = db.prepare("SELECT \"table\",rowid,fkid FROM pragma_foreign_key_check").map_err(|_| FAILED)?;
            let all = q.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map_err(|_| FAILED)?.collect::<Result<_, _>>().map_err(|_| FAILED)?;
            all
        };
        if lost.is_empty() {
            whole &= run("UPDATE conversations SET leaf_id=(SELECT id FROM messages m WHERE m.conversation_id=conversations.id ORDER BY created_ms DESC,rowid DESC LIMIT 1) WHERE (leaf_id IS NOT NULL AND leaf_id NOT IN(SELECT id FROM messages)) OR (leaf_id IS NULL AND title='Recovered chat')")? == 0;
            return Ok(whole);
        }
        whole = false;
        for (table, row, link) in lost {
            let free: Option<String> = db.query_row(&format!("SELECT f.\"from\" FROM pragma_foreign_key_list('{table}') f JOIN pragma_table_info('{table}') c ON c.name=f.\"from\" WHERE f.id=?1 AND c.\"notnull\"=0 AND c.pk=0"), [link], |r| r.get(0)).ok();
            let sql = match free { Some(column) => format!("UPDATE {table} SET {column}=NULL WHERE rowid=?1"), None => format!("DELETE FROM {table} WHERE rowid=?1") };
            db.execute(&sql, [row]).map_err(|_| FAILED)?;
        }
    }
    Err(FAILED)
}
/// A new file with everything that could be read, and whether that was all.
fn salvage(damaged: &Path, to: &Path) -> R<bool> {
    let reopen = || -> R<Connection> {
        let old = vault::connect_with(damaged, OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX).map_err(|_| "RESCUE_NOTHING_READABLE")?;
        let _ = old.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA cell_size_check=ON;");
        Ok(old)
    };
    let old = reopen()?;
    let version: i64 = old.query_row("PRAGMA user_version", [], |r| r.get(0)).map_err(|_| "RESCUE_NOTHING_READABLE")?;
    if !(1..=store::VERSION).contains(&version) { return Err("RESCUE_NOTHING_READABLE") }
    let new = vault::connect(to).map_err(|_| FAILED)?;
    new.execute_batch("PRAGMA foreign_keys=OFF;").map_err(|_| FAILED)?;
    store::fill(&new, version)?;
    let t = new.unchecked_transaction().map_err(|_| FAILED)?;
    let mut whole = true;
    for table in names(&t, "SELECT name FROM sqlite_schema WHERE type='table' AND name NOT LIKE 'sqlite\\_%' ESCAPE '\\' ORDER BY rowid")? { whole &= copy_table(&reopen, &t, &table)? }
    whole &= join_up(&t)?;
    let any: bool = t.query_row("SELECT EXISTS(SELECT 1 FROM messages) OR EXISTS(SELECT 1 FROM memories) OR EXISTS(SELECT 1 FROM projects) OR EXISTS(SELECT 1 FROM settings)", [], |r| r.get(0)).map_err(|_| FAILED)?;
    if !any && !whole { return Err("RESCUE_NOTHING_READABLE") }
    t.commit().map_err(|_| FAILED)?;
    new.close().map_err(|_| FAILED)?;
    Ok(whole)
}

impl Assistant {
    /// Tries to open the saved data again and says what can be done if not.
    pub(super) fn rescue_state(&self) -> R<Value> {
        let mut held = self.inner.store.lock().unwrap_or_else(|e| e.into_inner());
        if held.is_err() && !self.inner.dir.as_os_str().is_empty() {
            let again = store::open(&self.inner.dir.join("assistant.sqlite"));
            // The lock closes before anything can be read.
            if let Ok(db) = &again { self.lock_for(db) }
            *held = again;
        }
        let code = held.as_ref().err().copied();
        drop(held);
        let backups: Vec<Value> = if code == Some("ASSISTANT_STORE_DAMAGED") { self.backups()?.into_iter().filter(|b| b["place"] == "dakzo" && b["sealed"] == false).take(20).collect() } else { vec![] };
        Ok(json!({"code":code,"backups":backups}))
    }
    /// `backup` with a name, `repair`, or `empty`.
    pub(super) fn rescue(&self, how: &str, name: &str) -> R<Value> {
        let inner = &self.inner;
        let mut held = inner.store.lock().unwrap_or_else(|e| e.into_inner());
        if held.as_ref().err() != Some(&"ASSISTANT_STORE_DAMAGED") { return Err("RESCUE_NOT_NEEDED") }
        let (live, copy, staged) = (inner.dir.join("assistant.sqlite"), inner.dir.join("rescue.partial"), inner.dir.join("restore.partial"));
        let tidy = || for p in [&copy, &staged] { for end in ["", "-wal", "-shm", "-journal"] { let _ = std::fs::remove_file(beside(p, end)); } };
        tidy();
        let result = (|| -> R<bool> {
            // Reading may write, so only a copy is ever opened.
            std::fs::copy(&live, &copy).map_err(|_| FAILED)?;
            if beside(&live, "-wal").exists() { std::fs::copy(beside(&live, "-wal"), beside(&copy, "-wal")).map_err(|_| FAILED)?; }
            let old = vault::connect(&copy).map_err(|_| FAILED)?;
            let whole = match how {
                "repair" => salvage(&copy, &staged)?,
                "backup" => { upkeep::from_backup(inner, name, &staged, &old)?; false }
                "empty" => { let new = vault::connect(&staged).map_err(|_| FAILED)?; store::fill(&new, store::VERSION)?; false }
                _ => return Err("NOT_FOUND"),
            };
            upkeep::settle(&staged)?;
            let new = store::open(&staged).map_err(|_| FAILED)?;
            // The passcode stays, if it can still be read.
            let _ = lock::carry(&old, &new);
            store::notify(&new, "warning", "Saved data was rescued", if whole { "Everything could be read." } else { "Some data may be missing. The damaged file was kept." }, None)?;
            new.close().map_err(|_| FAILED)?;
            vault::fit(&inner.dir, &staged).map_err(|_| FAILED)?;
            let stamp = store::now_ms();
            let kept = inner.dir.join(format!("assistant.damaged-{stamp}.sqlite"));
            std::fs::rename(&live, &kept).map_err(|_| FAILED)?;
            for end in ["-wal", "-shm"] { if beside(&live, end).exists() { let _ = std::fs::rename(beside(&live, end), beside(&kept, end)); } }
            let opened = std::fs::rename(&staged, &live).map_err(|_| FAILED).and_then(|_| store::open(&live));
            match opened {
                Ok(db) => {
                    if super::ledger::after_rescue(inner, &db, how).is_err() { let _ = store::notify(&db, "error", "The security record could not be written", "Rescued damaged data", None); }
                    self.lock_for(&db); *held = Ok(db); Ok(whole) }
                Err(_) => {
                    let _ = std::fs::rename(&kept, &live);
                    for end in ["-wal", "-shm"] { if beside(&kept, end).exists() { let _ = std::fs::rename(beside(&kept, end), beside(&live, end)); } }
                    Err(FAILED)
                }
            }
        })();
        tidy();
        result.map(|whole| json!({"whole":whole}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn lab() -> (Assistant, PathBuf) {
        let dir = std::fs::canonicalize(std::env::temp_dir()).unwrap().join(format!("dakzo-rescue-{}", store::id()));
        (open(&dir), dir)
    }
    fn open(dir: &Path) -> Assistant { Assistant::new(dir.to_path_buf(), Box::new(|| Ok(())), Box::new(|_| ()), None) }
    fn fill(a: &Assistant, n: usize) {
        let db = a.inner.db().unwrap();
        for i in 0..n {
            let c = store::new_conversation(&db, None, "ask", "").unwrap();
            store::exec(&db, "UPDATE conversations SET title=?2 WHERE id=?1", &[&c, &format!("Chat {i}")]).unwrap();
            let m = store::id();
            store::exec(&db, "INSERT INTO messages(id,conversation_id,role,content,status,created_ms) VALUES(?1,?2,'user',?3,'done',?4)", &[&m, &c, &format!("{i} {}", "word ".repeat(300)), &(i as i64)]).unwrap();
            store::exec(&db, "UPDATE conversations SET leaf_id=?2 WHERE id=?1", &[&c, &m]).unwrap();
        }
        db.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);").unwrap();
    }
    /// Overwrites the page that holds a chosen part of a table or index.
    fn hurt(dir: &Path, what: &str, at: i64) {
        let live = dir.join("assistant.sqlite");
        let (page, size): (i64, i64) = { let db = Connection::open(&live).unwrap(); (db.query_row("SELECT rootpage FROM sqlite_schema WHERE name=?1", [what], |r| r.get(0)).unwrap(), db.query_row("PRAGMA page_size", [], |r| r.get(0)).unwrap()) };
        let mut bytes = std::fs::read(&live).unwrap();
        let mut from = ((page - 1) * size) as usize;
        if at >= 0 {
            // An inner page of a table lists its leaves; take one of them.
            assert_eq!(bytes[from], 5, "the table is large enough to have leaves");
            let cell = from + u16::from_be_bytes([bytes[from + 12 + at as usize * 2], bytes[from + 13 + at as usize * 2]]) as usize;
            from = (u32::from_be_bytes(bytes[cell..cell + 4].try_into().unwrap()) as usize - 1) * size as usize;
        }
        bytes[from..from + size as usize].fill(0xAA);
        std::fs::write(&live, bytes).unwrap();
    }
    fn ask(a: &Assistant, v: Value) -> R<Value> { a.request(serde_json::from_value(v).unwrap()) }
    fn count(a: &Assistant, table: &str) -> i64 { a.inner.db().unwrap().query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0)).unwrap() }
    fn kept(dir: &Path) -> usize { std::fs::read_dir(dir).unwrap().flatten().filter(|e| { let n = e.file_name().to_string_lossy().into_owned(); n.starts_with("assistant.damaged-") && n.ends_with(".sqlite") }).count() }

    #[test]
    fn a_damaged_index_costs_nothing_and_a_damaged_page_only_what_was_in_it() {
        let (a, dir) = lab();
        fill(&a, 200);
        assert_eq!(ask(&a, json!({"op":"rescue","how":"repair"})), Err("RESCUE_NOT_NEEDED"));
        drop(a);
        hurt(&dir, "messages_conversation", -1);
        let a = open(&dir);
        assert_eq!(ask(&a, json!({"op":"bootstrap"})), Err("ASSISTANT_STORE_DAMAGED"));
        assert_eq!(ask(&a, json!({"op":"rescue_state"})).unwrap()["code"], "ASSISTANT_STORE_DAMAGED");
        assert_eq!(ask(&a, json!({"op":"rescue","how":"repair"})), Ok(json!({"whole":true})));
        assert_eq!((count(&a, "conversations"), count(&a, "messages"), kept(&dir)), (200, 200, 1));
        drop(a);
        hurt(&dir, "messages", 1);
        let a = open(&dir);
        assert_eq!(ask(&a, json!({"op":"rescue","how":"repair"})), Ok(json!({"whole":false})));
        assert_eq!(ask(&a, json!({"op":"work","request":{"do":"audit","kind":""}})).unwrap()["state"]["ok"], true, "a repaired record fits");
        let left = count(&a, "messages");
        assert!((190..200).contains(&left), "{left}");
        assert_eq!((count(&a, "conversations"), kept(&dir)), (200, 2));
        assert!(store::rows(&a.inner.db().unwrap(), "PRAGMA foreign_key_check", &[]).unwrap().is_empty());
        drop(a);
        // The entries of the chats are gone, the messages bring them back.
        hurt(&dir, "conversations", -1);
        let a = open(&dir);
        ask(&a, json!({"op":"rescue","how":"repair"})).unwrap();
        assert_eq!(count(&a, "messages"), left);
        let all = ask(&a, json!({"op":"conversations","query":""})).unwrap();
        assert!(all[0]["title"] == "Recovered chat");
        let shown = ask(&a, json!({"op":"conversation","id":all[0]["id"]})).unwrap();
        assert_eq!(shown["messages"].as_array().unwrap().len(), 1);
        drop(a);
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn an_unreadable_file_goes_back_to_a_backup_or_starts_empty_and_is_kept() {
        let (a, dir) = lab();
        fill(&a, 20);
        let name = ask(&a, json!({"op":"create_backup"})).unwrap()["name"].clone();
        drop(a);
        std::fs::write(dir.join("assistant.sqlite"), vec![7u8; 20_000]).unwrap();
        let a = open(&dir);
        let state = ask(&a, json!({"op":"rescue_state"})).unwrap();
        assert_eq!((state["code"].clone(), state["backups"][0]["name"].clone()), (json!("ASSISTANT_STORE_DAMAGED"), name.clone()));
        assert_eq!(ask(&a, json!({"op":"rescue","how":"repair"})), Err("RESCUE_NOTHING_READABLE"));
        assert_eq!(ask(&a, json!({"op":"rescue","how":"backup","name":"../x"})), Err("NOT_FOUND"));
        assert_eq!(std::fs::read(dir.join("assistant.sqlite")).unwrap(), vec![7u8; 20_000], "a failed try changes nothing");
        ask(&a, json!({"op":"rescue","how":"backup","name":name})).unwrap();
        assert_eq!((count(&a, "messages"), kept(&dir)), (20, 1));
        drop(a);
        std::fs::write(dir.join("assistant.sqlite"), vec![7u8; 20_000]).unwrap();
        let a = open(&dir);
        ask(&a, json!({"op":"rescue","how":"empty"})).unwrap();
        assert_eq!((count(&a, "messages"), kept(&dir)), (0, 2));
        let record = ask(&a, json!({"op":"work","request":{"do":"audit","kind":""}})).unwrap();
        assert_eq!((record["state"]["ok"].clone(), record["entries"][0]["subject"].clone()), (json!(true), json!("Rescued damaged data")), "{record:#}");
        assert!(record["entries"][0]["detail"].as_str().unwrap().contains("record before: entry "));
        assert!(!dir.join("rescue.partial").exists() && !dir.join("restore.partial").exists());
        drop(a);
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn a_readable_passcode_still_locks_after_a_rescue() {
        let (a, dir) = lab();
        fill(&a, 200);
        ask(&a, json!({"op":"set_lock","current":"","passcode":"open sesame"})).unwrap();
        a.inner.db().unwrap().execute_batch("PRAGMA wal_checkpoint(TRUNCATE);").unwrap();
        drop(a);
        hurt(&dir, "messages", 0);
        let a = open(&dir);
        ask(&a, json!({"op":"rescue","how":"repair"})).unwrap();
        assert_eq!(ask(&a, json!({"op":"bootstrap"})), Err("APP_LOCKED"));
        ask(&a, json!({"op":"unlock","secret":"open sesame"})).unwrap();
        ask(&a, json!({"op":"bootstrap"})).unwrap();
        drop(a);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
