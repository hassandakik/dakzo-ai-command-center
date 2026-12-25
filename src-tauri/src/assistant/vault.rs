//! Encryption of the saved data, off until the owner turns it on. One random
//! key protects everything. It is stored twice: wrapped by Windows for this
//! user account, so DAKZO opens as usual, and wrapped by a recovery code for
//! the day that account is gone. Without both, nobody can open the data.
//!
//! Every file says by itself whether it is encrypted. Both kinds can be read
//! while the key exists, so a change-over that is interrupted loses nothing
//! and is simply continued. A file is replaced only by a copy that was read
//! back and compared.
use super::{files, keeping, lock, sealed, store::{self, R}, upkeep, Assistant};
use base64::{engine::general_purpose::STANDARD, Engine};
use chacha20poly1305::{aead::{Aead, KeyInit}, XChaCha20Poly1305, XNonce};
use rusqlite::{Connection, OpenFlags};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{collections::HashMap, io::{Read, Write}, path::{Path, PathBuf}, sync::Mutex};

type Key = [u8; 32];
const NAME: &str = "vault.json";
const PLAIN: &[u8; 16] = b"SQLite format 3\0";
const MAGIC: &[u8; 12] = b"DAKZO-FILE-1";
const FAILED: &str = "VAULT_FAILED";
/// How long a shown code can be confirmed.
const FRESH: i64 = 30 * 60_000;

#[derive(Clone, Copy)]
struct Open { key: Key, leaving: bool }
struct Pending { code: String, made_ms: i64 }
static OPEN: Mutex<Option<HashMap<PathBuf, Open>>> = Mutex::new(None);
static PENDING: Mutex<Option<HashMap<PathBuf, Pending>>> = Mutex::new(None);
fn with<T, U>(all: &Mutex<Option<HashMap<PathBuf, T>>>, f: impl FnOnce(&mut HashMap<PathBuf, T>) -> U) -> U { f(all.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new)) }

fn part(key: &Key, what: &str) -> Key { Sha256::new().chain_update(key).chain_update(what).finalize().into() }
fn beside(p: &Path, end: &str) -> PathBuf { PathBuf::from(format!("{}{end}", p.display())) }
fn wrap(key: &Key, data: &[u8]) -> R<Vec<u8>> {
    let nonce = &lock::random()[..24];
    let sealed = XChaCha20Poly1305::new(key.into()).encrypt(XNonce::from_slice(nonce), data).map_err(|_| FAILED)?;
    Ok([nonce, &sealed].concat())
}
fn unwrap(key: &Key, data: &[u8]) -> Option<Vec<u8>> {
    if data.len() < 24 { return None }
    XChaCha20Poly1305::new(key.into()).decrypt(XNonce::from_slice(&data[..24]), &data[24..]).ok()
}
/// Written beside the old file and put in its place in one move.
fn put(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let next = beside(path, ".new");
    let _ = std::fs::remove_file(&next);
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)] { use std::os::unix::fs::OpenOptionsExt; o.mode(0o600); }
    let done = o.open(&next).and_then(|mut f| { f.write_all(bytes)?; f.sync_all() }).and_then(|_| std::fs::rename(&next, path));
    if done.is_err() { let _ = std::fs::remove_file(&next); }
    done
}

/// Protection by the user account of the operating system.
#[cfg(windows)]
pub(super) mod guard {
    #[repr(C)]
    struct Blob { size: u32, data: *mut u8 }
    type Any = *mut core::ffi::c_void;
    #[link(name = "crypt32")]
    extern "system" {
        fn CryptProtectData(from: *const Blob, name: *const u16, extra: *const Blob, reserved: Any, prompt: Any, flags: u32, to: *mut Blob) -> i32;
        fn CryptUnprotectData(from: *const Blob, name: *mut *mut u16, extra: *const Blob, reserved: Any, prompt: Any, flags: u32, to: *mut Blob) -> i32;
    }
    #[link(name = "kernel32")]
    extern "system" { fn LocalFree(p: Any) -> Any; }
    /// Never ask with a window of its own.
    const QUIET: u32 = 1;
    fn run(protect: bool, data: &[u8]) -> Option<Vec<u8>> {
        let from = Blob { size: u32::try_from(data.len()).ok()?, data: data.as_ptr().cast_mut() };
        let mut to = Blob { size: 0, data: std::ptr::null_mut() };
        let none = std::ptr::null_mut();
        // SAFETY: the input outlives the call and is only read. Windows allocates
        // the output, which is copied and then given back with LocalFree.
        unsafe {
            let ok = if protect { CryptProtectData(&from, std::ptr::null(), std::ptr::null(), none, none, QUIET, &mut to) } else { CryptUnprotectData(&from, std::ptr::null_mut(), std::ptr::null(), none, none, QUIET, &mut to) };
            if ok == 0 || to.data.is_null() { return None }
            let out = std::slice::from_raw_parts(to.data, to.size as usize).to_vec();
            LocalFree(to.data.cast());
            Some(out)
        }
    }
    pub(crate) fn protect(_: &std::path::Path, data: &[u8]) -> Option<Vec<u8>> { run(true, data) }
    pub(crate) fn unprotect(_: &std::path::Path, data: &[u8]) -> Option<Vec<u8>> { run(false, data) }
}
/// Stands in for Windows in development builds only: a file that a test can
/// take away, as if the user account were a new one. It protects nothing.
#[cfg(all(not(windows), debug_assertions))]
pub(super) mod guard {
    use std::path::Path;
    const FILE: &str = "stand-in-account";
    fn key(dir: &Path) -> Option<super::Key> { std::fs::read(dir.join(FILE)).ok()?.try_into().ok() }
    pub(crate) fn protect(dir: &Path, data: &[u8]) -> Option<Vec<u8>> {
        if !dir.join(FILE).exists() { std::fs::write(dir.join(FILE), super::lock::random()).ok()? }
        super::wrap(&key(dir)?, data).ok()
    }
    pub(crate) fn unprotect(dir: &Path, data: &[u8]) -> Option<Vec<u8>> { super::unwrap(&key(dir)?, data) }
}
#[cfg(all(not(windows), not(debug_assertions)))]
pub(super) mod guard {
    use std::path::Path;
    pub(crate) fn protect(_: &Path, _: &[u8]) -> Option<Vec<u8>> { None }
    pub(crate) fn unprotect(_: &Path, _: &[u8]) -> Option<Vec<u8>> { None }
}
const AVAILABLE: bool = cfg!(windows) || cfg!(debug_assertions);

