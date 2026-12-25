//! Finding things by what they mean. A small embedding model in the local
//! Ollama turns chats, memories and project files into numbers; similar
//! meanings lie close together. Only numbers and places are kept, in a file
//! of their own that can be deleted at any time and is not part of a backup.
//! What a search shows is always read again from the original.
use super::{chat_http, engine::Project, files, store::{self, R}, Assistant, Inner};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use std::{collections::{HashMap, HashSet}, path::Path, sync::atomic::Ordering, time::Duration};

/// Internal setting: the model the numbers on disk belong to.
pub(super) const MODEL: &str = "meaning:model";
const LINES: usize = 40;
/// A project has at most this many parts: about four million lines.
const PIECES: usize = 100_000;
type Stop<'a> = &'a dyn Fn() -> Option<&'static str>;

pub(super) struct Near { pub item: String, pub place: String, sha: String, pub score: f32 }
struct Piece { item: String, place: String, sha: String, text: String }

/// Models that turn text into numbers and cannot answer.
pub(super) fn reads_only(name: &str) -> bool { let n = name.to_ascii_lowercase(); n.contains("embed") || n.contains("minilm") || n.rsplit('/').next().is_some_and(|n| n.starts_with("bge-") || n.starts_with("e5-")) }
pub(super) fn on(db: &Connection) -> bool { store::setting(db, "meaning").as_deref() != Some("0") }
pub(super) fn ready(db: &Connection) -> bool { on(db) && store::setting(db, MODEL).is_some() }
fn open(dir: &Path) -> R<Connection> {
    let db = super::vault::connect(&dir.join("meaning.sqlite"))?;
    db.busy_timeout(Duration::from_secs(5)).map_err(store::db_err)?;
    db.execute_batch("PRAGMA journal_mode=WAL; PRAGMA secure_delete=ON; CREATE TABLE IF NOT EXISTS pieces(scope TEXT NOT NULL,item TEXT NOT NULL,place TEXT NOT NULL,sha TEXT NOT NULL,vector BLOB NOT NULL,PRIMARY KEY(scope,item,place)) STRICT, WITHOUT ROWID; CREATE TABLE IF NOT EXISTS files(scope TEXT NOT NULL,item TEXT NOT NULL,stamp TEXT NOT NULL,PRIMARY KEY(scope,item)) STRICT, WITHOUT ROWID; CREATE TABLE IF NOT EXISTS scopes(scope TEXT PRIMARY KEY,files INTEGER NOT NULL,cut INTEGER NOT NULL) STRICT;").map_err(store::db_err)?;
    Ok(db)
}
fn unit(mut v: Vec<f32>) -> Option<Vec<f32>> {
    let length = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if !length.is_finite() || length <= 0.0 { return None }
    v.iter_mut().for_each(|x| *x /= length);
    Some(v)
}
/// One byte for each number and how much one step means. A search reads all of
/// them, so a quarter of the size counts; the closeness changes by less than 0.01.
fn pack(v: &[f32]) -> Vec<u8> {
    let step = v.iter().fold(0f32, |m, x| m.max(x.abs())) / 127.0;
    step.to_le_bytes().into_iter().chain(v.iter().map(|x| (x / step.max(f32::MIN_POSITIVE)).round() as i8 as u8)).collect()
}
/// Both sides have length one, so this is the cosine of the angle between them.
fn alike(a: &[f32], b: &[u8]) -> f32 {
    if b.len() == a.len() + 4 && b.len() != a.len() * 4 { return f32::from_le_bytes([b[0], b[1], b[2], b[3]]) * a.iter().zip(&b[4..]).map(|(x, y)| x * f32::from(*y as i8)).sum::<f32>() }
    // Written by an earlier version.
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
    pub(super) fn embed(&self, model: &str, texts: &[String], question: bool, stop: Stop) -> R<Vec<Vec<f32>>> {
        // Nomic models are trained with a word that tells questions from contents.
        let texts: Vec<String> = texts.iter().map(|t| if model.contains("nomic") { format!("{}: {t}", if question { "search_query" } else { "search_document" }) } else { t.clone() }).collect();
        let found = chat_http::embed(self.endpoint, &json!({"model":model,"input":texts,"truncate":true,"keep_alive":self.stay(model)}), stop)?;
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
        // Best first and never more than asked for, however large the project is.
        let mut all: Vec<Near> = Vec::with_capacity(limit + 1);
        while let Some(r) = rows.next().map_err(store::db_err)? {
            let score = alike(&asked, r.get_ref(3).map_err(store::db_err)?.as_blob().map_err(|_| "ASSISTANT_STORE_DAMAGED")?);
            if all.len() == limit && all.last().is_some_and(|l| l.score >= score) { continue }
            let at = all.partition_point(|n| n.score >= score);
            all.insert(at, Near { item: r.get(0).map_err(store::db_err)?, place: r.get(1).map_err(store::db_err)?, sha: r.get(2).map_err(store::db_err)?, score });
            all.truncate(limit);
        }
        // Only what is about as close as the best one; the rest is just less far away.
        let least = all.first().map_or(1.0, |b| (b.score - 0.15).max(0.35));
        all.retain(|n| n.score >= least);
        Ok(all)
    }
    /// Chats close to a question: id and the message that fits best.
    pub(super) fn near_chats(&self, question: &str, limit: usize, stop: Stop) -> R<Vec<(String, String)>> {
        let mut seen = HashSet::new();
        Ok(self.near("chat", question, 60, stop)?.into_iter().filter(|n| seen.insert(n.item.clone())).take(limit).map(|n| (n.item, n.place)).collect())
    }
    pub(super) fn forget_meaning(&self, scope: &str, item: Option<&str>) {
        if !self.dir.join("meaning.sqlite").exists() { return }
        if let Ok(db) = open(&self.dir) { for t in ["pieces", "files"] { let _ = db.execute(&format!("DELETE FROM {t} WHERE scope=?1 AND (?2 IS NULL OR item=?2)"), params![scope, item]); } if item.is_none() { let _ = db.execute("DELETE FROM scopes WHERE scope=?1", [scope]); } }
    }
    /// Pieces of a project that fit a question, with their text as it is now.
    pub(super) fn meaning_in(&self, p: &Project, question: &str, stop: Stop) -> R<String> {
        let mut out = String::new();
        for n in self.near(&format!("file:{}", p.id), question, 12, stop)? {
            let Some(piece) = files::read_text(&p.root, &n.item).ok().and_then(|t| pieces(&n.item, &t).into_iter().find(|x| x.place == n.place && x.sha == n.sha)) else { continue };
            out.push_str(&format!("## {} from line {}\n{}\n\n", n.item, n.place, piece.text.split_once('\n').map_or("", |t| t.1)));
            if out.len() > 9000 { break }
        }
        // How much of the project the answer rests on.
        let (done, all, cut) = part_read(&open(&self.dir)?, &format!("file:{}", p.id))?;
        if done < all || cut { out.push_str(&format!("Only {done} of {all} files have been read for this so far; search_code finds exact words in all of them.\n")) }
        Ok(if out.is_empty() { "Nothing similar was found. search_code finds exact words.".into() } else { out })
    }
}
/// Files read for a project, all of its files, and whether it was too large.
fn part_read(db: &Connection, scope: &str) -> R<(i64, i64, bool)> {
    let done = db.query_row("SELECT count(*) FROM files WHERE scope=?1", [scope], |r| r.get(0)).map_err(store::db_err)?;
    let (all, cut) = db.query_row("SELECT files,cut FROM scopes WHERE scope=?1", [scope], |r| Ok((r.get(0)?, r.get::<_, i64>(1)? != 0))).optional().map_err(store::db_err)?.unwrap_or((done, false));
    Ok((done, all.max(done), cut))
}
/// The files of one project, the ones changed last first. What was read is
/// kept at once, so a stop costs nothing; unchanged files are not opened.
fn read_files(db: &mut Connection, inner: &Inner, model: &str, scope: &str, root: &Path, stop: Stop) -> R<usize> {
    let mut list: Vec<(String, u64, u128)> = Vec::new();
    let cut = files::walk_with(root, &|| stop().is_some(), &mut |path, _, meta| {
        if meta.len() <= files::MAX_READ && telling(path) { list.push((path.into(), meta.len(), meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos()))) }
        true
    })?;
    if let Some(code) = stop() { return Err(code) }
    list.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.0.cmp(&b.0)));
    let mut known: HashMap<String, String> = HashMap::new();
    { let mut q = db.prepare("SELECT item,stamp FROM files WHERE scope=?1").map_err(store::db_err)?; let rows = q.query_map([scope], |r| Ok((r.get(0)?, r.get(1)?))).map_err(store::db_err)?; for r in rows { let (k, v) = r.map_err(store::db_err)?; known.insert(k, v); } }
    if !cut {
        // Also parts of files that were never finished.
        let here: HashSet<&str> = list.iter().map(|f| f.0.as_str()).collect();
        let had: Vec<String> = { let mut q = db.prepare("SELECT DISTINCT item FROM pieces WHERE scope=?1 UNION SELECT item FROM files WHERE scope=?1").map_err(store::db_err)?; let r = q.query_map([scope], |r| r.get(0)).map_err(store::db_err)?; r.filter_map(Result::ok).collect() };
        let t = db.transaction().map_err(store::db_err)?;
        for gone in had.iter().filter(|h| !here.contains(h.as_str())) { for table in ["pieces", "files"] { t.execute(&format!("DELETE FROM {table} WHERE scope=?1 AND item=?2"), params![scope, gone]).map_err(store::db_err)?; } }
        t.commit().map_err(store::db_err)?;
    }
    let mut count: i64 = db.query_row("SELECT count(*) FROM pieces WHERE scope=?1", [scope], |r| r.get(0)).map_err(store::db_err)?;
    let note = |db: &Connection, full: bool| db.execute("INSERT INTO scopes VALUES(?1,?2,?3) ON CONFLICT(scope) DO UPDATE SET files=?2,cut=?3", params![scope, list.len() as i64, i64::from(full || cut)]).map(|_| ()).map_err(store::db_err);
    note(db, false)?;
    let (mut added, mut open, mut done): (usize, Vec<Piece>, Vec<(String, String)>) = (0, Vec::new(), Vec::new());
    let flush = |db: &mut Connection, open: &mut Vec<Piece>, done: &mut Vec<(String, String)>| -> R<()> {
        let mut made = Vec::new();
        for part in open.chunks(16) {
            if let Some(code) = stop() { return Err(code) }
            made.extend(inner.embed(model, &part.iter().map(|p| p.text.clone()).collect::<Vec<_>>(), false, stop)?);
        }
        if let Some(code) = stop() { return Err(code) }
        let t = db.transaction().map_err(store::db_err)?;
        for (p, v) in open.iter().zip(made) { t.execute("INSERT OR REPLACE INTO pieces VALUES(?1,?2,?3,?4,?5)", params![scope, p.item, p.place, p.sha, pack(&v)]).map_err(store::db_err)?; }
        for (item, stamp) in done.iter() { t.execute("INSERT OR REPLACE INTO files VALUES(?1,?2,?3)", params![scope, item, stamp]).map_err(store::db_err)?; }
        t.commit().map_err(store::db_err)?;
        open.clear();
        done.clear();
        Ok(())
    };
    let now = store::now_ms() as u128 * 1_000_000;
    let mut full = false;
    for (path, size, changed) in &list {
        // A file written this very moment may change again within the same tick.
        let stamp = if now < changed + 2_000_000_000 { String::new() } else { format!("{size}-{changed}") };
        if !stamp.is_empty() && known.get(path) == Some(&stamp) { continue }
        if let Some(code) = stop() { return Err(code) }
        let now = files::read_text(root, path).map(|t| pieces(path, &t)).unwrap_or_default();
        let mut have: HashMap<String, String> = HashMap::new();
        { let mut q = db.prepare_cached("SELECT place,sha FROM pieces WHERE scope=?1 AND item=?2").map_err(store::db_err)?; let rows = q.query_map([scope, path], |r| Ok((r.get(0)?, r.get(1)?))).map_err(store::db_err)?; for r in rows { let (k, v) = r.map_err(store::db_err)?; have.insert(k, v); } }
        let mut new = Vec::new();
        for p in now { match have.remove(&p.place) { Some(sha) if sha == p.sha => {} was => { if was.is_none() { count += 1 } new.push(p) } } }
        for place in have.keys() { db.execute("DELETE FROM pieces WHERE scope=?1 AND item=?2 AND place=?3", params![scope, path, place]).map_err(store::db_err)?; count -= 1 }
        if count > PIECES as i64 { full = true; break }
        added += new.len();
        open.extend(new);
        done.push((path.clone(), stamp));
        if open.len() >= 16 || done.len() >= 500 { flush(db, &mut open, &mut done)? }
    }
    flush(db, &mut open, &mut done)?;
    if full { note(db, true)? }
    Ok(added)
}
/// Adds what is new, replaces what changed and removes what is gone.
fn settle(db: &mut Connection, inner: &Inner, model: &str, scope: &str, wanted: Vec<Piece>, stop: Stop) -> R<usize> {
    let mut have: HashMap<(String, String), String> = HashMap::new();
    {
        let mut q = db.prepare("SELECT item,place,sha FROM pieces WHERE scope=?1").map_err(store::db_err)?;
        let rows = q.query_map([scope], |r| Ok(((r.get(0)?, r.get(1)?), r.get(2)?))).map_err(store::db_err)?;
        for r in rows { let (k, v) = r.map_err(store::db_err)?; have.insert(k, v); }
    }
    let mut missing = Vec::new();
    for w in wanted { if have.remove(&(w.item.clone(), w.place.clone())).as_ref() != Some(&w.sha) { missing.push(w) } }
    {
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
            index.execute_batch("DELETE FROM pieces; DELETE FROM files; DELETE FROM scopes;").map_err(store::db_err)?;
            store::exec(&*inner.db()?, "INSERT INTO settings(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=?2", &[&MODEL, &model])?;
        }
        let gather = |sql: &str| -> R<Vec<Piece>> {
            Ok(store::rows(&*inner.db()?, sql, &[])?.into_iter().map(|r| {
                let get = |k: &str| r[k].as_str().unwrap_or("").to_owned();
                let text = files::clip(get("content").trim(), 1500);
                Piece { item: get("item"), place: get("place"), sha: files::sha(text.as_bytes()), text }
            }).filter(|p| p.text.len() > 3).collect())
        };
        let mut added = settle(&mut index, inner, &model, "memory", gather("SELECT id AS item,'' AS place,content FROM memories WHERE status='approved' AND superseded_by IS NULL")?, &busy)?;
        added += settle(&mut index, inner, &model, "chat", gather("SELECT m.conversation_id AS item,m.id AS place,c.title||': '||m.content AS content FROM messages m JOIN conversations c ON c.id=m.conversation_id WHERE m.status<>'streaming' AND m.content<>'' ORDER BY m.created_ms DESC LIMIT 20000")?, &busy)?;
        if !projects { return Ok(added) }
        let all = store::rows(&*inner.db()?, "SELECT id,path,EXISTS(SELECT 1 FROM conversations c WHERE c.project_id=projects.id AND c.updated_ms>?1) AS recent FROM projects WHERE archived=0", &[&(store::now_ms() - 30 * 86_400_000)])?;
        let known: HashSet<String> = all.iter().map(|p| format!("file:{}", p["id"].as_str().unwrap_or(""))).collect();
        let scopes: Vec<String> = { let mut q = index.prepare("SELECT DISTINCT scope FROM pieces WHERE scope LIKE 'file:%'").map_err(store::db_err)?; let r = q.query_map([], |r| r.get(0)).map_err(store::db_err)?; r.filter_map(Result::ok).collect() };
        for gone in scopes.iter().filter(|s| !known.contains(*s)) { for t in ["pieces", "files", "scopes"] { index.execute(&format!("DELETE FROM {t} WHERE scope=?1"), [gone]).map_err(store::db_err)?; } }
        for p in all.iter().filter(|p| p["recent"] == 1) {
            // A folder that is not there now may be back later.
            let Ok(root) = files::root(p["path"].as_str().unwrap_or("")) else { continue };
            added += read_files(&mut index, inner, &model, &format!("file:{}", p["id"].as_str().unwrap_or("")), &root, &busy)?;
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
        let mut projects = Vec::new();
        if count > 0 {
            let names = store::rows(&*self.inner.db()?, "SELECT id,name FROM projects WHERE archived=0 ORDER BY name COLLATE NOCASE", &[])?;
            let db = open(&self.inner.dir)?;
            for p in &names { let (done, all, cut) = part_read(&db, &format!("file:{}", p["id"].as_str().unwrap_or("")))?; if all > 0 { projects.push(json!({"name":p["name"],"done":done,"all":all,"cut":cut})) } }
        }
        Ok(json!({"on":on,"model":model,"pieces":count,"projects":projects,"reading":self.inner.reading.load(Ordering::Acquire)}))
    }
    /// Turning it off also deletes what was kept for it.
    pub(super) fn clear_meaning(&self) -> R<()> {
        store::exec(&*self.inner.db()?, "DELETE FROM settings WHERE key=?1", &[&MODEL])?;
        if self.inner.dir.join("meaning.sqlite").exists() { open(&self.inner.dir)?.execute_batch("DELETE FROM pieces; DELETE FROM files; DELETE FROM scopes;").map_err(store::db_err)?; }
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
        // Rounded to one byte the closeness stays the same to two places; the
        // longer form of an earlier version still counts.
        let long: Vec<f32> = unit((0..768).map(|n| ((n * 37 % 101) as f32 - 50.0) / 50.0).collect()).unwrap();
        assert!((alike(&long, &pack(&long)) - 1.0).abs() < 0.01 && pack(&long).len() == 772);
        assert!((alike(&long, &long.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<_>>()) - 1.0).abs() < 1e-5);
        assert_eq!(alike(&a, &b[..4]), -1.0, "numbers of another model never match");
        assert!(unit(vec![0.0]).is_none() && unit(vec![f32::NAN]).is_none());
        assert!(["nomic-embed-text:latest", "bge-m3", "x/bge-small", "all-minilm:l6"].iter().all(|n| reads_only(n)) && !reads_only("qwen2.5-coder:7b"));
        let text = (1..=90).map(|n| format!("line number {n}")).collect::<Vec<_>>().join("\n");
        assert_eq!(pieces("a.rs", &text).iter().map(|p| p.place.as_str()).collect::<Vec<_>>(), ["1", "41", "81"]);
        assert!(telling("src/a.rs") && !telling("Cargo.lock") && !telling("web/x.min.js"));
    }
}
