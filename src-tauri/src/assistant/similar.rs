//! Notices that a new request is much like a task that is still open, though
//! worded differently, and says which one, so that the owner can join them.
//! Words decide at once; a small model that reads meaning may help if it is
//! already in use, for a moment only. Nothing is joined without the owner.
use super::{chat_http, meaning, routing, store::{self, R}, Assistant};
use rusqlite::{Connection, OptionalExtension};
use serde_json::{json, Value};
use std::{collections::BTreeSet, time::{Duration, Instant}};

/// Words that say nothing about the subject, in the three languages.
const EMPTY: &[&str] = &["the", "a", "an", "and", "or", "of", "to", "in", "on", "for", "with", "my", "me", "please", "can", "could", "you", "i", "want", "would", "like", "is", "are", "it", "this", "that", "should", "now", "again", "all", "some", "be", "so", "we", "our", "need",
    "le", "la", "les", "un", "une", "des", "du", "de", "et", "ou", "à", "dans", "sur", "pour", "avec", "mon", "ma", "mes", "je", "veux", "peux", "tu", "vous", "est", "ce", "cette", "s", "il", "te", "plaît", "au", "aux", "l", "d",
    "في", "من", "على", "إلى", "الى", "و", "أو", "هل", "يمكنك", "أريد", "فضلك", "هذا", "هذه", "أن", "ان", "مع", "لي"];
