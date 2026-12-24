//! The owner's lock for DAKZO's window. While it is on, the backend answers
//! nothing private and changes nothing; running and scheduled work continues
//! and the emergency stop stays reachable. It protects the window only: data on
//! disk is as readable to this Windows account as before.
use super::{store::{self, R}, Assistant, Request};
use argon2::{password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString}, Argon2};
use rusqlite::{Connection, OptionalExtension};
use serde_json::{json, Value};
use std::sync::atomic::Ordering;

const FREE_TRIES: i64 = 5;
/// Native commands that stay available: status and stopping, never content.
pub(crate) const OPEN_COMMANDS: &[&str] = &["assistant", "controller_startup_status", "supervisor_status", "supervisor_stop", "development_cancel"];

struct Row { passcode: String, recovery: String, minutes: i64, failures: i64, until_ms: i64 }
fn row(db: &Connection) -> R<Option<Row>> {
    db.query_row("SELECT passcode,recovery,minutes,failures,until_ms FROM app_lock WHERE id=1", [], |r| Ok(Row { passcode: r.get(0)?, recovery: r.get(1)?, minutes: r.get(2)?, failures: r.get(3)?, until_ms: r.get(4)? })).optional().map_err(store::db_err)
}
pub(super) fn random() -> [u8; 32] {
    let mut out = [0; 32];
    out[..16].copy_from_slice(uuid::Uuid::new_v4().as_bytes());
    out[16..].copy_from_slice(uuid::Uuid::new_v4().as_bytes());
    out
}
fn hash(secret: &str) -> R<String> {
    let salt = SaltString::encode_b64(&random()).map_err(|_| "LOCK_FAILED")?;
    Ok(Argon2::default().hash_password(secret.as_bytes(), &salt).map_err(|_| "LOCK_FAILED")?.to_string())
}
fn matches(secret: &str, stored: &str) -> bool {
    PasswordHash::new(stored).is_ok_and(|h| Argon2::default().verify_password(secret.as_bytes(), &h).is_ok())
}
/// 24 letters and digits without look-alikes, read as groups of four.
pub(super) fn recovery_code() -> String {
    const LETTERS: &[u8; 32] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
    // The fixed bits of a UUID are in bytes 6 and 8, so those are skipped.
    let bytes = random();
    let letters: Vec<char> = bytes.iter().enumerate().filter(|(i, _)| ![6, 8].contains(&(i % 16))).take(24).map(|(_, b)| LETTERS[(b & 31) as usize] as char).collect();
    letters.chunks(4).map(|c| c.iter().collect::<String>()).collect::<Vec<_>>().join("-")
}
fn plain_code(text: &str) -> String { text.chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_ascii_uppercase() }

/// Checks the passcode or recovery code. Wrong tries are counted on disk, so
/// restarting DAKZO does not give more of them.
fn check(db: &Connection, secret: &str, now: i64) -> R<()> {
    let Some(row) = row(db)? else { return Ok(()) };
    // A clock moved back must not extend the wait without end.
    if now < row.until_ms && row.until_ms - now <= 3_600_000 { return Err("LOCK_WAIT") }
    if secret.len() <= 256 && (matches(secret, &row.passcode) || plain_code(secret).len() == 24 && matches(&plain_code(secret), &row.recovery)) {
        return store::exec(db, "UPDATE app_lock SET failures=0,until_ms=0", &[]).map(|_| ());
    }
    let failures = row.failures + 1;
    let wait = if failures < FREE_TRIES { 0 } else { (30_000i64 << (failures - FREE_TRIES).min(7)).min(3_600_000) };
    store::exec(db, "UPDATE app_lock SET failures=?1,until_ms=?2", &[&failures, &(if wait > 0 { now + wait } else { 0 })])?;
    Err("LOCK_WRONG")
}
/// A backup never carries the lock, and restoring one keeps the present lock.
pub(super) fn carry(from: &Connection, to: &Connection) -> R<()> {
    to.execute("DELETE FROM app_lock", []).map_err(store::db_err)?;
    if let Some(r) = row(from)? { store::exec(to, "INSERT INTO app_lock VALUES(1,?1,?2,?3,?4,?5)", &[&r.passcode, &r.recovery, &r.minutes, &r.failures, &r.until_ms])?; }
    Ok(())
}

