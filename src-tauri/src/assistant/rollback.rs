//! Going back to the last release that worked. The way back is written down
//! and checked beforehand and can be rehearsed in staging. It is carried out
//! only after approval, or with a permission the owner gave in advance for one
//! place, a few times and a limited time.
use super::{hosting::{self, adapter, run, Operation, Target}, keys::Keys, practice, releases::{self, healthy, place}, services::{self, Permit}, store::{self, R}, Assistant};
use rusqlite::Connection;
use serde_json::{json, Value};

const DAY: i64 = 86_400_000;
fn text(v: &Value, k: &str) -> String { v[k].as_str().unwrap_or("").to_owned() }

/// The live release and the newest earlier one that answered correctly.
fn pair(db: &Connection, keys: &Keys, t: &Target) -> R<(Value, Value)> {
    if !adapter(&t.provider)?.can().contains(&"restore") { return Err("HOSTING_UNSUPPORTED") }
    let live = store::rows(db, "SELECT * FROM releases WHERE target_id=?1 AND status='live' ORDER BY created_ms DESC,rowid DESC LIMIT 1", &[&t.id])?.into_iter().next().ok_or("ROLLBACK_NOTHING_BEFORE")?;
    let before = store::rows(db, "SELECT * FROM releases WHERE target_id=?1 AND status='replaced' AND health='healthy' AND (revision<>?2 OR settings<>?3) ORDER BY created_ms DESC,rowid DESC LIMIT 1", &[&t.id, &text(&live, "revision"), &text(&live, "settings")])?.into_iter().next().ok_or("ROLLBACK_NOTHING_BEFORE")?;
    // The provider must still have it.
    let listed = run(adapter(&t.provider)?, &practice::Providers(db), t, &keys.read(t)?, &Operation::Releases)?;
    if !listed.as_array().into_iter().flatten().any(|r| r["id"] == before["external_id"] && r["status"] != "failed") { return Err("ROLLBACK_NOTHING_BEFORE") }
    Ok((live, before))
}
/// When going back last worked in staging of this project at this provider.
fn rehearsed(db: &Connection, t: &Target) -> R<Option<i64>> {
    db.query_row("SELECT MAX(a.ended_ms) FROM service_actions a JOIN service_targets s ON s.id=a.subject WHERE a.kind='rehearsal' AND a.status='done' AND a.project_id=?1 AND s.provider=?2 AND a.ended_ms>?3", rusqlite::params![t.project, t.provider, store::now_ms() - 90 * DAY], |r| r.get(0)).map_err(store::db_err)
}
fn detail(db: &Connection, keys: &Keys, t: &Target) -> R<Value> {
    let (live, before) = pair(db, keys, t)?;
    let names = |r: &Value| serde_json::from_str::<serde_json::Map<String, Value>>(r["settings"].as_str().unwrap_or("")).unwrap_or_default();
    let (now, then) = (names(&live), names(&before));
    let mut settings: Vec<&String> = now.iter().filter(|(k, v)| then.get(*k) != Some(v)).map(|(k, _)| k).chain(then.keys().filter(|k| !now.contains_key(*k))).collect();
    settings.sort();
    Ok(json!({"target_id":t.id,"name":t.name,"provider":t.provider,"resource":t.resource,"environment":t.environment,"from":live["id"],"from_revision":live["revision"],"to":before["id"],"to_release":before["external_id"],"revision":before["revision"],"settings_back":settings,"rehearsed_ms":rehearsed(db, t)?}))
}
fn propose(db: &Connection, keys: &Keys, t: &Target) -> R<String> { services::propose(db, Some(&t.project), "rollback", &t.id, &format!("Go back to the previous release of {}", t.name), &detail(db, keys, t)?) }

/// Restores one earlier release and notes the outcome.
fn restore(db: &Connection, keys: &Keys, permit: &Permit, t: &Target, action: &str, to: &str, mark: &str) -> R<Value> {
    let old = store::row(db, "SELECT * FROM releases WHERE id=?1 AND target_id=?2 AND health='healthy'", &[&to, &t.id]).map_err(|_| "ROLLBACK_CHANGED")?;
    let live = store::rows(db, "SELECT id FROM releases WHERE target_id=?1 AND status='live'", &[&t.id])?;
    let made = run(adapter(&t.provider)?, &practice::Providers(db), t, &keys.write(t, permit)?, &Operation::Restore { release: text(&old, "external_id") })?;
    let done = releases::note(db, keys, t, Some(action), &made, &text(&old, "settings"))?;
    for r in live { store::exec(db, "UPDATE releases SET status=?2 WHERE id=?1 AND status='replaced'", &[&text(&r, "id"), &mark])?; }
    Ok(done)
}

