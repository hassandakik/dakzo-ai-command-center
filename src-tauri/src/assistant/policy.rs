//! The owner's policy: how far permissions may reach at most. Every version is
//! kept. A stricter version counts at once; a looser one only after the owner
//! agreed to each point by name. No tool leads here, so a model cannot change
//! it. What is not in the list (approval of changes, the emergency stop,
//! protected branches, secrets) is a fixed minimum that no version can lower.
use super::{ledger, permissions, services, standing, store::{self, R}, Assistant};
use rusqlite::Connection;
use serde_json::{json, Value};

/// Yes or no, where yes allows more. The defaults are what DAKZO always did.
const SWITCHES: &[&str] = &["web", "email", "inbox", "calendar", "office", "browser", "desktop", "cloud", "models", "voice", "dictation", "edit_all", "standing", "advance", "push", "releases"];
/// Upper limits for permissions given in advance, with their widest value.
const LIMITS: &[(&str, i64)] = &[("most_uses", 20), ("most_days", 30)];

fn first() -> Value { SWITCHES.iter().map(|k| (*k, json!(true))).chain(LIMITS.iter().map(|(k, n)| (*k, json!(n)))).map(|(k, v)| (k.to_owned(), v)).collect::<serde_json::Map<_, _>>().into() }
fn current(db: &Connection) -> R<(i64, Value)> {
    let row = store::rows(db, "SELECT name,data FROM records WHERE kind='policy' AND state='active'", &[])?.pop();
    let Some(row) = row else { return Ok((0, first())) };
    let d: Value = row["data"].as_str().and_then(|t| serde_json::from_str(t).ok()).ok_or("ASSISTANT_STORE_FAILED")?;
    let mut p = d["policy"].clone();
    // A switch that did not exist when this policy was written stays shut until the owner opens it.
    if let Some(o) = p.as_object_mut() { for k in SWITCHES { o.entry(*k).or_insert(json!(false)); } }
    Ok((row["name"].as_str().and_then(|n| n.parse().ok()).unwrap_or(0), p))
}
/// A policy that cannot be read allows nothing.
pub(super) fn may(db: &Connection, key: &str) -> bool { current(db).is_ok_and(|(_, p)| p[key] == true) }
pub(super) fn need(db: &Connection, key: &str) -> R<()> { if may(db, key) { Ok(()) } else { Err("POLICY_FORBIDS") } }
/// Whether a permission in advance may be this large.
pub(super) fn advance(db: &Connection, key: &str, uses: i64, days: i64) -> R<()> {
    let (_, p) = current(db)?;
    if p[key] == true && Some(uses) <= p["most_uses"].as_i64() && Some(days) <= p["most_days"].as_i64() { Ok(()) } else { Err("POLICY_FORBIDS") }
}
fn valid(p: &Value) -> bool {
    p.as_object().is_some_and(|o| o.len() == SWITCHES.len() + LIMITS.len()) && SWITCHES.iter().all(|k| p[*k].is_boolean()) && LIMITS.iter().all(|(k, most)| p[*k].as_i64().is_some_and(|n| (1..=*most).contains(&n)))
}
fn looser(old: &Value, new: &Value) -> Vec<&'static str> {
    SWITCHES.iter().copied().filter(|k| old[*k] != true && new[*k] == true).chain(LIMITS.iter().map(|l| l.0).filter(|k| new[*k].as_i64() > old[*k].as_i64())).collect()
}
fn stricter(old: &Value, new: &Value) -> Vec<&'static str> { looser(new, old) }

