//! Imports chats the owner selects from a ChatGPT or Claude data export in
//! Downloads. Only the shown branch of each chat is read. Secrets are redacted
//! before anything is stored, and a chat that is already here is not added twice.
//! Pictures and documents inside the export come along with their message; what
//! the export only names stays a note.
use super::{files, redact, store::{self, R}, Assistant};
use rusqlite::OptionalExtension;
use serde::de::{DeserializeSeed, Deserializer as _, SeqAccess, Visitor};
use serde_json::{json, Value};
use std::{collections::{HashMap, HashSet}, io::{BufReader, Read}, path::{Path, PathBuf}};

/// Unpacked size limit for one export file, against damaged or hostile archives.
const LIMIT: u64 = 1 << 30;
const NOT_INCLUDED: &str = "[File not imported]";

/// A file that belongs to a message: its name, where the archive keeps it, or
/// its text if the export holds only that.
#[derive(Clone, Default, Debug, PartialEq)]
struct Part { id: String, name: String, text: Option<String>, marked: bool }
#[derive(Default)]
struct Message { user: bool, text: String, at: i64, files: Vec<Part> }
struct Chat { source: &'static str, key: String, title: String, created: i64, updated: i64, messages: Vec<Message>, redacted: bool, digest: String }
/// At most so much comes along with one import.
const FILES_ROOM: usize = 1 << 30;
const FILES_EACH: usize = 200;

/// The files inside an export archive, found by the number ChatGPT gave them.
pub(super) struct Inside { zip: Option<zip::ZipArchive<BufReader<std::fs::File>>>, names: Vec<String>, taken: usize }
impl Inside {
    fn open(path: &Path) -> Self {
        let zip = if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("json")) { None } else { std::fs::File::open(path).ok().and_then(|f| zip::ZipArchive::new(BufReader::new(f)).ok()) };
        let names = zip.as_ref().map(|z| z.file_names().filter_map(|n| n.ok().map(|n| n.into_owned())).filter(|n| !n.ends_with('/')).collect()).unwrap_or_default();
        Self { zip, names, taken: 0 }
    }
    fn place(&self, p: &Part) -> Option<&String> {
        if p.id.len() < 6 { return None }
        self.names.iter().find(|n| n.rsplit('/').next().unwrap_or("").strip_prefix(p.id.as_str()).is_some_and(|rest| !rest.starts_with(|c: char| c.is_ascii_alphanumeric())))
    }
    fn has(&self, p: &Part) -> bool { p.text.as_ref().is_some_and(|t| !t.trim().is_empty()) || self.place(p).is_some() }
    fn read(&mut self, p: &Part) -> Option<(String, Vec<u8>)> {
        if let Some(t) = p.text.as_ref().filter(|t| !t.trim().is_empty()) { return Some((if p.name.is_empty() { "text.txt".into() } else { p.name.clone() }, t.clone().into_bytes())) }
        let place = self.place(p)?.clone();
        let own = place.rsplit('/').next().unwrap_or("").to_owned();
        let mut bytes = Vec::new();
        // The size an archive claims is not believed.
        self.zip.as_mut()?.by_name(&place).ok()?.take(super::MAX_ATTACHMENT as u64 + 1).read_to_end(&mut bytes).ok()?;
        self.taken += bytes.len();
        if bytes.is_empty() || bytes.len() > super::MAX_ATTACHMENT || self.taken > FILES_ROOM { return None }
        let name = if !p.name.is_empty() { p.name.clone() } else { let n = own[p.id.len()..].trim_start_matches(['-', '_']); if n.is_empty() || n.starts_with('.') { format!("picture{n}") } else { n.into() } };
        Some((name, bytes))
    }
}
/// What a message says once its files are known: a note stands only for those
/// that could not be brought along.
fn shown(m: &Message, here: &dyn Fn(&Part) -> bool) -> String {
    if m.files.is_empty() { return m.text.clone() }
    let mut text = m.text.clone();
    for p in &m.files {
        let note = if here(p) { String::new() } else if p.name.is_empty() { NOT_INCLUDED.to_owned() } else { format!("[File not imported: {}]", redact::redact(&p.name)) };
        if p.marked { text = text.replacen(NOT_INCLUDED, if note.is_empty() { "\u{0}" } else { "\u{1}" }, 1).replace('\u{1}', &note.replace(NOT_INCLUDED, "\u{2}")) } else if !note.is_empty() { text = format!("{text}\n\n{note}") }
    }
    let text = text.replace('\u{2}', NOT_INCLUDED);
    // The place of a file that came along disappears with its line.
    let mut text = text.lines().filter(|l| l.trim() != "\u{0}").collect::<Vec<_>>().join("\n").replace('\u{0}', "").trim().to_owned();
    while text.contains("\n\n\n") { text = text.replace("\n\n\n", "\n\n") }
    text
}