impl Assistant {
    pub(super) fn plan_rollback(&self, id: &str) -> R<Value> {
        let db = self.inner.db()?;
        let t = hosting::target(&db, id)?;
        Ok(json!({"action_id":propose(&db, &self.keys(), &t)?}))
    }
    pub(super) fn roll_back(&self, action: &str, d: &Value, permit: &Permit) -> R<Value> {
        let db = self.inner.db()?;
        let t = place(&db, d)?;
        // Another release went live since: the plan no longer fits.
        if store::rows(&db, "SELECT id FROM releases WHERE id=?1 AND status='live'", &[&text(d, "from")])?.is_empty() { return Err("ROLLBACK_CHANGED") }
        let done = restore(&db, &self.keys(), permit, &t, action, &text(d, "to"), "rolled_back")?;
        store::notify(&db, if done["health"] == "healthy" { "info" } else { "error" }, if done["health"] == "healthy" { "Went back to the previous release" } else { "Going back did not help" }, &t.name, None)?;
        Ok(done)
    }
    /// Goes back and forward again in staging, checking the app each time.
    pub(super) fn plan_rehearsal(&self, id: &str) -> R<Value> {
        let action = {
            let db = self.inner.db()?;
            let t = hosting::target(&db, id)?;
            if t.environment == "production" { return Err("ROLLBACK_REHEARSE_ELSEWHERE") }
            services::propose(&db, Some(&t.project), "rehearsal", &t.id, &format!("Rehearse going back on {}", t.name), &detail(&db, &self.keys(), &t)?)?
        };
        self.at_once(action)
    }
    pub(super) fn rehearse(&self, action: &str, d: &Value, permit: &Permit) -> R<Value> {
        let db = self.inner.db()?;
        let t = place(&db, d)?;
        if t.environment == "production" { return Err("ROLLBACK_REHEARSE_ELSEWHERE") }
        let from = text(d, "from");
        if store::rows(&db, "SELECT id FROM releases WHERE id=?1 AND status='live' AND health='healthy'", &[&from])?.is_empty() { return Err("ROLLBACK_CHANGED") }
        let back = restore(&db, &self.keys(), permit, &t, action, &text(d, "to"), "replaced")?;
        let again = restore(&db, &self.keys(), permit, &t, action, &from, "replaced")?;
        if back["health"] == "healthy" && again["health"] == "healthy" { Ok(json!({"back":"healthy","again":"healthy"})) } else { Err("ROLLBACK_REHEARSAL_FAILED") }
    }