fn letters(code: &str) -> String { code.chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_ascii_uppercase() }
fn by_code(key: &Key, code: &str) -> R<String> {
    let mut out = Vec::new();
    sealed::seal(&key[..], &mut out, &letters(code)).map_err(|_| FAILED)?;
    Ok(STANDARD.encode(out))
}
fn from_code(file: &Value, code: &str) -> Option<Key> {
    let mut out = Vec::new();
    sealed::open(&STANDARD.decode(file["code"].as_str()?).ok()?[..], &mut out, &letters(code)).ok()?;
    out.try_into().ok()
}
fn from_account(dir: &Path, file: &Value) -> Option<Key> { guard::unprotect(dir, &STANDARD.decode(file["account"].as_str()?).ok()?)?.try_into().ok() }
fn read_file(path: &Path) -> Option<Value> { serde_json::from_slice::<Value>(&std::fs::read(path).ok()?).ok().filter(|v| v["code"].is_string()) }
/// The wrapped key. A second copy lies with the backups, because without it
/// not even the recovery code opens anything.
fn file(dir: &Path) -> Option<Value> { read_file(&dir.join(NAME)).or_else(|| read_file(&dir.join("saves").join(NAME))) }
fn save(dir: &Path, v: &Value) -> R<()> {
    let text = v.to_string();
    std::fs::create_dir_all(dir.join("saves")).map_err(|_| FAILED)?;
    for at in [dir.join(NAME), dir.join("saves").join(NAME)] {
        put(&at, text.as_bytes()).map_err(|_| FAILED)?;
        if read_file(&at).as_ref() != Some(v) { return Err(FAILED) }
    }
    Ok(())
}
/// The key for this data folder, if there is one.
fn key(dir: &Path) -> R<Option<Open>> {
    if let Some(o) = with(&OPEN, |all| all.get(dir).copied()) { return Ok(Some(o)) }
    let Some(f) = file(dir) else { return Ok(None) };
    let o = Open { key: from_account(dir, &f).ok_or("VAULT_LOCKED")?, leaving: f["leaving"] == true };
    with(&OPEN, |all| all.insert(dir.into(), o));
    Ok(Some(o))
}
/// The data folder a path belongs to: files lie in it or one folder deeper. The
/// folder of the backups holds only the second copy and is never the data folder.
fn home(path: &Path) -> Option<&Path> { path.ancestors().skip(1).take(2).filter(|d| !d.ends_with("saves")).find(|d| d.join(NAME).is_file() || d.join("saves").join(NAME).is_file()) }
fn key_for(path: &Path) -> R<Option<Open>> { home(path).map_or(Ok(None), key) }

fn starts(path: &Path, with: &[u8]) -> bool {
    let mut start = vec![0; with.len()];
    std::fs::File::open(path).and_then(|mut f| f.read_exact(&mut start)).is_ok() && start == with
}
fn plain_database(path: &Path) -> bool { starts(path, PLAIN) }
fn literal(key: &Key) -> String { format!("x'{}'", part(key, "database").iter().map(|b| format!("{b:02x}")).collect::<String>()) }