impl Assistant {
    pub(super) fn lock_at_start(&self) { if let Ok(db) = self.inner.db() { self.lock_for(&db) } }
    pub(super) fn lock_for(&self, db: &Connection) { self.inner.locked.store(row(db).ok().flatten().is_some(), Ordering::SeqCst) }
    pub(crate) fn locked(&self) -> bool { self.inner.locked.load(Ordering::SeqCst) }
    /// Entry point for the window. Everything private needs an open lock.
    pub(crate) fn request(&self, request: Request) -> R<Value> {
        if !self.locked() { return self.call(request) }
        match request {
            Request::LockState {} | Request::Unlock { .. } | Request::Lock {} | Request::Status {} | Request::Notice { .. } => self.call(request),
            // Enough for "a task needs you", without what it is about.
            Request::Notifications {} => {
                let mut all = self.call(request)?;
                for n in all.as_array_mut().into_iter().flatten() { n["body"] = "".into(); n["conversation_id"] = Value::Null }
                Ok(all)
            }
            _ => Err("APP_LOCKED"),
        }
    }
    pub(super) fn lock_state(&self) -> R<Value> {
        let db = self.inner.db()?;
        let row = row(&db)?;
        let set = |k: &str| store::setting(&db, k).unwrap_or_default();
        Ok(json!({"enabled":row.is_some(),"locked":self.locked(),"minutes":row.as_ref().map_or(0, |r| r.minutes),"wait_ms":row.as_ref().map_or(0, |r| (r.until_ms - store::now_ms()).clamp(0, 3_600_000)),
            "language":set("language"),"theme":set("theme"),"accent":set("accent")}))
    }
    pub(super) fn lock(&self) -> R<Value> {
        if row(&*self.inner.db()?)?.is_none() { return Err("LOCK_NOT_SET") }
        self.inner.locked.store(true, Ordering::SeqCst);
        Ok(Value::Null)
    }
    pub(super) fn unlock(&self, secret: &str) -> R<Value> {
        let db = self.inner.db()?;
        check(&db, secret, store::now_ms())?;
        self.inner.locked.store(false, Ordering::SeqCst);
        Ok(Value::Null)
    }
    /// Sets, changes or (without a new passcode) removes the lock.
    pub(super) fn set_lock(&self, current: &str, passcode: Option<&str>) -> R<Value> {
        let db = self.inner.db()?;
        check(&db, current, store::now_ms())?;
        let Some(new) = passcode else { store::exec(&db, "DELETE FROM app_lock", &[])?; return Ok(Value::Null) };
        if new.chars().count() < 6 || new.len() > 256 { return Err("LOCK_TOO_SHORT") }
        let code = recovery_code();
        store::exec(&db, "INSERT INTO app_lock VALUES(1,?1,?2,15,0,0) ON CONFLICT(id) DO UPDATE SET passcode=?1,recovery=?2,failures=0,until_ms=0", &[&hash(new)?, &hash(&plain_code(&code))?])?;
        Ok(json!({"recovery":code}))
    }
    pub(super) fn lock_after(&self, minutes: i64) -> R<Value> {
        if ![0, 1, 5, 15, 30, 60].contains(&minutes) { return Err("SETTING_REJECTED") }
        store::one(&*self.inner.db()?, "UPDATE app_lock SET minutes=?1", &[&minutes])?;
        Ok(Value::Null)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wrong_tries_wait_longer_and_the_recovery_code_works_in_any_spelling() {
        let db = store::blank(store::VERSION).unwrap();
        assert_eq!(check(&db, "anything", 0), Ok(()));
        let code = recovery_code();
        assert_eq!((code.len(), plain_code(&code).len()), (29, 24));
        assert_ne!(code, recovery_code());
        db.execute("INSERT INTO app_lock VALUES(1,?1,?2,15,0,0)", [hash("correct one").unwrap(), hash(&plain_code(&code)).unwrap()]).unwrap();
        for _ in 0..5 { assert_eq!(check(&db, "wrong", 1000), Err("LOCK_WRONG")) }
        // Even the right passcode waits now, and asking does not count as a try.
        assert_eq!(check(&db, "correct one", 30_999), Err("LOCK_WAIT"));
        assert_eq!(check(&db, "wrong", 31_000), Err("LOCK_WRONG"));
        assert_eq!(check(&db, "correct one", 90_999), Err("LOCK_WAIT"));
        assert_eq!(check(&db, &code.to_lowercase().replace('-', " "), 91_000), Ok(()));
        assert_eq!(check(&db, "correct one", 91_001), Ok(()));
        assert_eq!(row(&db).unwrap().unwrap().failures, 0);
        assert!(!row(&db).unwrap().unwrap().passcode.contains("correct"));
    }
}
