//! How hard DAKZO may work this computer: how many processor threads the local
//! AI gets, how much memory stays free for other programs, and a night in
//! which it may use more while the owner sleeps. The owner's choice comes
//! first; "automatic" follows power and time of day.
use super::{engine::Run, store::{self, R}, upkeep::{self, Machine}, Assistant, Inner};
use rusqlite::Connection;
use serde_json::{json, Value};

const GB: u64 = 1 << 30;
/// Threads for the AI, or `None` to let Ollama use what it thinks best. Half
/// of the reported processors are real cores; more threads do not help it.
fn threads(budget: &str, processors: usize, plugged: Option<bool>, night: bool) -> Option<usize> {
    // At night the owner is not there to be disturbed.
    if night { return None }
    let share = match budget { "balanced" => 60, "gentle" => 30, "" if plugged == Some(false) => 60, _ => return None };
    Some(((processors / 2).max(1) * share).div_ceil(100).max(1))
}
/// Memory that stays free for everything else.
fn reserve(chosen: Option<u64>, total: Option<u64>) -> u64 { chosen.map_or_else(|| (3 * GB / 2).max(total.unwrap_or(0) / 10), |g| g * GB) }
/// Roughly what a model takes with its context.
fn need(size: u64) -> u64 { size + size / 5 + GB / 2 }
/// Whether a model can be loaded without touching the reserve. `back` is what
/// models that may go would give back. Without a reading nothing is refused.
fn fits(size: u64, here: bool, free: Option<u64>, back: u64, reserve: u64) -> bool { here || free.is_none_or(|f| need(size) + reserve <= f + back) }
fn chosen(db: &Connection) -> Option<u64> { store::setting(db, "reserve_gb").and_then(|v| v.parse().ok()).filter(|g| (1..=64).contains(g)) }
/// Inside the hours of the overnight profile, whatever the power.
pub(super) fn hours(db: &Connection) -> bool { store::setting(db, "night").as_deref() == Some("1") && upkeep::between(db, "night_from", "night_to") }
/// The owner's limit of heat; at night, without anyone near, at most 80 °C.
pub(super) fn heat(limit: i32, night: bool) -> i32 { if night && limit > 80 { 80 } else { limit } }