/// Hands each element of the outer JSON list to `each` without keeping the rest.
struct Each<'a>(&'a mut dyn FnMut(Value));
impl<'de> DeserializeSeed<'de> for Each<'_> {
    type Value = ();
    fn deserialize<D: serde::Deserializer<'de>>(self, d: D) -> Result<(), D::Error> { d.deserialize_seq(self) }
}
impl<'de> Visitor<'de> for Each<'_> {
    type Value = ();
    fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result { f.write_str("a list of chats") }
    fn visit_seq<A: SeqAccess<'de>>(self, mut list: A) -> Result<(), A::Error> {
        while let Some(v) = list.next_element::<Value>()? { (self.0)(v) }
        Ok(())
    }
}
fn list(from: impl Read, each: &mut dyn FnMut(Chat)) -> R<()> {
    let mut d = serde_json::Deserializer::from_reader(BufReader::new(from.take(LIMIT)));
    let mut take = |v: Value| if let Some(c) = chat(&v) { each(c) };
    d.deserialize_seq(Each(&mut take)).and_then(|_| d.end()).map_err(|_| "IMPORT_NOT_RECOGNISED")
}
fn export(path: &Path, each: &mut dyn FnMut(Chat)) -> R<()> {
    let open = || std::fs::File::open(path).map_err(|_| "NOT_FOUND");
    if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("json")) { return list(open()?, each) }
    let mut z = zip::ZipArchive::new(BufReader::new(open()?)).map_err(|_| "IMPORT_NOT_RECOGNISED")?;
    // Large exports are split into conversations-000.json and so on.
    let mut names: Vec<String> = z.file_names().filter_map(|n| n.ok().map(|n| n.into_owned())).filter(|n| { let n = n.rsplit('/').next().unwrap_or(""); n.starts_with("conversations") && n.ends_with(".json") }).collect();
    names.sort();
    if names.is_empty() { return Err("IMPORT_NOT_RECOGNISED") }
    for n in names { list(z.by_name(&n).map_err(|_| "IMPORT_NOT_RECOGNISED")?, each)? }
    Ok(())
}

