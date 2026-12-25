//! New versions of DAKZO itself, from a file the owner downloaded. A file
//! counts only with the signature of the key that is built into the program;
//! without such a key there are no updates at all. DAKZO never looks for or
//! downloads one. The way back uses the same kind of file.
use super::{lock, policy, store::{self, R}, upkeep, vault, Assistant, Inner};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{io::{BufRead, BufReader, Read, Write}, path::{Path, PathBuf}};

/// The owner's public key, given when the program is built. The private one
/// stays with the owner and signs with tools/update/sign.mjs.
const KEY: Option<&str> = option_env!("DAKZO_UPDATE_KEY");
pub(super) const DONE: &str = "renewed";
const ENDING: &str = ".dakzo-update";
const NOW: &str = env!("CARGO_PKG_VERSION");

#[derive(Deserialize)]
struct Head { dakzo: String, version: String, layout: i64, size: u64, sha256: String, #[serde(default)] notes: String }
fn number(v: &str) -> Option<[u32; 3]> { let p: Vec<u32> = v.split('.').map(|n| if n.len() < 7 && n.bytes().all(|b| b.is_ascii_digit()) { n.parse().ok() } else { None }).collect::<Option<_>>()?; p.try_into().ok() }
fn plain_name(n: &str) -> bool { n.ends_with(ENDING) && n.len() < 150 && !n.starts_with('.') && n.chars().all(|c| c.is_ascii_alphanumeric() || " ._-()".contains(c)) }

/// Two lines, what is inside and its signature, then the installer.
fn opened(path: &Path, key: &str) -> R<(Head, impl Read)> {
    if !std::fs::symlink_metadata(path).is_ok_and(|m| m.is_file()) { return Err("NOT_FOUND") }
    let mut file = BufReader::new(std::fs::File::open(path).map_err(|_| "NOT_FOUND")?);
    let mut line = |limit: u64| -> R<Vec<u8>> {
        let mut l = Vec::new();
        file.by_ref().take(limit).read_until(b'\n', &mut l).map_err(|_| "UPDATE_DAMAGED")?;
        if l.pop() == Some(b'\n') { Ok(l) } else { Err("UPDATE_DAMAGED") }
    };
    let (head, signature) = (line(20_000)?, line(200)?);
    let key = STANDARD.decode(key).map_err(|_| "UPDATE_KEY_MISSING")?;
    // Nothing in the file is believed before this line.
    ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, key).verify(&head, &STANDARD.decode(signature).map_err(|_| "UPDATE_NOT_SIGNED")?).map_err(|_| "UPDATE_NOT_SIGNED")?;
    let head: Head = serde_json::from_slice(&head).map_err(|_| "UPDATE_DAMAGED")?;
    if head.dakzo != "update" || number(&head.version).is_none() || head.layout < 1 || head.size > 2 << 30 { return Err("UPDATE_DAMAGED") }
    Ok((head, file))
}
/// Copies the installer out while its size and fingerprint are compared.
fn taken(head: &Head, mut from: impl Read, to: &mut dyn Write) -> R<()> {
    let (mut hash, mut size, mut buffer) = (Sha256::new(), 0u64, vec![0u8; 1 << 16]);
    loop {
        let n = from.read(&mut buffer).map_err(|_| "UPDATE_DAMAGED")?;
        if n == 0 { break }
        size += n as u64;
        if size > head.size { return Err("UPDATE_DAMAGED") }
        hash.update(&buffer[..n]);
        to.write_all(&buffer[..n]).map_err(|_| "UPDATE_NOT_PREPARED")?;
    }
    if size == head.size && format!("{:x}", hash.finalize()) == head.sha256 { Ok(()) } else { Err("UPDATE_DAMAGED") }
}
/// The installer of DAKZO replaces the program folder and opens the new one.
fn start(setup: &Path) -> R<()> {
    if !cfg!(windows) { return Err("UPDATE_ONLY_WINDOWS") }
    std::process::Command::new(setup).args(["/P", "/R", "/UPDATE"]).spawn().map(|_| ()).map_err(|_| "UPDATE_NOT_STARTED")
}
/// Whether this program was put here by the installer that updates replace.
fn installed() -> bool { std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.join("uninstall.exe").is_file())).unwrap_or(false) }