impl Inner {
    #[cfg(not(test))]
    pub(super) fn machine(&self) -> Machine { upkeep::machine() }
    /// Tests say themselves what the computer has.
    #[cfg(test)]
    pub(super) fn machine(&self) -> Machine { self.pretend.lock().unwrap_or_else(|e| e.into_inner()).clone() }
    pub(super) fn night(&self) -> bool { self.machine().plugged != Some(false) && self.db().is_ok_and(|db| hours(&db)) }
    pub(super) fn reserve(&self) -> u64 { reserve(self.db().ok().and_then(|db| chosen(&db)), self.machine().memory_total) }
    fn threads(&self) -> Option<usize> {
        let budget = self.db().ok().and_then(|db| store::setting(&db, "cpu_budget")).unwrap_or_default();
        threads(&budget, std::thread::available_parallelism().map_or(2, |n| n.get()), self.machine().plugged, self.night())
    }
    /// Puts the limit into a request. All requests carry the same one, as
    /// another number would load the model again. Not while the database is held.
    pub(super) fn paced(&self, mut body: Value) -> Value {
        if let Some(n) = self.threads() { body["options"]["num_thread"] = json!(n) }
        body
    }
    /// Models that would push other programs out of memory, as a test on size.
    pub(super) fn tight(&self) -> impl Fn(&str, u64) -> bool {
        let (free, reserve) = (self.machine().memory_free, self.reserve());
        let here = if free.is_some() { self.loaded().unwrap_or_default() } else { vec![] };
        let back = here.iter().filter(|m| m["ours"] == true).filter_map(|m| m["size"].as_u64()).sum::<u64>();
        move |name, size| !fits(size, here.iter().any(|m| m["name"] == name), free, back, reserve)
    }
    /// Lets go of DAKZO's other models that no task uses if this one would not
    /// fit beside them. Returns whether it fits now.
    fn clear_for(&self, model: &str, size: u64) -> R<bool> {
        let (free, reserve) = (self.machine().memory_free, self.reserve());
        if free.is_none() { return Ok(true) }
        // An Ollama that cannot say what is loaded must not stop the task.
        let Ok(here) = self.loaded() else { return Ok(true) };
        let loaded = here.iter().any(|m| m["name"] == model);
        if fits(size, loaded, free, 0, reserve) { return Ok(true) }
        let used: Vec<String> = store::rows(&*self.db()?, "SELECT DISTINCT model FROM runs WHERE ended_ms IS NULL AND status<>'queued'", &[])?.iter().filter_map(|r| r["model"].as_str().map(str::to_owned)).collect();
        let mut back = 0;
        for m in here.iter().filter(|m| m["ours"] == true && m["answers"] == true && m["name"] != model) {
            let name = m["name"].as_str().unwrap_or("");
            if !used.iter().any(|u| u == name) && self.let_go(name).is_ok() { back += m["size"].as_u64().unwrap_or(0) }
        }
        Ok(fits(size, false, free, back, reserve))
    }
}
impl Run {
    /// Before a model is loaded for this task.
    pub(super) fn make_way(&self, model: &str) -> R<()> {
        let _ = self.inner.step_back();
        let Some(size) = self.inner.models()?.iter().find(|m| m.name == model).map(|m| m.size) else { return Ok(()) };
        if self.inner.clear_for(model, size)? { return Ok(()) }
        self.note("route", "Ollama", "This model leaves little memory for other programs", &format!("{model}\nIt needs about {:.1} GB. A smaller model would leave your reserve of {:.1} GB free.", need(size) as f64 / GB as f64, self.inner.reserve() as f64 / GB as f64))
    }
}
impl Assistant {
    pub(super) fn pace(&self) -> Value {
        let i = &self.inner;
        json!({"threads":i.threads(),"processors":std::thread::available_parallelism().map_or(0, |n| n.get()),"reserve":i.reserve(),"night":i.night(),"behind":i.behind()})
    }
    /// Notes when a night begins, and says in the morning what came of it.
    pub(super) fn watch_night(&self, now: i64) -> R<()> {
        const SINCE: &str = "night:since";
        let db = self.inner.db()?;
        let since: Option<i64> = store::setting(&db, SINCE).and_then(|v| v.parse().ok());
        match (hours(&db), since) {
            (true, None) => { store::exec(&db, "INSERT OR REPLACE INTO settings(key,value) VALUES(?1,?2)", &[&SINCE, &now.to_string()])?; }
            (false, Some(from)) => {
                store::exec(&db, "DELETE FROM settings WHERE key=?1", &[&SINCE])?;
                let r = store::row(&db, "SELECT COALESCE(SUM(status='completed'),0) AS done,COALESCE(SUM(status='failed'),0) AS failed,(SELECT COUNT(*) FROM approvals WHERE status='pending') AS waiting FROM runs WHERE ended_ms BETWEEN ?1 AND ?2", &[&from, &now])?;
                let n = |k: &str| r[k].as_i64().unwrap_or(0);
                if n("done") + n("failed") > 0 { store::notify(&db, if n("failed") > 0 { "warning" } else { "info" }, "Work done overnight", &format!("Finished: {}. Failed: {}. Waiting for you: {}.", n("done"), n("failed"), n("waiting")), None)? }
            }
            _ => {}
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn threads_follow_the_owner_then_power_and_night() {
        let t = |b: &str, plugged, night| threads(b, 16, plugged, night);
        assert_eq!((t("", Some(true), false), t("", None, false), t("", Some(false), false)), (None, None, Some(5)));
        assert_eq!((t("full", Some(false), false), t("balanced", Some(true), false), t("gentle", Some(true), false)), (None, Some(5), Some(3)));
        assert_eq!((t("gentle", Some(true), true), threads("gentle", 1, None, false)), (None, Some(1)));
        assert_eq!((heat(90, true), heat(70, true), heat(90, false), heat(0, true)), (80, 70, 90, 0));
    }
    #[test]
    fn a_model_fits_only_beside_the_reserve() {
        let r = reserve(None, Some(16 * GB));
        assert_eq!((r, reserve(None, Some(64 * GB)) / GB, reserve(Some(4), Some(16 * GB))), (1717986918, 6, 4 * GB));
        assert!(fits(5 * GB, false, Some(9 * GB), 0, r) && !fits(5 * GB, false, Some(7 * GB), 0, r));
        assert!(fits(5 * GB, false, Some(4 * GB), 5 * GB, r) && fits(5 * GB, true, Some(0), 0, r) && fits(99 * GB, false, None, 0, r));
    }
}
