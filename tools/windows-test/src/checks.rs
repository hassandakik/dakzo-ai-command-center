//! Reads what the isolated DAKZO copy actually recorded. Nothing here writes to its data.
use rusqlite::{Connection, OpenFlags};
use sha2::{Digest, Sha256};
use std::{path::{Path, PathBuf}, process::Command};

pub enum Measured { Pass(String), Fail(String) }
use Measured::{Fail, Pass};
pub const FAKE_SECRET: &str = "sk-dakzo-fake-9f27c1d4e8";
pub const DATA: &str = "dakzo-development-data-v1";

pub fn when(ok: bool, yes: impl Into<String>, no: impl Into<String>) -> Measured { if ok { Pass(yes.into()) } else { Fail(no.into()) } }
pub fn sha256(path: &Path) -> Option<String> {
    let mut hash = Sha256::new();
    std::io::copy(&mut std::fs::File::open(path).ok()?, &mut hash).ok()?;
    Some(hash.finalize().iter().map(|b| format!("{b:02x}")).collect())
}
/// Every listed file must exist with the listed hash.
pub fn package(dir: &Path) -> Measured {
    let Ok(list) = std::fs::read_to_string(dir.join("SHA256SUMS")) else { return Fail("The file list SHA256SUMS is missing.".into()) };
    let mut count = 0;
    for line in list.lines().filter(|l| !l.trim().is_empty()) {
        let Some((hash, name)) = line.split_once("  ") else { return Fail("The file list is damaged.".into()) };
        if name.contains("..") || Path::new(name).is_absolute() { return Fail("The file list is damaged.".into()) }
        if sha256(&dir.join(name)).as_deref() != Some(hash) { return Fail(format!("{name} is missing or was changed.")) }
        count += 1;
    }
    when(count > 0, format!("All {count} files match their recorded SHA-256."), "The file list is empty.")
}
pub struct App { pub dir: PathBuf, pub project: PathBuf }
impl App {
    pub fn data(&self) -> PathBuf { self.dir.join(DATA) }
    fn db(&self) -> Result<Connection, String> {
        Connection::open_with_flags(self.data().join("assistant/assistant.sqlite"), OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(|_| "DAKZO has not created its data yet.".to_string())
    }
    fn number(&self, sql: &str) -> Result<i64, String> {
        self.db()?.query_row(sql, [], |r| r.get(0)).map_err(|_| "DAKZO's records could not be read.".to_string())
    }
    fn count(&self, sql: &str, yes: &str, no: &str) -> Measured {
        match self.number(sql) { Ok(0) => Fail(no.into()), Ok(n) => Pass(yes.replace("{n}", &n.to_string())), Err(e) => Fail(e) }
    }
    pub fn started(&self) -> Measured {
        let status = std::fs::read_to_string(self.data().join("startup-status.txt")).unwrap_or_default();
        when(status.trim() == "ready", "DAKZO reported: ready.", if status.is_empty() { "DAKZO has not reported that it is ready.".into() } else { format!("DAKZO reported: {}.", status.trim()) })
    }
    pub fn chat(&self) -> Measured {
        self.count("SELECT count(*) FROM runs r JOIN messages m ON m.id=r.message_id WHERE r.status='completed' AND length(m.content)>0 AND EXISTS(SELECT 1 FROM activities a WHERE a.run_id=r.id AND a.ended_ms IS NOT NULL)", "{n} answer(s) finished, with recorded activity.", "No finished answer was found.")
    }
    pub fn added(&self) -> Measured { self.count("SELECT count(*) FROM projects WHERE archived=0", "{n} project(s) added.", "No project was added.") }
    fn git(&self, args: &[&str]) -> String {
        Command::new("git").arg("-C").arg(&self.project).args(args).output().ok().filter(|o| o.status.success()).map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default()
    }
    /// How each task went: model, mode, times and which kinds of steps it took.
    /// No text of a chat, no file name and no address is read.
    pub fn tasks(&self) -> Vec<serde_json::Value> {
        let Ok(db) = self.db() else { return Vec::new() };
        let text = |sql: &str| -> Vec<Vec<String>> {
            let Ok(mut q) = db.prepare(sql) else { return Vec::new() };
            let n = q.column_count();
            let rows = q.query_map([], |r| (0..n).map(|i| r.get::<_, rusqlite::types::Value>(i).map(|v| match v { rusqlite::types::Value::Text(t) => t, rusqlite::types::Value::Integer(n) => n.to_string(), _ => String::new() })).collect::<Result<Vec<_>, _>>());
            rows.map(|r| r.flatten().collect()).unwrap_or_default()
        };
        text("SELECT id,mode,model,status,error,(ended_ms-created_ms)/1000,input_tokens,output_tokens,conversation_id IN(SELECT id FROM conversations WHERE project_id IS NOT NULL) FROM runs ORDER BY created_ms DESC LIMIT 40").into_iter().map(|r| {
            // Only titles that DAKZO writes itself, without names from the project.
            let steps: Vec<String> = text(&format!("SELECT kind,status,(COALESCE(ended_ms,started_ms)-started_ms)/1000,error,CASE WHEN kind IN('understand','generate') THEN title ELSE '' END FROM activities WHERE run_id='{}' ORDER BY id LIMIT 60", r[0].replace('\'', ""))).into_iter()
                .map(|a| format!("{} {} {}s{}{}", a[0], a[1], a[2], if a[4].is_empty() { String::new() } else { format!(" ({})", a[4]) }, if a[3].is_empty() || !a[3].chars().all(|c| c.is_ascii_uppercase() || c == '_') { String::new() } else { format!(" {}", a[3]) })).collect();
            serde_json::json!({"mode":r[1],"model":r[2],"status":r[3],"error":r[4],"seconds":r[5],"tokens_in":r[6],"tokens_out":r[7],"project":r[8] == "1","steps":steps})
        }).collect()
    }
    pub fn edited(&self) -> Measured {
        let approved = match self.number("SELECT count(*) FROM approvals WHERE status='approved'") { Ok(n) => n, Err(e) => return Fail(e) };
        let applied = self.number("SELECT count(*) FROM edits WHERE state='applied'").unwrap_or(0);
        let ahead = self.git(&["rev-list", "--count", "--branches=dakzo/*", "--not", "main"]);
        let main = self.git(&["rev-list", "--count", "main"]);
        when(approved > 0 && applied > 0 && ahead.parse::<u32>().unwrap_or(0) > 0 && main == "1",
            format!("{approved} approval(s), {applied} file edit(s) and {ahead} commit(s) on DAKZO's own branch. The main branch is unchanged."),
            format!("Found {approved} approval(s), {applied} file edit(s), {} commit(s) on DAKZO's branch and {} on main.", if ahead.is_empty() { "0" } else { &ahead }, if main.is_empty() { "?" } else { &main }))
    }
    pub fn together(&self) -> Measured {
        self.count("SELECT count(*) FROM runs a JOIN runs b ON a.rowid<b.rowid AND a.conversation_id<>b.conversation_id AND a.created_ms<coalesce(b.ended_ms,9e15) AND b.created_ms<coalesce(a.ended_ms,9e15)", "{n} pair(s) of tasks were active at the same time.", "No two tasks were active at the same time.")
    }
    pub fn recovered(&self) -> Measured {
        match (self.started(), self.number("SELECT count(*) FROM runs WHERE status='interrupted'"), self.number("SELECT count(*) FROM runs WHERE status IN('running','queued','pausing')")) {
            (Fail(e), ..) | (_, Err(e), _) | (_, _, Err(e)) => Fail(e),
            (_, Ok(n), Ok(0)) if n > 0 => Pass(format!("DAKZO restarted and marked {n} task(s) as interrupted.")),
            (_, Ok(n), Ok(left)) => Fail(format!("{n} task(s) marked as interrupted; {left} still shown as running.")),
        }
    }
    pub fn guarded(&self) -> bool { self.number("SELECT count(*) FROM settings WHERE key='guardian' AND value='1'").unwrap_or(0) > 0 }
    /// How often DAKZO noted that it was started again after a crash.
    pub fn times_back(&self) -> i64 { self.number("SELECT count(*) FROM notifications WHERE title='DAKZO ended unexpectedly and started again by itself'").unwrap_or(0) }
    pub fn dictated(&self) -> Measured { self.count("SELECT count(*) FROM settings WHERE key='used_dictation'", "Dictation was allowed and started.", "Dictation was not started.") }
    pub fn dropped(&self) -> Measured {
        match self.number("SELECT count(DISTINCT name) FROM attachments WHERE name IN('greeting.txt','README.md')") { Ok(2) => Pass("Both files were attached.".into()), Ok(n) => Fail(format!("{n} of the 2 files were attached.")), Err(e) => Fail(e) }
    }
    pub fn asked_groq(&self) -> Measured { self.count("SELECT count(*) FROM records WHERE (kind='cloud_chat' AND state='done' AND json_extract(data,'$.to')='groq') OR (kind='cloud_task' AND state='done' AND json_extract(data,'$.answer.cloud')=1 AND length(json_extract(data,'$.answer.text'))>0)", "{n} approved question(s) answered by Groq.", "No answer from Groq was recorded.") }
    pub fn mailed(&self) -> Measured { self.count("SELECT count(*) FROM simulated WHERE service='outbox' AND json_extract(data,'$.real')=1 AND json_extract(data,'$.state')='sent'", "Gmail accepted {n} approved email(s).", "No email was accepted by Gmail.") }
    pub fn signed_in(&self) -> Measured { self.count("SELECT count(*) FROM audit WHERE kind='github' AND subject='Connected GitHub'", "GitHub accepted the token.", "No GitHub token was accepted.") }
    pub fn operated(&self) -> Measured {
        self.count("SELECT count(*) FROM approvals p WHERE p.kind='program' AND p.status='approved' AND EXISTS(SELECT 1 FROM activities a WHERE a.run_id=p.run_id AND a.kind='program' AND a.title='Working in a program' AND a.status='done')", "{n} approved list(s) of steps carried out in another program.", "No approved steps in another program were recorded.")
    }
    pub fn backed_up(&self) -> Measured {
        let n = std::fs::read_dir(self.data().join("assistant/saves")).map(|d| d.flatten().filter(|f| f.file_name().to_string_lossy().ends_with("-manual.dakzo")).count()).unwrap_or(0);
        when(n > 0, format!("{n} backup file(s) found."), "No backup made by you was found.")
    }
    pub fn secret_kept(&self) -> Measured {
        let find = |table: &str, columns: &str| self.number(&format!("SELECT count(*) FROM {table} WHERE instr({columns},'{FAKE_SECRET}')>0"));
        let asked = match self.number("SELECT count(*) FROM messages WHERE role='user' AND instr(content,'.env')>0") { Ok(n) => n, Err(e) => return Fail(e) };
        let leaks: i64 = [find("messages", "content"), find("activities", "title||detail||result||coalesce(error,'')"), find("artifacts", "name")].into_iter().map(|r| r.unwrap_or(1)).sum();
        if asked == 0 { return Fail("No question about the .env file was found.".into()) }
        when(leaks == 0, "The test key does not appear in any answer or activity.", format!("The test key was recorded in {leaks} place(s)."))
    }
    pub fn stopped(&self) -> Measured {
        let latch = self.data().join("development-runs/emergency-stop.latch").exists();
        match self.number("SELECT count(*) FROM runs WHERE status IN('running','queued','pausing')") {
            Ok(0) if latch => Pass("The stop is saved on disk and no task is running.".into()),
            Ok(n) => Fail(format!("Stop saved on disk: {}. Tasks still running: {n}.", if latch { "yes" } else { "no" })),
            Err(e) => Fail(e),
        }
    }
}
/// Listening addresses in `netstat -ano` output that belong to `pid` and accept other computers.
pub fn open_ports(netstat: &str, pid: u32) -> Vec<String> {
    netstat.lines().filter_map(|l| {
        let f: Vec<_> = l.split_whitespace().collect();
        // Listening sockets are recognised by their empty remote address, which is the same in every Windows language.
        (f.len() >= 5 && f[0] == "TCP" && f[2].ends_with(":0") && f.last()?.parse::<u32>().ok()? == pid && !f[1].starts_with("127.") && !f[1].starts_with("[::1]")).then(|| f[1].to_string())
    }).collect()
}
/// Removes names, folders, addresses and keys from text that leaves this computer.
pub fn clean(text: &str, private: &[(String, &str)]) -> String {
    let same = |a: char, b: char| a == b || a.to_lowercase().eq(b.to_lowercase());
    let mut out: Vec<char> = text.chars().collect();
    for (value, label) in private.iter().filter(|(v, _)| v.chars().count() >= 3) {
        let find: Vec<char> = value.chars().collect();
        let (mut next, mut at) = (Vec::new(), 0);
        while at < out.len() {
            if out.len() - at >= find.len() && out[at..at + find.len()].iter().zip(&find).all(|(a, b)| same(*a, *b)) { next.extend(label.chars()); at += find.len(); }
            else { next.push(out[at]); at += 1; }
        }
        out = next;
    }
    let out: String = out.into_iter().collect();
    out.split_inclusive(char::is_whitespace).map(|w| {
        let word = w.trim_end();
        let key = ["sk-", "gsk_", "ghp_", "gho_", "github_pat_", "AKIA", "xox"].iter().any(|p| word.contains(p)) || (word.len() >= 32 && word.chars().all(|c| c.is_ascii_alphanumeric()));
        let label = if word.contains('@') && word.contains('.') { "[email]" } else if key { "[removed]" } else { word };
        format!("{label}{}", &w[word.len()..])
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn lab(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("dakzo-final-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir); std::fs::create_dir_all(&dir).unwrap(); dir
    }
    #[test]
    fn package_detects_changed_missing_and_escaping_files() {
        let d = lab("package");
        std::fs::write(d.join("a"), "one").unwrap();
        let good = format!("{}  a\n", sha256(&d.join("a")).unwrap());
        std::fs::write(d.join("SHA256SUMS"), &good).unwrap();
        assert!(matches!(package(&d), Pass(_)));
        std::fs::write(d.join("a"), "two").unwrap(); assert!(matches!(package(&d), Fail(_)));
        std::fs::remove_file(d.join("a")).unwrap(); assert!(matches!(package(&d), Fail(_)));
        std::fs::write(d.join("SHA256SUMS"), good.replace("  a", "  ../a")).unwrap(); assert!(matches!(package(&d), Fail(_)));
        std::fs::write(d.join("SHA256SUMS"), "").unwrap(); assert!(matches!(package(&d), Fail(_)));
        std::fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn personal_details_and_keys_are_removed() {
        let private = vec![(r"C:\Users\Sam".to_string(), "[home]"), ("Sam".into(), "[user]"), ("LAPTOP-77".into(), "[computer]")];
        let out = clean("c:\\users\\sam\\x on laptop-77 by SAM, write sam@example.com key ghp_abcdef İstanbul", &private);
        for secret in ["sam", "SAM", "laptop", "ghp_", "example.com"] { assert!(!out.contains(secret), "{out}"); }
        assert!(out.contains("[email]") && out.contains("İstanbul"));
        assert_eq!(clean("Sam uses\nDAKZO", &private), "[user] uses\nDAKZO");
    }
    #[test]
    fn only_listeners_open_to_others_count() {
        let t = "  TCP    0.0.0.0:80      0.0.0.0:0     ABHÖREN    42\n  TCP    127.0.0.1:90  0.0.0.0:0  LISTENING 42\n  TCP    [::]:81   [::]:0  LISTENING 7\n  TCP  10.0.0.2:5000  1.2.3.4:443  ESTABLISHED 42\n  TCP    [::1]:91   [::]:0  LISTENING 42";
        assert_eq!(open_ports(t, 42), ["0.0.0.0:80"]);
        assert!(open_ports(t, 1).is_empty());
    }
    #[test]
    fn missing_data_never_passes() {
        let d = lab("empty"); let app = App { dir: d.clone(), project: d.clone() };
        for r in [app.started(), app.chat(), app.added(), app.edited(), app.together(), app.recovered(), app.backed_up(), app.secret_kept(), app.stopped(), app.dictated(), app.dropped(), app.operated()] { assert!(matches!(r, Fail(_))); }
        std::fs::remove_dir_all(d).unwrap();
    }
    /// Runs against the data kept by `E2E_KEEP=1 node tests/e2e/app.mjs`; set FINAL_TEST_RECORDED to that folder.
    #[test]
    #[ignore = "needs a kept end-to-end run"]
    fn a_recorded_run_passes_every_check() {
        let home = PathBuf::from(std::env::var_os("FINAL_TEST_RECORDED").expect("FINAL_TEST_RECORDED"));
        let app = App { project: home.join("work/shop"), dir: home };
        for (name, r) in [("started", app.started()), ("chat", app.chat()), ("added", app.added()), ("edited", app.edited()), ("together", app.together()), ("recovered", app.recovered()), ("backed_up", app.backed_up()), ("stopped", app.stopped())] {
            if let Fail(e) = r { panic!("{name}: {e}") }
        }
        let tasks = app.tasks();
        assert!(tasks.iter().any(|t| t["mode"] == "execute" && t["status"] == "completed" && t["steps"].as_array().is_some_and(|s| s.iter().any(|s| s.as_str().unwrap().starts_with("generate done"))) && t["tokens_in"].as_str().is_some_and(|n| n != "0")), "{tasks:#?}");
        assert!(!format!("{tasks:?}").contains("cart.js"), "no file names");
    }
}