/// Opens a database, encrypted or not. A new one is encrypted if the rest is.
pub(super) fn connect(path: &Path) -> R<Connection> { connect_with(path, OpenFlags::default()) }
pub(super) fn connect_with(path: &Path, flags: OpenFlags) -> R<Connection> {
    let new = std::fs::metadata(path).map_or(true, |m| m.len() == 0);
    let key = if !new && plain_database(path) { None } else { key_for(path)?.filter(|o| !new || !o.leaving) };
    let db = Connection::open_with_flags(path, flags).map_err(store::db_err)?;
    // The library would write each refused page to the error output.
    let _ = db.execute_batch("PRAGMA cipher_log_level=NONE;");
    if let Some(o) = key { db.execute_batch(&format!("PRAGMA key=\"{}\";", literal(&o.key))).map_err(store::db_err)? }
    Ok(db)
}
/// Reads a stored file, encrypted or not.
pub(super) fn read(path: &Path) -> std::io::Result<Vec<u8>> {
    let bytes = std::fs::read(path)?;
    if !bytes.starts_with(MAGIC) { return Ok(bytes) }
    let bad = || std::io::Error::from(std::io::ErrorKind::InvalidData);
    match key_for(path).map_err(|_| bad())? { None => Ok(bytes), Some(o) => unwrap(&part(&o.key, "files"), &bytes[MAGIC.len()..]).ok_or_else(bad) }
}
pub(super) fn write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    match key_for(path).map_err(|_| std::io::Error::from(std::io::ErrorKind::PermissionDenied))? {
        Some(o) if !o.leaving => put(path, &[&MAGIC[..], &wrap(&part(&o.key, "files"), bytes).map_err(|_| std::io::Error::from(std::io::ErrorKind::Other))?].concat()),
        _ => std::fs::write(path, bytes),
    }
}

/// Everything in a database as one number, row by row in its own order.
fn content(db: &Connection) -> R<Vec<(String, i64, [u8; 32])>> {
    use rusqlite::types::ValueRef as V;
    let names: Vec<String> = { let mut q = db.prepare("SELECT name FROM sqlite_schema WHERE type='table' ORDER BY name").map_err(store::db_err)?; let r = q.query_map([], |r| r.get(0)).map_err(store::db_err)?.collect::<Result<_, _>>().map_err(store::db_err)?; r };
    names.into_iter().map(|name| {
        let mut q = db.prepare(&format!("SELECT * FROM \"{name}\" NOT INDEXED ORDER BY rowid")).map_err(store::db_err)?;
        let (columns, mut sum, mut n) = (q.column_count(), Sha256::new(), 0);
        let mut rows = q.query([]).map_err(store::db_err)?;
        while let Some(r) = rows.next().map_err(store::db_err)? {
            n += 1;
            for i in 0..columns {
                let (kind, bytes): (u8, Vec<u8>) = match r.get_ref(i).map_err(store::db_err)? { V::Null => (0, vec![]), V::Integer(v) => (1, v.to_le_bytes().into()), V::Real(v) => (2, v.to_le_bytes().into()), V::Text(v) => (3, v.into()), V::Blob(v) => (4, v.into()) };
                sum.update([kind]); sum.update((bytes.len() as u64).to_le_bytes()); sum.update(&bytes);
            }
        }
        Ok((name, n, sum.finalize().into()))
    }).collect()
}
/// A copy of a closed database with or without encryption, compared with the original.
fn copy(from: &Path, to: &Path, key: Option<&Key>) -> R<()> {
    let _ = std::fs::remove_file(to);
    let result = (|| -> R<()> {
        let old = connect_with(from, OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
        let version: i64 = old.query_row("PRAGMA user_version", [], |r| r.get(0)).map_err(store::db_err)?;
        let secret = key.map(literal).unwrap_or_default();
        // The connection may not create files, so the empty one is made here.
        std::fs::File::create(to).map_err(|_| FAILED)?;
        old.execute("ATTACH ?1 AS copied KEY ?2", [to.to_string_lossy().as_ref(), &secret]).map_err(|_| FAILED)?;
        old.query_row("SELECT sqlcipher_export('copied')", [], |_| Ok(())).map_err(|_| FAILED)?;
        old.execute_batch(&format!("PRAGMA copied.user_version={version}; DETACH copied;")).map_err(|_| FAILED)?;
        let new = Connection::open_with_flags(to, OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX).map_err(|_| FAILED)?;
        if key.is_some() { new.execute_batch(&format!("PRAGMA key=\"{secret}\";")).map_err(|_| FAILED)? }
        let whole: String = new.query_row("PRAGMA integrity_check(1)", [], |r| r.get(0)).map_err(|_| FAILED)?;
        let same = new.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0)).map_err(|_| FAILED)? == version && store::shape(&old)? == store::shape(&new)? && content(&old)? == content(&new)?;
        if whole != "ok" || !same || plain_database(to) != key.is_none() { return Err(FAILED) }
        new.close().map_err(|_| FAILED)?;
        std::fs::File::options().write(true).open(to).and_then(|f| f.sync_all()).map_err(|_| FAILED)
    })();
    if result.is_err() { let _ = std::fs::remove_file(to); }
    result
}
/// The key new files get, or none.
fn wanted(dir: &Path) -> R<Option<Key>> { Ok(key(dir)?.filter(|o| !o.leaving).map(|o| o.key)) }
/// Brings a closed database to the kind that is in force.
pub(super) fn fit(dir: &Path, path: &Path) -> R<()> {
    let key = wanted(dir)?;
    if plain_database(path) == key.is_none() { return Ok(()) }
    let next = dir.join("vault.partial");
    copy(path, &next, key.as_ref())?;
    // What a closed database left beside it would be read into the new file.
    if ["-wal", "-journal"].iter().any(|e| std::fs::metadata(beside(path, e)).is_ok_and(|m| m.len() > 0)) { let _ = std::fs::remove_file(&next); return Err(FAILED) }
    let time = std::fs::metadata(path).and_then(|m| m.modified()).ok();
    std::fs::rename(&next, path).map_err(|_| { let _ = std::fs::remove_file(&next); FAILED })?;
    for e in ["-wal", "-shm"] { let _ = std::fs::remove_file(beside(path, e)); }
    if let Some(t) = time { let _ = std::fs::File::options().write(true).open(path).and_then(|f| f.set_modified(t)); }
    Ok(())
}
/// An unencrypted copy that another computer can open; the caller seals and deletes it.
pub(super) fn portable(from: &Path, to: &Path) -> R<()> { if plain_database(from) { std::fs::copy(from, to).map(|_| ()).map_err(|_| "BACKUP_FAILED") } else { copy(from, to, None) } }
pub(super) fn on(dir: &Path) -> bool { file(dir).is_some_and(|f| f["leaving"] != true) }

