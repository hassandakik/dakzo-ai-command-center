//! Parts of the app the owner can switch off. A part that is off starts
//! nothing, offers its tools to no model and takes no new work; its data
//! stays, and stopping or deleting something there still works. Switching a
//! part off or hiding it never allows anything: every approval stays needed.
use super::{services, store::{self, R}, Request};
use rusqlite::Connection;
use serde_json::Value;
use std::collections::BTreeMap;

const PARTS: &[&str] = &["history", "roadmaps", "services", "schedules", "files", "connections", "memory", "dashboard"];
/// Pages that can be opened first.
const PAGES: &[&str] = &["chat", "projects", "tasks", "notifications", "security", "settings"];
const TOOLS: &[(&str, &[&str])] = &[
    ("history", &["search_chats"]), ("roadmaps", &["propose_roadmap", "add_roadmap_step"]), ("services", &["check_hosting", "draft_email"]),
    ("files", &["save_artifact", "change_document"]), ("connections", &["open_web_page", "find_sources", "research", "report_findings"]), ("memory", &["remember"]),
];
pub(super) fn off(db: &Connection, part: &str) -> bool { store::setting(db, "modules_off").is_some_and(|v| v.split(',').any(|p| p == part)) }
pub(super) fn on(db: &Connection, part: &str) -> R<()> { if off(db, part) { Err("MODULE_OFF") } else { Ok(()) } }
/// Leaves out the tools of parts that are off; the same list is asked again
/// when a model calls a tool, so a made-up call is refused as well.
pub(super) fn offered(db: &Connection, mut all: Vec<Value>) -> Vec<Value> {
    let gone: Vec<&str> = TOOLS.iter().filter(|(p, _)| off(db, p)).flat_map(|(_, t)| t.iter().copied()).collect();
    all.retain(|t| !gone.iter().any(|g| t["function"]["name"] == *g));
    all
}
/// Whether a request would put a part to new work.
fn uses(q: &Request) -> Option<&'static str> {
    use services::Request as S;
    Some(match q {
        Request::SaveGoal { .. } | Request::RetryStep { .. } | Request::GoalProposal { accept: true, .. } => "roadmaps",
        Request::GoalAction { action, .. } if ["start", "resume"].contains(&action.as_str()) => "roadmaps",
        Request::SaveSchedule { enabled: true, .. } | Request::Work { request: super::work::Request::SaveTrigger { enabled: true, .. } | super::work::Request::StartTrigger { .. } } => "schedules",
        Request::SaveMemory { .. } | Request::RestoreMemory { .. } => "memory",
        Request::Services { request } if !matches!(request, S::Actions { .. } | S::Decide { approve: false, .. } | S::Tracker { .. } | S::Targets { .. } | S::Disconnect { .. } | S::Inspect { .. } | S::Automatic { on: false, .. } | S::PracticeAuto { on: false, .. }
            | S::Rollback { .. } | S::CheckHealth {} | S::Grants { .. } | S::Revoke { .. } | S::Emails { .. } | S::DeleteEmail { .. } | S::Delivery { .. } | S::Releases { .. }) => "services",
        _ => return None,
    })
}
/// Only opens the store when it matters: a damaged one must still be rescued.
pub(super) fn gate(a: &super::Assistant, q: &Request) -> R<()> { uses(q).map_or(Ok(()), |p| on(&*a.inner.db()?, p)) }

fn combination(k: &str) -> bool {
    let key = k.strip_prefix("shift+").unwrap_or(k);
    // Copy, paste, undo and the like keep their meaning.
    key.chars().count() == 1 && !key.contains(|c: char| c.is_whitespace() || c.is_control() || c.is_uppercase()) && (k != key || !"acvxyz+-0".contains(key))
}
/// Settings that would leave the app without a way back are not saved.
pub(super) fn valid(key: &str, value: &str) -> R<()> {
    let good = match key {
        "modules_off" => value.is_empty() || value.split(',').all(|p| PARTS.contains(&p)),
        "home" => PARTS.iter().chain(PAGES).any(|p| *p == value),
        "attempts" | "limit_minutes" | "limit_tokens" => super::attempts::valid(key, value),
        "view" => ["simple", "full"].contains(&value),
        "shortcuts" => serde_json::from_str::<BTreeMap<String, String>>(value).is_ok_and(|m| {
            let mut keys: Vec<&String> = m.values().filter(|k| !k.is_empty()).collect();
            keys.sort();
            m.len() <= 20 && keys.iter().all(|k| combination(k)) && keys.windows(2).all(|w| w[0] != w[1])
        }),
        "dashboards" => serde_json::from_str::<Value>(value).is_ok_and(|v| v["active"].is_string() && v["list"].as_object().is_some_and(|l| l.len() <= 12 && l.iter().all(|(n, c)| !n.trim().is_empty() && n.chars().count() <= 40 && c.is_string()))),
        _ => true,
    };
    if good { Ok(()) } else { Err("SETTING_REJECTED") }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn saved_choices_keep_a_way_back() {
        for (k, v) in [("modules_off", ""), ("modules_off", "roadmaps,memory"), ("home", "schedules"), ("home", "chat"), ("shortcuts", r#"{"new":"j","keys":"shift+c","lock":""}"#), ("dashboards", r#"{"active":"Work","list":{"Work":"day,tasks"}}"#)] { assert!(valid(k, v).is_ok(), "{k} {v}") }
        for (k, v) in [("modules_off", "security"), ("modules_off", "settings"), ("home", "nowhere"), ("view", "x"), ("shortcuts", r#"{"new":"c"}"#), ("shortcuts", r#"{"new":"j","keys":"j"}"#), ("shortcuts", r#"{"new":"Enter"}"#), ("shortcuts", "[]"), ("dashboards", r#"{"active":1}"#)] { assert!(valid(k, v).is_err(), "{k} {v}") }
    }
}
