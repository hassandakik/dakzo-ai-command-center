//! Which AI a question should go to: the one on this computer, or the cheapest
//! cloud AI that is good enough. Easy work stays here. For hard work, or where
//! the AI here did poorly before, a connected cloud AI is suggested with its
//! reason and its highest price. It is only a suggestion: nothing is sent
//! before the owner approved the exact text, and "answer here" is always there.
use super::{classify::{self, Level}, online, permissions, privacy, routing, store::{self, R}, tuning, Assistant};
use serde_json::{json, Value};

/// Work that takes long thought, many steps or exact knowledge.
const HARD: &[&str] = &[
    "prove", "proof", "derive", "architecture", "race condition", "deadlock", "concurrency", "memory leak", "vulnerability", "vulnerabilities", "threat model", "optimise the algorithm", "optimize the algorithm", "time complexity", "migrate", "migration", "refactor the whole", "whole project", "entire codebase", "trade-offs", "tradeoffs", "trade offs", "in depth", "in detail", "step by step", "business plan", "legal", "contract", "tax", "diagnosis", "differential", "statistical", "regression", "strategy", "root cause", "from scratch", "sometimes fails", "intermittent", "distributed", "scalable", "design a", "research",
    "prouve", "démontre", "démonstration", "situation de compétition", "interblocage", "fuite de mémoire", "faille", "failles", "vulnérabilité", "migre", "tout le projet", "compromis", "en détail", "en profondeur", "étape par étape", "plan d'affaires", "juridique", "contrat", "impôts", "stratégie", "cause profonde", "de zéro", "échoue parfois", "conçois", "réparti",
    "أثبت", "اثبت", "برهن", "معمارية", "حالة سباق", "تسرب ذاكرة", "ثغرة", "ثغرات", "ترحيل", "المشروع كله", "كامل المشروع", "بالتفصيل", "بعمق", "خطوة بخطوة", "خطة عمل", "قانوني", "عقد", "ضريبة", "استراتيجية", "السبب الجذري", "من الصفر", "يفشل أحيانا", "صمم",
];
/// Small jobs a small model does well.
const EASY: &[&str] = &[
    "translate", "spell", "correct the spelling", "rephrase", "rewrite this", "shorten", "what is", "what's", "who is", "when was", "where is", "convert", "how many", "give me a synonym", "define", "list the", "rename", "summarise this", "summarize this", "write a short", "a title for", "say",
    "traduis", "traduisez", "orthographe", "reformule", "raccourcis", "qu'est-ce que", "c'est quoi", "qui est", "où est", "convertis", "combien", "synonyme", "définis", "renomme", "résume ce", "écris un court",
    "ترجم", "صحح الإملاء", "أعد صياغة", "اختصر", "ما هو", "ما هي", "من هو", "متى", "أين", "حول", "كم", "مرادف", "عرّف", "لخص هذا", "اكتب جملة",
];
/// 1 easy, 2 usual, 3 hard: by words in English, Arabic and French, the length and the number of points asked for.
pub(super) fn need(text: &str) -> u8 {
    let low = text.trim().to_lowercase().replace('’', "'");
    let has = |p: &str| low.match_indices(p).any(|(i, _)| { let edge = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric()); edge(low[..i].chars().next_back()) && edge(low[i + p.len()..].chars().next()) });
    let points = low.lines().filter(|l| { let l = l.trim_start(); l.starts_with(['-', '*', '•']) || l.split_once(['.', ')']).is_some_and(|(n, _)| !n.is_empty() && n.len() < 3 && n.chars().all(|c| c.is_numeric())) }).count();
    let long = low.chars().count();
    if routing::greeting(text) { return 1 }
    // A short job stays short, whatever it is about: "translate: the contract is signed".
    let start = EASY.iter().any(|p| low.starts_with(p));
    if start && long < 200 && points < 3 { return 1 }
    if HARD.iter().any(|p| has(p)) || points >= 4 || long > 4000 { return 3 }
    2
}
/// What the best model here manages. No graphics card is assumed.
fn here(largest: Option<u64>, good: i64, bad: i64) -> u8 {
    let g = match largest { None => return 0, Some(s) if s < 2 << 30 => 1, Some(s) if s < 14 << 30 => 2, _ => 3 };
    // Two clear failures more than successes: it is not up to this kind of work.
    if bad >= good + 2 { g.min(1) } else if good >= bad + 5 { (g + 1).min(3) } else { g }
}
/// Request and how hard it is, in the languages of DAKZO. The second half was not used to adjust the words.
#[cfg(test)]
const EXAMPLES: &[(&str, u8)] = &[
    ("Hello", 1), ("Translate this to French: the contract is signed", 1), ("What is the capital of Peru?", 1), ("Traduis cette phrase en anglais", 1), ("ترجم هذه الجملة", 1), ("Shorten this text", 1), ("Convert 12 miles to km", 1),
    ("Write a letter to my landlord", 2), ("Fix the total in cart.js", 2), ("Corrige le total du panier", 2), ("أصلح المجموع في السلة", 2), ("Plan a weekend in Lisbon", 2), ("Why does this function crash?", 2),
    ("Prove that the square root of 2 is irrational", 3), ("There is a race condition in the queue, find it", 3), ("Compare both databases in depth", 3), ("Trouve la cause profonde de cette panne", 3), ("صمم نظام دفع كامل", 3), ("Do this:\n1. read\n2. compare\n3. decide\n4. write", 3),
    ("Thanks", 1), ("How many days has February?", 1), ("Combien font 12 fois 12 ?", 1), ("كم عدد أيام السنة؟", 1), ("Rename this title", 1),
    ("Add a dark theme", 2), ("Give me ideas for a birthday", 2), ("Écris un e-mail à mon chef", 2), ("اكتب رسالة إلى المدير", 2), ("Explain this error message", 2),
    ("Look for vulnerabilities in the login code", 3), ("Migrate the shop to Postgres", 3), ("Explique ce contrat en détail", 3), ("حلل السبب الجذري للعطل", 3), ("The test sometimes fails on the server", 3), ("Draw up a business plan for a bakery", 3),
];

