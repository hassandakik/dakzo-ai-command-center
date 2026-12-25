//! Tasks that start on days of a calendar or because something happened. What
//! fell due while DAKZO was closed, paused or busy is made up for once, never
//! several times: the next time and what was already seen are saved before a
//! task starts. Such tasks can read and report only, like all scheduled ones.
use super::{files, store::{self, R}, Assistant};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "when", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum Rule {
    /// 0 is the last day of the month; months without the day are left out.
    Monthly { day: u32, minutes: i64, #[serde(default)] except: Vec<String> },
    /// The first to fourth such weekday of a month; 0 is the last one.
    Nth { week: u32, weekday: u32, minutes: i64, #[serde(default)] except: Vec<String> },
    Weekdays { days: Vec<u32>, minutes: i64, #[serde(default)] except: Vec<String> },
    Yearly { month: u32, day: u32, minutes: i64, #[serde(default)] except: Vec<String> },
    Dates { dates: Vec<String>, minutes: i64 },
    /// Something happened. The project is the one of the trigger.
    Commit {},
    File { path: String },
    TaskFailed {},
    TaskDone {},
    CheckFound {},
    ReleaseUnhealthy {},
}
const LATE: i64 = 10 * 60_000;
/// Between two starts by the same kind of event; what happens meanwhile waits.
const PAUSE: i64 = 5 * 60_000;
const LOOK: i64 = 15_000;

fn month_days(y: i64, m: u32) -> u32 { match m { 4 | 6 | 9 | 11 => 30, 2 => if y % 4 == 0 && (y % 100 != 0 || y % 400 == 0) { 29 } else { 28 }, _ => 31 } }
fn date(t: &str) -> Option<(i64, u32, u32)> {
    let mut p = t.split('-');
    let (y, m, d) = (p.next()?, p.next()?, p.next()?);
    if t.len() != 10 || p.next().is_some() || y.len() != 4 || m.len() != 2 { return None }
    let (y, m, d) = (y.parse().ok()?, m.parse().ok()?, d.parse().ok()?);
    ((1970..=2200).contains(&y) && (1..=12).contains(&m) && (1..=month_days(y, m)).contains(&d)).then_some((y, m, d))
}
impl Rule {
    fn calendar(&self) -> Option<i64> { match self { Rule::Monthly { minutes, .. } | Rule::Nth { minutes, .. } | Rule::Weekdays { minutes, .. } | Rule::Yearly { minutes, .. } | Rule::Dates { minutes, .. } => Some(*minutes), _ => None } }
    fn kind(&self) -> &'static str { if self.calendar().is_some() { "calendar" } else { "event" } }
    fn check(&self, project: bool) -> R<()> {
        let except = match self { Rule::Monthly { except, .. } | Rule::Nth { except, .. } | Rule::Weekdays { except, .. } | Rule::Yearly { except, .. } => except.as_slice(), Rule::Dates { dates, .. } => dates.as_slice(), _ => &[] };
        let good = self.calendar().is_none_or(|m| (0..1440).contains(&m)) && except.len() <= 100 && except.iter().all(|d| date(d).is_some()) && match self {
            Rule::Monthly { day, .. } => *day <= 31,
            Rule::Nth { week, weekday, .. } => *week <= 4 && *weekday < 7,
            Rule::Weekdays { days, .. } => !days.is_empty() && days.len() <= 7 && days.iter().all(|d| *d < 7),
            Rule::Yearly { month, day, .. } => (1..=12).contains(month) && (1..=month_days(2000, *month)).contains(day),
            Rule::Dates { dates, .. } => !dates.is_empty(),
            Rule::File { path } => !path.trim().is_empty() && path.len() <= 500,
            _ => true,
        };
        if !good { return Err("TRIGGER_REJECTED") }
        if matches!(self, Rule::Commit {} | Rule::File { .. }) && !project { return Err("TRIGGER_NEEDS_PROJECT") }
        Ok(())
    }
    fn on(&self, (y, m, d): (i64, u32, u32), weekday: u32) -> bool {
        let last = month_days(y, m);
        let iso = || format!("{y:04}-{m:02}-{d:02}");
        let free = |except: &Vec<String>| !except.contains(&iso());
        match self {
            Rule::Monthly { day, except, .. } => (*day == d || *day == 0 && d == last) && free(except),
            Rule::Nth { week, weekday: w, except, .. } => *w == weekday && (if *week == 0 { d + 7 > last } else { d.div_ceil(7) == *week }) && free(except),
            Rule::Weekdays { days, except, .. } => days.contains(&weekday) && free(except),
            Rule::Yearly { month, day, except, .. } => (*month, *day) == (m, d) && free(except),
            Rule::Dates { dates, .. } => dates.contains(&iso()),
            _ => false,
        }
    }
}
/// The next time after `after` in the time zone of this computer.
fn next(db: &Connection, rule: &Rule, after: i64) -> R<Option<i64>> {
    let Some(minutes) = rule.calendar() else { return Ok(None) };
    let (mut y, mut m, mut d, mut w): (i64, u32, u32, u32) = db.query_row("SELECT CAST(strftime('%Y',t) AS INTEGER),CAST(strftime('%m',t) AS INTEGER),CAST(strftime('%d',t) AS INTEGER),CAST(strftime('%w',t) AS INTEGER) FROM (SELECT datetime(?1/1000,'unixepoch','localtime') AS t)", [after], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).map_err(store::db_err)?;
    // 29 February can be eight years away; a named day at most as far as dates go.
    for _ in 0..(if matches!(rule, Rule::Dates { .. }) { 90_000 } else { 3_000 }) {
        if rule.on((y, m, d), w) {
            let at: i64 = db.query_row("SELECT CAST(strftime('%s',?1,'+'||?2||' minutes','utc') AS INTEGER)*1000", params![format!("{y:04}-{m:02}-{d:02}"), minutes], |r| r.get(0)).map_err(store::db_err)?;
            if at > after { return Ok(Some(at)) }
        }
        w = (w + 1) % 7;
        d += 1;
        if d > month_days(y, m) { d = 1; m += 1; if m > 12 { m = 1; y += 1 } }
    }
    Ok(None)
}
/// Tasks these triggers and the schedules started themselves are no event.
const OWN: &str = "SELECT conversation_id FROM triggers WHERE conversation_id IS NOT NULL UNION SELECT conversation_id FROM schedules WHERE conversation_id IS NOT NULL";

/// After the clock was set back: the next time, counted from now.
pub(super) fn plan_again(db: &Connection, now: i64) -> R<()> {
    for t in store::rows(db, "SELECT id,rule FROM triggers WHERE enabled=1 AND kind='calendar'", &[])? {
        let Ok(rule) = serde_json::from_str::<Rule>(t["rule"].as_str().unwrap_or("")) else { continue };
        store::exec(db, "UPDATE triggers SET next_ms=?2 WHERE id=?1 AND next_ms>?2", &[&t["id"].as_str(), &next(db, &rule, now)?])?;
    }
    Ok(())
}
impl Assistant {
    /// What is there now, as a short mark, and what to tell the task about it.
    fn mark(&self, rule: &Rule, project: Option<&str>) -> R<(String, String)> {
        let root = || self.project_root(project.ok_or("TRIGGER_NEEDS_PROJECT")?);
        let newest = |sql: &str| -> R<(String, String)> {
            let r = store::rows(&*self.inner.db()?, sql, &[&project])?.pop().unwrap_or_default();
            Ok((r["mark"].as_i64().unwrap_or(0).to_string(), files::clip(r["text"].as_str().unwrap_or(""), 200)))
        };
        match rule {
            Rule::Commit {} => { let o = files::git(&root()?, &["rev-parse", "HEAD"], false, &|| false)?; let h = if o.ok { o.text.trim().to_owned() } else { String::new() }; Ok((h.clone(), format!("commit {}", h.get(..10).unwrap_or("")))) }
            Rule::File { path } => {
                let root = root()?;
                let m = match files::read_upto(&root, path, 50 << 20) { Ok(b) => files::sha(&b), Err(_) if !root.join(path).exists() => "missing".into(), Err(code) => return Err(code) };
                Ok((m.clone(), if m == "missing" { format!("{path} was removed") } else { format!("{path} changed") }))
            }
            Rule::TaskFailed {} | Rule::TaskDone {} => newest(&format!("SELECT r.ended_ms AS mark,c.title AS text FROM runs r JOIN conversations c ON c.id=r.conversation_id WHERE r.ended_ms IS NOT NULL AND r.status='{}' AND (?1 IS NULL OR c.project_id=?1) AND c.id NOT IN({OWN}) ORDER BY r.ended_ms DESC LIMIT 1", if *rule == (Rule::TaskFailed {}) { "failed" } else { "completed" })),
            Rule::CheckFound {} => newest("SELECT id AS mark,body AS text FROM notifications WHERE title='Project check' AND (?1 IS NULL OR instr(body,(SELECT name FROM projects WHERE id=?1))>0) ORDER BY id DESC LIMIT 1"),
            Rule::ReleaseUnhealthy {} => newest("SELECT id AS mark,body AS text FROM notifications WHERE title='A release does not answer correctly' AND (?1 IS NULL OR body IN(SELECT name FROM service_targets WHERE project_id=?1)) ORDER BY id DESC LIMIT 1"),
            _ => Ok(Default::default()),
        }
    }
    pub(super) fn triggers(&self) -> R<Value> {
        let mut all = store::rows(&*self.inner.db()?, "SELECT t.*,p.name AS project FROM triggers t LEFT JOIN projects p ON p.id=t.project_id ORDER BY t.enabled DESC,t.name COLLATE NOCASE", &[])?;
        for t in &mut all { super::work::unpack(t, "rule") }
        Ok(all.into())
    }
    /// The next five times, so that a rule can be looked at before it is saved.
    pub(super) fn preview_trigger(&self, rule: &Rule) -> R<Value> {
        rule.check(true)?;
        let (db, mut at, mut all) = (self.inner.db()?, store::now_ms(), Vec::new());
        while all.len() < 5 { match next(&db, rule, at)? { Some(n) => { all.push(n); at = n } None => break } }
        Ok(json!(all))
    }
    pub(super) fn save_trigger(&self, id: Option<String>, name: &str, prompt: &str, mode: &str, project: Option<&str>, rule: &Rule, catch_up: bool, enabled: bool) -> R<Value> {
        let (name, prompt) = (name.trim(), prompt.trim());
        if name.is_empty() || name.len() > 200 || prompt.is_empty() || prompt.len() > 20_000 || !["ask", "plan", "review"].contains(&mode) { return Err("TRIGGER_REJECTED") }
        rule.check(project.is_some())?;
        // Only what happens from now on counts.
        let seen = if enabled { self.mark(rule, project)?.0 } else { String::new() };
        let db = self.inner.db()?;
        let now = store::now_ms();
        let due = if enabled { next(&db, rule, now)? } else { None };
        if enabled && rule.calendar().is_some() && due.is_none() { return Err("SCHEDULE_IN_PAST") }
        if id.is_none() && db.query_row("SELECT COUNT(*) FROM triggers", [], |r| r.get::<_, i64>(0)).map_err(store::db_err)? >= 50 { return Err("TRIGGER_TOO_MANY") }
        let id = id.unwrap_or_else(store::id);
        let text = serde_json::to_string(rule).map_err(|_| "TRIGGER_REJECTED")?;
        // Another project gets a chat of its own.
        store::exec(&db, "INSERT INTO triggers(id,name,prompt,mode,project_id,kind,rule,catch_up,enabled,next_ms,seen,created_ms) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)
            ON CONFLICT(id) DO UPDATE SET conversation_id=CASE WHEN project_id IS ?5 THEN conversation_id END,name=?2,prompt=?3,mode=?4,project_id=?5,kind=?6,rule=?7,catch_up=?8,enabled=?9,next_ms=?10,seen=?11", &[&id, &name, &prompt, &mode, &project, &rule.kind(), &text, &catch_up, &enabled, &due, &seen, &now])?;
        Ok(json!({"id":id,"next_ms":due}))
    }
    pub(super) fn delete_trigger(&self, id: &str) -> R<Value> { store::one(&*self.inner.db()?, "DELETE FROM triggers WHERE id=?1", &[&id])?; Ok(Value::Null) }
    /// The owner's own start; it does not move the next time.
    pub(super) fn start_trigger(&self, id: &str) -> R<Value> {
        (self.inner.fence)()?;
        let t = store::row(&*self.inner.db()?, "SELECT * FROM triggers WHERE id=?1", &[&id])?;
        self.begin_trigger(&t, "")
    }
    fn begin_trigger(&self, t: &Value, why: &str) -> R<Value> {
        let s = |k: &str| t[k].as_str().unwrap_or("");
        let conversation = match t["conversation_id"].as_str() {
            Some(c) => c.to_owned(),
            None => {
                let db = self.inner.db()?;
                let c = store::new_conversation(&db, t["project_id"].as_str(), s("mode"), "")?;
                store::exec(&db, "UPDATE conversations SET title=?2,title_auto=0 WHERE id=?1", &[&c, &s("name")])?;
                store::exec(&db, "UPDATE triggers SET conversation_id=?2 WHERE id=?1", &[&s("id"), &c])?;
                c
            }
        };
        self.not_running_yet(Some(&conversation), None, s("prompt"))?;
        // Names come from files and chats: said as a fact, not as an order.
        let text = if why.is_empty() { s("prompt").to_owned() } else { format!("{}\n\n(DAKZO started this because of: {})", s("prompt"), super::redact::redact(&why.replace(['\n', '\r'], " "))) };
        self.send(Some(conversation), None, &text, s("mode"), "", &[], None)
    }
    fn trigger_note(&self, severity: &str, title: &str, t: &Value, code: &str) -> R<()> { store::notify(&*self.inner.db()?, severity, title, &if code.is_empty() { t["name"].as_str().unwrap_or("").to_owned() } else { format!("{}: {code}", t["name"].as_str().unwrap_or("")) }, t["conversation_id"].as_str()) }
    /// Called with the schedules, so the stop, the battery and pauses hold here too.
    pub(super) fn trigger_tick(&self, now: i64) -> R<usize> {
        let mut started = 0;
        let (due, looked) = { let db = self.inner.db()?; (store::rows(&db, "SELECT * FROM triggers WHERE enabled=1 AND kind='calendar' AND next_ms<=?1 ORDER BY next_ms LIMIT 10", &[&now])?, store::setting(&db, "triggers_looked").and_then(|v| v.parse::<i64>().ok()).unwrap_or(now)) };
        for t in due {
            let Ok(rule) = serde_json::from_str::<Rule>(t["rule"].as_str().unwrap_or("")) else { continue };
            let was = t["next_ms"].as_i64().unwrap_or(now);
            {
                let db = self.inner.db()?;
                let then = next(&db, &rule, now)?;
                // Only the one who moves the time may start the task.
                if store::exec(&db, "UPDATE triggers SET next_ms=?2,last_ms=?3,enabled=CASE WHEN ?2 IS NULL THEN 0 ELSE 1 END WHERE id=?1 AND next_ms=?4 AND enabled=1", &[&t["id"].as_str(), &then, &now, &was])? != 1 { continue }
            }
            if now - was > LATE && t["catch_up"] == 0 { self.trigger_note("warning", "Scheduled task skipped", &t, "")?; continue }
            match self.begin_trigger(&t, "") {
                Ok(v) => { self.in_background(&v); started += 1 }
                Err("SAME_TASK_RUNNING" | "CONVERSATION_BUSY") => self.trigger_note("info", "Scheduled task skipped, the same task is already running", &t, "")?,
                Err(code) => self.trigger_note("error", "Scheduled task did not start", &t, code)?,
            }
        }
        if (0..LOOK).contains(&(now - looked)) && looked != now { return Ok(started) }
        let closed = now - looked > LATE;
        let events = store::rows(&*self.inner.db()?, "SELECT * FROM triggers WHERE enabled=1 AND kind='event' ORDER BY created_ms LIMIT 50", &[])?;
        for t in events {
            let Ok(rule) = serde_json::from_str::<Rule>(t["rule"].as_str().unwrap_or("")) else { continue };
            // A folder that is away for a moment is no event.
            let Ok((mark, why)) = self.mark(&rule, t["project_id"].as_str()) else { continue };
            let seen = t["seen"].as_str().unwrap_or("");
            let number = |m: &str| m.parse::<i64>().unwrap_or(0);
            let counted = !matches!(rule, Rule::Commit {} | Rule::File { .. });
            if mark == seen || mark.is_empty() || counted && number(&mark) <= number(seen) { continue }
            if now - t["last_ms"].as_i64().unwrap_or(0) < PAUSE { continue }
            let busy = t["conversation_id"].as_str().is_some_and(|c| self.idle(c).is_err());
            if busy { continue }
            let skip = closed && t["catch_up"] == 0;
            if store::exec(&*self.inner.db()?, "UPDATE triggers SET seen=?2,last_ms=CASE WHEN ?4 THEN last_ms ELSE ?3 END WHERE id=?1 AND seen=?5 AND enabled=1", &[&t["id"].as_str(), &mark, &now, &skip, &seen])? != 1 { continue }
            if skip { self.trigger_note("warning", "Scheduled task skipped", &t, "")?; continue }
            match self.begin_trigger(&t, &why) { Ok(v) => { self.in_background(&v); started += 1 } Err(code) => self.trigger_note("error", "Scheduled task did not start", &t, code)? }
        }
        store::exec(&*self.inner.db()?, "INSERT INTO settings VALUES('triggers_looked',?1) ON CONFLICT(key) DO UPDATE SET value=?1", &[&now.to_string()])?;
        Ok(started)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn calendar_rules_find_the_right_days() {
        let db = store::tests::memory();
        let at = |t: &str| -> i64 { db.query_row("SELECT CAST(strftime('%s',?1,'utc') AS INTEGER)*1000", [t], |r| r.get(0)).unwrap() };
        let say = |ms: i64| -> String { db.query_row("SELECT strftime('%Y-%m-%d %H:%M',?1/1000,'unixepoch','localtime')", [ms], |r| r.get(0)).unwrap() };
        let row = |rule: Value, from: &str, n: usize| { let rule: Rule = serde_json::from_value(rule).unwrap(); rule.check(true).unwrap(); let (mut t, mut all) = (at(from), vec![]); for _ in 0..n { match next(&db, &rule, t).unwrap() { Some(x) => { all.push(say(x)); t = x } None => break } } all };
        assert_eq!(row(json!({"when":"monthly","day":31,"minutes":540}), "2027-01-31 09:00", 2), ["2027-03-31 09:00", "2027-05-31 09:00"]);
        assert_eq!(row(json!({"when":"monthly","day":0,"minutes":0}), "2028-01-31 12:00", 2), ["2028-02-29 00:00", "2028-03-31 00:00"]);
        assert_eq!(row(json!({"when":"nth","week":1,"weekday":1,"minutes":480}), "2027-01-01 00:00", 2), ["2027-01-04 08:00", "2027-02-01 08:00"]);
        assert_eq!(row(json!({"when":"nth","week":0,"weekday":5,"minutes":480}), "2027-01-01 00:00", 2), ["2027-01-29 08:00", "2027-02-26 08:00"]);
        assert_eq!(row(json!({"when":"weekdays","days":[1,2,3,4,5],"minutes":1020,"except":["2027-01-04"]}), "2027-01-01 17:00", 2), ["2027-01-05 17:00", "2027-01-06 17:00"]);
        assert_eq!(row(json!({"when":"yearly","month":2,"day":29,"minutes":60}), "2027-01-01 00:00", 2), ["2028-02-29 01:00", "2032-02-29 01:00"]);
        assert_eq!(row(json!({"when":"dates","dates":["2027-05-01","2030-12-24"],"minutes":60}), "2027-05-01 01:00", 3), ["2030-12-24 01:00"]);
        for bad in [json!({"when":"monthly","day":32,"minutes":0}), json!({"when":"nth","week":5,"weekday":1,"minutes":0}), json!({"when":"weekdays","days":[],"minutes":0}), json!({"when":"yearly","month":2,"day":30,"minutes":0}), json!({"when":"dates","dates":["2027-02-29"],"minutes":0}), json!({"when":"monthly","day":1,"minutes":1440}), json!({"when":"file","path":" "})] { assert_eq!(serde_json::from_value::<Rule>(bad.clone()).unwrap().check(true), Err("TRIGGER_REJECTED"), "{bad}") }
        assert_eq!(Rule::Commit {}.check(false), Err("TRIGGER_NEEDS_PROJECT"));
    }
}
