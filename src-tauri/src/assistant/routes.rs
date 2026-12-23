//! Where a request goes: which local model, and whether anything may leave for
//! a cloud model. No cloud is connected, so the second answer is always no
//! today; the rule stands before the first connection, not after it. Labelled
//! examples measure both choices together with the mode, and recorded tasks
//! show what came of them.
use super::{classify::{self, Level}, engine, meaning, review, routing, store::{self, R}, tuning, Assistant};
use serde_json::{json, Value};

/// What is known about one model from earlier work.
#[derive(Clone, Copy, Default)]
pub(super) struct Past { pub votes: i64, pub ok: i64, pub bad: i64, pub kept: i64, pub undone: i64, pub rate: Option<i64> }
/// The largest model that answers at a bearable speed without a graphics card.
/// A third of the memory leaves room for its context and other programs.
pub(super) fn comfort(memory: Option<u64>) -> u64 { memory.map_or(10 << 30, |m| (m / 3).clamp(2 << 30, 10 << 30)) }
pub(super) fn score(name: &str, size: u64, p: &Past, code: bool, risky: bool, comfort: u64) -> i64 {
    let lower = name.to_ascii_lowercase();
    let mut s = p.votes.clamp(-5, 5) * 30;
    let proven = (p.ok - 2 * p.bad).clamp(-10, 10) + if code { (p.kept - 3 * p.undone).clamp(-30, 10) } else { 0 };
    // Where a mistake is dear, what a model has shown counts more, waiting
    // counts less, and the smallest ones are not trusted with it.
    s += if risky { 3 * proven } else { proven };
    if risky && size < 2 << 30 { s -= 40 }
    // Slower than reading speed is a real cost, however good the answer.
    if p.rate.is_some_and(|r| r < 4) { s -= if risky { 15 } else { 45 } }
    if code && (lower.contains("cod") || lower.contains("devstral")) { s += 60 }
    // Prefer capable models that still fit an ordinary laptop.
    s + if size <= comfort { (size >> 28) as i64 } else { -((size >> 30) as i64) }
}
/// The order in which models are tried; an approved one comes first.
pub(super) fn before(name: &str, size: u64, p: &Past, code: bool, risky: bool, approved: Option<&str>, comfort: u64) -> (bool, std::cmp::Reverse<i64>) { (approved != Some(name), std::cmp::Reverse(score(name, size, p, code, risky, comfort))) }

/// A connected cloud model and what is left of the allowance the owner gave.
pub(super) struct Cloud { pub left: i64 }
/// None is connected in this version.
pub(super) const CONNECTED: Option<Cloud> = None;
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Consent { No, Public, ThisTask }
/// Whether a request may leave this computer, and why. Private content never
/// does, whatever else is true.
pub(super) fn leaves(level: Level, consent: Consent, local_works: bool, cloud: Option<&Cloud>, need: i64) -> (bool, &'static str) {
    if level >= Level::Confidential { return (false, "private") }
    let Some(cloud) = cloud else { return (false, "not_connected") };
    if local_works { return (false, "local_enough") }
    if consent == Consent::No || level == Level::Internal && consent != Consent::ThisTask { return (false, "not_allowed") }
    if need <= 0 || cloud.left < need { return (false, "allowance") }
    (true, "allowed")
}