/// Different words for the same work.
const SAME: &[&[&str]] = &[&["fix", "repair", "correct", "solve"], &["add", "create", "make", "build", "implement", "write"], &["remove", "delete", "drop"], &["explain", "describe"], &["check", "review", "inspect"], &["improve", "optimise", "optimize"], &["change", "update", "modify", "adjust"], &["bug", "error", "problem", "fault"]];
fn stem(w: &str) -> String {
    let mut w = w.to_owned();
    for end in ["ing", "ed", "es", "s"] { if w.is_ascii() && w.len() > end.len() + 3 && w.ends_with(end) && !w.ends_with("ss") { w.truncate(w.len() - end.len()); break } }
    // "rounding" and "round", "saving" and "save" meet here.
    if w.is_ascii() && w.len() > 3 && w.ends_with('e') { w.pop(); }
    SAME.iter().find(|g| g.iter().any(|x| w == *x || x.strip_suffix('e') == Some(w.as_str()))).map_or(w, |g| g[0].to_owned())
}
struct Words { all: BTreeSet<String>, exact: BTreeSet<String> }
fn words(text: &str) -> Words {
    let low = text.to_lowercase();
    let all = low.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty() && !EMPTY.contains(w)).take(120).map(stem).collect();
    // Numbers, file names and negations change what is wanted, not how it is said.
    let exact = low.split_whitespace().map(|w| w.trim_matches(|c: char| !c.is_alphanumeric())).filter(|w| w.chars().any(|c| c.is_ascii_digit()) || w.contains('.') || w.contains('/') || ["not", "no", "without", "never", "don't", "pas", "sans", "ne", "لا", "بدون", "دون"].contains(w)).map(str::to_owned).collect();
    Words { all, exact }
}
/// How much of both is the same, from 0 to 1.
fn alike(a: &Words, b: &Words) -> f32 {
    if a.all.len() < 3 || b.all.len() < 3 || a.exact != b.exact { return 0.0 }
    // Adding and removing the same thing are opposite wishes.
    let acts = |w: &Words| w.all.iter().filter(|x| SAME[..7].iter().any(|g| g[0].trim_end_matches('e') == x.trim_end_matches('e'))).cloned().collect::<BTreeSet<_>>();
    let (x, y) = (acts(a), acts(b));
    if !x.is_empty() && !y.is_empty() && x.is_disjoint(&y) { return 0.0 }
    let both = a.all.intersection(&b.all).count();
    if both < 3 { 0.0 } else { both as f32 / a.all.union(&b.all).count() as f32 }
}
/// Tasks of the same project that run or ended without being done.
fn open(db: &Connection, project: Option<&str>) -> R<Vec<Value>> {
    let since = store::now_ms() - 7 * 86_400_000;
    let mut all = store::rows(db, "SELECT r.id AS run_id,r.conversation_id,r.status,r.mode,c.title,m.content,r.ended_ms IS NULL AS running FROM runs r JOIN conversations c ON c.id=r.conversation_id JOIN messages a ON a.id=r.message_id JOIN messages m ON m.id=a.parent_id WHERE c.project_id IS ?1 AND r.created_ms>?2 AND (r.ended_ms IS NULL OR r.status IN('failed','cancelled','interrupted')) AND r.rowid=(SELECT MAX(rowid) FROM runs WHERE conversation_id=r.conversation_id) ORDER BY r.ended_ms IS NULL DESC,r.created_ms DESC LIMIT 40", &[&project, &since])?;
    all.retain(|r| r["content"].as_str().is_some_and(|t| t.len() < 8000));
    Ok(all)
}
impl Assistant {
    /// The open task most like this request, or nothing.
    pub(super) fn similar(&self, project: Option<&str>, text: &str) -> R<Value> {
        let text = text.trim();
        if text.len() > 8000 || routing::greeting(text) { return Ok(Value::Null) }
        let (all, model) = {
            let db = self.inner.db()?;
            if let Some(p) = project { db.query_row("SELECT 1 FROM projects WHERE id=?1", [p], |_| Ok(())).optional().map_err(store::db_err)?.ok_or("NOT_FOUND")?; }
            (open(&db, project)?, meaning::ready(&db).then(|| store::setting(&db, meaning::MODEL)).flatten())
        };
        // The very same words are noticed when the message is sent.
        let plain = |t: &str| t.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_lowercase).collect::<Vec<_>>();
        if all.iter().any(|r| r["running"] == 1 && r["content"].as_str().is_some_and(|t| plain(t) == plain(text))) { return Ok(Value::Null) }
        let mine = words(text);
        if all.is_empty() || mine.all.len() < 3 { return Ok(Value::Null) }
        let tell = |r: &Value, how: &str| json!({"run_id":r["run_id"],"conversation_id":r["conversation_id"],"title":r["title"],"text":super::files::clip(r["content"].as_str().unwrap_or(""), 300),"running":r["running"] == 1,"status":r["status"],"how":how});
        let best = all.iter().map(|r| (alike(&mine, &words(r["content"].as_str().unwrap_or(""))), r)).filter(|x| x.0 >= 0.6).max_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, r)) = best { return Ok(tell(r, "words")) }
        // The same thing in other words, or in another language.
        let Some(model) = model else { return Ok(Value::Null) };
        let near: Vec<&Value> = all.iter().filter(|r| { let w = words(r["content"].as_str().unwrap_or("")); w.exact == mine.exact && w.all.len() >= 3 }).take(8).collect();
        if near.is_empty() { return Ok(Value::Null) }
        let (began, input) = (Instant::now(), std::iter::once(text).chain(near.iter().filter_map(|r| r["content"].as_str())).map(|t| super::files::clip(t, 1500)).collect::<Vec<_>>());
        let Ok(v) = chat_http::embed(self.inner.endpoint, &json!({"model":model,"input":input,"truncate":true,"keep_alive":self.inner.stay(&model)}), &|| (began.elapsed() > Duration::from_millis(1500)).then_some("TIMEOUT")) else { return Ok(Value::Null) };
        let angle = |a: &[f32], b: &[f32]| { let dot = |x: &[f32], y: &[f32]| x.iter().zip(y).map(|(p, q)| p * q).sum::<f32>(); let n = (dot(a, a) * dot(b, b)).sqrt(); if n > 0.0 { dot(a, b) / n } else { 0.0 } };
        let best = near.iter().zip(v.iter().skip(1)).map(|(r, b)| (angle(&v[0], b), *r)).filter(|x| x.0 >= 0.88).max_by(|a, b| a.0.total_cmp(&b.0));
        Ok(best.map_or(Value::Null, |(_, r)| tell(r, "meaning")))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn similar_wording_is_told_from_a_different_wish() {
        let score = |a: &str, b: &str| alike(&words(a), &words(b));
        for (a, b) in [("Fix the rounding error in the cart total", "Please repair the rounding bug in my cart total"), ("Add a dark theme to the settings page", "Can you create the dark theme for the settings page?"), ("Corrige le total du panier dans la page", "Je veux que tu corrige le total du panier, page"), ("أصلح مجموع سلة المشتريات", "هل يمكنك أصلح مجموع سلة المشتريات")] { assert!(score(a, b) >= 0.6, "{a} / {b}: {}", score(a, b)) }
        for (a, b) in [("Explain the start file", "Explain the end file"), ("Fix the total in cart.js", "Fix the total in order.js"), ("Add 5 rows to the price table", "Add 50 rows to the price table"), ("Change the price table", "Do not change the price table"), ("go on", "go on"), ("Delete the old login page", "Add the old login page")] { assert!(score(a, b) < 0.6, "{a} / {b}: {}", score(a, b)) }
    }
}