/// Data of a newer layout cannot be read by an older version, which finds its
/// own last copy again. The present data stays in the backup made before.
fn step_back(inner: &Inner, layout: i64) -> R<()> {
    if layout >= store::VERSION { return Ok(()) }
    let live = inner.dir.join("assistant.sqlite");
    let old = live.with_extension(format!("v{layout}.sqlite"));
    if !old.is_file() { return Err("UPDATE_DATA_TOO_NEW") }
    let staged = inner.dir.join("restore.partial");
    let _ = std::fs::remove_file(&staged);
    let ready = std::fs::copy(&old, &staged).map_err(|_| "UPDATE_NOT_PREPARED").and_then(|_| {
        let new = vault::connect(&staged)?;
        let held = inner.db()?;
        // The older copy must open neither the lock nor what the owner has closed since.
        lock::carry(&held, &new)?;
        policy::carry(&held, &new)?;
        new.execute_batch("UPDATE schedules SET enabled=0;").map_err(store::db_err)?;
        new.close().map_err(|_| "UPDATE_NOT_PREPARED")
    });
    if ready.is_err() { let _ = std::fs::remove_file(&staged); return Err("UPDATE_DATA_TOO_NEW") }
    let mut held = inner.store.lock().unwrap_or_else(|e| e.into_inner());
    // From here the program only waits for its end.
    let db = std::mem::replace(&mut *held, Err("ASSISTANT_STORE_NEWER_VERSION")).map_err(|_| "UPDATE_NOT_PREPARED")?;
    let folded = db.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);").is_ok();
    drop(db);
    let aside = inner.dir.join("assistant.replaced.sqlite");
    let _ = std::fs::remove_file(&aside);
    if !folded || std::fs::rename(&live, &aside).is_err() { *held = store::open(&live); return Err("UPDATE_NOT_PREPARED") }
    if std::fs::rename(&staged, &live).is_err() { let _ = std::fs::rename(&aside, &live); *held = store::open(&live); return Err("UPDATE_NOT_PREPARED") }
    for s in ["-wal", "-shm"] { let _ = std::fs::remove_file(format!("{}{s}", live.display())); }
    Ok(())
}
fn step_forward(inner: &Inner) {
    let (live, aside) = (inner.dir.join("assistant.sqlite"), inner.dir.join("assistant.replaced.sqlite"));
    let mut held = inner.store.lock().unwrap_or_else(|e| e.into_inner());
    if held.is_err() && aside.is_file() && std::fs::rename(&aside, &live).is_ok() { *held = store::open(&live); }
}