/// Stored files besides the open database that are not of the kind in force.
/// The second value marks databases that DAKZO can still open.
fn others(dir: &Path, encrypt: bool) -> Vec<(PathBuf, bool)> {
    let mut all = Vec::new();
    let mut add = |d: &Path, pick: &dyn Fn(&str) -> Option<bool>| for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
        let (path, name) = (e.path(), e.file_name().to_string_lossy().into_owned());
        if !e.metadata().is_ok_and(|m| m.is_file()) { continue }
        let Some(database) = pick(&name) else { continue };
        let sealed = starts(&path, MAGIC);
        let done = if database && !sealed { plain_database(&path) != encrypt } else { sealed == encrypt };
        if !done { all.push((path, database && !sealed)) }
    };
    for kind in upkeep::STORES { add(&dir.join(kind), &|n| (!n.ends_with(".new")).then_some(false)); }
    // Copies sealed with a password already have their own protection.
    add(&dir.join("saves"), &|n| (n.ends_with(".dakzo") && !sealed::is(&dir.join("saves").join(n))).then_some(true));
    add(dir, &|n| if n.starts_with("assistant.v") && n.ends_with(".sqlite") || n == "assistant.replaced.sqlite" { Some(true) }
        // A damaged file cannot be opened as a database; it is encrypted as it is.
        else if n.starts_with("assistant.damaged-") || n.starts_with("audit-") && n.ends_with(".json") { Some(false) } else { None });
    all
}
fn change_file(path: &Path) -> R<()> {
    let bytes = read(path).map_err(|_| FAILED)?;
    let time = std::fs::metadata(path).and_then(|m| m.modified()).ok();
    let leaving = key_for(path)?.is_none_or(|o| o.leaving);
    if leaving { put(path, &bytes) } else { write(path, &bytes) }.map_err(|_| FAILED)?;
    if files::sha(&read(path).map_err(|_| FAILED)?) != files::sha(&bytes) { return Err(FAILED) }
    if let Some(t) = time { let _ = std::fs::File::options().write(true).open(path).and_then(|f| f.set_modified(t)); }
    Ok(())
}

