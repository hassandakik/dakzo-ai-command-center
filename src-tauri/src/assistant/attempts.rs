//! What happens when an answer fails, and what a task may use before it asks.
//! A failed answer is tried again a limited number of times, each time in
//! another way: again, with less text, or with another local model. Finished
//! steps are not repeated. A model the owner chose is never replaced.
use super::{engine::Run, store::{self, R}};
use serde_json::{json, Value};
use std::time::Duration;

pub(super) const KIND: &str = "retry";
#[derive(Clone, Copy, PartialEq, Debug)]
enum Way { Same, Shorter, Other }
/// What can help against a failure, best first. Nothing helps against a
/// refusal, a limit or a server that is not there.
fn ways(code: &str) -> &'static [Way] {
    match code {
        "TRANSPORT_ERROR" | "RESPONSE_INCOMPLETE" | "EMPTY_RESPONSE" | "SERVER_REJECTED" | "INVALID_JSON" => &[Way::Same, Way::Other],
        "MODEL_OUT_OF_MEMORY" => &[Way::Shorter, Way::Other],
        "TIMEOUT" | "RESPONSE_LIMIT" | "MODEL_TOOLS_UNSUPPORTED" | "MODEL_USED_NO_TOOL" => &[Way::Other],
        _ => &[],
    }
}
#[derive(Default)]
pub(super) struct Trying {
    /// Mode and model as asked for, before a model was picked.
    pub asked: Option<(String, String)>,
    pub avoid: Vec<String>,
    pub shorter: bool,
    /// The records of this same run are the starting point.
    pub again: bool,
    left: usize,
}
impl Run {
    /// Another installed model that could take over, unless the owner chose one.
    pub(super) fn substitute(&self) -> bool {
        if self.trying.left == 0 || self.trying.asked.as_ref().is_none_or(|(_, m)| !m.is_empty()) { return false }
        let now = self.model().unwrap_or_default();
        self.inner.models().is_ok_and(|all| all.iter().any(|m| m.name != now && !self.trying.avoid.contains(&m.name) && !super::meaning::reads_only(&m.name) && self.inner.capabilities(&m.name).is_ok_and(|(c, _)| c.iter().any(|c| c == "completion"))))
    }
    fn model(&self) -> R<String> { self.inner.db()?.query_row("SELECT model FROM runs WHERE id=?1", [&self.id], |r| r.get(0)).map_err(store::db_err) }
    fn told(&self, title: &str, model: &str, code: &str) -> R<()> { let a = self.begin(KIND, "DAKZO", title, &format!("{model}\n{code}"))?; self.end(a, Ok("")) }
    pub(super) fn attempts(&mut self) -> R<()> {
        self.trying.left = { let db = self.inner.db()?; if super::goals::in_roadmap(&db, &self.conversation) { 0 } else { store::setting(&db, "attempts").and_then(|v| v.parse().ok()).unwrap_or(2usize).min(4) } };
        let limited = self.trying.left > 0;
        let (mut used, mut failed): (Vec<(String, Way)>, usize) = (Vec::new(), 0);
        loop {
            let before = self.text.len();
            let steps = self.work_done()?;
            let Err(code) = self.work() else { return Ok(()) };
            self.guard()?;
            let model = self.model()?;
            let way = ways(code).iter().copied().find(|w| !used.contains(&(model.clone(), *w)) && (*w != Way::Other || self.substitute()));
            failed += 1;
            let Some(way) = way.filter(|_| self.trying.left > 0) else {
                if limited && !ways(code).is_empty() { self.told("No further attempt", &model, code)? }
                return Err(code);
            };
            self.trying.left -= 1;
            used.push((model.clone(), way));
            self.told(match way { Way::Same => "Trying the same model once more", Way::Shorter => "Trying again with less text", Way::Other => "Trying another model" }, &model, code)?;
            match way {
                Way::Same => for _ in 0..(20 * failed.min(3)) { self.guard()?; std::thread::sleep(Duration::from_millis(if cfg!(test) { 1 } else { 100 })) },
                Way::Shorter => self.trying.shorter = true,
                Way::Other => { self.trying.avoid.push(model); self.trying.shorter = false }
            }
            // Half an answer is dropped; what tools did is passed on.
            self.shorten(before)?;
            self.trying.again |= self.work_done()? > steps;
        }
    }
    /// Steps with an effect or a result, not counting thinking and choosing.
    fn work_done(&self) -> R<i64> { self.inner.db()?.query_row("SELECT COUNT(*) FROM activities WHERE run_id=?1 AND kind NOT IN('generate','route','queue','pause','understand','approval','memory','project','resume','retry','context','instruction')", [&self.id], |r| r.get(0)).map_err(store::db_err) }
}