impl Assistant {
    pub(super) fn cloud_advice(&self, conversation: Option<&str>, project: Option<&str>, mode: &str, text: &str, pictures: usize) -> R<Value> {
        let stay = |why: &str| Ok(json!({"go":false,"why":why}));
        let open = self.online();
        let (mode, change) = {
            let db = self.inner.db()?;
            if !permissions::on(&db, "cloud") || store::setting(&db, "cloud_advice").as_deref() == Some("0") { return stay("off") }
            if open.is_empty() { return stay("not_connected") }
            let project = match conversation { Some(c) => store::row(&db, "SELECT project_id FROM conversations WHERE id=?1", &[&c])?["project_id"].as_str().map(str::to_owned), None => project.filter(|p| !p.is_empty()).map(str::to_owned) };
            if let Some(p) = &project { if classify::of(&db, p)?.default >= Level::Confidential { return stay("private") } }
            let mode = if mode == "auto" { routing::choose(text, project.is_some(), &tuning::policy(&db).words).0.to_owned() } else { mode.to_owned() };
            let change = mode == "execute" && project.is_some();
            (mode, change)
        };
        // What tells something about the owner is no case for a stranger, unless they choose it themselves.
        if classify::text(text).0 >= Level::Confidential || !privacy::facts(text).is_empty() { return stay("private") }
        let need = need(text);
        let models = self.inner.models().unwrap_or_default();
        let sees = pictures == 0 || models.iter().any(|m| self.inner.capabilities(&m.name).is_ok_and(|(c, _)| c.iter().any(|c| c == "vision")));
        let db = self.inner.db()?;
        let most = super::routes::comfort(self.inner.machine().memory_total);
        // Only what runs at a bearable speed counts.
        let largest = models.iter().filter(|m| !super::meaning::reads_only(&m.name) && m.size <= most.max(2 << 30)).map(|m| m.size).max().or_else(|| models.iter().map(|m| m.size).min());
        let past = store::row(&db, "SELECT SUM(feedback=1) AS good,SUM(feedback=-1)+SUM(status='failed') AS bad FROM (SELECT feedback,status FROM runs WHERE mode=?1 AND model<>'' AND ended_ms IS NOT NULL ORDER BY created_ms DESC LIMIT 40)", &[&mode])?;
        let n = |k: &str| past[k].as_i64().unwrap_or(0);
        let here = here(largest, n("good"), n("bad"));
        let why = if !sees { "picture" } else if here == 0 { "none" } else if here >= need { return stay("local_enough") } else if n("bad") >= n("good") + 2 && need < 3 { "poor" } else { "hard" };
        // The owner's ratings of answers of each cloud model.
        let rated = store::rows(&db, "SELECT route,SUM(feedback) AS votes FROM runs WHERE route LIKE 'cloud:%' GROUP BY route", &[])?;
        let votes = |to: &str, model: &str| rated.iter().find(|r| r["route"] == format!("cloud:{to}:{model}")).and_then(|r| r["votes"].as_i64()).unwrap_or(0);
        let mut all: Vec<(u8, online::Able)> = online::able(&db, &open, text, pictures)?.into_iter().filter(|a| a.fits && (pictures == 0 || a.sees)).map(|a| { let v = votes(a.to, a.model); (if v <= -2 { a.grade.saturating_sub(1) } else if v >= 3 { (a.grade + 1).min(3) } else { a.grade }, a) }).collect();
        // The cheapest that is good enough; if none is, the best there is, but only if better than here.
        all.sort_by_key(|(g, a)| (g < &need, if g < &need { std::cmp::Reverse(*g) } else { std::cmp::Reverse(0) }, a.most, !a.chosen));
        let Some((grade, a)) = all.into_iter().next() else { return stay("nothing_fits") };
        if grade <= here && why != "picture" { return stay("local_enough") }
        Ok(json!({"go":true,"why":why,"need":need,"change":change,"to":a.to,"model":a.model,"name":a.name,"model_name":a.model_name,"most":a.most}))
    }
    pub(super) fn set_cloud_advice(&self, on: bool) -> R<Value> { let db = self.inner.db()?; store::exec(&db, "INSERT INTO settings VALUES('cloud_advice',?1) ON CONFLICT(key) DO UPDATE SET value=?1", &[&if on { "1" } else { "0" }])?; Ok(Value::Null) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::services::Bench;
    #[test]
    fn how_hard_a_request_is_shows_in_its_words_in_three_languages() {
        let wrong: Vec<_> = EXAMPLES.iter().filter(|(t, want)| need(t) != *want).map(|(t, want)| (t, need(t), want)).collect();
        assert!(wrong.is_empty(), "{wrong:?}");
    }
    #[test]
    fn what_the_computer_has_shown_counts() {
        assert_eq!([here(None, 9, 0), here(Some(1 << 30), 0, 0), here(Some(5 << 30), 0, 0), here(Some(20 << 30), 0, 0), here(Some(5 << 30), 0, 2), here(Some(5 << 30), 5, 0)], [0, 1, 2, 3, 1, 3]);
    }
    #[test]
    fn the_cheapest_cloud_ai_that_is_good_enough_is_suggested_and_never_for_private_things() {
        let b = Bench::new();
        let work = |v: Value| b.call(json!({"op":"work","request":v}));
        let ask = |text: &str, pictures: usize| work(json!({"do":"cloud_advice","conversation_id":null,"project_id":b.project,"mode":"ask","text":text,"pictures":pictures})).unwrap();
        assert_eq!(ask("Prove it", 0)["why"], "off");
        work(json!({"do":"set_permission","key":"cloud","project_id":null,"on":true})).unwrap();
        assert_eq!(ask("Prove it", 0)["why"], "not_connected");
        for (id, key) in [("claude", concat!("sk-", "ant-api03-0123456789_abcdefghij-ABCDEFGHIJ")), ("chatgpt", concat!("sk-", "proj-0123456789_abcdefghij-ABCDEFGHIJ"))] { b.a.online_connect_by(id, key, &|url, _| Ok((200, json!({"id":url.rsplit('/').next()})))).unwrap(); }
        // The test computer has no model at all: also easy work gets a suggestion, the cheapest one.
        let easy = ask("What is the capital of Peru?", 0);
        assert_eq!((easy["go"].clone(), easy["why"].clone(), easy["model"].clone()), (json!(true), json!("none"), json!("claude-haiku-5-5")));
        let hard = ask("Prove that the square root of 2 is irrational", 0);
        assert_eq!((hard["to"].clone(), hard["model"].clone(), hard["need"].clone()), (json!("chatgpt"), json!("gpt-6.2-sol"), json!(3)));
        assert!(hard["most"].as_i64().unwrap() > easy["most"].as_i64().unwrap());
        // Poor ratings put another one first.
        for n in 0..2 { b.sql(&format!("INSERT INTO conversations(id,title,created_ms,updated_ms) VALUES('v{n}','x',1,1); INSERT INTO messages(id,conversation_id,role,content,status,created_ms) VALUES('w{n}','v{n}','assistant','','done',1); INSERT INTO runs(id,conversation_id,message_id,mode,model,route,status,feedback,created_ms) VALUES('x{n}','v{n}','w{n}','ask','','cloud:chatgpt:gpt-6.2-sol','completed',-1,1);")) }
        assert_eq!(ask("Prove that the square root of 2 is irrational", 0)["model"], "claude-opus-5-6");
        // Nothing left of the limit, private words or a private project: it stays here.
        assert_eq!(ask("Strictly confidential: prove it", 0)["why"], "private");
        assert_eq!(ask("I was diagnosed with diabetes, research it", 0)["why"], "private");
        work(json!({"do":"cloud_limit","dollars":0})).unwrap();
        assert_eq!(ask("Prove it", 0)["why"], "nothing_fits");
        work(json!({"do":"cloud_limit","dollars":5})).unwrap();
        work(json!({"do":"save_classes","project_id":b.project,"classes":{"default":"confidential","marks":[]}})).unwrap();
        assert_eq!(ask("Prove it", 0)["why"], "private");
        work(json!({"do":"set_cloud_advice","on":false})).unwrap();
        assert_eq!(ask("Prove it", 0)["why"], "off");
        assert!(store::rows(&b.a.inner.db().unwrap(), "SELECT id FROM ledger WHERE subject LIKE 'Sent approved%'", &[]).unwrap_or_default().is_empty(), "a suggestion sends nothing");
    }
}
