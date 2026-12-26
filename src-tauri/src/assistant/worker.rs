//! Reading a document someone else made is the one place where a hostile file
//! meets a large parser, so it happens in a separate process. The process has
//! nothing but its input and output: no settings, no chats, no keys. It is
//! watched: it says every second that it is alive, a frozen or crashed one is
//! ended and started again a few times, and then the owner is told.
//!
//! The two sides speak a small protocol that does not care where the other
//! side is. Every message is sealed with a key both know, numbered, and bound
//! to this one connection. A worker on another computer would speak the same,
//! but would get no private content; none can be connected in this version.
use super::{classify, documents, store::{self, R}};
use base64::{engine::general_purpose::STANDARD, Engine};
use ring::{aead, hmac, rand::{SecureRandom, SystemRandom}};
use serde_json::{json, Value};
use std::{collections::VecDeque, io::{Read, Write}, process::Child, sync::{mpsc, Arc, Mutex}, time::{Duration, Instant}};

pub(crate) const ARGUMENT: &str = "--document-worker";
const VERSION: u64 = 1;
/// Marks the start of every frame; anything else on the line is refused.
const MARK: &[u8; 4] = b"DKW1";
const LARGEST: usize = 64 << 20;
const BEAT: Duration = Duration::from_millis(1000);
/// So many starts after failures within the time, then it stays off.
const STARTS: usize = 3;
const WITHIN: Duration = Duration::from_secs(300);
type Key = [u8; 32];

fn random() -> R<Key> { let mut k = [0; 32]; SystemRandom::new().fill(&mut k).map_err(|_| "WORKER_FAILED")?; Ok(k) }
fn write_frame(w: &mut dyn Write, bytes: &[u8]) -> R<()> {
    if bytes.len() > LARGEST { return Err("FILE_TOO_LARGE") }
    w.write_all(MARK).and_then(|_| w.write_all(&(bytes.len() as u32).to_be_bytes())).and_then(|_| w.write_all(bytes)).and_then(|_| w.flush()).map_err(|_| "WORKER_GONE")
}
/// `noise`: how many bytes before the first frame are passed over.
fn read_frame(r: &mut dyn Read, mut noise: usize) -> R<Vec<u8>> {
    let mut head = [0; 4];
    r.read_exact(&mut head).map_err(|_| "WORKER_GONE")?;
    while &head != MARK {
        if noise == 0 { return Err("WORKER_PROTOCOL") }
        noise -= 1;
        head.rotate_left(1);
        r.read_exact(&mut head[3..]).map_err(|_| "WORKER_GONE")?;
    }
    r.read_exact(&mut head).map_err(|_| "WORKER_GONE")?;
    let len = u32::from_be_bytes(head) as usize;
    if len > LARGEST { return Err("WORKER_PROTOCOL") }
    // The length is only a claim, so memory grows with what really arrives.
    let mut out = Vec::new();
    r.take(len as u64).read_to_end(&mut out).map_err(|_| "WORKER_GONE")?;
    if out.len() == len { Ok(out) } else { Err("WORKER_GONE") }
}
/// One direction of one connection. A repeated, dropped, changed or foreign
/// message does not open.
struct Seal { key: aead::LessSafeKey, next: u64 }
impl Seal {
    fn new(shared: &Key, way: &str, ours: &[u8], theirs: &[u8]) -> R<Self> {
        let mut c = hmac::Context::with_key(&hmac::Key::new(hmac::HMAC_SHA256, shared));
        for part in [b"dakzo worker 1 ".as_slice(), way.as_bytes(), ours, theirs] { c.update(part) }
        let key = aead::UnboundKey::new(&aead::CHACHA20_POLY1305, c.sign().as_ref()).map_err(|_| "WORKER_FAILED")?;
        Ok(Self { key: aead::LessSafeKey::new(key), next: 0 })
    }
    fn nonce(&mut self) -> aead::Nonce { let mut n = [0; 12]; n[4..].copy_from_slice(&self.next.to_be_bytes()); self.next += 1; aead::Nonce::assume_unique_for_key(n) }
    fn close(&mut self, v: &Value) -> R<Vec<u8>> { let mut b = v.to_string().into_bytes(); let n = self.nonce(); self.key.seal_in_place_append_tag(n, aead::Aad::empty(), &mut b).map_err(|_| "WORKER_PROTOCOL")?; Ok(b) }
    fn open(&mut self, mut b: Vec<u8>) -> R<Value> { let n = self.nonce(); serde_json::from_slice(self.key.open_in_place(n, aead::Aad::empty(), &mut b).map_err(|_| "WORKER_PROTOCOL")?).map_err(|_| "WORKER_PROTOCOL") }
}
fn hello(nonce: &Key) -> Vec<u8> { json!({"v":VERSION,"nonce":STANDARD.encode(nonce)}).to_string().into_bytes() }
fn greeted(bytes: &[u8]) -> R<Vec<u8>> {
    let v: Value = serde_json::from_slice(bytes).map_err(|_| "WORKER_PROTOCOL")?;
    if v["v"] != VERSION { return Err("WORKER_VERSION") }
    STANDARD.decode(v["nonce"].as_str().unwrap_or("")).ok().filter(|n| n.len() == 32).ok_or("WORKER_PROTOCOL")
}

