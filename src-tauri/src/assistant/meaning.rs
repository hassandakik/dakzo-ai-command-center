//! Finding things by what they mean. A small embedding model in the local
//! Ollama turns chats, memories and project files into numbers; similar
//! meanings lie close together. Only numbers and places are kept, in a file
//! of their own that can be deleted at any time and is not part of a backup.
//! What a search shows is always read again from the original.
use super::{chat_http, engine::Project, files, store::{self, R}, Assistant, Inner};
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::{collections::{HashMap, HashSet}, path::Path, sync::atomic::Ordering, time::Duration};

/// Internal setting: the model the numbers on disk belong to.
pub(super) const MODEL: &str = "meaning:model";
const LINES: usize = 40;
const PIECES: usize = 3000;
type Stop<'a> = &'a dyn Fn() -> Option<&'static str>;

pub(super) struct Near { pub item: String, pub place: String, sha: String, pub score: f32 }
struct Piece { item: String, place: String, sha: String, text: String }

/// Models that turn text into numbers and cannot answer.
pub(super) fn reads_only(name: &str) -> bool { let n = name.to_ascii_lowercase(); n.contains("embed") || n.contains("minilm") || n.rsplit('/').next().is_some_and(|n| n.starts_with("bge-") || n.starts_with("e5-")) }
pub(super) fn on(db: &Connection) -> bool { store::setting(db, "meaning").as_deref() != Some("0") }
pub(super) fn ready(db: &Connection) -> bool { on(db) && store::setting(db, MODEL).is_some() }
fn open(dir: &Path) -> R<Connection> {
    let db = Connection::open(dir.join("meaning.sqlite")).map_err(store::db_err)?;
    db.busy_timeout(Duration::from_secs(5)).map_err(store::db_err)?;
    db.execute_batch("PRAGMA journal_mode=WAL; PRAGMA secure_delete=ON; CREATE TABLE IF NOT EXISTS pieces(scope TEXT NOT NULL,item TEXT NOT NULL,place TEXT NOT NULL,sha TEXT NOT NULL,vector BLOB NOT NULL,PRIMARY KEY(scope,item,place)) STRICT, WITHOUT ROWID;").map_err(store::db_err)?;
    Ok(db)
}
fn unit(mut v: Vec<f32>) -> Option<Vec<f32>> {
    let length = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if !length.is_finite() || length <= 0.0 { return None }
    v.iter_mut().for_each(|x| *x /= length);
    Some(v)
}
fn pack(v: &[f32]) -> Vec<u8> { v.iter().flat_map(|x| x.to_le_bytes()).collect() }
/// Both sides have length one, so this is the cosine of the angle between them.
fn alike(a: &[f32], b: &[u8]) -> f32 {
    if b.len() != a.len() * 4 { return -1.0 }
    a.iter().zip(b.chunks_exact(4)).map(|(x, y)| x * f32::from_le_bytes([y[0], y[1], y[2], y[3]])).sum()
}
/// Files whose text says little about what a project does.
fn telling(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or("").to_lowercase();
    !["package-lock.json", "npm-shrinkwrap.json", "yarn.lock", "pnpm-lock.yaml", "cargo.lock", "poetry.lock", "composer.lock", "go.sum"].contains(&name.as_str()) && !name.contains(".min.") && ![".map", ".svg", ".csv", ".log"].iter().any(|e| name.ends_with(e))
}
fn pieces(path: &str, text: &str) -> Vec<Piece> {
    let lines: Vec<&str> = text.lines().collect();
    lines.chunks(LINES).enumerate().filter_map(|(i, part)| {
        let part = files::clip(&part.join("\n"), 1500);
        (part.trim().len() > 20).then(|| Piece { item: path.into(), place: (i * LINES + 1).to_string(), sha: files::sha(part.as_bytes()), text: format!("{path}\n{part}") })
    }).collect()
}
impl Inner {
    fn embedder(&self) -> R<Option<String>> {
        let mut names: Vec<_> = self.models()?.into_iter().filter(|m| reads_only(&m.name)).collect();
        names.sort_by(|a, b| (a.size, &a.name).cmp(&(b.size, &b.name)));
        // The one in use stays, so that nothing has to be read again.
        let used = store::setting(&*self.db()?, MODEL);
        names.sort_by_key(|m| used.as_ref() != Some(&m.name));
        Ok(names.into_iter().take(6).map(|m| m.name).find(|m| self.capabilities(m).is_ok_and(|(c, _)| c.iter().any(|c| c == "embedding"))))
    }
    fn embed(&self, model: &str, texts: &[String], question: bool, stop: Stop) -> R<Vec<Vec<f32>>> {
        // Nomic models are trained with a word that tells questions from contents.
        let texts: Vec<String> = texts.iter().map(|t| if model.contains("nomic") { format!("{}: {t}", if question { "search_query" } else { "search_document" }) } else { t.clone() }).collect();
        let found = chat_http::embed(self.endpoint, &json!({"model":model,"input":texts,"truncate":true,"keep_alive":"5m"}), stop)?;
        if found.len() != texts.len() { return Err("RESPONSE_INCOMPLETE") }
        found.into_iter().map(|v| unit(v).ok_or("RESPONSE_INCOMPLETE")).collect()
    }
    /// The places closest in meaning, best first.
    pub(super) fn near(&self, scope: &str, question: &str, limit: usize, stop: Stop) -> R<Vec<Near>> {
        let model = { let db = self.db()?; if !on(&db) { return Ok(vec![]) } match store::setting(&db, MODEL) { Some(m) => m, None => return Ok(vec![]) } };
        let question = files::clip(question.trim(), 1500);
        if question.is_empty() { return Ok(vec![]) }
        let asked = self.embed(&model, &[question], true, stop)?.remove(0);
        let db = open(&self.dir)?;
        let mut q = db.prepare("SELECT item,place,sha,vector FROM pieces WHERE scope=?1").map_err(store::db_err)?;
        let mut rows = q.query([scope]).map_err(store::db_err)?;
        let mut all = Vec::new();
        while let Some(r) = rows.next().map_err(store::db_err)? {
            let score = alike(&asked, r.get_ref(3).map_err(store::db_err)?.as_blob().map_err(|_| "ASSISTANT_STORE_DAMAGED")?);
            all.push(Near { item: r.get(0).map_err(store::db_err)?, place: r.get(1).map_err(store::db_err)?, sha: r.get(2).map_err(store::db_err)?, score });
        }
        all.sort_by(|a, b| b.score.total_cmp(&a.score));
        // Only what is about as close as the best one; the rest is just less far away.
        let least = all.first().map_or(1.0, |b| (b.score - 0.15).max(0.35));
        all.retain(|n| n.score >= least);
        all.truncate(limit);
        Ok(all)
    }
    /// Chats close to a question: id and the message that fits best.
    pub(super) fn near_chats(&self, question: &str, limit: usize, stop: Stop) -> R<Vec<(String, String)>> {
        let mut seen = HashSet::new();
        Ok(self.near("chat", question, 60, stop)?.into_iter().filter(|n| seen.insert(n.item.clone())).take(limit).map(|n| (n.item, n.place)).collect())
    }
    pub(super) fn forget_meaning(&self, scope: &str, item: Option<&str>) {
        if !self.dir.join("meaning.sqlite").exists() { return }
        if let Ok(db) = open(&self.dir) { let _ = db.execute("DELETE FROM pieces WHERE scope=?1 AND (?2 IS NULL OR item=?2)", params![scope, item]); }
    }
    /// Pieces of a project that fit a question, with their text as it is now.
    pub(super) fn meaning_in(&self, p: &Project, question: &str, stop: Stop) -> R<String> {
        let mut out = String::new();
        for n in self.near(&format!("file:{}", p.id), question, 12, stop)? {
            let Some(piece) = files::read_text(&p.root, &n.item).ok().and_then(|t| pieces(&n.item, &t).into_iter().find(|x| x.place == n.place && x.sha == n.sha)) else { continue };
            out.push_str(&format!("## {} from line {}\n{}\n\n", n.item, n.place, piece.text.split_once('\n').map_or("", |t| t.1)));
            if out.len() > 9000 { break }
        }
        Ok(if out.is_empty() { "Nothing similar was found. Not every file may have been read yet; search_code finds exact words.".into() } else { out })
    }
}
/// Adds what is new, replaces what changed and removes what is gone.
fn settle(db: &mut Connection, inner: &Inner, model: &str, scope: &str, wanted: Vec<Piece>, complete: bool, stop: Stop) -> R<usize> {
    let mut have: HashMap<(String, String), String> = HashMap::new();
    {
        let mut q = db.prepare("SELECT item,place,sha FROM pieces WHERE scope=?1").map_err(store::db_err)?;
        let rows = q.query_map([scope], |r| Ok(((r.get(0)?, r.get(1)?), r.get(2)?))).map_err(store::db_err)?;
        for r in rows { let (k, v) = r.map_err(store::db_err)?; have.insert(k, v); }
    }
    let mut missing = Vec::new();
    for w in wanted { if have.remove(&(w.item.clone(), w.place.clone())).as_ref() != Some(&w.sha) { missing.push(w) } }
    if complete {
        let t = db.transaction().map_err(store::db_err)?;
        for (item, place) in have.keys() { t.execute("DELETE FROM pieces WHERE scope=?1 AND item=?2 AND place=?3", params![scope, item, place]).map_err(store::db_err)?; }
        t.commit().map_err(store::db_err)?;
    }
    let mut added = 0;
    for part in missing.chunks(16) {
        if let Some(code) = stop() { return Err(code) }
        let vectors = inner.embed(model, &part.iter().map(|p| p.text.clone()).collect::<Vec<_>>(), false, stop)?;
        if let Some(code) = stop() { return Err(code) }
        let t = db.transaction().map_err(store::db_err)?;
        for (p, v) in part.iter().zip(vectors) { t.execute("INSERT OR REPLACE INTO pieces VALUES(?1,?2,?3,?4,?5)", params![scope, p.item, p.place, p.sha, pack(&v)]).map_err(store::db_err)?; added += 1 }
        t.commit().map_err(store::db_err)?;
    }
    Ok(added)
}
impl Assistant {
    /// One pass over chats and memories, and over project files when asked.
    /// It gives way as soon as the owner starts something.
    pub(super) fn read_meaning(&self, projects: bool, asked: bool) -> R<usize> {
        let inner = &self.inner;
        let looked = std::cell::Cell::new(std::time::Instant::now());
        let busy = || {
            if let Err(code) = (inner.fence)() { return Some(code) }
            if !inner.active.lock().unwrap_or_else(|e| e.into_inner()).is_empty() || !inner.db().is_ok_and(|db| on(&db)) { return Some("COMPUTER_BUSY") }
            if asked || looked.get().elapsed().as_secs() < 5 { return None }
            looked.set(std::time::Instant::now());
            self.defer_background().unwrap_or(Some("COMPUTER_BUSY"))
        };
        if !on(&*inner.db()?) { return Ok(0) }
        if let Some(code) = busy() { return Err(code) }
        let Some(model) = inner.embedder()? else { return Ok(0) };
        let mut index = open(&inner.dir)?;
        let used = store::setting(&*inner.db()?, MODEL);
        if used.as_ref() != Some(&model) {
            index.execute("DELETE FROM pieces", []).map_err(store::db_err)?;
            store::exec(&*inner.db()?, "INSERT INTO settings(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=?2", &[&MODEL, &model])?;
        }
        let gather = |sql: &str| -> R<Vec<Piece>> {
            Ok(store::rows(&*inner.db()?, sql, &[])?.into_iter().map(|r| {
                let get = |k: &str| r[k].as_str().unwrap_or("").to_owned();
                let text = files::clip(get("content").trim(), 1500);
                Piece { item: get("item"), place: get("place"), sha: files::sha(text.as_bytes()), text }
            }).filter(|p| p.text.len() > 3).collect())
        };
        let mut added = settle(&mut index, inner, &model, "memory", gather("SELECT id AS item,'' AS place,content FROM memories WHERE status='approved' AND superseded_by IS NULL")?, true, &busy)?;
        added += settle(&mut index, inner, &model, "chat", gather("SELECT m.conversation_id AS item,m.id AS place,c.title||': '||m.content AS content FROM messages m JOIN conversations c ON c.id=m.conversation_id WHERE m.status<>'streaming' AND m.content<>'' ORDER BY m.created_ms DESC LIMIT 20000")?, true, &busy)?;
        if !projects { return Ok(added) }
        let all = store::rows(&*inner.db()?, "SELECT id,path,EXISTS(SELECT 1 FROM conversations c WHERE c.project_id=projects.id AND c.updated_ms>?1) AS recent FROM projects WHERE archived=0", &[&(store::now_ms() - 30 * 86_400_000)])?;
        let known: HashSet<String> = all.iter().map(|p| format!("file:{}", p["id"].as_str().unwrap_or(""))).collect();
        let scopes: Vec<String> = { let mut q = index.prepare("SELECT DISTINCT scope FROM pieces WHERE scope LIKE 'file:%'").map_err(store::db_err)?; let r = q.query_map([], |r| r.get(0)).map_err(store::db_err)?; r.filter_map(Result::ok).collect() };
        for gone in scopes.iter().filter(|s| !known.contains(*s)) { index.execute("DELETE FROM pieces WHERE scope=?1", [gone]).map_err(store::db_err)?; }
        for p in all.iter().filter(|p| p["recent"] == 1) {
            // A folder that is not there now may be back later.
            let Ok(root) = files::root(p["path"].as_str().unwrap_or("")) else { continue };
            let mut wanted = Vec::new();
            files::each_text(&root, &|| busy().is_some(), &mut |path, text| if wanted.len() < PIECES && telling(path) { wanted.extend(pieces(path, text)) })?;
            wanted.truncate(PIECES);
            added += settle(&mut index, inner, &model, &format!("file:{}", p["id"].as_str().unwrap_or("")), wanted, true, &busy)?;
        }
        Ok(added)
    }
    /// Called every minute; the reading itself runs beside the scheduler.
    pub(super) fn watch_meaning(&self, minute: u64) {
        if !self.inner.reading.load(Ordering::Acquire) && matches!(self.defer_background(), Ok(None)) { self.start_meaning(minute % 20 == 2, false) }
    }
    /// `asked`: the owner turned it on just now, so a busy computer is no reason to wait.
    pub(super) fn start_meaning(&self, projects: bool, asked: bool) {
        if self.inner.reading.swap(true, Ordering::AcqRel) { return }
        let a = Assistant { inner: self.inner.clone() };
        let work = move || { let _ = a.read_meaning(projects, asked); a.inner.reading.store(false, Ordering::Release) };
        if std::thread::Builder::new().name("dakzo-meaning".into()).spawn(work).is_err() { self.inner.reading.store(false, Ordering::Release) }
    }
    pub(super) fn meaning_state(&self) -> R<Value> {
        let (on, used) = { let db = self.inner.db()?; (on(&db), store::setting(&db, MODEL)) };
        let count: i64 = if self.inner.dir.join("meaning.sqlite").exists() { open(&self.inner.dir)?.query_row("SELECT count(*) FROM pieces", [], |r| r.get(0)).map_err(store::db_err)? } else { 0 };
        let model = if on { self.inner.embedder().ok().flatten() } else { used };
        Ok(json!({"on":on,"model":model,"pieces":count,"reading":self.inner.reading.load(Ordering::Acquire)}))
    }
    /// Turning it off also deletes what was kept for it.
    pub(super) fn clear_meaning(&self) -> R<()> {
        store::exec(&*self.inner.db()?, "DELETE FROM settings WHERE key=?1", &[&MODEL])?;
        if self.inner.dir.join("meaning.sqlite").exists() { open(&self.inner.dir)?.execute("DELETE FROM pieces", []).map_err(store::db_err)?; }
        Ok(())
    }
    pub(super) fn related_chats(&self, query: &str) -> R<Value> {
        let inner = &self.inner;
        if query.trim().chars().count() < 3 || (inner.fence)().is_err() { return Ok(json!([])) }
        let began = std::time::Instant::now();
        let stop = || if began.elapsed().as_secs() > 20 { Some("TIMEOUT") } else { (inner.fence)().err() };
        // A missing or busy model must not get in the way of the word search.
        let ids: Vec<String> = inner.near_chats(query, 8, &stop).unwrap_or_default().into_iter().map(|n| n.0).collect();
        let all = store::by_ids(&*inner.db()?, &ids)?;
        Ok(all.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn closeness_and_pieces() {
        let (a, b, c) = (unit(vec![1.0, 1.0]).unwrap(), pack(&unit(vec![2.0, 2.0]).unwrap()), pack(&unit(vec![1.0, -1.0]).unwrap()));
        assert!((alike(&a, &b) - 1.0).abs() < 1e-6 && alike(&a, &c).abs() < 1e-6);
        assert_eq!(alike(&a, &b[..4]), -1.0, "numbers of another model never match");
        assert!(unit(vec![0.0]).is_none() && unit(vec![f32::NAN]).is_none());
        assert!(["nomic-embed-text:latest", "bge-m3", "x/bge-small", "all-minilm:l6"].iter().all(|n| reads_only(n)) && !reads_only("qwen2.5-coder:7b"));
        let text = (1..=90).map(|n| format!("line number {n}")).collect::<Vec<_>>().join("\n");
        assert_eq!(pieces("a.rs", &text).iter().map(|p| p.place.as_str()).collect::<Vec<_>>(), ["1", "41", "81"]);
        assert!(telling("src/a.rs") && !telling("Cargo.lock") && !telling("web/x.min.js"));
    }
}