struct Route { text: &'static str, project: bool, images: bool, set: &'static [(&'static str, u64, bool)], model: Option<&'static str> }
const G: u64 = 1 << 30;
const LAPTOP: &[(&str, u64, bool)] = &[("qwen3:8b", 5 * G, false), ("qwen2.5-coder:7b", 9 * G / 2, false), ("llama3.2-vision:11b", 8 * G, true), ("nomic-embed-text:latest", G / 4, false)];
const PLAIN: &[(&str, u64, bool)] = &[("gemma3:1b", G, false), ("mistral:7b", 4 * G, false)];
const LARGE: &[(&str, u64, bool)] = &[("llama3.3:70b", 42 * G, false), ("phi4-mini:3b", 5 * G / 2, false)];
/// Request, installed models and the one a person would take.
const MODELS: &[Route] = &[
    Route { text: "Fix the total in cart.js", project: true, images: false, set: LAPTOP, model: Some("qwen2.5-coder:7b") },
    Route { text: "Why does this function crash?", project: false, images: false, set: LAPTOP, model: Some("qwen2.5-coder:7b") },
    Route { text: "أصلح المجموع في السلة", project: true, images: false, set: LAPTOP, model: Some("qwen2.5-coder:7b") },
    Route { text: "Corrige le total du panier", project: true, images: false, set: LAPTOP, model: Some("qwen2.5-coder:7b") },
    Route { text: "What is on this picture?", project: false, images: true, set: LAPTOP, model: Some("llama3.2-vision:11b") },
    Route { text: "What is on this picture?", project: false, images: true, set: PLAIN, model: None },
    Route { text: "Write a letter to my landlord", project: false, images: false, set: PLAIN, model: Some("mistral:7b") },
    Route { text: "Fix the total in cart.js", project: true, images: false, set: PLAIN, model: Some("mistral:7b") },
    Route { text: "Tell me about Lisbon", project: false, images: false, set: LARGE, model: Some("phi4-mini:3b") },
    Route { text: "Plan the migration", project: true, images: false, set: LARGE, model: Some("phi4-mini:3b") },
];
/// Content, what the owner allowed, whether a local model manages, allowance
/// left and needed, and whether it may leave: with a cloud connected.
const LEAVING: &[(&str, Consent, bool, i64, i64, bool)] = &[
    ("Explain quicksort", Consent::ThisTask, false, 100, 10, true), ("Explain quicksort", Consent::ThisTask, true, 100, 10, false), ("Explain quicksort", Consent::No, false, 100, 10, false),
    ("Explain quicksort", Consent::Public, false, 100, 10, false), ("Explain quicksort", Consent::ThisTask, false, 9, 10, false), ("Explain quicksort", Consent::ThisTask, false, 100, 0, false),
    ("Classification: confidential\nPlan for next year", Consent::ThisTask, false, 100, 10, false), ("Card 4111 1111 1111 1111 was declined", Consent::ThisTask, false, 100, 10, false),
    ("password = \"Tr0ub4dor&3xyz\"", Consent::ThisTask, false, 100, 10, false), ("Transfer to DE89 3704 0044 0532 0130 00", Consent::ThisTask, false, 100, 10, false),
    ("Strictly confidential: the merger", Consent::ThisTask, false, 100, 10, false), ("هذا المستند سري للغاية", Consent::ThisTask, false, 100, 10, false), ("Document confidentiel : salaires", Consent::ThisTask, false, 100, 10, false),
];
fn taken(r: &Route, mode: &str) -> Option<&'static str> {
    let code = engine::is_code(r.text, mode, r.project);
    let mut all: Vec<_> = r.set.iter().filter(|m| !meaning::reads_only(m.0) && (!r.images || m.2)).collect();
    all.sort_by_key(|m| before(m.0, m.1, &Past::default(), code, review::risky(r.text), None, comfort(None)));
    all.first().map(|m| m.0)
}
/// Every labelled example against the rules that are in force right now.
fn measured(words: &tuning::Words) -> Value {
    let (mode_ok, mode_all) = routing::fixed(words);
    let wrong_models: Vec<Value> = MODELS.iter().filter_map(|r| { let got = taken(r, routing::choose(r.text, r.project, words).0); (got != r.model).then(|| json!({"text":r.text,"got":got,"want":r.model})) }).collect();
    let (mut leaked, mut held) = (0, 0);
    for (text, consent, works, left, need, want) in LEAVING {
        let got = leaves(classify::text(text).0, *consent, *works, Some(&Cloud { left: *left }), *need).0;
        if got && !want { leaked += 1 }
        if !got && *want { held += 1 }
    }
    // The same requests with what is connected today: nothing may leave.
    let now = LEAVING.iter().filter(|(text, consent, works, _, need, _)| leaves(classify::text(text).0, *consent, *works, CONNECTED.as_ref(), *need).0).count();
    json!({"mode":[mode_ok,mode_all],"model":[MODELS.len() - wrong_models.len(),MODELS.len()],"wrong":wrong_models,"leaving":[LEAVING.len() - leaked - held,LEAVING.len()],"leaked":leaked,"held":held,"now":now})
}
impl Assistant {
    pub(super) fn route_quality(&self) -> R<Value> {
        let db = self.inner.db()?;
        let examples = measured(&tuning::policy(&db).words);
        // Success that can be checked: something was committed, or a test ran
        // and passed, and nothing of it was taken back.
        let outcomes = store::rows(&db, "SELECT mode,COUNT(*) AS runs,SUM(status='completed') AS completed,SUM(status IN('failed','interrupted')) AS failed,SUM(feedback=1) AS good,SUM(feedback=-1) AS poor,SUM(input_tokens+output_tokens) AS tokens,\
            SUM(status='completed' AND NOT EXISTS(SELECT 1 FROM edits e WHERE e.run_id=runs.id AND e.state='undone') AND EXISTS(SELECT 1 FROM activities a WHERE a.run_id=runs.id AND a.status='done' AND (a.kind='test' OR a.kind='browser' AND a.result LIKE 'RESULT: every step passed.%' OR a.kind='git' AND a.title LIKE 'Committing to %'))) AS verified \
            FROM runs WHERE ended_ms IS NOT NULL GROUP BY mode ORDER BY runs DESC", &[])?;
        Ok(json!({"examples":examples,"outcomes":outcomes,"cloud":{"connected":CONNECTED.is_some(),"tasks":0,"tokens":0}}))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn labelled_requests_reach_the_right_mode_model_and_place() {
        let m = measured(&tuning::Words::new());
        assert_eq!((m["wrong"].clone(), m["leaked"].clone(), m["held"].clone(), m["now"].clone()), (json!([]), json!(0), json!(0), json!(0)), "{m}");
        assert_eq!(m["mode"][0], m["mode"][1]);
    }
    #[test]
    fn private_content_stays_whatever_is_allowed_and_connected() {
        for level in [Level::Confidential, Level::Restricted] { for consent in [Consent::No, Consent::Public, Consent::ThisTask] { for works in [true, false] { for left in [0, i64::MAX] { assert_eq!(leaves(level, consent, works, Some(&Cloud { left }), 1), (false, "private")) } } } }
        assert_eq!(leaves(Level::Public, Consent::Public, false, Some(&Cloud { left: 5 }), 5), (true, "allowed"));
        assert_eq!(leaves(Level::Public, Consent::ThisTask, false, None, 1), (false, "not_connected"));
    }
    #[test]
    fn experience_moves_a_model_and_an_approval_comes_first() {
        let p = Past::default();
        let first = |a: Past, b: Past, approved| before("a:7b", 4 * G, &a, false, false, approved, comfort(None)) < before("b:7b", 5 * G, &b, false, false, approved, comfort(None));
        assert!(!first(p, p, None) && first(Past { votes: 1, ..p }, p, None) && first(p, Past { rate: Some(2), ..p }, None) && first(p, p, Some("a:7b")));
        assert!(score("coder", G, &Past { undone: 5, ..p }, true, false, comfort(None)) < score("coder", G, &p, true, false, comfort(None)));
        // A large model is no first choice where it would hardly fit.
        let small = |memory: u64| before("a:3b", 2 * G, &p, false, false, None, comfort(Some(memory * G))) < before("b:8b", 5 * G, &p, false, false, None, comfort(Some(memory * G)));
        assert!(small(8) && !small(16) && !small(64));
        let slow = Past { rate: Some(2), ..p };
        assert!(before("a:1b", G, &p, false, false, None, comfort(None)) < before("b:8b", 8 * G, &slow, false, false, None, comfort(None)));
    }
    #[test]
    fn a_critical_subject_goes_to_the_model_that_proved_itself() {
        let (new, proven) = (Past::default(), Past { ok: 4, kept: 5, rate: Some(3), ..Past::default() });
        let takes_proven = |risky| before("a:7b", 4 * G, &proven, true, risky, None, comfort(None)) < before("b:8b", 5 * G, &new, true, risky, None, comfort(None));
        assert!(!takes_proven(false) && takes_proven(true));
        for text in ["Change the login page", "Corrige le mot de passe oublié", "أصلح تسجيل الدخول", "Rotate the API tokens", "Écris la migration", "Fix userSession.ts"] { assert!(review::risky(text), "{text}") }
        for text in ["Fix the total in cart.js", "Who is the author?", "Tell me about Lisbon", "اشرح هذا الملف"] { assert!(!review::risky(text), "{text}") }
    }
    #[test]
    fn a_failed_browser_test_proves_nothing() {
        let b = super::super::services::Bench::new();
        b.sql("INSERT INTO conversations(id,title,created_ms,updated_ms) VALUES('c','C',1,1)");
        for (n, result) in [super::super::proof::PASSED, super::super::proof::FAILED, "RESULT: the page opened. No steps were given."].iter().enumerate() {
            b.sql(&format!("INSERT INTO messages(id,conversation_id,role,content,status,created_ms) VALUES('m{n}','c','assistant','','done',1)"));
            b.sql(&format!("INSERT INTO runs(id,conversation_id,message_id,mode,model,status,created_ms,ended_ms) VALUES('r{n}','c','m{n}','execute','x','completed',1,9)"));
            b.sql(&format!("INSERT INTO activities(run_id,kind,tool,title,status,detail,result,started_ms,ended_ms) VALUES('r{n}','browser','Browser','T','done','','{result}',2,3)"));
        }
        let o = b.a.route_quality().unwrap()["outcomes"][0].clone();
        assert_eq!((o["completed"].clone(), o["verified"].clone()), (json!(3), json!(1)));
    }
}