// ---- the side that works ----

fn perform(job: &Value) -> R<String> {
    let bytes = STANDARD.decode(job["data"].as_str().unwrap_or("")).map_err(|_| "WORKER_PROTOCOL")?;
    match job["kind"].as_str() {
        Some("document") => documents::here(job["name"].as_str().unwrap_or(""), bytes),
        Some("change") => {
            let v: Value = serde_json::from_str(job["name"].as_str().unwrap_or("")).map_err(|_| "WORKER_PROTOCOL")?;
            Ok(match super::amend::change(v["name"].as_str().unwrap_or(""), &bytes, v["changes"].as_array().map_or(&[], Vec::as_slice))? { Ok((new, told)) => json!({"data":STANDARD.encode(new),"told":told}), Err(why) => json!({"why":why}) }.to_string())
        }
        // What the system says about this process, asked in this process.
        Some("rights") => Ok(super::rights::mine().to_string()),
        Some("echo") => String::from_utf8(bytes).map_err(|_| "WORKER_PROTOCOL"),
        _ => Err("WORKER_UNKNOWN_JOB"),
    }
}
/// Answers jobs until the other side leaves. `rest` is called after a while
/// without work.
fn serve(mut from: impl Read, to: impl Write + Send + 'static, shared: &Key, rest: Option<(Duration, fn())>) -> R<()> {
    let mine = random()?;
    let theirs = greeted(&read_frame(&mut from, 0)?)?;
    let mut to = to;
    write_frame(&mut to, &hello(&mine))?;
    let mut open = Seal::new(shared, "to worker", &theirs, &mine)?;
    let out = Arc::new(Mutex::new((to, Seal::new(shared, "from worker", &theirs, &mine)?)));
    let tell = |out: &Mutex<(_, Seal)>, v: Value| -> R<()> { let mut o = out.lock().unwrap_or_else(|e| e.into_inner()); let b = o.1.close(&v)?; write_frame(&mut o.0, &b) };
    // What the other side sends first proves that it knows the key.
    if open.open(read_frame(&mut from, 0)?)?["t"] != "ready" { return Err("WORKER_PROTOCOL") }
    tell(&out, json!({"t":"ready","can":["document","echo"]}))?;
    let used = Arc::new(Mutex::new((Instant::now(), None::<String>)));
    {
        let (out, used) = (Arc::downgrade(&out), used.clone());
        std::thread::spawn(move || loop {
            std::thread::sleep(BEAT);
            let Some(out) = out.upgrade() else { return };
            if tell(&out, json!({"t":"alive"})).is_err() { return }
            let u = used.lock().unwrap_or_else(|e| e.into_inner());
            if let Some((after, then)) = rest { if u.1.is_none() && u.0.elapsed() > after { then() } }
        });
    }
    loop {
        let m = open.open(match read_frame(&mut from, 0) { Ok(b) => b, Err("WORKER_GONE") => return Ok(()), Err(e) => return Err(e) })?;
        let id = m["id"].as_str().unwrap_or("").to_owned();
        match m["t"].as_str() {
            Some("job") => {
                let mut u = used.lock().unwrap_or_else(|e| e.into_inner());
                if u.1.is_some() { drop(u); tell(&out, json!({"t":"failed","id":id,"code":"WORKER_BUSY"}))?; continue }
                *u = (Instant::now(), Some(id.clone()));
                drop(u);
                let (out, used) = (out.clone(), used.clone());
                std::thread::Builder::new().stack_size(16 << 20).spawn(move || {
                    let answer = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| perform(&m))).unwrap_or(Err("DOCUMENT_UNREADABLE"));
                    let mut u = used.lock().unwrap_or_else(|e| e.into_inner());
                    let wanted = u.1.as_deref() == Some(id.as_str());
                    if wanted { *u = (Instant::now(), None) }
                    drop(u);
                    // Nobody waits for the answer of a job that was called off.
                    if wanted { let _ = tell(&out, match answer { Ok(text) => json!({"t":"done","id":id,"text":text}), Err(code) => json!({"t":"failed","id":id,"code":code}) }); }
                }).map_err(|_| "WORKER_FAILED")?;
            }
            Some("cancel") => { let mut u = used.lock().unwrap_or_else(|e| e.into_inner()); if u.1.as_deref() == Some(id.as_str()) { *u = (Instant::now(), None) } }
            _ => return Err("WORKER_PROTOCOL"),
        }
    }
}
/// The whole life of the separate process.
pub(crate) fn main() -> i32 {
    super::rights::give_up();
    let mut key = [0; 32];
    let mut from = std::io::stdin();
    if from.read_exact(&mut key).is_err() { return 2 }
    match serve(from, std::io::stdout(), &key, Some((Duration::from_secs(120), || std::process::exit(0)))) { Ok(()) => 0, Err(_) => 1 }
}