/// Working time and tokens one task may use before it has to ask.
#[derive(Default)]
pub(super) struct Budget { minutes: f64, tokens: i64, time_for: u32, tokens_for: u32 }
const TIMES: u32 = 4;
impl Run {
    pub(super) fn budget(&mut self) -> R<()> {
        let db = self.inner.db()?;
        let get = |k: &str, d: f64| store::setting(&db, k).and_then(|v| v.parse::<f64>().ok()).unwrap_or(d);
        let (minutes, tokens) = (get("limit_minutes", 60.0), get("limit_tokens", 200_000.0) as i64);
        drop(db);
        if self.budget.time_for == 0 { self.budget = Budget { minutes, tokens, time_for: 1, tokens_for: 1 } }
        Ok(())
    }
    /// An answer in progress may run a quarter over, then it is interrupted.
    pub(super) fn time_left(&self) -> Option<Duration> { (self.budget.minutes > 0.0).then(|| Duration::from_secs_f64(self.budget.minutes * 75.0 * f64::from(self.budget.time_for)).saturating_sub(self.worked())) }
    /// Between two steps: goes on, asks for more, or ends with the reason.
    pub(super) fn within(&mut self) -> R<()> {
        let b = &self.budget;
        let tokens: i64 = self.inner.db()?.query_row("SELECT input_tokens+output_tokens FROM runs WHERE id=?1", [&self.id], |r| r.get(0)).map_err(store::db_err)?;
        let late = b.minutes > 0.0 && self.worked().as_secs_f64() >= b.minutes * 60.0 * f64::from(b.time_for);
        let much = b.tokens > 0 && tokens >= b.tokens * i64::from(b.tokens_for);
        for (over, time) in [(late, true), (much, false)] {
            if !over { continue }
            let b = &self.budget;
            let (count, code) = if time { (b.time_for, "TIME_LIMIT_REACHED") } else { (b.tokens_for, "TOKEN_LIMIT_REACHED") };
            let detail: Value = if time { json!({"limit":format!("{} min", b.minutes),"used":self.worked().as_secs(),"times":count}) } else { json!({"limit":format!("{} tokens", b.tokens),"used":tokens,"times":count}) };
            let (title, why) = if time { ("Let this task work longer", "It has used its allowed working time. Waiting for you does not count. Its other permissions stay the same.") } else { ("Let this task use more tokens", "It has used its allowed tokens. Its other permissions stay the same.") };
            if count >= TIMES || self.approval("steps", title, why, detail).is_err() {
                self.guard()?;
                self.append(if time { "\n\n*Stopped: this task used its allowed working time before finishing. Use Continue to go on from there.*" } else { "\n\n*Stopped: this task used its allowed tokens before finishing. Use Continue to go on from there.*" })?;
                return Err(code);
            }
            if time { self.budget.time_for += 1 } else { self.budget.tokens_for += 1 }
        }
        Ok(())
    }
}
/// Numbers only; 0 switches a limit off.
pub(super) fn valid(key: &str, value: &str) -> bool {
    let most = match key { "attempts" => 4, "limit_minutes" => 1440, _ => 100_000_000 };
    value.parse::<u32>().is_ok_and(|n| n <= most && (key != "limit_tokens" || n == 0 || n >= 1000))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_failures_that_another_attempt_can_help_are_repeated() {
        for code in ["CANCELLED", "EMERGENCY_STOP_LATCHED", "STEP_LIMIT_REACHED", "TIME_LIMIT_REACHED", "REJECTED_BY_OWNER", "LOCAL_SERVER_UNAVAILABLE", "CHAT_HELD"] { assert_eq!(ways(code), [], "{code}") }
        assert_eq!(ways("TIMEOUT"), [Way::Other], "a slow model is not waited for twice");
        assert!(valid("attempts", "0") && !valid("attempts", "5") && !valid("limit_tokens", "10") && !valid("limit_minutes", "-1"));
    }
}
