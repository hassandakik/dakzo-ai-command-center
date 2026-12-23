//! A second place for backups: a folder the owner chose, on another disk or
//! one that a cloud program copies. After every backup DAKZO puts a copy
//! there that only the owner's password opens. The password is kept for this
//! Windows account only, so that it works by itself; a new computer asks for it.
use super::{files, sealed, store::{self, R}, vault::guard, Assistant, Inner};
use serde_json::{json, Value};
use std::{path::{Path, PathBuf}, sync::Mutex};

const FILE: &str = "outside.bin";
/// DAKZO writes and removes only inside its own folder there. That folder also
/// tells the chosen disk from another one with the same letter.
const FOLDER: &str = "DAKZO backups";
const KEEP: usize = 7;
const AGAIN: i64 = 15 * 60_000;
const SILENT: i64 = 3 * 86_400_000;
/// One copy at a time.
static BUSY: Mutex<()> = Mutex::new(());

/// What was chosen, or nothing. `Err` if another account chose it.
fn load(dir: &Path) -> R<Option<Value>> {
    let Ok(bytes) = std::fs::read(dir.join(FILE)) else { return Ok(None) };
    guard::unprotect(dir, &bytes).and_then(|b| serde_json::from_slice(&b).ok()).filter(Value::is_object).map(Some).ok_or("OUTSIDE_OTHER_ACCOUNT")
}
fn save(dir: &Path, v: &Value) -> R<()> {
    let bytes = guard::protect(dir, v.to_string().as_bytes()).ok_or("VAULT_UNAVAILABLE")?;
    let next = dir.join(format!("{FILE}.new"));
    std::fs::write(&next, bytes).and_then(|_| std::fs::rename(&next, dir.join(FILE))).map_err(|_| "FILE_WRITE_FAILED")
}
pub(super) fn folder(inner: &Inner) -> Option<PathBuf> { load(&inner.dir).ok().flatten().and_then(|v| v["dir"].as_str().map(|d| Path::new(d).join(FOLDER))) }