    /// Checks every live release. One that stopped answering gets a written way
    /// back at once; only an advance permission lets DAKZO also take it.
    pub(super) fn watch_releases(&self) -> R<usize> {
        let all: Vec<(Target, String)> = {
            let db = self.inner.db()?;
            store::rows(&db, "SELECT r.id,r.target_id FROM releases r WHERE r.status='live'", &[])?.iter().map(|r| Ok((hosting::target(&db, &text(r, "target_id"))?, text(r, "id")))).collect::<R<_>>()?
        };
        let mut changed = 0;
        for (t, release) in all {
            let turned = {
                let db = self.inner.db()?;
                let now = if healthy(&db, &t).unwrap_or(false) { "healthy" } else { "unhealthy" };
                store::exec(&db, "UPDATE releases SET health=?2 WHERE id=?1 AND status='live' AND health<>?2", &[&release, &now])? == 1 && now == "unhealthy"
            };
            if turned { changed += 1; self.unhealthy(&t)?; }
        }
        Ok(changed)
    }
    /// A release that does not answer: tells the owner and prepares the way back.
    pub(super) fn unhealthy(&self, t: &Target) -> R<()> {
        let (action, grant) = {
            let db = self.inner.db()?;
            store::notify(&db, "error", "A release does not answer correctly", &t.name, None)?;
            let Ok(action) = propose(&db, &self.keys(), t) else { return Ok(()) };
            (action, valid(&db, t)?)
        };
        if let Some(grant) = grant {
            if let Err(code) = self.carry_out(&action, &format!("grant:{grant}")) { store::notify(&*self.inner.db()?, "error", "Going back did not start", &format!("{}: {code}", t.name), None)? }
        }
        Ok(())
    }
    /// Permission given in advance: one place, few uses, an end date, and only
    /// after going back was rehearsed.
    pub(super) fn grant_rollback(&self, id: &str, uses: i64, days: i64) -> R<Value> {
        (self.inner.fence)()?;
        let db = self.inner.db()?;
        let t = hosting::target(&db, id)?;
        if !(1..=3).contains(&uses) || !(1..=30).contains(&days) { return Err("GRANT_REJECTED") }
        super::policy::advance(&db, "advance", uses, days)?;
        if rehearsed(&db, &t)?.is_none() { return Err("ROLLBACK_NOT_REHEARSED") }
        store::exec(&db, "UPDATE service_grants SET revoked=1 WHERE kind='rollback' AND json_extract(scope,'$.target_id')=?1", &[&t.id])?;
        let now = store::now_ms();
        store::exec(&db, "INSERT INTO service_grants(id,project_id,kind,scope,uses,until_ms,created_ms) VALUES(?1,?2,'rollback',?3,?4,?5,?6)", &[&store::id(), &t.project, &json!({"target_id":t.id,"resource":t.resource,"environment":t.environment}).to_string(), &uses, &(now + days * DAY), &now])?;
        Ok(Value::Null)
    }
    /// Uses up one permitted rollback, if everything about it still holds.
    pub(super) fn use_rollback_grant(&self, grant: &str, d: &Value) -> R<()> {
        let db = self.inner.db()?;
        let t = place(&db, d)?;
        if valid(&db, &t)?.as_deref() != Some(grant) || healthy(&db, &t)? { return Err("GRANT_NOT_VALID") }
        store::one(&db, "UPDATE service_grants SET used=used+1 WHERE id=?1 AND revoked=0 AND used<uses AND until_ms>?2", &[&grant, &store::now_ms()]).map_err(|_| "GRANT_NOT_VALID")
    }
}
fn valid(db: &Connection, t: &Target) -> R<Option<String>> {
    Ok(store::rows(db, "SELECT id,scope FROM service_grants WHERE kind='rollback' AND revoked=0 AND used<uses AND until_ms>?1", &[&store::now_ms()])?.iter().find(|g| {
        let s: Value = serde_json::from_str(g["scope"].as_str().unwrap_or("")).unwrap_or(Value::Null);
        s["target_id"] == t.id.as_str() && s["resource"] == t.resource.as_str() && s["environment"] == t.environment.as_str()
    }).map(|g| text(g, "id")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::services::Bench;
    /// Production with two healthy releases, staging with a rehearsal.
    fn ready(rehearse: bool) -> (Bench, String, String) {
        let b = Bench::new();
        let (staging, live) = (b.target("tea-a/srv-s", "staging"), b.target("tea-a/srv-p", "production"));
        for v in ["v1", "v2"] { for id in [&staging, &live] { assert_eq!(b.deploy(id, v, json!({})).unwrap()["health"], "healthy"); } }
        if rehearse { let a = b.ask(json!({"do":"rehearse","id":staging})).unwrap()["action_id"].clone(); b.ask(json!({"do":"decide","id":a,"approve":true})).unwrap(); }
        (b, staging, live)
    }
    fn break_it(b: &Bench, id: &str) { b.ask(json!({"do":"practice_fault","id":id,"fault":"broken_now"})).unwrap(); }
    fn actions(b: &Bench, kind: &str) -> Vec<Value> { b.ask(json!({"do":"actions","project_id":b.project})).unwrap().as_array().unwrap().iter().filter(|a| a["kind"] == kind).cloned().collect() }

    #[test]
    fn an_unhealthy_release_gets_a_checked_plan_that_waits_for_the_owner() {
        let (b, _, live) = ready(true);
        assert_eq!(b.a.watch_releases(), Ok(0));
        break_it(&b, &live);
        assert_eq!(b.a.watch_releases(), Ok(1));
        assert_eq!(b.a.watch_releases(), Ok(0), "told once");
        let plans = actions(&b, "rollback");
        assert_eq!((plans.len(), plans[0]["status"].clone(), plans[0]["detail"]["revision"].clone(), plans[0]["detail"]["from_revision"].clone()), (1, json!("pending"), json!("v1"), json!("v2")));
        assert!(plans[0]["detail"]["rehearsed_ms"].is_number());
        assert_eq!(b.live(&live)["revision"], "v2", "nothing happens without the owner");
        let done = b.ask(json!({"do":"decide","id":plans[0]["id"],"approve":true})).unwrap();
        assert_eq!((done["health"].clone(), b.live(&live)["revision"].clone()), (json!("healthy"), json!("v1")));
        let history = b.ask(json!({"do":"releases","id":live})).unwrap();
        assert_eq!((history[0]["status"].clone(), history[1]["status"].clone(), history[1]["revision"].clone()), (json!("live"), json!("rolled_back"), json!("v2")));
    }
    #[test]
    fn an_advance_permission_covers_one_place_a_few_times_and_can_end() {
        let (b, staging, live) = ready(false);
        let grant = |uses: i64, days: i64| b.ask(json!({"do":"grant_rollback","id":live,"uses":uses,"days":days}));
        assert_eq!(grant(1, 7), Err("ROLLBACK_NOT_REHEARSED"));
        let (b, staging, live) = { drop((b, staging, live)); ready(true) };
        let grant = |uses: i64, days: i64| b.ask(json!({"do":"grant_rollback","id":live,"uses":uses,"days":days}));
        assert_eq!((grant(0, 7), grant(1, 31), grant(9, 1)), (Err("GRANT_REJECTED"), Err("GRANT_REJECTED"), Err("GRANT_REJECTED")));
        // Expired, revoked and other places: the plan only waits.
        grant(1, 7).unwrap();
        break_it(&b, &staging);
        b.a.watch_releases().unwrap();
        assert_eq!(b.live(&staging)["revision"], "v2");
        b.sql("UPDATE service_grants SET until_ms=1");
        break_it(&b, &live);
        b.a.watch_releases().unwrap();
        assert_eq!(b.live(&live)["revision"], "v2");
        // A valid one works once, and not while the app is fine.
        grant(1, 7).unwrap();
        let g = b.ask(json!({"do":"grants","project_id":b.project})).unwrap()[0].clone();
        b.sql("UPDATE releases SET health='healthy'");
        b.a.watch_releases().unwrap();
        assert_eq!(b.live(&live)["revision"], "v1");
        assert!(actions(&b, "rollback").iter().any(|a| a["allowed_by"] == format!("grant:{}", g["id"].as_str().unwrap()).as_str() && a["status"] == "done"));
        assert_eq!(b.ask(json!({"do":"grants","project_id":b.project})).unwrap()[0]["used"], 1);
        b.deploy(&live, "v2", json!({})).unwrap();
        assert_eq!(b.live(&live)["revision"], "v2", "used up: the broken release stays until the owner decides");
        grant(2, 7).unwrap();
        let g = b.ask(json!({"do":"grants","project_id":b.project})).unwrap()[0]["id"].clone();
        b.ask(json!({"do":"revoke","id":g})).unwrap();
        b.sql("UPDATE releases SET health='healthy'");
        b.a.watch_releases().unwrap();
        assert_eq!(b.live(&live)["revision"], "v2");
        // The emergency stop wins over a permission.
        grant(1, 7).unwrap();
        b.sql("UPDATE releases SET health='healthy'");
        b.stop.store(true, std::sync::atomic::Ordering::SeqCst);
        b.a.watch_releases().unwrap();
        assert_eq!(b.live(&live)["revision"], "v2");
        assert_eq!(b.ask(json!({"do":"grants","project_id":b.project})).unwrap()[0]["used"], 0);
    }
    #[test]
    fn a_rehearsal_stays_out_of_production_and_an_outdated_plan_is_refused() {
        let (b, staging, live) = ready(true);
        assert_eq!(b.ask(json!({"do":"rehearse","id":live})), Err("ROLLBACK_REHEARSE_ELSEWHERE"));
        assert_eq!(b.live(&staging)["revision"], "v2", "back where it was");
        let plan = b.ask(json!({"do":"rollback","id":live})).unwrap()["action_id"].clone();
        let other = b.ask(json!({"do":"rollback","id":staging})).unwrap()["action_id"].clone();
        b.deploy(&staging, "v3", json!({})).unwrap();
        b.deploy(&live, "v3", json!({})).unwrap();
        for id in [plan, other] { assert_eq!(b.ask(json!({"do":"decide","id":id,"approve":true})), Err("ROLLBACK_CHANGED")); }
        assert_eq!(b.live(&live)["revision"], "v3");
        let fresh = b.target("tea-a/srv-n", "staging");
        assert_eq!(b.ask(json!({"do":"rollback","id":fresh})), Err("ROLLBACK_NOTHING_BEFORE"));
        // Going back to a release the provider dropped is not offered.
        b.sql("UPDATE simulated SET data=json_set(data,'$.releases',json('[]')) WHERE id='tea-a/srv-p'");
        assert_eq!(b.ask(json!({"do":"rollback","id":live})), Err("ROLLBACK_NOTHING_BEFORE"));
    }
}