/// A restored backup brings old chats, never an older policy.
pub(super) fn carry(now: &Connection, restored: &Connection) -> R<()> {
    let all = store::rows(now, "SELECT id,name,state,data,created_ms,updated_ms FROM records WHERE kind='policy'", &[])?;
    // A computer without a policy of its own takes the one it is given.
    if all.is_empty() { return Ok(()) }
    store::exec(restored, "DELETE FROM records WHERE kind='policy'", &[])?;
    let get = |r: &Value, k: &str| r[k].as_str().unwrap_or("").to_owned();
    for r in &all { store::exec(restored, "INSERT INTO records VALUES(?1,NULL,NULL,'policy',?2,?3,?4,?5,?6)", &[&get(r, "id"), &get(r, "name"), &get(r, "state"), &get(r, "data"), &r["created_ms"].as_i64(), &r["updated_ms"].as_i64()])?; }
    // Personal services it forbids are off, whatever the backup says.
    for key in SWITCHES { if !may(restored, key) { permissions::end(restored, key)? } }
    Ok(())
}
impl Assistant {
    pub(super) fn policy(&self) -> R<Value> {
        let db = self.inner.db()?;
        let (version, policy) = current(&db)?;
        let mut history = store::rows(&db, "SELECT name,data,created_ms FROM records WHERE kind='policy' ORDER BY CAST(name AS INTEGER) DESC LIMIT 100", &[])?;
        for h in &mut history { super::work::unpack(h, "data") }
        Ok(json!({"version":version,"policy":policy,"first":first(),"history":history,"limits":LIMITS.iter().map(|(k, n)| json!([k, n])).collect::<Vec<_>>()}))
    }
    /// `agreed` names every point that becomes looser. If it does not match,
    /// nothing changes and the answer says what has to be agreed to.
    pub(super) fn save_policy(&self, version: i64, new: Value, why: &str, agreed: &[String]) -> R<Value> {
        let why = why.trim();
        if !valid(&new) || why.is_empty() || why.len() > 500 { return Err("POLICY_REJECTED") }
        let db = self.inner.db()?;
        let (was, old) = current(&db)?;
        if was != version { return Err("POLICY_MOVED_ON") }
        if new == old { return Ok(json!({"saved":true})) }
        let (loose, strict) = (looser(&old, &new), stricter(&old, &new));
        if !loose.is_empty() {
            (self.inner.fence)()?;
            if loose.len() != agreed.len() || !loose.iter().all(|k| agreed.iter().any(|a| a == k)) { return Ok(json!({"saved":false,"looser":loose})) }
        }
        let (now, next) = (store::now_ms(), was + 1);
        let t = db.unchecked_transaction().map_err(store::db_err)?;
        store::exec(&t, "UPDATE records SET state='old',updated_ms=?1 WHERE kind='policy' AND state='active'", &[&now])?;
        store::exec(&t, "INSERT INTO records VALUES(?1,NULL,NULL,'policy',?2,'active',?3,?4,?4)", &[&store::id(), &next.to_string(), &json!({"policy":new,"why":why,"looser":loose,"stricter":strict}).to_string(), &now])?;
        // What was given before does not come back by itself later.
        for key in &strict { permissions::end(&t, key)? }
        if new["standing"] != true { store::exec(&t, standing::END, &[])?; }
        if new["advance"] != true { store::exec(&t, "UPDATE service_grants SET revoked=1 WHERE revoked=0", &[])?; }
        if new["releases"] != true { store::exec(&t, services::NO_RELEASES, &[])?; }
        t.commit().map_err(store::db_err)?;
        ledger::add(&self.inner, &db, "permission", if loose.is_empty() { "Made the policy stricter" } else { "Loosened the policy" }, &format!("version {next}\n{why}\n+ {}\n- {}", loose.join(", "), strict.join(", ")))?;
        drop(db);
        Ok(json!({"saved":true}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::services::Bench;
    #[test]
    fn restoring_a_backup_never_loosens_the_policy() {
        let b = Bench::new();
        let save = |key: &str, v: Value| { let now = b.a.policy().unwrap(); let mut p = now["policy"].clone(); p[key] = v; b.a.save_policy(now["version"].as_i64().unwrap(), p, "Because", &[]).unwrap() };
        b.a.set_permission("calendar", None, true).unwrap();
        let old = b.call(json!({"op":"create_backup"})).unwrap()["name"].clone();
        let back = || b.call(json!({"op":"restore_backup","place":"dakzo","name":old,"password":"","delete_again":false})).unwrap();
        save("calendar", json!(false)); save("push", json!(false));
        back();
        let p = b.a.policy().unwrap();
        assert_eq!((p["version"].clone(), p["policy"]["push"].clone(), p["history"].as_array().unwrap().len()), (json!(2), json!(false), 2));
        assert!(!permissions::on(&b.a.inner.db().unwrap(), "calendar"));
    }
    #[test]
    fn a_policy_is_loosened_only_point_by_point_and_every_version_stays() {
        let b = Bench::new();
        let now = || b.a.policy().unwrap();
        let email = || permissions::on(&b.a.inner.db().unwrap(), "email");
        let with = |changes: &[(&str, Value)]| { let mut p = now()["policy"].clone(); for (k, v) in changes { p[*k] = v.clone() } p };
        let save = |p: Value, agreed: &[&str]| b.a.save_policy(now()["version"].as_i64().unwrap(), p, "Because", &agreed.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>());
        b.a.set_permission("email", None, true).unwrap();
        b.a.grant_standing(&b.project, "edit", &["docs/".into()], "", 5, 5, 5).unwrap();
        // Stricter: at once, and what was given ends.
        save(with(&[("email", json!(false)), ("standing", json!(false)), ("most_days", json!(2))]), &[]).unwrap();
        assert_eq!((now()["version"].clone(), email(), b.a.standing(None).unwrap()[0]["state"].clone()), (json!(1), false, json!("revoked")));
        assert_eq!((b.a.set_permission("email", None, true), b.a.grant_standing(&b.project, "edit", &["docs/".into()], "", 5, 1, 1)), (Err("POLICY_FORBIDS"), Err("POLICY_FORBIDS")));
        // Looser: named point by point, never while stopped, never by half.
        let wide = with(&[("email", json!(true)), ("most_days", json!(5)), ("push", json!(false))]);
        assert_eq!(save(wide.clone(), &[]).unwrap(), json!({"saved":false,"looser":["email", "most_days"]}));
        assert_eq!(save(wide.clone(), &["email"]).unwrap()["saved"], false);
        b.stop.store(true, std::sync::atomic::Ordering::SeqCst);
        assert_eq!(save(wide.clone(), &["email", "most_days"]), Err("EMERGENCY_STOP_LATCHED"));
        save(with(&[("releases", json!(false))]), &[]).unwrap(); // stricter always works
        b.stop.store(false, std::sync::atomic::Ordering::SeqCst);
        assert_eq!(b.a.save_policy(1, wide.clone(), "Late", &[]), Err("POLICY_MOVED_ON"));
        save(with(&[("email", json!(true)), ("most_days", json!(5)), ("push", json!(false))]), &["most_days", "email"]).unwrap();
        assert!(!email(), "allowed again is not switched on again");
        b.a.set_permission("email", None, true).unwrap();
        // The fixed minimum is not part of a policy and cannot be named in one.
        let mut more = now()["policy"].clone();
        more["approvals"] = json!(false);
        assert_eq!((save(more, &[]), save(with(&[("most_uses", json!(21))]), &["most_uses"]), save(with(&[("push", json!("yes"))]), &["push"])), (Err("POLICY_REJECTED"), Err("POLICY_REJECTED"), Err("POLICY_REJECTED")));
        let all = now()["history"].clone();
        assert_eq!(all.as_array().unwrap().iter().map(|h| (h["name"].as_str().unwrap().to_owned(), h["data"]["looser"].as_array().unwrap().len())).collect::<Vec<_>>(), [("3".to_owned(), 2), ("2".to_owned(), 0), ("1".to_owned(), 0)]);
        let record = b.a.work(serde_json::from_value(json!({"do":"audit","kind":"permission"})).unwrap()).unwrap().to_string();
        assert!(record.contains("Loosened the policy") && record.contains("Made the policy stricter"));
    }
}