impl Assistant {
    fn newest_backup(&self) -> R<Option<String>> { Ok(self.backups_here()?.iter().find(|b| b["sealed"] == false).and_then(|b| b["name"].as_str().map(str::to_owned))) }
    /// Writes one sealed copy, reads it back, and lets the oldest of its own go.
    fn put_outside(&self, state: &mut Value, name: &str) -> R<()> {
        let folder = Path::new(state["dir"].as_str().unwrap_or("")).join(FOLDER);
        if !folder.is_dir() { return Err("OUTSIDE_NOT_THERE") }
        let made = self.sealed_copy(name, state["password"].as_str().unwrap_or(""))?;
        let to = name.replace(".dakzo", "-protected.dakzo");
        let partial = folder.join(format!("{to}.partial"));
        let done = (|| {
            std::fs::copy(&made, &partial).map_err(|_| "OUTSIDE_FAILED")?;
            std::fs::File::options().write(true).open(&partial).and_then(|f| f.sync_all()).map_err(|_| "OUTSIDE_FAILED")?;
            if files::sha_file(&partial).ok_or("OUTSIDE_FAILED")? != files::sha_file(&made).ok_or("BACKUP_FAILED")? { return Err("OUTSIDE_FAILED") }
            std::fs::rename(&partial, folder.join(&to)).map_err(|_| "OUTSIDE_FAILED")
        })();
        let _ = std::fs::remove_file(&made);
        if done.is_err() { let _ = std::fs::remove_file(&partial); return done }
        let mut mine: Vec<String> = state["mine"].as_array().into_iter().flatten().filter_map(|n| n.as_str().map(str::to_owned)).filter(|n| *n != to).collect();
        mine.push(to);
        while mine.len() > KEEP { let _ = std::fs::remove_file(folder.join(mine.remove(0))); }
        state["mine"] = json!(mine);
        (state["last"], state["error"], state["since"]) = (json!({"name":name,"ms":store::now_ms()}), Value::Null, Value::Null);
        Ok(())
    }
    pub(super) fn outside_state(&self) -> R<Value> {
        Ok(match load(&self.inner.dir) {
            Ok(None) => json!({"on":false,"error":null}),
            Err(code) => json!({"on":false,"error":code}),
            Ok(Some(v)) => json!({"on":true,"dir":v["dir"],"folder":super::plain(&Path::new(v["dir"].as_str().unwrap_or("")).join(FOLDER)),"last_ms":v["last"]["ms"],"error":v["error"]}),
        })
    }
    /// Kept only after the first copy lies there and was read back.
    pub(super) fn outside_on(&self, dir: &str, password: &str) -> R<Value> {
        let _one = BUSY.lock().unwrap_or_else(|e| e.into_inner());
        if password.chars().count() < sealed::SHORTEST || password.len() > 256 { return Err("BACKUP_PASSWORD_SHORT") }
        let root = std::fs::canonicalize(dir).ok().filter(|d| Path::new(dir).is_absolute() && d.is_dir()).ok_or("FOLDER_UNAVAILABLE")?;
        let own = std::fs::canonicalize(&self.inner.dir).map_err(|_| "FOLDER_UNAVAILABLE")?;
        if root.starts_with(&own) { return Err("OUTSIDE_SAME_PLACE") }
        std::fs::create_dir_all(root.join(FOLDER)).map_err(|_| "OUTSIDE_FAILED")?;
        let name = match self.newest_backup()? { Some(n) => n, None => self.backup("manual")?["name"].as_str().unwrap_or("").to_owned() };
        let mut state = json!({"dir":super::plain(&root),"password":password,"mine":[]});
        self.put_outside(&mut state, &name)?;
        save(&self.inner.dir, &state)?;
        self.outside_state()
    }
    /// Copies that lie there already stay.
    pub(super) fn outside_off(&self) -> R<Value> {
        let _one = BUSY.lock().unwrap_or_else(|e| e.into_inner());
        match std::fs::remove_file(self.inner.dir.join(FILE)) { Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err("FILE_WRITE_FAILED"), _ => self.outside_state() }
    }
    /// Copies the newest backup if it is not there yet. `asked` does not wait after a failure.
    pub(super) fn outside_copy(&self, now: i64, asked: bool) -> R<bool> {
        let one = if asked { Some(BUSY.lock().unwrap_or_else(|e| e.into_inner())) } else { BUSY.try_lock().ok() };
        let Some(_one) = one else { return Ok(false) };
        let Ok(Some(mut state)) = load(&self.inner.dir) else { return Ok(false) };
        if !asked && state["tried"].as_i64().is_some_and(|t| (0..AGAIN).contains(&(now - t))) && !state["error"].is_null() { return Ok(false) }
        let Some(name) = self.newest_backup()? else { return Ok(false) };
        // After a failure the disk itself is asked, so that a warning goes once it is back.
        if state["last"]["name"] == name.as_str() && (!asked && state["error"].is_null() || self.outside_has(&state, &name)) {
            if !state["error"].is_null() { (state["error"], state["since"]) = (Value::Null, Value::Null); save(&self.inner.dir, &state)?; }
            return Ok(false)
        }
        state["tried"] = now.into();
        let done = self.put_outside(&mut state, &name);
        if let Err(code) = done {
            state["error"] = code.into();
            let since = state["since"].as_i64().unwrap_or(now);
            state["since"] = since.into();
            // A disk that is away now and then is normal; one that stays away is not.
            if now - since >= SILENT {
                store::notify(&*self.inner.db()?, "error", "The second place for backups could not be reached for days", code, None)?;
                state["since"] = now.into();
            }
        }
        save(&self.inner.dir, &state)?;
        done.map(|_| true)
    }
    fn outside_has(&self, state: &Value, name: &str) -> bool { Path::new(state["dir"].as_str().unwrap_or("")).join(FOLDER).join(name.replace(".dakzo", "-protected.dakzo")).is_file() }
    /// Beside the scheduler, because a slow disk must not hold up other work.
    pub(super) fn outside_later(&self, now: i64) {
        if !self.inner.dir.join(FILE).exists() { return }
        let me = Assistant { inner: self.inner.clone() };
        let _ = std::thread::Builder::new().name("dakzo-outside".into()).spawn(move || { let _ = me.outside_copy(now, false); });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::services::Bench;
    #[test]
    fn a_second_place_gets_sealed_copies_waits_for_its_disk_and_restores() {
        let b = Bench::new();
        let disk = b.dir.join("disk");
        std::fs::create_dir(&disk).unwrap();
        let on = |dir: &Path, p: &str| b.call(json!({"op":"outside_on","dir":dir,"password":p}));
        let state = || b.call(json!({"op":"outside_state"})).unwrap();
        assert_eq!(on(&disk, "short"), Err("BACKUP_PASSWORD_SHORT"));
        assert_eq!(on(&b.dir.join("nowhere"), "correct horse"), Err("FOLDER_UNAVAILABLE"));
        assert_eq!(on(&b.dir.join("data"), "correct horse"), Err("OUTSIDE_SAME_PLACE"));
        assert_eq!(state()["on"], false);
        b.sql("INSERT INTO conversations(id,title,created_ms,updated_ms) VALUES('c','Kept outside',1,1)");
        on(&disk, "correct horse").unwrap();
        let there = |of: &Path| -> Vec<String> { let mut n: Vec<String> = std::fs::read_dir(of.join(FOLDER)).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect(); n.sort(); n };
        let first = there(&disk);
        assert!(first.len() == 1 && sealed::is(&disk.join(FOLDER).join(&first[0])));
        let kept = std::fs::read(b.dir.join("data").join(FILE)).unwrap();
        assert!(!String::from_utf8_lossy(&kept).contains("correct horse"));
        assert!(!b.a.outside_copy(store::now_ms(), false).unwrap(), "nothing new");
        // A file somebody else put there is never touched.
        std::fs::write(disk.join(FOLDER).join("dakzo-other-protected.dakzo"), "x").unwrap();
        for _ in 0..KEEP { b.a.backup("manual").unwrap(); assert!(b.a.outside_copy(store::now_ms(), false).unwrap()); }
        assert!(there(&disk).len() == KEEP + 1 && !there(&disk).contains(&first[0]) && there(&disk).contains(&"dakzo-other-protected.dakzo".to_owned()));
        // Unplugged: said in the settings, tried again later, reported only when it lasts.
        let away = b.dir.join("away");
        std::fs::rename(&disk, &away).unwrap();
        std::fs::create_dir(&disk).unwrap();
        b.a.backup("manual").unwrap();
        let (now, notes) = (store::now_ms(), || store::rows(&b.a.inner.db().unwrap(), "SELECT 1 FROM notifications WHERE title LIKE 'The second place%'", &[]).unwrap().len());
        assert_eq!(b.a.outside_copy(now, false), Err("OUTSIDE_NOT_THERE"));
        assert_eq!((state()["error"].clone(), std::fs::read_dir(&disk).unwrap().count()), (json!("OUTSIDE_NOT_THERE"), 0), "another disk stays untouched");
        assert_eq!((b.a.outside_copy(now + 60_000, false), notes()), (Ok(false), 0));
        assert_eq!((b.a.outside_copy(now + SILENT, false), notes()), (Err("OUTSIDE_NOT_THERE"), 1));
        assert_eq!((b.a.outside_copy(now + SILENT + AGAIN, false), notes()), (Err("OUTSIDE_NOT_THERE"), 1));
        std::fs::remove_dir(&disk).unwrap();
        std::fs::rename(&away, &disk).unwrap();
        assert!(b.a.outside_copy(now + 2 * SILENT, false).unwrap() && state()["error"].is_null());
        // The newest copy is on the disk already: once it is back, by hand or by itself, the warning goes.
        for asked in [true, false] {
            std::fs::rename(&disk, &away).unwrap();
            assert_eq!((b.a.outside_copy(now + 2 * SILENT, true), state()["error"].clone()), (Err("OUTSIDE_NOT_THERE"), json!("OUTSIDE_NOT_THERE")));
            std::fs::rename(&away, &disk).unwrap();
            assert_eq!((b.a.outside_copy(now + 2 * SILENT + AGAIN, asked), state()["error"].clone()), (Ok(false), Value::Null));
        }
        // It comes back from there with the password.
        b.call(json!({"op":"delete_conversation","id":"c"})).unwrap();
        let name = b.call(json!({"op":"backups"})).unwrap().as_array().unwrap().iter().find(|x| x["place"] == "outside" && x["name"] != "dakzo-other-protected.dakzo").unwrap()["name"].clone();
        let restore = |p: &str| b.call(json!({"op":"restore_backup","place":"outside","name":name,"password":p}));
        assert_eq!(restore("wrong password").err(), Some("BACKUP_PASSWORD_WRONG"));
        restore("correct horse").unwrap();
        assert_eq!(b.call(json!({"op":"conversations","query":""})).unwrap()[0]["title"], "Kept outside");
        // Under another account the password is gone, and nothing pretends to work.
        std::fs::write(b.dir.join("data").join(FILE), "other").unwrap();
        assert_eq!((state()["on"].clone(), state()["error"].clone(), b.a.outside_copy(now, true)), (json!(false), json!("OUTSIDE_OTHER_ACCOUNT"), Ok(false)));
        assert!(b.call(json!({"op":"outside_off"})).unwrap()["error"].is_null() && there(&disk).len() == KEEP + 1);
        assert!(!std::fs::read_dir(b.dir.join("data/saves")).unwrap().flatten().any(|e| e.file_name().to_string_lossy().ends_with(".partial")));
    }
}