impl Assistant {
    fn update_folders(&self) -> [(&'static str, Option<PathBuf>); 2] { [("downloads", super::home().map(|h| h.join("Downloads"))), ("kept", Some(self.inner.dir.join("updates")))] }
    pub(super) fn renewals(&self) -> R<Value> { self.renewals_with(KEY) }
    fn renewals_with(&self, key: Option<&str>) -> R<Value> {
        let mut all: Vec<Value> = Vec::new();
        for (place, dir) in self.update_folders() {
            for e in key.and(dir).and_then(|d| std::fs::read_dir(d).ok()).into_iter().flatten().flatten().take(5000) {
                let name = e.file_name().to_string_lossy().into_owned();
                if !plain_name(&name) || all.len() >= 20 { continue }
                all.push(match opened(&e.path(), key.unwrap_or("")) {
                    Ok((h, _)) => json!({"place":place,"name":name,"version":h.version,"notes":h.notes,"size":h.size,"sha256":h.sha256,"way":match number(&h.version).cmp(&number(NOW)) { std::cmp::Ordering::Greater => "newer", std::cmp::Ordering::Less => "older", _ => "same" }}),
                    Err(code) => json!({"place":place,"name":name,"error":code}),
                });
            }
        }
        all.sort_by_key(|u| std::cmp::Reverse(u["version"].as_str().and_then(number)));
        Ok(json!({"version":NOW,"signed":key.is_some(),"installed":installed(),"here":cfg!(windows),"found":all}))
    }
    pub(super) fn renew(&self, place: &str, name: &str, sha256: &str, back: bool) -> R<Value> {
        if cfg!(windows) && !installed() { return Err("UPDATE_NOT_INSTALLED") }
        self.renew_with(KEY, &start, place, name, sha256, back)
    }
    /// Only for the file the owner saw: its fingerprint is part of the request.
    fn renew_with(&self, key: Option<&str>, start: &dyn Fn(&Path) -> R<()>, place: &str, name: &str, sha256: &str, back: bool) -> R<Value> {
        let key = key.ok_or("UPDATE_KEY_MISSING")?;
        let inner = &self.inner;
        // Held throughout, so no task starts while the program is replaced.
        let active = inner.active.lock().unwrap_or_else(|e| e.into_inner());
        if !active.is_empty() || super::downloads::busy() { return Err("TASKS_RUNNING") }
        let folder = self.update_folders().into_iter().find(|f| f.0 == place).and_then(|f| f.1).filter(|_| plain_name(name)).ok_or("NOT_FOUND")?;
        let source = folder.join(name);
        let (head, installer) = opened(&source, key)?;
        if head.sha256 != sha256 { return Err("UPDATE_CHANGED") }
        match (number(&head.version).cmp(&number(NOW)), back) { (std::cmp::Ordering::Greater, false) | (std::cmp::Ordering::Less, true) => {} _ => return Err("UPDATE_NOT_NEWER") }
        let kept = inner.dir.join("updates");
        std::fs::create_dir_all(&kept).map_err(|_| "UPDATE_NOT_PREPARED")?;
        let setup = kept.join(format!("{}-setup.exe", store::id()));
        let result = (|| {
            let mut out = std::fs::File::create_new(&setup).map_err(|_| "UPDATE_NOT_PREPARED")?;
            taken(&head, installer, &mut out)?;
            out.sync_all().map_err(|_| "UPDATE_NOT_PREPARED")?;
            drop(out);
            // Kept for the way back, under a name this program gave.
            let mine = kept.join(format!("DAKZO-{}{ENDING}", head.version));
            if source != mine { std::fs::copy(&source, &mine).map_err(|_| "UPDATE_NOT_PREPARED")?; }
            let backup = upkeep::write_backup(inner, if back { "before-going-back" } else { "before-update" })?;
            let backup = backup.file_name().map(|n| n.to_string_lossy().into_owned());
            store::exec(&*inner.db()?, "INSERT INTO settings(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=?2", &[&DONE, &json!({"from":NOW,"to":head.version,"ms":store::now_ms()}).to_string()])?;
            if back { step_back(inner, head.layout)? }
            if let Err(code) = start(&setup) { step_forward(inner); store::exec(&*inner.db()?, "DELETE FROM settings WHERE key=?1", &[&DONE])?; return Err(code) }
            Ok(json!({"version":head.version,"backup":backup}))
        })();
        if result.is_err() { let _ = std::fs::remove_file(&setup); } else { (inner.emit)(json!({"type":"leave"})) }
        result
    }
    /// At the start after an update: what came of it, and nothing left behind.
    pub(super) fn after_renewal(&self) { self.after_renewal_as(NOW) }
    fn after_renewal_as(&self, now: &str) {
        let kept = self.inner.dir.join("updates");
        let Some(done) = self.inner.db().ok().and_then(|db| store::setting(&db, DONE)).and_then(|t| serde_json::from_str::<Value>(&t).ok()) else { return };
        for e in std::fs::read_dir(&kept).into_iter().flatten().flatten() { if e.file_name().to_string_lossy().ends_with("-setup.exe") { let _ = std::fs::remove_file(e.path()); } }
        // This version and the one before it stay; older ones go.
        let stay = [&done["from"], &done["to"]].map(|v| format!("DAKZO-{}{ENDING}", v.as_str().unwrap_or("")));
        for e in std::fs::read_dir(&kept).into_iter().flatten().flatten() { let n = e.file_name().to_string_lossy().into_owned(); if plain_name(&n) && !stay.contains(&n) { let _ = std::fs::remove_file(e.path()); } }
        let _ = std::fs::remove_file(self.inner.dir.join("assistant.replaced.sqlite"));
        if let Ok(db) = self.inner.db() {
            let arrived = done["to"] == now;
            let _ = store::notify(&db, if arrived { "info" } else { "warning" }, if arrived { "DAKZO was updated" } else { "DAKZO was not updated" }, if arrived { "Your data is unchanged. A backup from before is under Settings." } else { "The installer did not finish. This is still the version from before, with your data." }, None);
            let _ = store::exec(&db, "DELETE FROM settings WHERE key=?1", &[&DONE]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::services::Bench;
    use super::*;
    use ring::signature::{Ed25519KeyPair, KeyPair};
    fn pack(pair: &Ed25519KeyPair, version: &str, layout: i64, body: &[u8]) -> Vec<u8> {
        let head = json!({"dakzo":"update","version":version,"layout":layout,"size":body.len(),"sha256":format!("{:x}", Sha256::digest(body)),"notes":"Faster"}).to_string();
        [head.as_bytes(), b"\n", STANDARD.encode(pair.sign(head.as_bytes())).as_bytes(), b"\n", body].concat()
    }
    #[test]
    fn only_a_signed_file_updates_and_the_way_back_keeps_lock_and_policy() {
        let b = Bench::new();
        let pair = Ed25519KeyPair::from_seed_unchecked(&[7; 32]).unwrap();
        let other = Ed25519KeyPair::from_seed_unchecked(&[8; 32]).unwrap();
        let key = STANDARD.encode(pair.public_key().as_ref());
        let kept = b.dir.join("data/updates");
        std::fs::create_dir_all(&kept).unwrap();
        let put = |name: &str, bytes: &[u8]| std::fs::write(kept.join(name), bytes).unwrap();
        let ran = std::sync::Mutex::new(Vec::<Vec<u8>>::new());
        let run = |p: &Path| { ran.lock().unwrap().push(std::fs::read(p).unwrap()); Ok(()) };
        let sha = |body: &[u8]| format!("{:x}", Sha256::digest(body));
        let go = |name: &str, body: &[u8], back: bool| b.a.renew_with(Some(&key), &run, "kept", name, &sha(body), back);

        put("new.dakzo-update", &pack(&pair, "9.0.0", store::VERSION, b"setup nine"));
        put("fake.dakzo-update", &pack(&other, "9.1.0", store::VERSION, b"setup evil"));
        let mut bent = pack(&pair, "9.2.0", store::VERSION, b"setup bent"); *bent.last_mut().unwrap() = b'x';
        put("bent.dakzo-update", &bent);
        put("same.dakzo-update", &pack(&pair, NOW, store::VERSION, b"setup same"));
        put("noise.dakzo-update", b"MZ");
        // A program that was built without a key accepts nothing.
        assert_eq!((b.a.renewals_with(None).unwrap()["found"].clone(), b.a.renew_with(None, &run, "kept", "new.dakzo-update", &sha(b"setup nine"), false)), (json!([]), Err("UPDATE_KEY_MISSING")));
        let found = b.a.renewals_with(Some(&key)).unwrap()["found"].clone();
        let of = |n: &str| found.as_array().unwrap().iter().find(|f| f["name"] == n).cloned().unwrap();
        assert_eq!((of("new.dakzo-update")["way"].clone(), of("same.dakzo-update")["way"].clone(), of("fake.dakzo-update")["error"].clone(), of("noise.dakzo-update")["error"].clone()), (json!("newer"), json!("same"), json!("UPDATE_NOT_SIGNED"), json!("UPDATE_DAMAGED")));
        assert_eq!([go("fake.dakzo-update", b"setup evil", false), go("bent.dakzo-update", b"setup bent", false), go("same.dakzo-update", b"setup same", false), go("new.dakzo-update", b"setup nine", true), go("new.dakzo-update", b"another", false), go("../new.dakzo-update", b"setup nine", false)].map(|r| r.unwrap_err()),
            ["UPDATE_NOT_SIGNED", "UPDATE_DAMAGED", "UPDATE_NOT_NEWER", "UPDATE_NOT_NEWER", "UPDATE_CHANGED", "NOT_FOUND"]);
        assert!(ran.lock().unwrap().is_empty());
        // An installer that does not start leaves everything as it was.
        assert_eq!(b.a.renew_with(Some(&key), &|_| Err("UPDATE_NOT_STARTED"), "kept", "new.dakzo-update", &sha(b"setup nine"), false), Err("UPDATE_NOT_STARTED"));
        assert!(!std::fs::read_dir(&kept).unwrap().flatten().any(|e| e.file_name().to_string_lossy().ends_with("-setup.exe")));

        let done = go("new.dakzo-update", b"setup nine", false).unwrap();
        assert_eq!(ran.lock().unwrap().as_slice(), [b"setup nine".to_vec()]);
        assert!(b.dir.join("data/saves").join(done["backup"].as_str().unwrap()).is_file());
        let told = || b.call(json!({"op":"notifications"})).unwrap().to_string();
        b.a.after_renewal_as("9.0.0");
        assert!(told().contains("DAKZO was updated") && !told().contains("was not updated") && kept.join("DAKZO-9.0.0.dakzo-update").is_file() && !kept.join("bent.dakzo-update").exists());

        // Back to a version that knows only an older layout: its own last copy returns.
        let live = b.dir.join("data/assistant.sqlite");
        put("old.dakzo-update", &pack(&pair, "0.0.1", store::VERSION - 1, b"setup old"));
        assert_eq!(go("old.dakzo-update", b"setup old", true), Err("UPDATE_DATA_TOO_NEW"));
        b.call(json!({"op":"save_memory","id":null,"project_id":null,"kind":"fact","content":"Before"})).unwrap();
        store::exec(&*b.a.inner.db().unwrap(), "VACUUM INTO ?1", &[&live.with_extension(format!("v{}.sqlite", store::VERSION - 1)).to_string_lossy().into_owned()]).unwrap();
        b.call(json!({"op":"save_memory","id":null,"project_id":null,"kind":"fact","content":"After"})).unwrap();
        b.call(json!({"op":"set_lock","current":"","passcode":"open sesame"})).unwrap();
        // A failed start puts the present data back at once.
        assert_eq!(b.a.renew_with(Some(&key), &|_| Err("UPDATE_NOT_STARTED"), "kept", "old.dakzo-update", &sha(b"setup old"), true), Err("UPDATE_NOT_STARTED"));
        assert!(b.call(json!({"op":"memories"})).unwrap().to_string().contains("After"));
        go("old.dakzo-update", b"setup old", true).unwrap();
        assert!(b.call(json!({"op":"memories"})).is_err(), "nothing is written any more");
        let old = store::open(&live).unwrap();
        let count = |sql: &str| old.query_row(sql, [], |r| r.get::<_, i64>(0)).unwrap();
        assert_eq!((count("SELECT COUNT(*) FROM memories WHERE content='After'"), count("SELECT COUNT(*) FROM memories WHERE content='Before'"), count("SELECT COUNT(*) FROM app_lock")), (0, 1, 1));
    }
    #[test]
    fn versions_are_compared_as_numbers() {
        assert!(number("0.10.0") > number("0.9.9") && number("1.0").is_none() && number("1.0.x").is_none() && number("1.0.0.0").is_none());
        assert!(plain_name("DAKZO-0.3.0.dakzo-update") && plain_name("DAKZO-0.3.0 (1).dakzo-update") && !plain_name("../a.dakzo-update") && !plain_name("a.exe"));
    }
}