impl Assistant {
    pub(super) fn vault_state(&self) -> R<Value> {
        let dir = &self.inner.dir;
        let f = file(dir);
        let encrypt = f.as_ref().is_some_and(|f| f["leaving"] != true);
        let left = if f.is_some() { others(dir, encrypt).len() + usize::from(plain_database(&dir.join("assistant.sqlite")) == encrypt) } else { 0 };
        Ok(json!({"available":AVAILABLE,"on":encrypt,"leaving":f.as_ref().is_some_and(|f| f["leaving"] == true),"left":left,"since_ms":f.map(|f| f["since_ms"].clone())}))
    }
    /// Makes a recovery code. Nothing changes until the owner types it back.
    pub(super) fn vault_code(&self) -> R<Value> {
        if !AVAILABLE { return Err("VAULT_UNAVAILABLE") }
        let code = lock::recovery_code();
        with(&PENDING, |all| all.insert(self.inner.dir.clone(), Pending { code: code.clone(), made_ms: store::now_ms() }));
        Ok(json!({"code":code}))
    }
    /// Turns encryption on, or replaces the recovery code if it is on already.
    pub(super) fn vault_on(&self, code: &str) -> R<Value> {
        let inner = &self.inner;
        let dir = &inner.dir;
        if !with(&PENDING, |all| all.get(dir).is_some_and(|p| store::now_ms() - p.made_ms < FRESH && letters(&p.code) == letters(code))) { return Err("VAULT_CODE_WRONG") }
        let had = file(dir);
        if had.as_ref().is_some_and(|f| f["leaving"] == true) { return Err("VAULT_CHANGING") }
        if had.is_none() {
            // Room for a copy of everything that is replaced, with some to spare.
            let size = |p: &Path| std::fs::metadata(p).map_or(0, |m| m.len());
            let saves = std::fs::read_dir(dir.join("saves")).into_iter().flatten().flatten().map(|e| size(&e.path())).max().unwrap_or(0);
            if keeping::free_space(dir).is_some_and(|free| free < size(&dir.join("assistant.sqlite")) * 4 + saves * 2 + (50 << 20)) { return Err("VAULT_NO_ROOM") }
            if !inner.active.lock().unwrap_or_else(|e| e.into_inner()).is_empty() { return Err("TASKS_RUNNING") }
            upkeep::write_backup(inner, "before-encryption")?;
        }
        let key = match &had { Some(_) => key(dir)?.ok_or(FAILED)?.key, None => lock::random() };
        let f = json!({"version":1,"account":STANDARD.encode(guard::protect(dir, &key).ok_or("VAULT_UNAVAILABLE")?),"code":by_code(&key, code)?,"since_ms":had.as_ref().map_or(json!(store::now_ms()), |f| f["since_ms"].clone()),"leaving":false});
        // Both ways in are tried before anything depends on them.
        if from_account(dir, &f) != Some(key) || from_code(&f, code) != Some(key) { return Err(FAILED) }
        save(dir, &f)?;
        with(&OPEN, |all| all.insert(dir.clone(), Open { key, leaving: false }));
        with(&PENDING, |all| all.remove(dir));
        { let db = inner.db()?; super::ledger::add(inner, &db, "control", if had.is_some() { "New recovery code for the encrypted data" } else { "Encryption turned on" }, "")?; }
        if had.is_none() { self.vault_go_on()? }
        self.vault_state()
    }
    pub(super) fn vault_off(&self) -> R<Value> {
        let dir = &self.inner.dir;
        let mut f = file(dir).ok_or("NOT_FOUND")?;
        if !self.inner.active.lock().unwrap_or_else(|e| e.into_inner()).is_empty() { return Err("TASKS_RUNNING") }
        let o = key(dir)?.ok_or(FAILED)?;
        f["leaving"] = true.into();
        save(dir, &f)?;
        with(&OPEN, |all| all.insert(dir.clone(), Open { leaving: true, ..o }));
        { let db = self.inner.db()?; super::ledger::add(&self.inner, &db, "control", "Encryption turned off", "")?; }
        self.vault_go_on()?;
        self.vault_state()
    }
    /// Changes every file that is not yet of the kind in force. Runs when the
    /// owner decides and, after an interruption, at the next start.
    pub(super) fn vault_go_on(&self) -> R<()> {
        let inner = &self.inner;
        let dir = &inner.dir;
        let Some(o) = key(dir)? else { return Ok(()) };
        // Held throughout, so no task can start on data that is being changed.
        let active = inner.active.lock().unwrap_or_else(|e| e.into_inner());
        if !active.is_empty() { return Err("TASKS_RUNNING") }
        let live = dir.join("assistant.sqlite");
        let mut held = inner.store.lock().unwrap_or_else(|e| e.into_inner());
        if held.is_ok() && plain_database(&live) != o.leaving {
            let db = std::mem::replace(&mut *held, Err("ASSISTANT_STORE_FAILED")).map_err(|_| FAILED)?;
            let folded = db.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);").is_ok();
            drop(db);
            let changed = if folded { fit(dir, &live) } else { Err(FAILED) };
            *held = store::open(&live);
            changed?;
        }
        drop(held);
        // Unfinished copies from an interrupted run, and numbers that can be made again.
        for e in std::fs::read_dir(dir.join("saves")).into_iter().flatten().flatten() { if e.file_name().to_string_lossy().ends_with(".partial") { let _ = std::fs::remove_file(e.path()); } }
        let index = dir.join("meaning.sqlite");
        if index.exists() && plain_database(&index) != o.leaving {
            for e in ["", "-wal", "-shm"] { let _ = std::fs::remove_file(beside(&index, e)); }
            if let Ok(db) = inner.db() { let _ = db.execute("DELETE FROM settings WHERE key=?1", [super::meaning::MODEL]); }
        }
        let mut failed = 0;
        for (path, database) in others(dir, !o.leaving) {
            // An old copy that no longer opens is still encrypted, as a plain file.
            if !(database && fit(dir, &path).is_ok()) && (database && o.leaving || change_file(&path).is_err()) { failed += 1 }
        }
        if failed > 0 || (index.exists() && plain_database(&index) != o.leaving) { return Err("VAULT_UNFINISHED") }
        if o.leaving && plain_database(&live) {
            // The copy goes first: it counts as a lost original otherwise.
            for at in [dir.join("saves").join(NAME), dir.join(NAME)] { if at.exists() { std::fs::remove_file(at).map_err(|_| "VAULT_UNFINISHED")? } }
            with(&OPEN, |all| all.remove(dir));
        }
        Ok(())
    }
    /// At the start: puts back a lost copy of the wrapped key and continues what was interrupted.
    pub(super) fn vault_at_start(&self) {
        let dir = &self.inner.dir;
        let Some(f) = file(dir) else { return };
        if [dir.join(NAME), dir.join("saves").join(NAME)].iter().any(|p| read_file(p).as_ref() != Some(&f)) { let _ = save(dir, &f); }
        if self.vault_state().is_ok_and(|s| s["left"].as_i64() > Some(0) || s["leaving"] == true) { let _ = self.vault_go_on(); }
    }
    /// The way in when Windows no longer knows this account.
    pub(super) fn vault_open(&self, code: &str) -> R<Value> {
        let dir = &self.inner.dir;
        let mut held = self.inner.store.lock().unwrap_or_else(|e| e.into_inner());
        if held.as_ref().err() != Some(&"VAULT_LOCKED") { return Err("RESCUE_NOT_NEEDED") }
        let mut f = file(dir).ok_or("NOT_FOUND")?;
        let key = from_code(&f, code).ok_or("VAULT_CODE_WRONG")?;
        // From now on this account opens it as usual.
        f["account"] = STANDARD.encode(guard::protect(dir, &key).ok_or("VAULT_UNAVAILABLE")?).into();
        if from_account(dir, &f) != Some(key) { return Err(FAILED) }
        save(dir, &f)?;
        with(&OPEN, |all| all.insert(dir.clone(), Open { key, leaving: f["leaving"] == true }));
        let again = store::open(&dir.join("assistant.sqlite"));
        if let Ok(db) = &again { self.lock_for(db); let _ = super::ledger::add(&self.inner, db, "control", "Data opened with the recovery code", ""); }
        let failed = again.as_ref().err().copied();
        *held = again;
        failed.map_or(Ok(Value::Null), Err)
    }
    /// Without account and code only a new start is left. Everything encrypted
    /// is moved aside as a whole, in case the code turns up later.
    pub(super) fn vault_leave(&self) -> R<Value> {
        let dir = &self.inner.dir;
        let mut held = self.inner.store.lock().unwrap_or_else(|e| e.into_inner());
        if held.as_ref().err() != Some(&"VAULT_LOCKED") { return Err("RESCUE_NOT_NEEDED") }
        let aside = dir.join(format!("locked-{}", store::now_ms()));
        std::fs::create_dir(&aside).map_err(|_| "RESCUE_FAILED")?;
        let mut moved: Vec<(PathBuf, PathBuf)> = Vec::new();
        for e in std::fs::read_dir(dir).map_err(|_| "RESCUE_FAILED")?.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if !(name.starts_with("assistant.") || name.starts_with("meaning.sqlite") || name.starts_with("audit") || name == NAME || name == "saves" || upkeep::STORES.contains(&name.as_str())) { continue }
            if std::fs::rename(e.path(), aside.join(&name)).is_err() {
                for (from, to) in moved.iter().rev() { let _ = std::fs::rename(to, from); }
                let _ = std::fs::remove_dir(&aside);
                return Err("RESCUE_FAILED");
            }
            moved.push((e.path(), aside.join(&name)));
        }
        with(&OPEN, |all| all.remove(dir));
        *held = store::open(&dir.join("assistant.sqlite"));
        match held.as_ref() { Ok(db) => { self.lock_for(db); let _ = store::notify(db, "warning", "Encrypted data was set aside", &aside.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), None); Ok(json!({"whole":false})) } Err(code) => Err(code) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::services::Bench;

    fn ask(a: &Assistant, v: Value) -> R<Value> { a.request(serde_json::from_value(v).unwrap()) }
    fn everything(dir: &Path) -> Vec<PathBuf> {
        let mut all = Vec::new();
        let mut look = vec![dir.to_owned()];
        while let Some(d) = look.pop() { for e in std::fs::read_dir(d).unwrap().flatten() { if e.path().is_dir() { look.push(e.path()) } else { all.push(e.path()) } } }
        all
    }
    fn readable(dir: &Path, word: &str) -> Vec<String> { everything(dir).into_iter().filter(|p| std::fs::read(p).unwrap().windows(word.len()).any(|w| w == word.as_bytes())).map(|p| p.display().to_string()).collect() }
    fn turn_on(a: &Assistant) -> String { let code = ask(a, json!({"op":"vault_code"})).unwrap()["code"].as_str().unwrap().to_owned(); let s = ask(a, json!({"op":"vault_on","code":code.to_lowercase().replace('-', " ")})).unwrap(); assert_eq!((s["on"].clone(), s["left"].clone()), (json!(true), json!(0)), "{s}"); code }
    /// Chats, an attachment, a saved file, a backup, an old copy and a damaged one, all with one word.
    const WORD: &str = "marmalade-secret";
    fn furnish(b: &Bench) -> String {
        use base64::Engine as _;
        let upload = b.call(json!({"op":"upload","name":"note.txt","data":STANDARD.encode(format!("{WORD} in a file"))})).unwrap();
        b.call(json!({"op":"save_memory","id":null,"kind":"fact","content":format!("{WORD} is remembered"),"project_id":null})).unwrap();
        b.call(json!({"op":"create_backup"})).unwrap();
        let data = b.dir.join("data");
        std::fs::copy(data.join("saves").join(b.call(json!({"op":"backups"})).unwrap()[0]["name"].as_str().unwrap()), data.join("assistant.v1.sqlite")).unwrap();
        std::fs::write(data.join("assistant.damaged-1.sqlite"), format!("broken {WORD}")).unwrap();
        upload["id"].as_str().unwrap().into()
    }

    #[test]
    fn encryption_leaves_nothing_readable_and_goes_back_without_loss() {
        let b = Bench::new();
        let (data, file) = (b.dir.join("data"), furnish(&b));
        assert_eq!(ask(&b.a, json!({"op":"vault_state"})).unwrap()["on"], false);
        assert!(readable(&data, WORD).len() >= 5, "{:?}", readable(&data, WORD));
        let before = content(&b.a.inner.db().unwrap()).unwrap();
        ask(&b.a, json!({"op":"vault_code"})).unwrap();
        assert_eq!(ask(&b.a, json!({"op":"vault_on","code":"AAAA-AAAA-AAAA-AAAA-AAAA-AAAA"})), Err("VAULT_CODE_WRONG"));
        assert!(!data.join(NAME).exists());
        let code = turn_on(&b.a);
        assert_eq!(readable(&data, WORD), Vec::<String>::new());
        assert_eq!(readable(&data, &code), Vec::<String>::new());
        assert!(!everything(&data).iter().any(|p| plain_database(p)));
        // The same data, still usable, and new data is encrypted as well.
        let kept = |before: &[(String, i64, [u8; 32])], now: &[(String, i64, [u8; 32])]| before.iter().filter(|(n, ..)| !["audit", "notifications", "sqlite_sequence"].contains(&n.as_str())).all(|t| now.contains(t));
        assert!(kept(&before, &content(&b.a.inner.db().unwrap()).unwrap()));
        assert_eq!(b.call(json!({"op":"attachment","id":file})).unwrap()["text"], format!("{WORD} in a file"));
        b.call(json!({"op":"upload","name":"b.txt","data":STANDARD.encode(format!("{WORD} again"))})).unwrap();
        let name = b.call(json!({"op":"create_backup"})).unwrap()["name"].clone();
        assert_eq!(readable(&data, WORD), Vec::<String>::new());
        b.call(json!({"op":"restore_backup","place":"dakzo","name":name})).unwrap();
        assert_eq!(b.call(json!({"op":"attachment","id":file})).unwrap()["text"], format!("{WORD} in a file"));
        assert_eq!(readable(&data, WORD), Vec::<String>::new());
        assert_eq!(b.call(json!({"op":"export_backup","name":name})), Err("BACKUP_NEEDS_PASSWORD"));
        assert_eq!(b.call(json!({"op":"work","request":{"do":"audit","kind":""}})).unwrap()["state"]["ok"], true);
        // A copy for elsewhere is an ordinary backup again before its password seals it.
        let (saved, bare) = (data.join("saves").join(name.as_str().unwrap()), b.dir.join("bare.dakzo"));
        portable(&saved, &bare).unwrap();
        assert!(!plain_database(&saved) && plain_database(&bare) && content(&connect(&bare).unwrap()).unwrap() == content(&connect(&saved).unwrap()).unwrap());
        let before = content(&b.a.inner.db().unwrap()).unwrap();
        let s = ask(&b.a, json!({"op":"vault_off"})).unwrap();
        assert_eq!((s["on"].clone(), s["leaving"].clone(), s["left"].clone()), (json!(false), json!(false), json!(0)));
        assert!(!data.join(NAME).exists() && !data.join("saves").join(NAME).exists());
        assert!(everything(&data).iter().all(|p| !starts(p, MAGIC) && (!p.extension().is_some_and(|e| e == "dakzo" || e == "sqlite") || plain_database(p) || p.to_string_lossy().contains("damaged"))));
        assert_eq!(std::fs::read_to_string(data.join("assistant.damaged-1.sqlite")).unwrap(), format!("broken {WORD}"));
        assert!(kept(&before, &content(&b.a.inner.db().unwrap()).unwrap()));
        assert_eq!(b.call(json!({"op":"attachment","id":file})).unwrap()["text"], format!("{WORD} in a file"));
    }
    #[test]
    fn a_new_account_needs_the_code_and_a_lost_code_only_a_new_start() {
        let b = Bench::new();
        let (data, file) = (b.dir.join("data"), furnish(&b));
        let first = turn_on(&b.a);
        let code = turn_on(&b.a);
        assert_ne!(first, code);
        // Another account: what the system wrapped can no longer be unwrapped.
        let away = |a: &Assistant| { *a.inner.store.lock().unwrap() = Err("ASSISTANT_STORE_FAILED"); with(&OPEN, |all| all.remove(&data)); let mut f = file_of(&data); f["account"] = STANDARD.encode("of another account").into(); save(&data, &f).unwrap(); };
        away(&b.a);
        // The wrapped key was lost too; its copy steps in.
        std::fs::remove_file(data.join(NAME)).unwrap();
        assert_eq!(ask(&b.a, json!({"op":"rescue_state"})).unwrap()["code"], "VAULT_LOCKED");
        assert_eq!(ask(&b.a, json!({"op":"bootstrap"})), Err("VAULT_LOCKED"));
        assert_eq!(ask(&b.a, json!({"op":"rescue","how":"empty"})), Err("RESCUE_NOT_NEEDED"));
        assert_eq!(ask(&b.a, json!({"op":"vault_open","code":first})), Err("VAULT_CODE_WRONG"), "a replaced code no longer works");
        ask(&b.a, json!({"op":"vault_open","code":code})).unwrap();
        assert_eq!(b.call(json!({"op":"attachment","id":file})).unwrap()["text"], format!("{WORD} in a file"));
        // Opens by itself from now on.
        *b.a.inner.store.lock().unwrap() = Err("ASSISTANT_STORE_FAILED"); with(&OPEN, |all| all.remove(&data));
        assert!(ask(&b.a, json!({"op":"rescue_state"})).unwrap()["code"].is_null());
        assert!(data.join(NAME).exists());
        // Neither account nor code: a new start that deletes nothing.
        away(&b.a);
        ask(&b.a, json!({"op":"rescue_state"})).unwrap();
        ask(&b.a, json!({"op":"vault_leave"})).unwrap();
        assert_eq!(ask(&b.a, json!({"op":"memories"})).unwrap(), json!([]));
        assert_eq!(ask(&b.a, json!({"op":"vault_state"})).unwrap()["on"], false);
        let aside = std::fs::read_dir(&data).unwrap().flatten().find(|e| e.file_name().to_string_lossy().starts_with("locked-")).unwrap().path();
        assert!(from_code(&read_file(&aside.join(NAME)).unwrap(), &code).is_some() && aside.join("assistant.sqlite").exists() && aside.join("attachments").join(&file).exists());
    }
    #[test]
    fn an_interrupted_change_is_readable_and_continues() {
        let b = Bench::new();
        let (data, file) = (b.dir.join("data"), furnish(&b));
        // As if the computer had stopped right after the key was saved.
        let key = lock::random();
        let f = json!({"version":1,"account":STANDARD.encode(guard::protect(&data, &key).unwrap()),"code":by_code(&key, "ABCDEFGHJKLMNPQRSTUVWXYZ").unwrap(),"since_ms":1,"leaving":false});
        save(&data, &f).unwrap();
        change_file(&data.join("attachments").join(&file)).unwrap();
        assert!(ask(&b.a, json!({"op":"vault_state"})).unwrap()["left"].as_i64().unwrap() > 2);
        assert_eq!(b.call(json!({"op":"attachment","id":file})).unwrap()["text"], format!("{WORD} in a file"));
        assert_eq!(ask(&b.a, json!({"op":"memories"})).unwrap().as_array().unwrap().len(), 1);
        std::fs::write(data.join("saves/half.partial"), WORD).unwrap();
        b.a.vault_at_start();
        assert_eq!(ask(&b.a, json!({"op":"vault_state"})).unwrap()["left"], 0);
        assert_eq!(readable(&data, WORD), Vec::<String>::new());
        // The same on the way back.
        let mut f = file_of(&data); f["leaving"] = true.into(); save(&data, &f).unwrap(); with(&OPEN, |all| all.remove(&data));
        b.a.vault_at_start();
        assert!(!data.join(NAME).exists() && plain_database(&data.join("assistant.sqlite")));
        assert_eq!(ask(&b.a, json!({"op":"memories"})).unwrap().as_array().unwrap().len(), 1);
    }
    fn file_of(dir: &Path) -> Value { file(dir).unwrap() }
    #[test]
    fn a_damaged_encrypted_file_is_rescued_like_any_other() {
        let b = Bench::new();
        let data = b.dir.join("data");
        {
            let db = b.a.inner.db().unwrap();
            for i in 0..200i64 { let (c, m) = (store::new_conversation(&db, None, "ask", "").unwrap(), store::id()); store::exec(&db, "INSERT INTO messages(id,conversation_id,role,content,status,created_ms) VALUES(?1,?2,'user',?3,'done',?4)", &[&m, &c, &format!("{i} {}", "word ".repeat(300)), &i]).unwrap(); }
        }
        turn_on(&b.a);
        let page: i64 = { let db = b.a.inner.db().unwrap(); db.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);").unwrap(); let root: i64 = db.query_row("SELECT rootpage FROM sqlite_schema WHERE name='messages_conversation'", [], |r| r.get(0)).unwrap(); root };
        *b.a.inner.store.lock().unwrap() = Err("ASSISTANT_STORE_FAILED");
        let live = data.join("assistant.sqlite");
        let mut bytes = std::fs::read(&live).unwrap();
        let from = (page as usize - 1) * 4096;
        bytes[from..from + 4096].fill(0xAA);
        std::fs::write(&live, bytes).unwrap();
        assert_eq!(ask(&b.a, json!({"op":"rescue_state"})).unwrap()["code"], "ASSISTANT_STORE_DAMAGED");
        ask(&b.a, json!({"op":"rescue","how":"repair"})).unwrap();
        assert_eq!(b.a.inner.db().unwrap().query_row("SELECT count(*) FROM messages", [], |r| r.get::<_, i64>(0)), Ok(200));
        assert!(!plain_database(&live) && readable(&data, "word word").is_empty());
    }
}
