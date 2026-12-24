//! Keys of connected resources. Every resource has two: one that only reads and
//! one that can change things. The second is handed out only against a permit,
//! which exists only while an allowed change is being carried out. Keys are kept
//! in their own file: never in the database, a backup, a report, a chat or the
//! window. On Windows the file can be read by this user account only; elsewhere
//! it is a plain file.
use super::{vault::guard, hosting::{Key, Target}, practice, services::Permit, store::{self, R}};
use rusqlite::Connection;
use serde_json::{json, Value};
use std::{io::Write, path::{Path, PathBuf}};

pub(super) struct Keys(PathBuf);
const MAGIC: &[u8] = b"DAKZO-WIN-1";
impl Keys {
    pub(super) fn at(dir: &Path) -> Self { Self(dir.join("service-keys.json")) }
    pub(super) fn all(&self) -> Value {
        let parse = |b: &[u8]| serde_json::from_slice(b).ok().filter(Value::is_object);
        let Ok(bytes) = std::fs::read(&self.0) else { return json!({}) };
        // Under another account the keys are gone and are asked for again.
        if let Some(sealed) = bytes.strip_prefix(MAGIC) { return self.0.parent().and_then(|d| guard::unprotect(d, sealed)).and_then(|b| parse(&b)).unwrap_or_else(|| json!({})) }
        let all = parse(&bytes).unwrap_or_else(|| json!({}));
        // Written by an earlier version.
        if cfg!(windows) { let _ = self.save(&all); }
        all
    }
    fn save(&self, all: &Value) -> R<()> {
        let mut bytes = all.to_string().into_bytes();
        if cfg!(windows) { bytes = [MAGIC, &self.0.parent().and_then(|d| guard::protect(d, &bytes)).ok_or("HOSTING_KEY_NOT_SAVED")?].concat() }
        let next = self.0.with_extension("new");
        let _ = std::fs::remove_file(&next);
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)] { use std::os::unix::fs::OpenOptionsExt; options.mode(0o600); }
        options.open(&next).and_then(|mut f| { f.write_all(&bytes)?; f.sync_all() }).and_then(|_| std::fs::rename(&next, &self.0)).map_err(|_| "HOSTING_KEY_NOT_SAVED")
    }
    fn key(&self, t: &Target, right: &str) -> R<Key> {
        let all = self.all();
        let token = all[&t.id][right].as_str().ok_or("HOSTING_KEY_MISSING")?;
        Ok(Key { resource: t.resource.clone(), write: right == "write", token: token.into() })
    }
    pub(super) fn read(&self, t: &Target) -> R<Key> { self.key(t, "read") }
    pub(super) fn write(&self, t: &Target, permit: &Permit) -> R<Key> { if permit.covers(&t.id) { self.key(t, "write") } else { Err("HOSTING_KEY_REFUSED") } }
    /// One key of a real service, which the owner made there.
    pub(super) fn secret(&self, name: &str, user: Option<&str>) -> Option<String> { let one = &self.all()[name]; if user.is_some() && one["user"].as_str() != user { return None } one["key"].as_str().map(str::to_owned) }
    pub(super) fn set_secret(&self, name: &str, user: Option<&str>, key: &str) -> R<()> { let mut all = self.all(); all[name] = json!({"user":user,"key":key}); self.save(&all) }
    /// Asks the provider for a new pair; the earlier pair stops working.
    pub(super) fn renew(&self, db: &Connection, t: &Target) -> R<()> {
        let (read, write) = (store::id(), store::id());
        let mut all = self.all();
        all[&t.id] = json!({"read":read,"write":write});
        self.save(&all)?;
        practice::issue(db, &t.provider, &t.resource, &read, &write)
    }
    pub(super) fn forget(&self, id: &str) -> R<()> {
        let mut all = self.all();
        if all.as_object_mut().and_then(|a| a.remove(id)).is_some() { self.save(&all)? }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::{hosting::{self, adapter, run, Call, Operation, Transport}, services::Bench};
    #[test]
    fn looking_uses_a_key_that_cannot_change_anything_and_each_place_has_its_own() {
        let b = Bench::new();
        let (staging, live) = (b.target("tea-a/srv-s", "staging"), b.target("tea-a/srv-p", "production"));
        let keys = Keys::at(&b.dir.join("data"));
        let db = b.a.inner.db().unwrap();
        let (staging, live) = (hosting::target(&db, &staging).unwrap(), hosting::target(&db, &live).unwrap());
        let service = practice::Providers(&db);
        let render = adapter("render").unwrap();
        let reading = keys.read(&live).unwrap();
        assert_eq!(run(render, &service, &live, &reading, &Operation::Status).unwrap()["facts"]["environment"], "production");
        for op in [Operation::Restart, Operation::Deploy { revision: "v1".into() }] { assert_eq!(run(render, &service, &live, &reading, &op), Err("HOSTING_KEY_REFUSED")) }
        // Even a key that claims more is judged by what the provider issued.
        let lie = Key { write: true, ..reading.clone() };
        assert_eq!(run(render, &service, &live, &lie, &Operation::Restart), Err("HOSTING_KEY_REFUSED"));
        let other = Key { resource: live.resource.clone(), ..keys.read(&staging).unwrap() };
        assert_eq!(service.send("render", &Call { method: "GET", path: "/v1/services/srv-p".into(), body: Value::Null }, &other).unwrap().0, 401);
        // The changing key needs a permit for exactly this place.
        assert_eq!(keys.write(&live, &Permit::for_test(&staging.id)).err(), Some("HOSTING_KEY_REFUSED"));
        let writing = keys.write(&live, &Permit::for_test(&live.id)).unwrap();
        assert!(run(render, &service, &live, &writing, &Operation::Restart).is_ok());
        // Renewed: the old pair is dead.
        keys.renew(&db, &live).unwrap();
        assert_eq!(run(render, &service, &live, &reading, &Operation::Status), Err("HOSTING_KEY_REFUSED"));
    }
    #[test]
    fn keys_stay_in_their_own_file_and_out_of_backups_and_reports() {
        let b = Bench::new();
        let id = b.target("tea-a/srv-p", "production");
        let file = b.dir.join("data/service-keys.json");
        let all = Keys(file.clone()).all();
        // An earlier plain file is taken over, on Windows protected.
        std::fs::write(&file, all.to_string()).unwrap();
        assert_eq!(Keys(file.clone()).all(), all);
        assert_eq!(std::fs::read(&file).unwrap().starts_with(MAGIC), cfg!(windows));
        assert_eq!(Keys(file.clone()).all(), all);
        let tokens = [all[&id]["read"].as_str().unwrap().to_owned(), all[&id]["write"].as_str().unwrap().to_owned()];
        #[cfg(unix)] { use std::os::unix::fs::PermissionsExt; assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600); }
        b.call(json!({"op":"create_backup"})).unwrap();
        let mut places = vec![b.dir.join("data/assistant.sqlite"), b.dir.join("data/assistant.sqlite-wal")];
        places.extend(std::fs::read_dir(b.dir.join("data/saves")).unwrap().map(|f| f.unwrap().path()));
        assert!(places.len() > 2);
        for p in places { let bytes = std::fs::read(&p).unwrap_or_default(); for t in &tokens { assert!(!bytes.windows(t.len()).any(|w| w == t.as_bytes()), "{}", p.display()) } }
        for answer in [b.ask(json!({"do":"targets","project_id":b.project})), b.ask(json!({"do":"inspect","id":id,"what":"status","release":""}))] { let text = answer.unwrap().to_string(); assert!(tokens.iter().all(|t| !text.contains(t.as_str()))) }
        // Gone keys are named as the reason and can be renewed; a disconnected place keeps none.
        std::fs::remove_file(&file).unwrap();
        assert_eq!(b.ask(json!({"do":"inspect","id":id,"what":"status","release":""})), Err("HOSTING_KEY_MISSING"));
        b.ask(json!({"do":"renew_keys","id":id})).unwrap();
        assert!(b.ask(json!({"do":"inspect","id":id,"what":"status","release":""})).is_ok());
        b.ask(json!({"do":"disconnect","id":id})).unwrap();
        assert!(Keys(file.clone()).all()[&id].is_null());
    }
}