// ---- the side that asks ----

/// The process that reads documents now, or 0.
pub(super) static READER: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
pub(super) struct Link { out: mpsc::Sender<Value>, back: mpsc::Receiver<Value>, child: Option<Child>, end: Option<Box<dyn Fn() + Send>>, #[cfg(windows)] _job: Option<job::Job> }
impl Link {
    fn new(mut from: impl Read + Send + 'static, mut to: impl Write + Send + 'static, shared: Key, noise: usize) -> R<Self> {
        let (tx, back) = mpsc::channel();
        let (out, jobs) = mpsc::channel::<Value>();
        // Reading and writing have their own threads, so that a worker that
        // takes nothing and says nothing can still be ended.
        std::thread::Builder::new().name("dakzo-worker".into()).spawn(move || {
            let _ = (|| -> R<()> {
                let mine = random()?;
                write_frame(&mut to, &hello(&mine))?;
                let theirs = match read_frame(&mut from, noise).and_then(|b| greeted(&b)) { Ok(n) => n, Err(code) => { if code != "WORKER_GONE" { let _ = tx.send(json!({"t":"refused","code":code})); } return Err(code) } };
                let mut close = Seal::new(&shared, "to worker", &mine, &theirs)?;
                let mut open = Seal::new(&shared, "from worker", &mine, &theirs)?;
                write_frame(&mut to, &close.close(&json!({"t":"ready"}))?)?;
                std::thread::spawn(move || for v in jobs { let Ok(b) = close.close(&v) else { return }; if write_frame(&mut to, &b).is_err() { return } });
                loop {
                    match read_frame(&mut from, 0).and_then(|b| open.open(b)) {
                        Ok(v) => if tx.send(v).is_err() { return Ok(()) },
                        Err(code) => { if code != "WORKER_GONE" { let _ = tx.send(json!({"t":"refused","code":code})); } return Err(code) }
                    }
                }
            })();
        }).map_err(|_| "WORKER_FAILED")?;
        Ok(Self { out, back, child: None, end: None, #[cfg(windows)] _job: None })
    }
    /// Whether it left by itself after a rest, which is no failure.
    fn rested(&mut self) -> bool { self.child.as_mut().is_some_and(|c| { for _ in 0..20 { match c.try_wait() { Ok(Some(s)) => return s.success(), Ok(None) => std::thread::sleep(Duration::from_millis(10)), Err(_) => return false } } false }) }
}
impl Drop for Link {
    fn drop(&mut self) {
        if let Some(c) = &mut self.child { let _ = READER.compare_exchange(c.id(), 0, std::sync::atomic::Ordering::Relaxed, std::sync::atomic::Ordering::Relaxed); let _ = c.kill(); let _ = c.wait(); }
        if let Some(end) = &self.end { end() }
    }
}
fn started(mut command: std::process::Command, noise: usize) -> R<Link> {
    use std::process::Stdio;
    let key = random()?;
    command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).current_dir(std::env::temp_dir()).env_clear();
    for k in ["SystemRoot", "WINDIR", "TEMP", "TMP"] { if let Some(v) = std::env::var_os(k) { command.env(k, v); } }
    // Without a window, and after the programs the owner works with.
    #[cfg(windows)] { use std::os::windows::process::CommandExt; command.creation_flags(0x0800_0000 | 0x4000); }
    let mut child = command.spawn().map_err(|_| "WORKER_FAILED")?;
    // It gets no work before its limits are in force.
    #[cfg(windows)]
    let job = match job::Job::around(&child) { Some(j) => j, None => { let _ = child.kill(); let _ = child.wait(); return Err("WORKER_FAILED") } };
    let (Some(mut to), Some(from)) = (child.stdin.take(), child.stdout.take()) else { return Err("WORKER_FAILED") };
    let made = to.write_all(&key).map_err(|_| "WORKER_FAILED").and_then(|_| Link::new(from, to, key, noise));
    match made {
        Ok(mut l) => { READER.store(child.id(), std::sync::atomic::Ordering::Relaxed); l.child = Some(child); #[cfg(windows)] { l._job = Some(job); } Ok(l) }
        Err(e) => { let _ = child.kill(); let _ = child.wait(); Err(e) }
    }
}
/// Windows ends the worker with DAKZO, whatever happens, keeps it below a
/// limit of memory and lets it start no other program.
#[cfg(windows)]
mod job {
    use std::{ffi::c_void, os::windows::io::AsRawHandle};
    #[link(name = "kernel32")]
    extern "system" {
        fn CreateJobObjectW(security: *const c_void, name: *const u16) -> *mut c_void;
        fn SetInformationJobObject(job: *mut c_void, class: i32, info: *const c_void, len: u32) -> i32;
        fn AssignProcessToJobObject(job: *mut c_void, process: *mut c_void) -> i32;
        fn CloseHandle(h: *mut c_void) -> i32;
    }
    #[repr(C)]
    #[derive(Default)]
    struct Limits { process_time: i64, job_time: i64, flags: u32, least: usize, most: usize, processes: u32, affinity: usize, priority: u32, scheduling: u32, io: [u64; 6], process_memory: usize, job_memory: usize, peak_process: usize, peak_job: usize }
    pub(super) struct Job(*mut c_void);
    // SAFETY: a handle may be used and closed from any thread.
    unsafe impl Send for Job {}
    impl Job {
        pub(super) fn around(child: &std::process::Child) -> Option<Self> {
            // Close kills; one process; memory for one process.
            let limits = Limits { flags: 0x2000 | 0x8 | 0x100, processes: 1, process_memory: 1 << 30, ..Default::default() };
            // SAFETY: plain calls with valid pointers; the handle is closed in `drop`.
            unsafe {
                let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
                if job.is_null() { return None }
                let job = Self(job);
                let ok = SetInformationJobObject(job.0, 9, (&limits as *const Limits).cast(), std::mem::size_of::<Limits>() as u32) != 0 && AssignProcessToJobObject(job.0, child.as_raw_handle().cast()) != 0;
                ok.then_some(job)
            }
        }
    }
    impl Drop for Job { fn drop(&mut self) { unsafe { CloseHandle(self.0); } } }
}

/// Starts a worker when one is needed, watches it and gives up in time.
pub(super) struct Keeper { open: Box<dyn Fn() -> R<Link> + Send>, remote: bool, silent: Duration, link: Option<Link>, failed: Vec<Instant>, stopped: bool, told: bool, jobs: u64, restarts: u64, seen: VecDeque<Value> }
impl Keeper {
    pub(super) fn new(remote: bool, open: Box<dyn Fn() -> R<Link> + Send>) -> Self { Self { open, remote, silent: Duration::from_secs(10), link: None, failed: vec![], stopped: false, told: false, jobs: 0, restarts: 0, seen: VecDeque::new() } }
    fn note(&mut self, what: &str) { self.seen.push_front(json!({"ms":store::now_ms(),"what":what})); self.seen.truncate(10) }
    /// Ends the worker and counts why.
    fn fail(&mut self, what: &str) {
        self.link = None;
        self.note(what);
        self.failed.retain(|t| t.elapsed() < WITHIN);
        self.failed.push(Instant::now());
        if self.failed.len() > STARTS && !self.stopped { self.stopped = true; self.note("given_up") }
    }
    fn ready(&mut self) -> R<()> {
        if self.stopped { return Err("WORKER_STOPPED") }
        if let Some(l) = &mut self.link {
            // What it said while nobody asked.
            loop { match l.back.try_recv() { Ok(_) => {} Err(mpsc::TryRecvError::Empty) => return Ok(()), Err(_) => break } }
            if l.rested() { self.link = None } else { self.fail("crashed") }
            if self.stopped { return Err("WORKER_STOPPED") }
        }
        if !self.failed.is_empty() { self.restarts += 1 }
        let link = match (self.open)() { Ok(l) => l, Err(code) => { self.fail("not_started"); return Err(code) } };
        match link.back.recv_timeout(self.silent) {
            Ok(v) if v["t"] == "ready" => { self.link = Some(link); Ok(()) }
            // Another version or a wrong key does not get better by trying again.
            Ok(v) if v["code"] == "WORKER_VERSION" => { self.stopped = true; self.note("other_version"); Err("WORKER_VERSION") }
            Ok(_) => { self.stopped = true; self.note("not_trusted"); Err("WORKER_NOT_TRUSTED") }
            Err(_) => { drop(link); self.fail("not_started"); Err("WORKER_FAILED") }
        }
    }
    /// One job. A worker that dies gets it once more, in case the job was not
    /// the reason.
    pub(super) fn job(&mut self, kind: &str, name: &str, data: &[u8], limit: Duration, stop: &dyn Fn() -> bool) -> R<String> {
        // Another computer never gets private content, nor what cannot be judged.
        if self.remote && std::str::from_utf8(data).map_or(true, |t| classify::text(&format!("{name}\n{t}")).0 >= classify::Level::Confidential) { return Err("WORKER_PRIVATE") }
        for _ in 0..2 {
            match self.ready() { Err("WORKER_FAILED") => continue, r => r? }
            let id = store::id();
            let Some(link) = &self.link else { continue };
            let _ = link.out.send(json!({"t":"job","id":id,"kind":kind,"name":name,"data":STANDARD.encode(data)}));
            let (began, mut heard) = (Instant::now(), Instant::now());
            loop {
                if stop() { let _ = link.out.send(json!({"t":"cancel","id":id})); return Err("CANCELLED") }
                if began.elapsed() > limit { self.link = None; self.note("too_slow"); return Err("WORKER_TOO_SLOW") }
                match link.back.recv_timeout(Duration::from_millis(100)) {
                    Ok(v) if v["id"] == id.as_str() && v["t"] == "done" => { self.jobs += 1; return Ok(v["text"].as_str().unwrap_or("").to_owned()) }
                    Ok(v) if v["id"] == id.as_str() && v["t"] == "failed" => { self.jobs += 1; return Err(known(v["code"].as_str().unwrap_or(""))) }
                    Ok(v) if v["t"] == "refused" => { self.fail("not_trusted"); break }
                    Ok(_) => heard = Instant::now(),
                    Err(mpsc::RecvTimeoutError::Timeout) => if heard.elapsed() > self.silent { self.fail("frozen"); break },
                    Err(_) => { self.fail("crashed"); break }
                }
            }
        }
        Err(if self.stopped { "WORKER_STOPPED" } else { "WORKER_FAILED" })
    }
    fn state(&mut self) -> Value {
        let here = self.link.as_mut().is_some_and(|l| l.child.as_mut().is_none_or(|c| matches!(c.try_wait(), Ok(None))));
        json!({"state":if self.stopped { "stopped" } else if here { "ready" } else { "resting" },"jobs":self.jobs,"restarts":self.restarts,"seen":self.seen})
    }
    /// The owner asks for a fresh start.
    fn again(&mut self) { self.link = None; self.failed.clear(); (self.stopped, self.told) = (false, false) }
}
fn known(code: &str) -> &'static str { ["DOCUMENT_HAS_NO_TEXT", "FILE_TOO_LARGE", "WORKER_BUSY", "WORKER_UNKNOWN_JOB", "WORKER_PROTOCOL"].into_iter().find(|k| *k == code).unwrap_or("DOCUMENT_UNREADABLE") }

static LOCAL: Mutex<Option<Keeper>> = Mutex::new(None);
fn local<T>(f: impl FnOnce(&mut Keeper) -> T) -> T {
    let mut k = LOCAL.lock().unwrap_or_else(|e| e.into_inner());
    f(k.get_or_insert_with(|| Keeper::new(false, Box::new(|| { let mut c = std::process::Command::new(std::env::current_exe().map_err(|_| "WORKER_FAILED")?); c.arg(ARGUMENT); started(c, 0) }))))
}
pub(super) fn document(name: &str, bytes: &[u8]) -> R<String> {
    local(|k| k.job("document", name, bytes, Duration::from_secs(40), &|| false)).map_err(|e| match e { "WORKER_STOPPED" => e, _ if e.starts_with("WORKER_") => "DOCUMENT_UNREADABLE", _ => e })
}
/// A changed Word or Excel file, made by the same separate process.
pub(super) fn changed(name: &str, bytes: &[u8], changes: &[Value]) -> R<super::amend::Outcome> {
    if cfg!(test) { return super::amend::change(name, bytes, changes) }
    let what = json!({"name":name,"changes":changes}).to_string();
    let said = local(|k| k.job("change", &what, bytes, Duration::from_secs(60), &|| false)).map_err(|e| match e { "WORKER_STOPPED" => e, _ if e.starts_with("WORKER_") => "DOCUMENT_UNREADABLE", _ => e })?;
    let v: Value = serde_json::from_str(&said).map_err(|_| "DOCUMENT_UNREADABLE")?;
    if let Some(why) = v["why"].as_str() { return Ok(Err(why.into())) }
    let new = STANDARD.decode(v["data"].as_str().unwrap_or("")).map_err(|_| "DOCUMENT_UNREADABLE")?;
    Ok(Ok((new, v["told"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect())))
}
/// With which rights the separate process works.
pub(super) fn rights() -> R<Value> {
    // A test program would only start itself.
    if cfg!(test) { return Err("WORKER_FAILED") }
    serde_json::from_str(&local(|k| k.job("rights", "", b"", Duration::from_secs(20), &|| false))?).map_err(|_| "WORKER_PROTOCOL")
}
/// For the owner: how it is, or a fresh start with a real round trip.
pub(super) fn look(check: bool) -> R<Value> {
    local(|k| {
        if check { k.again(); let sent = store::id(); if k.job("echo", "", sent.as_bytes(), Duration::from_secs(20), &|| false).map_err(|_| "WORKER_FAILED")? != sent { return Err("WORKER_FAILED") } }
        Ok(k.state())
    })
}
/// Once after it was given up. Never waits for a job that is running.
pub(super) fn gave_up() -> bool {
    LOCAL.try_lock().ok().and_then(|mut k| k.as_mut().map(|k| k.stopped && !std::mem::replace(&mut k.told, k.stopped))).unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{net::{TcpListener, TcpStream}, sync::atomic::{AtomicUsize, Ordering}};
    const LIMIT: Duration = Duration::from_secs(20);
    /// Not a test by itself: the other process of the tests below.
    #[test]
    #[ignore = "started by the worker tests as their separate process"]
    fn child() {
        if std::env::args().any(|a| a == "crash") { std::process::exit(9) }
        std::process::exit(main())
    }
    fn local_keeper() -> Keeper { Keeper::new(false, Box::new(|| { let mut c = std::process::Command::new(std::env::current_exe().unwrap()); c.args(["assistant::worker::tests::child", "--exact", "--ignored", "--nocapture", "--test-threads=1"]); started(c, 4096) })) }
    fn echo(k: &mut Keeper, text: &str) -> R<String> { k.job("echo", "", text.as_bytes(), LIMIT, &|| false) }
    #[test]
    fn a_separate_process_reads_documents_and_a_killed_one_is_replaced() {
        let mut k = local_keeper();
        assert_eq!(echo(&mut k, "hello").unwrap(), "hello");
        let sheet = super::super::office::make("a.xlsx", "Guest,Seats\nAnna,2").unwrap();
        assert!(k.job("document", "a.xlsx", &sheet, LIMIT, &|| false).unwrap().contains("Anna"));
        assert_eq!(k.job("document", "a.pdf", b"nonsense", LIMIT, &|| false), Err("DOCUMENT_UNREADABLE"));
        assert_eq!(k.job("format_disk", "", b"", LIMIT, &|| false), Err("WORKER_UNKNOWN_JOB"));
        assert_eq!(k.job("echo", "", b"x", LIMIT, &|| true), Err("CANCELLED"));
        let first = k.link.as_ref().unwrap().child.as_ref().unwrap().id();
        k.link.as_mut().unwrap().child.as_mut().unwrap().kill().unwrap();
        assert_eq!(echo(&mut k, "again").unwrap(), "again");
        assert_ne!(k.link.as_ref().unwrap().child.as_ref().unwrap().id(), first);
        let s = k.state();
        assert_eq!((s["state"].clone(), s["restarts"].clone(), s["seen"][0]["what"].clone()), (json!("ready"), json!(1), json!("crashed")));
    }
    #[cfg(target_os = "linux")]
    #[test]
    fn a_frozen_process_is_noticed_by_its_silence() {
        let mut k = local_keeper();
        k.silent = Duration::from_secs(3);
        echo(&mut k, "x").unwrap();
        let id = k.link.as_ref().unwrap().child.as_ref().unwrap().id().to_string();
        assert!(std::process::Command::new("kill").args(["-STOP", &id]).status().unwrap().success());
        // Larger than a pipe holds, so that writing would wait as well.
        let long = "y".repeat(1 << 20);
        assert_eq!(echo(&mut k, &long).unwrap(), long);
        assert_eq!(k.state()["seen"][0]["what"], "frozen");
    }
    #[test]
    fn a_worker_that_always_crashes_is_given_up_until_the_owner_asks() {
        let tries = Arc::new(AtomicUsize::new(0));
        let count = tries.clone();
        let mut k = Keeper::new(false, Box::new(move || { count.fetch_add(1, Ordering::SeqCst); let mut c = std::process::Command::new(std::env::current_exe().unwrap()); c.args(["assistant::worker::tests::child", "--exact", "--ignored", "--nocapture", "--test-threads=1", "--skip", "crash"]); started(c, 4096) }));
        let mut last = "";
        for _ in 0..6 { last = echo(&mut k, "x").unwrap_err() }
        assert_eq!((last, tries.load(Ordering::SeqCst)), ("WORKER_STOPPED", STARTS + 1));
        let s = k.state();
        assert_eq!((s["state"].clone(), s["seen"][0]["what"].clone()), (json!("stopped"), json!("given_up")));
        k.again();
        assert_eq!((echo(&mut k, "x"), tries.load(Ordering::SeqCst)), (Err("WORKER_FAILED"), STARTS + 3));
    }
    /// A second computer in miniature: another end of a network connection
    /// that knows only the key and the protocol.
    fn distant(theirs: Key, ours: Key, drop_first: bool) -> Keeper {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = l.local_addr().unwrap();
        std::thread::spawn(move || for (n, s) in l.incoming().enumerate() {
            let s = s.unwrap();
            if drop_first && n == 0 { let mut r = s.try_clone().unwrap(); let _ = read_frame(&mut r, 0); continue }
            std::thread::spawn(move || { let _ = serve(s.try_clone().unwrap(), s, &theirs, None); });
        });
        Keeper::new(true, Box::new(move || {
            let s = TcpStream::connect(at).map_err(|_| "WORKER_FAILED")?;
            let mut link = Link::new(s.try_clone().unwrap(), s.try_clone().unwrap(), ours, 0)?;
            link.end = Some(Box::new(move || { let _ = s.shutdown(std::net::Shutdown::Both); }));
            Ok(link)
        }))
    }
    #[test]
    fn a_simulated_distant_worker_speaks_the_same_protocol_and_gets_nothing_private() {
        let key = random().unwrap();
        let mut k = distant(key, key, true);
        k.silent = Duration::from_secs(3);
        // The first connection breaks; the job still arrives, once.
        assert_eq!(echo(&mut k, "Explain quicksort").unwrap(), "Explain quicksort");
        assert_eq!((k.state()["restarts"].clone(), k.state()["jobs"].clone()), (json!(1), json!(1)));
        for private in ["password = \"Tr0ub4dor&3xyz\"", "Strictly confidential: the merger"] { assert_eq!(echo(&mut k, private), Err("WORKER_PRIVATE")) }
        assert_eq!(k.job("document", "a.pdf", &[0xff, 0xfe, 0], LIMIT, &|| false), Err("WORKER_PRIVATE"), "what cannot be judged stays");
        // A stranger with another key gets no job.
        let mut k = distant(random().unwrap(), key, false);
        k.silent = Duration::from_secs(3);
        assert!(["WORKER_NOT_TRUSTED", "WORKER_FAILED"].contains(&echo(&mut k, "x").unwrap_err()));
        assert_eq!(k.jobs, 0);
    }
    #[test]
    fn messages_open_only_once_in_order_and_on_their_own_connection() {
        let key = random().unwrap();
        let pair = |n: &[u8]| (Seal::new(&key, "a", n, b"2").unwrap(), Seal::new(&key, "a", n, b"2").unwrap());
        let (mut a, mut b) = pair(b"1");
        let (one, two) = (a.close(&json!({"n":1})).unwrap(), a.close(&json!({"n":2})).unwrap());
        assert_eq!(b.open(one.clone()).unwrap()["n"], 1);
        assert!(b.open(one.clone()).is_err(), "said twice");
        let (_, mut b) = pair(b"1");
        assert!(b.open(two).is_err(), "one is missing");
        assert!(pair(b"9").1.open(one.clone()).is_err(), "another connection");
        let mut changed = one;
        changed[0] ^= 1;
        assert!(pair(b"1").1.open(changed).is_err());
        assert_eq!(greeted(br#"{"v":2,"nonce":""}"#), Err("WORKER_VERSION"));
        assert_eq!(read_frame(&mut &b"DKW1\xff\xff\xff\xff"[..], 0), Err("WORKER_PROTOCOL"));
        assert_eq!(read_frame(&mut &b"GET / HTTP/1.1"[..], 0), Err("WORKER_PROTOCOL"));
        assert_eq!(read_frame(&mut &b"noise DKW1\0\0\0\x01x"[..], 64).unwrap(), b"x");
    }
}