fn seconds(v: &Value) -> i64 { v.as_f64().filter(|s| *s > 0.0 && *s < 1e11).map_or(0, |s| (s * 1000.0) as i64) }
/// `2025-01-31T10:20:30.123456Z`, always UTC in these exports.
fn iso(v: &Value) -> i64 {
    let read = |s: &str| -> Option<i64> {
        let n = |a: usize, b: usize| s.get(a..b)?.parse::<i64>().ok();
        let (y, m, d) = (n(0, 4)?, n(5, 7)?, n(8, 10)?);
        if !(1970..=9999).contains(&y) || !(1..=12).contains(&m) || !(1..=31).contains(&d) { return None }
        // Days since 1970, counting years from March so leap days come last.
        let (y, m) = if m > 2 { (y, m - 3) } else { (y - 1, m + 9) };
        let days = 365 * y + y / 4 - y / 100 + y / 400 + (153 * m + 2) / 5 + d - 1 - 719_468;
        Some((days * 86_400 + n(11, 13)? * 3600 + n(14, 16)? * 60 + n(17, 19)?) * 1000)
    };
    v.as_str().and_then(read).unwrap_or(0)
}
fn chat(v: &Value) -> Option<Chat> {
    let text = |v: &Value| v.as_str().unwrap_or("").to_owned();
    let (source, key, title, created, updated, raw) = if v["mapping"].is_object() {
        let key = v["conversation_id"].as_str().or(v["id"].as_str()).unwrap_or("").to_owned();
        ("ChatGPT", key, text(&v["title"]), seconds(&v["create_time"]), seconds(&v["update_time"]), chatgpt(v))
    } else if v["chat_messages"].is_array() {
        ("Claude", text(&v["uuid"]), text(&v["name"]), iso(&v["created_at"]), iso(&v["updated_at"]), claude(v))
    } else { return None };
    let (mut redacted, mut messages) = (false, Vec::<Message>::new());
    let mut clean = |t: &str| { let c = redact::redact(t.trim()); redacted |= c != t.trim(); c };
    // A picture that a tool of the assistant made belongs to the next answer.
    let mut waiting: Vec<Part> = Vec::new();
    for mut m in raw {
        let body = clean(&m.text);
        if body.is_empty() {
            match messages.last_mut() { Some(last) if last.user == m.user => last.files.append(&mut m.files), _ => waiting.append(&mut m.files) }
            continue;
        }
        if !m.user { m.files.append(&mut waiting) }
        match messages.last_mut() {
            Some(last) if last.user == m.user => { last.text.push_str("\n\n"); last.text.push_str(&body); last.files.append(&mut m.files) }
            _ => messages.push(Message { text: body, ..m }),
        }
    }
    if let Some(last) = messages.last_mut() { last.files.append(&mut waiting) }
    let title: String = clean(&title).split_whitespace().collect::<Vec<_>>().join(" ").chars().take(100).collect();
    let digest = digest(messages.iter().map(|m| (m.user, m.text.as_str())));
    let key = if key.is_empty() || key.len() > 200 { digest.clone() } else { key };
    Some(Chat { source, key, title, created, updated: updated.max(created), messages, redacted, digest })
}
fn digest<'a>(messages: impl Iterator<Item = (bool, &'a str)>) -> String { files::sha(json!(messages.collect::<Vec<_>>()).to_string().as_bytes()) }

/// The branch that was open in ChatGPT, oldest message first.
fn chatgpt(v: &Value) -> Vec<Message> {
    let nodes = &v["mapping"];
    let newest = || nodes.as_object()?.iter().filter(|(_, n)| n["children"].as_array().is_none_or(Vec::is_empty))
        .max_by_key(|(_, n)| seconds(&n["message"]["create_time"])).map(|(k, _)| k.as_str());
    let mut at = v["current_node"].as_str().filter(|k| nodes[*k].is_object()).or_else(newest);
    let (mut seen, mut out) = (HashSet::new(), Vec::new());
    while let Some(id) = at.filter(|k| seen.insert(k.to_string())) {
        let (m, parent) = (&nodes[id]["message"], nodes[id]["parent"].as_str());
        at = parent;
        let role = m["author"]["role"].as_str().unwrap_or("");
        let to_tool = m["recipient"].as_str().is_some_and(|r| r != "all");
        let shown = matches!(m["content"]["content_type"].as_str(), Some("text" | "multimodal_text")) && m["metadata"]["is_visually_hidden_from_conversation"] != true;
        let mut files: Vec<Part> = m["content"]["parts"].as_array().into_iter().flatten().filter(|p| !p.is_string() && !p["text"].is_string()).map(|p| Part { id: p["asset_pointer"].as_str().and_then(|a| a.rsplit("://").next()).unwrap_or("").into(), marked: true, ..Part::default() }).collect();
        if role == "tool" && shown && !files.is_empty() { for f in &mut files { f.marked = false } out.push(Message { user: false, text: String::new(), at: seconds(&m["create_time"]), files }); continue }
        if !matches!(role, "user" | "assistant") || to_tool || !shown { continue }
        for a in m["metadata"]["attachments"].as_array().into_iter().flatten() {
            let (id, name) = (a["id"].as_str().unwrap_or(""), a["name"].as_str().unwrap_or(""));
            match files.iter_mut().find(|f| !id.is_empty() && f.id == id) { Some(f) => f.name = name.into(), None => files.push(Part { id: id.into(), name: name.into(), ..Part::default() }) }
        }
        let parts: Vec<&str> = m["content"]["parts"].as_array().into_iter().flatten().map(|p| match p { Value::String(s) => s.as_str(), _ => p["text"].as_str().unwrap_or(NOT_INCLUDED) }).collect();
        out.push(Message { user: role == "user", text: parts.join("\n"), at: seconds(&m["create_time"]), files });
    }
    out.reverse();
    out
}
fn claude(v: &Value) -> Vec<Message> {
    v["chat_messages"].as_array().into_iter().flatten().filter_map(|m| {
        let user = match m["sender"].as_str()? { "human" => true, "assistant" => false, _ => return None };
        let mut parts: Vec<&str> = m["content"].as_array().into_iter().flatten().filter(|p| p["type"] == "text").filter_map(|p| p["text"].as_str()).collect();
        if parts.is_empty() { parts.extend(m["text"].as_str()) }
        let files: Vec<Part> = ["attachments", "files"].iter().filter_map(|k| m[*k].as_array()).flatten().map(|f| Part { id: f["file_uuid"].as_str().or(f["id"].as_str()).unwrap_or("").into(), name: f["file_name"].as_str().unwrap_or("").into(), text: f["extracted_content"].as_str().map(str::to_owned), marked: true }).collect();
        parts.extend(std::iter::repeat_n(NOT_INCLUDED, files.len()));
        Some(Message { user, text: parts.join("\n\n"), at: iso(&m["created_at"]), files })
    }).collect()
}

fn export_name(name: &str) -> bool { let n = name.to_ascii_lowercase(); (n.ends_with(".zip") || n.ends_with(".json")) && !name.contains(['/', '\\', ':']) }
fn find(name: &str) -> R<PathBuf> {
    if !export_name(name) { return Err("NOT_FOUND") }
    let path = super::upkeep::downloads()?.join(name);
    if std::fs::symlink_metadata(&path).is_ok_and(|m| m.is_file()) { Ok(path) } else { Err("NOT_FOUND") }
}

impl Assistant {
    /// ZIP and JSON files in Downloads, newest first. Nothing is opened yet.
    pub(super) fn import_files(&self) -> R<Value> {
        let mut all: Vec<Value> = std::fs::read_dir(super::upkeep::downloads()?).map_err(|_| "DOWNLOADS_UNAVAILABLE")?.flatten().filter_map(|e| {
            let (name, meta) = (e.file_name().into_string().ok()?, e.metadata().ok()?);
            if !meta.is_file() || !export_name(&name) { return None }
            let modified = meta.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_millis() as i64;
            Some(json!({"name":name,"size":meta.len(),"modified_ms":modified}))
        }).collect();
        all.sort_by_key(|f| std::cmp::Reverse(f["modified_ms"].as_i64()));
        all.truncate(50);
        Ok(all.into())
    }
    /// `new`, `same` or `changed` against what was imported before; `files` if
    /// only its files are missing here.
    fn import_state(&self, c: &Chat, inside: &Inside) -> R<&'static str> {
        let db = self.inner.db()?;
        let (same, any): (bool, bool) = db.query_row("SELECT COALESCE(MAX(digest=?3),0),COUNT(*)>0 FROM imports WHERE source=?1 AND external_id=?2", [c.source, &c.key, &c.digest], |r| Ok((r.get(0)?, r.get(1)?))).map_err(store::db_err)?;
        if same && c.messages.iter().flat_map(|m| &m.files).any(|p| inside.has(p)) && db.query_row("SELECT NOT EXISTS(SELECT 1 FROM attachments a JOIN imports i ON i.conversation_id=a.conversation_id WHERE i.source=?1 AND i.external_id=?2 AND i.digest=?3)", [c.source, &c.key, &c.digest], |r| r.get(0)).map_err(store::db_err)? { return Ok("files") }
        Ok(if same { "same" } else if any { "changed" } else { "new" })
    }
    pub(super) fn import_preview(&self, name: &str) -> R<Value> { self.preview_export(&find(name)?) }
    pub(super) fn preview_export(&self, path: &Path) -> R<Value> {
        let mut found: HashMap<String, Value> = HashMap::new();
        let (mut empty, mut failed) = (0, None);
        let inside = Inside::open(path);
        export(path, &mut |c| {
            if c.messages.is_empty() { empty += 1; return }
            match self.import_state(&c, &inside) {
                Ok(state) => { found.insert(format!("{}:{}", c.source, c.key), json!({"key":c.key,"source":c.source,"title":c.title,"messages":c.messages.len(),"updated_ms":c.updated,"redacted":c.redacted,"state":state,"files":c.messages.iter().flat_map(|m| &m.files).filter(|p| inside.has(p)).count(),"missing":c.messages.iter().flat_map(|m| &m.files).filter(|p| !inside.has(p)).count()})); }
                Err(code) => failed = Some(code),
            }
        })?;
        if let Some(code) = failed { return Err(code) }
        if found.is_empty() { return Err("IMPORT_NOT_RECOGNISED") }
        let mut chats: Vec<Value> = found.into_values().collect();
        chats.sort_by_key(|c| std::cmp::Reverse(c["updated_ms"].as_i64()));
        Ok(json!({"chats":chats,"empty":empty}))
    }
    pub(super) fn import_chats(&self, name: &str, keys: &[String], project: Option<&str>) -> R<Value> { self.import_export(&find(name)?, name, keys, project) }
    pub(super) fn import_export(&self, path: &Path, name: &str, keys: &[String], project: Option<&str>) -> R<Value> {
        let wanted: HashSet<&str> = keys.iter().map(String::as_str).collect();
        if wanted.is_empty() { return Err("IMPORT_NOTHING_SELECTED") }
        let (mut added, mut skipped, mut failed, mut files) = (0, 0, None, 0);
        let mut inside = Inside::open(path);
        export(path, &mut |c| {
            if failed.is_some() || c.messages.is_empty() || !wanted.contains(c.key.as_str()) { return }
            match self.import_one(name, &c, project, &mut inside) { Ok((new, n)) => { files += n; if new { added += 1 } else if n == 0 { skipped += 1 } } Err(code) => failed = Some(code) }
        })?;
        if let Some(code) = failed { return Err(code) }
        Ok(json!({"added":added,"skipped":skipped,"files":files}))
    }
    /// Whether the chat is new here, and how many files came with it.
    fn import_one(&self, file: &str, c: &Chat, project: Option<&str>, inside: &mut Inside) -> R<(bool, usize)> {
        let state = self.import_state(c, inside)?;
        if state == "same" { return Ok((false, 0)) }
        // Everything is read and written first; a failure leaves nothing behind.
        let dir = self.inner.dir.join("attachments");
        let mut written: Vec<String> = Vec::new();
        let done = self.store_chat(file, c, project, inside, state, &dir, &mut written);
        if done.is_err() { for id in &written { let _ = std::fs::remove_file(dir.join(id)); } }
        done.map(|new| (new, written.len()))
    }
    #[allow(clippy::too_many_arguments)]
    fn store_chat(&self, file: &str, c: &Chat, project: Option<&str>, inside: &mut Inside, state: &str, dir: &Path, written: &mut Vec<String>) -> R<bool> {
        struct File { id: String, name: String, mime: &'static str, kind: &'static str, size: i64, sha: String }
        let mut redacted = c.redacted;
        let (mut texts, mut parts): (Vec<String>, Vec<Vec<File>>) = (Vec::new(), Vec::new());
        for m in &c.messages {
            let (mut here, mut got): (Vec<File>, Vec<Part>) = (Vec::new(), Vec::new());
            for p in &m.files {
                if written.len() >= FILES_EACH { break }
                let Some((name, bytes)) = inside.read(p) else { continue };
                let Ok(name) = super::file_name(&redact::redact(&name)) else { continue };
                let (kind, found) = super::sniff(&bytes);
                let bytes = if kind == "text" { let t = String::from_utf8(bytes).unwrap_or_default(); let clean = redact::redact(&t); redacted |= clean != t; clean.into_bytes() } else { bytes };
                got.push(p.clone());
                let sha = files::sha(&bytes);
                // The same picture twice in one message is kept once.
                if here.iter().any(|f| f.sha == sha) { continue }
                let id = store::id();
                std::fs::create_dir_all(dir).map_err(|_| "ATTACHMENT_WRITE_FAILED")?;
                written.push(id.clone());
                super::vault::write(&dir.join(&id), &bytes).map_err(|_| "ATTACHMENT_WRITE_FAILED")?;
                here.push(File { id, name, mime: found.unwrap_or(if kind == "text" { "text/plain" } else { "application/octet-stream" }), kind, size: bytes.len() as i64, sha });
            }
            texts.push(shown(m, &|p| got.contains(p)));
            parts.push(here);
        }
        let (db, now) = (self.inner.db()?, store::now_ms());
        let t = db.unchecked_transaction().map_err(store::db_err)?;
        let keep = |conversation: &str, message: &str, all: &[File]| -> R<()> { for f in all { store::exec(&t, "INSERT INTO attachments(id,conversation_id,message_id,name,mime,kind,size,sha256,created_ms) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)", &[&f.id, &conversation, &message, &f.name, &f.mime, &f.kind, &f.size, &f.sha, &now])?; } Ok(()) };
        if state == "files" {
            // The chat came earlier without its files: each goes to its message,
            // if that message still says what the export says.
            let id: String = t.query_row("SELECT conversation_id FROM imports WHERE source=?1 AND external_id=?2 AND digest=?3", [c.source, &c.key, &c.digest], |r| r.get(0)).map_err(store::db_err)?;
            let old = store::rows(&t, "SELECT id,role,content FROM messages WHERE conversation_id=?1 ORDER BY rowid", &[&id])?;
            for (n, m) in c.messages.iter().enumerate() {
                let Some(o) = old.get(n).filter(|o| (o["role"] == "user") == m.user && (o["content"].as_str() == Some(&m.text) || o["content"].as_str() == Some(&shown(m, &|_| false)))) else { return Err("IMPORT_CHAT_CHANGED") };
                let at = o["id"].as_str().unwrap_or("");
                if parts[n].is_empty() { continue }
                store::one(&t, "UPDATE messages SET content=?2 WHERE id=?1", &[&at, &texts[n]])?;
                keep(&id, at, &parts[n])?;
            }
            store::exec(&t, "UPDATE imports SET redacted=MAX(redacted,?2) WHERE conversation_id=?1", &[&id, &redacted])?;
            t.commit().map_err(store::db_err)?;
            return Ok(false);
        }
        let id = store::id();
        let when = |at: i64| if at > 0 && at < now { at } else { now };
        let title = if c.title.is_empty() { super::auto_title(&c.messages[0].text) } else { c.title.clone() };
        store::exec(&t, "INSERT INTO conversations(id,project_id,title,title_auto,created_ms,updated_ms) VALUES(?1,?2,?3,0,?4,?5)", &[&id, &project, &title, &when(c.created), &when(c.updated)])?;
        let mut parent: Option<String> = None;
        for ((m, text), all) in c.messages.iter().zip(&texts).zip(&parts) {
            let next = store::id();
            store::exec(&t, "INSERT INTO messages(id,conversation_id,parent_id,role,content,status,created_ms) VALUES(?1,?2,?3,?4,?5,'done',?6)", &[&next, &id, &parent, &if m.user { "user" } else { "assistant" }, text, &when(m.at)])?;
            keep(&id, &next, all)?;
            parent = Some(next);
        }
        store::exec(&t, "UPDATE conversations SET leaf_id=?2 WHERE id=?1", &[&id, &parent])?;
        store::exec(&t, "INSERT INTO imports VALUES(?1,?2,?3,?4,?5,?6,?7)", &[&c.source, &c.key, &c.digest, &id, &file, &redacted, &now])?;
        // Read back what was stored before keeping it.
        let stored = store::branch(&t, &id, None)?;
        if digest(stored.iter().map(|m| (m["role"] == "user", m["content"].as_str().unwrap_or("")))) != digest(c.messages.iter().zip(&texts).map(|(m, x)| (m.user, x.as_str()))) || stored.iter().map(|m| m["attachments"].as_array().map_or(0, Vec::len)).sum::<usize>() != written.len() { return Err("IMPORT_FAILED") }
        for f in parts.iter().flatten() { if super::vault::read(&dir.join(&f.id)).map(|b| files::sha(&b)).ok().as_ref() != Some(&f.sha) { return Err("IMPORT_FAILED") } }
        t.commit().map_err(store::db_err)?;
        Ok(true)
    }
}
/// Where an imported chat came from, for display beside it.
pub(super) fn origin(db: &rusqlite::Connection, conversation: &str) -> R<Option<Value>> {
    db.query_row("SELECT source,file,redacted,created_ms FROM imports WHERE conversation_id=?1", [conversation], |r| Ok(json!({"source":r.get::<_, String>(0)?,"file":r.get::<_, String>(1)?,"redacted":r.get::<_, bool>(2)?,"created_ms":r.get::<_, i64>(3)?}))).optional().map_err(store::db_err)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn times_in_exports_become_milliseconds() {
        assert_eq!(iso(&json!("1970-01-02T00:00:01.5Z")), 86_401_000);
        assert_eq!(iso(&json!("2024-02-29T12:00:00Z")), 1_709_208_000_000);
        assert_eq!((iso(&json!("yesterday")), iso(&json!("٢٠٢٤-٠١-٠١")), seconds(&json!(1.5)), seconds(&json!(null))), (0, 0, 1500, 0));
    }
    #[test]
    fn a_zip_export_is_read_across_its_numbered_parts() {
        let path = std::env::temp_dir().join(format!("dakzo-export-{}.zip", store::id()));
        let mut z = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        for (name, body) in [("x/conversations-001.json", json!([{"uuid":"2","name":"B","chat_messages":[]}])), ("x/conversations-000.json", json!([{"uuid":"1","name":"A","chat_messages":[]}, 5])), ("x/user.json", json!({"email":"private"}))] {
            z.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
            std::io::Write::write_all(&mut z, body.to_string().as_bytes()).unwrap();
        }
        z.finish().unwrap();
        let mut titles = Vec::new();
        export(&path, &mut |c| titles.push(c.title)).unwrap();
        assert_eq!(titles, ["A", "B"]);
        std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn only_the_open_branch_and_visible_text_are_read() {
        let m = |role: &str, kind: &str, text: &str| json!({"author":{"role":role},"content":{"content_type":kind,"parts":[text]},"create_time":1.0});
        let v = json!({"id":"x","title":"T","mapping":{
            "root":{"message":null,"parent":null,"children":["s"]},
            "s":{"message":m("system","text","hidden rules"),"parent":"root","children":["u"]},
            "u":{"message":{"author":{"role":"user"},"content":{"content_type":"multimodal_text","parts":[{"asset_pointer":"file"},"Look"]}},"parent":"s","children":["old","think"]},
            "old":{"message":m("assistant","text","rejected answer"),"parent":"u","children":[]},
            "think":{"message":m("assistant","thoughts","private"),"parent":"u","children":["a"]},
            "a":{"message":m("assistant","text","Good"),"parent":"think","children":["b"]},
            "b":{"message":m("assistant","text","password=hunter2hunter2"),"parent":"a","children":[]}},"current_node":"b"});
        let c = chat(&v).unwrap();
        assert_eq!((c.messages.len(), c.redacted), (2, true));
        assert_eq!(c.messages[0].text, "[File not imported]\nLook");
        assert!(c.messages[1].text.starts_with("Good\n\n") && !c.messages[1].text.contains("hunter2"));
        let circle = json!({"id":"y","mapping":{"a":{"message":m("user","text","Hi"),"parent":"b"},"b":{"message":m("assistant","text","Yo"),"parent":"a"}},"current_node":"b"});
        assert_eq!(chat(&circle).unwrap().messages.len(), 2);
        assert!(chat(&json!({"other":1})).is_none() && chat(&json!("text")).is_none());
    }
}
