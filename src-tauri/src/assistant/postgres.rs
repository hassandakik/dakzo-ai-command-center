//! A real PostgreSQL server for one rehearsal: made from the programs that
//! are already installed, in a temporary folder of its own, reachable only
//! from this computer with a random password, and deleted afterwards. No
//! server of the owner is contacted. Scripts run as a role without rights to
//! files, programs or other databases. DAKZO speaks to the server itself:
//! `psql` would also carry out shell commands written in a script.
use super::{files, migrate::{self, State, Table, Ground}, store::{self, R}};
use std::{io::{Read, Write}, net::{TcpListener, TcpStream}, path::{Path, PathBuf}, process::{Child, Command, Stdio}, time::{Duration, Instant}};

const PREFIX: &str = "dakzo-postgres-";
const LONGEST: Duration = Duration::from_secs(90);
/// What a rehearsal may write, and what one answer may hold.
const MOST_DISK: u64 = 1 << 30;
const MOST_ANSWER: usize = 64 << 20;
const ROLE: &str = "trial";

fn program(name: &str) -> String { if cfg!(windows) { format!("{name}.exe") } else { name.into() } }
fn number(at: &Path) -> Option<u32> { at.file_name()?.to_str()?.split('.').next()?.parse().ok() }
/// The newest installed PostgreSQL from 12 on, only in the usual places: a
/// project cannot name another program.
pub(super) fn installed() -> Option<(PathBuf, u32)> {
    let mut roots: Vec<PathBuf> = Vec::new();
    #[cfg(windows)] for k in ["ProgramW6432", "ProgramFiles"] { if let Some(v) = std::env::var_os(k) { roots.push(PathBuf::from(v).join("PostgreSQL")) } }
    #[cfg(not(windows))] roots.extend(["/usr/lib/postgresql", "/Library/PostgreSQL"].map(PathBuf::from));
    let all = roots.iter().filter_map(|r| std::fs::read_dir(r).ok()).flat_map(|d| d.flatten()).filter_map(|e| Some((e.path().join("bin"), number(&e.path())?)));
    all.filter(|(b, n)| *n >= 12 && ["initdb", "postgres", "pg_ctl"].iter().all(|p| b.join(program(p)).is_file())).max_by_key(|x| x.1)
}
/// Signs that a script was written for PostgreSQL and not for SQLite.
pub(super) fn meant(sql: &str) -> bool {
    let low = sql.to_lowercase();
    let words: std::collections::HashSet<&str> = low.split(|c: char| !(c.is_alphanumeric() || c == '_')).collect();
    ["serial", "bigserial", "smallserial", "jsonb", "timestamptz", "bytea", "tsvector", "plpgsql", "gen_random_uuid", "uuid_generate_v4", "regclass", "nextval"].iter().any(|w| words.contains(w))
        || low.contains("$$") || low.contains("::") || low.contains("'{}'") || ["create extension", "create type", "alter column", "using gin", "using gist", "as identity", "index concurrently", "add constraint", "create schema"].iter().any(|p| low.contains(p))
}

struct Server { child: Child, dir: PathBuf, bin: PathBuf, port: u16, key: String }
fn command(bin: &Path, name: &str) -> Command {
    let mut c = Command::new(bin.join(program(name)));
    c.env_clear().env("LC_ALL", "C").env("TZ", "UTC").current_dir(bin).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    for k in ["SystemRoot", "WINDIR", "SystemDrive", "TEMP", "TMP", "ComSpec"] { if let Some(v) = std::env::var_os(k) { c.env(k, v); } }
    #[cfg(windows)] {
        use std::os::windows::process::CommandExt;
        if let Some(v) = std::env::var_os("SystemRoot") { c.env("PATH", PathBuf::from(v).join("System32")); }
        c.creation_flags(0x0800_0000);
    }
    #[cfg(not(windows))] c.env("PATH", "/usr/bin:/bin");
    // PostgreSQL refuses to run as root, which only the build machine does.
    #[cfg(all(unix, debug_assertions))] if root() { use std::os::unix::process::CommandExt; c.uid(65534).gid(65534); }
    c
}
#[cfg(all(unix, debug_assertions))]
fn root() -> bool { use std::os::unix::fs::MetadataExt; std::fs::metadata("/proc/self").is_ok_and(|m| m.uid() == 0) }
/// On Windows the server refuses to run for an administrator. Its own tool
/// starts it without those rights, and then it is no child of DAKZO.
fn by_tool() -> bool { cfg!(windows) }
fn halt(bin: &Path, dir: &Path) {
    if dir.join("data/postmaster.pid").exists() { let _ = command(bin, "pg_ctl").arg("stop").arg("-D").arg(dir.join("data")).args(["-m", "immediate", "-w", "-t", "10"]).status(); }
}
fn remove(dir: &Path, bin: &Path) {
    halt(bin, dir);
    for _ in 0..20 { if std::fs::remove_dir_all(dir).is_ok() || !dir.exists() { break } std::thread::sleep(Duration::from_millis(100)) }
}
/// Servers a crash of DAKZO left behind; younger ones may still be at work.
fn sweep(bin: &Path) {
    for e in std::fs::read_dir(std::env::temp_dir()).into_iter().flatten().flatten() {
        let old = e.metadata().ok().filter(|m| m.is_dir()).and_then(|m| m.modified().ok()).and_then(|t| t.elapsed().ok()).is_some_and(|a| a > LONGEST * 4);
        if old && e.file_name().to_string_lossy().starts_with(PREFIX) { remove(&e.path(), bin) }
    }
}
impl Drop for Server {
    fn drop(&mut self) {
        remove(&self.dir, &self.bin);
        if !matches!(self.child.try_wait(), Ok(Some(_))) { let _ = self.child.kill(); }
        let _ = self.child.wait();
        if self.dir.exists() { let _ = std::fs::remove_dir_all(&self.dir); }
    }
}
fn weight(dir: &Path) -> u64 {
    std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| match e.metadata() { Ok(m) if m.is_dir() => weight(&e.path()), Ok(m) => m.len(), Err(_) => 0 }).sum()
}
/// A running server with an empty database that belongs to the trial role.
fn start(bin: &Path, stop: &dyn Fn() -> bool) -> R<Server> {
    sweep(bin);
    let bad = "POSTGRES_START_FAILED";
    let dir = std::fs::canonicalize(std::env::temp_dir()).map_err(|_| bad)?.join(format!("{PREFIX}{}", store::id()));
    std::fs::create_dir(&dir).map_err(|_| bad)?;
    #[cfg(unix)] { use std::os::unix::fs::PermissionsExt; let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)); }
    #[cfg(all(unix, debug_assertions))] if root() { let _ = std::os::unix::fs::chown(&dir, Some(65534), Some(65534)); }
    let dir = PathBuf::from(super::plain(&dir));
    let made = (|| {
        let key = format!("{}{}", store::id(), store::id()).replace('-', "");
        let file = dir.join("key");
        std::fs::write(&file, &key).map_err(|_| bad)?;
        #[cfg(all(unix, debug_assertions))] if root() { let _ = std::os::unix::fs::chown(&file, Some(65534), Some(65534)); }
        #[cfg(unix)] { use std::os::unix::fs::PermissionsExt; let _ = std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)); }
        let data = dir.join("data");
        let mut init = command(bin, "initdb").arg("-D").arg(&data).args(["-U", "keeper", "-A", "password", "-E", "UTF8", "--locale=C", "--no-sync"]).arg(format!("--pwfile={}", file.display())).spawn().map_err(|_| bad)?;
        let began = Instant::now();
        loop {
            match init.try_wait() { Ok(Some(s)) if s.success() => break, Ok(None) if !stop() && began.elapsed() < LONGEST => std::thread::sleep(Duration::from_millis(30)), _ => { let _ = init.kill(); let _ = init.wait(); return Err(if stop() { "CANCELLED" } else { bad }) } }
        }
        let _ = std::fs::remove_file(&file);
        // A port is free only until someone else takes it: then once more.
        for again in 0..3 {
            if again > 0 && by_tool() { halt(bin, &dir); }
            let port = TcpListener::bind(("127.0.0.1", 0)).and_then(|l| l.local_addr()).map_err(|_| bad)?.port();
            let mut c = command(bin, if by_tool() { "pg_ctl" } else { "postgres" });
            if by_tool() { c.arg("start"); }
            c.arg("-D").arg(&data);
            let mut written = String::new();
            for s in [&format!("port={port}"), "listen_addresses=127.0.0.1", "unix_socket_directories=", "max_connections=6", "superuser_reserved_connections=1", "shared_buffers=16MB", "dynamic_shared_memory_type=mmap", "fsync=off", "full_page_writes=off", "autovacuum=off", "jit=off", "max_wal_size=64MB", "min_wal_size=32MB", "temp_file_limit=200MB", "max_parallel_workers=0", "logging_collector=off"] {
                if s.starts_with("dynamic") && cfg!(windows) { continue }
                if by_tool() { if let Some((k, v)) = s.split_once('=') { written += &format!("{k} = '{v}'\n"); } } else { c.args(["-c", s]); }
            }
            if by_tool() {
                use std::io::Write as _;
                std::fs::OpenOptions::new().append(true).open(data.join("postgresql.conf")).and_then(|mut f| f.write_all(written.as_bytes())).map_err(|_| bad)?;
                c.arg("-W").arg("-l").arg(dir.join("log"));
            }
            let mut child = c.spawn().map_err(|_| bad)?;
            let from = Instant::now();
            loop {
                if stop() || matches!(child.try_wait(), Ok(Some(s)) if !by_tool() || !s.success()) || from.elapsed() > Duration::from_secs(30) { break }
                if let Ok(mut l) = Line::open(port, "keeper", "postgres", &key) {
                    let ready = l.ask(&format!("CREATE ROLE {ROLE} LOGIN PASSWORD '{key}t'"), stop).and_then(|_| l.ask(&format!("CREATE DATABASE {ROLE} OWNER {ROLE}"), stop)).and_then(|_| l.ask("REVOKE CONNECT ON DATABASE postgres, template1 FROM PUBLIC", stop));
                    // Versions before 15 let everybody create in `public`; its owner may in all.
                    let ready = ready.is_ok() && Line::open(port, "keeper", ROLE, &key).is_ok_and(|mut l| l.ask(&format!("ALTER SCHEMA public OWNER TO {ROLE}"), stop).is_ok());
                    if ready { return Ok(Server { child, dir: dir.clone(), bin: bin.into(), port, key: format!("{key}t") }) }
                    break;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            let _ = child.kill();
            let _ = child.wait();
            if stop() { return Err("CANCELLED") }
        }
        Err(bad)
    })();
    if made.is_err() {
        #[cfg(test)] println!("{:?}", std::fs::read_to_string(dir.join("log")));
        remove(&dir, bin)
    }
    made
}

type Row = Vec<Option<String>>;
/// One connection in the server's own language (version 3).
struct Line { s: TcpStream, open: bool }
impl Line {
    fn open(port: u16, user: &str, base: &str, key: &str) -> R<Self> {
        let bad = |_| "POSTGRES_FAILED";
        let s = TcpStream::connect_timeout(&([127, 0, 0, 1], port).into(), Duration::from_secs(2)).map_err(bad)?;
        s.set_read_timeout(Some(Duration::from_millis(100))).map_err(bad)?;
        s.set_write_timeout(Some(Duration::from_secs(10))).map_err(bad)?;
        let mut l = Line { s, open: false };
        let hello = [&196_608u32.to_be_bytes()[..], b"user\0", user.as_bytes(), b"\0database\0", base.as_bytes(), b"\0\0"].concat();
        l.s.write_all(&(hello.len() as u32 + 4).to_be_bytes()).and_then(|_| l.s.write_all(&hello)).map_err(bad)?;
        let from = Instant::now();
        let slow = || from.elapsed() > Duration::from_secs(10);
        loop {
            let (kind, body) = l.next(&slow)?;
            match (kind, body.get(..4)) {
                (b'R', Some([0, 0, 0, 0])) => {}
                (b'R', Some([0, 0, 0, 3])) => l.say(b'p', &[key.as_bytes(), b"\0"].concat())?,
                (b'R', _) | (b'E', _) => return Err("POSTGRES_FAILED"),
                (b'Z', _) => return Ok(l),
                _ => {}
            }
        }
    }
    fn say(&mut self, kind: u8, body: &[u8]) -> R<()> { self.s.write_all(&[&[kind][..], &(body.len() as u32 + 4).to_be_bytes(), body].concat()).map_err(|_| "POSTGRES_FAILED") }
    fn fill(&mut self, to: &mut [u8], stop: &dyn Fn() -> bool) -> R<()> {
        let mut at = 0;
        while at < to.len() {
            match self.s.read(&mut to[at..]) {
                Ok(0) => return Err("POSTGRES_FAILED"),
                Ok(n) => at += n,
                Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut | std::io::ErrorKind::Interrupted) => {}
                Err(_) => return Err("POSTGRES_FAILED"),
            }
            if stop() { return Err("POSTGRES_STOPPED") }
        }
        Ok(())
    }
    fn next(&mut self, stop: &dyn Fn() -> bool) -> R<(u8, Vec<u8>)> {
        let mut head = [0; 5];
        self.fill(&mut head, stop)?;
        let long = (u32::from_be_bytes([head[1], head[2], head[3], head[4]]) as usize).checked_sub(4).filter(|n| *n <= MOST_ANSWER).ok_or("POSTGRES_STOPPED")?;
        let mut body = vec![0; long];
        self.fill(&mut body, stop)?;
        Ok((head[0], body))
    }
    /// The rows of one statement, or what the server says is wrong with it.
    fn tell(&mut self, sql: &str, stop: &dyn Fn() -> bool) -> R<Result<Vec<Row>, String>> {
        if sql.contains('\0') { return Ok(Err("The script contains a zero byte.".into())) }
        self.say(b'Q', &[sql.as_bytes(), b"\0"].concat())?;
        let (mut rows, mut wrong, mut size) = (Vec::new(), None, 0);
        loop {
            let (kind, b) = self.next(stop)?;
            match kind {
                b'D' => { size += b.len(); if size > MOST_ANSWER { return Err("POSTGRES_STOPPED") } rows.push(cells(&b).ok_or("POSTGRES_FAILED")?) }
                b'E' => wrong = Some(complaint(&b)),
                // Rows that a file or `psql` would have to send.
                b'G' => self.say(b'f', b"rows for COPY FROM STDIN are not sent in a rehearsal\0")?,
                b'Z' => { self.open = b.first() != Some(&b'I'); return Ok(wrong.map_or(Ok(rows), Err)) }
                _ => {}
            }
        }
    }
    fn ask(&mut self, sql: &str, stop: &dyn Fn() -> bool) -> R<Vec<Row>> { self.tell(sql, stop)?.map_err(|_| "POSTGRES_FAILED") }
}
fn cells(b: &[u8]) -> Option<Row> {
    let count = u16::from_be_bytes(b.get(..2)?.try_into().ok()?);
    let (mut at, mut out) = (2, Vec::new());
    for _ in 0..count {
        let long = i32::from_be_bytes(b.get(at..at + 4)?.try_into().ok()?);
        at += 4;
        out.push(if long < 0 { None } else { let t = b.get(at..at + long as usize)?; at += long as usize; Some(String::from_utf8_lossy(t).into_owned()) });
    }
    Some(out)
}
fn complaint(b: &[u8]) -> String {
    let of = |k: u8| b.split(|c| *c == 0).find(|f| f.first() == Some(&k)).map(|f| String::from_utf8_lossy(&f[1..]).into_owned());
    [of(b'M'), of(b'D'), of(b'H')].into_iter().flatten().collect::<Vec<_>>().join(" ")
}
/// The statements of a script, each run by itself like `psql -f` does. A
/// semicolon in text, a comment, a function body or brackets ends nothing.
fn split(sql: &str) -> Vec<&str> {
    let b = sql.as_bytes();
    let word = |c: u8| c.is_ascii_alphanumeric() || c == b'_' || c >= 128;
    let to = |from: usize, what: &str| sql[from..].find(what).map_or(b.len(), |i| from + i + what.len());
    let (mut out, mut start, mut n, mut deep, mut body, mut before) = (Vec::new(), 0, 0, 0i32, 0i32, "");
    while n < b.len() {
        match b[n] {
            b'\'' => {
                let escapes = n > 0 && matches!(b[n - 1], b'e' | b'E') && (n < 2 || !word(b[n - 2]));
                n += 1;
                while n < b.len() && b[n] != b'\'' { n += if escapes && b[n] == b'\\' { 2 } else { 1 } }
                n += 1;
            }
            b'"' => n = to(n + 1, "\""),
            b'-' if b.get(n + 1) == Some(&b'-') => n = to(n, "\n"),
            b'/' if b.get(n + 1) == Some(&b'*') => {
                let mut open = 0;
                while n < b.len() { if b[n..].starts_with(b"/*") { open += 1; n += 2 } else if b[n..].starts_with(b"*/") { open -= 1; n += 2; if open == 0 { break } } else { n += 1 } }
            }
            b'$' if n == 0 || !word(b[n - 1]) => {
                let end = b[n + 1..].iter().position(|c| !word(*c)).map(|i| n + 1 + i);
                match end { Some(e) if b[e] == b'$' && !b[n + 1].is_ascii_digit() => n = to(e + 1, &sql[n..=e]), _ => n += 1 }
            }
            b'(' => { deep += 1; n += 1 }
            b')' => { deep -= 1; n += 1 }
            b';' if deep <= 0 && body == 0 => { out.push(&sql[start..n]); n += 1; start = n; deep = 0; before = "" }
            c if word(c) => {
                let from = n;
                while n < b.len() && word(b[n]) { n += 1 }
                let w = &sql[from..n];
                // The body of an SQL function: BEGIN ATOMIC … END.
                if body == 0 { if before.eq_ignore_ascii_case("begin") && w.eq_ignore_ascii_case("atomic") { body = 1 } }
                else if w.eq_ignore_ascii_case("case") { body += 1 } else if w.eq_ignore_ascii_case("end") { body -= 1 }
                before = w;
            }
            _ => n += 1,
        }
    }
    if start < b.len() { out.push(&sql[start..]) }
    out.into_iter().filter(|s| !blank(s)).collect()
}
/// Nothing but space and comments.
fn blank(s: &str) -> bool {
    let mut t = s.trim_start();
    loop {
        if let Some(r) = t.strip_prefix("--") { t = r.split_once('\n').map_or("", |x| x.1).trim_start() }
        else if let Some(r) = t.strip_prefix("/*") { t = r.split_once("*/").map_or("", |x| x.1).trim_start() }
        else { return t.is_empty() }
    }
}

const SCHEMAS: &str = "n.nspname <> 'information_schema' AND n.nspname !~ '^pg_'";
/// Everything apart from tables and columns: kind, name and definition.
fn others() -> String {
    let own = |class: &str, oid: &str| format!("NOT EXISTS (SELECT 1 FROM pg_catalog.pg_depend x WHERE x.classid='pg_catalog.{class}'::regclass AND x.objid={oid} AND x.deptype='e')");
    [
        format!("SELECT 'constraint', n.nspname, r.relname||'.'||c.conname, pg_catalog.pg_get_constraintdef(c.oid) FROM pg_catalog.pg_constraint c JOIN pg_catalog.pg_class r ON r.oid=c.conrelid JOIN pg_catalog.pg_namespace n ON n.oid=r.relnamespace WHERE c.contype<>'n' AND {SCHEMAS}"),
        format!("SELECT 'index', n.nspname, r.relname, pg_catalog.pg_get_indexdef(r.oid) FROM pg_catalog.pg_index i JOIN pg_catalog.pg_class r ON r.oid=i.indexrelid JOIN pg_catalog.pg_namespace n ON n.oid=r.relnamespace WHERE NOT EXISTS (SELECT 1 FROM pg_catalog.pg_constraint c WHERE c.conindid=r.oid) AND {SCHEMAS}"),
        format!("SELECT 'view', n.nspname, r.relname, pg_catalog.pg_get_viewdef(r.oid) FROM pg_catalog.pg_class r JOIN pg_catalog.pg_namespace n ON n.oid=r.relnamespace WHERE r.relkind IN('v','m') AND {} AND {SCHEMAS}", own("pg_class", "r.oid")),
        format!("SELECT 'sequence', n.nspname, r.relname, '' FROM pg_catalog.pg_class r JOIN pg_catalog.pg_namespace n ON n.oid=r.relnamespace WHERE r.relkind='S' AND NOT EXISTS (SELECT 1 FROM pg_catalog.pg_depend x WHERE x.objid=r.oid AND x.deptype IN('a','i')) AND {SCHEMAS}"),
        format!("SELECT 'type', n.nspname, t.typname, (SELECT string_agg(e.enumlabel, ', ' ORDER BY e.enumsortorder) FROM pg_catalog.pg_enum e WHERE e.enumtypid=t.oid) FROM pg_catalog.pg_type t JOIN pg_catalog.pg_namespace n ON n.oid=t.typnamespace WHERE t.typtype IN('e','d','r') AND {} AND {SCHEMAS}", own("pg_type", "t.oid")),
        format!("SELECT 'function', n.nspname, p.proname||'('||pg_catalog.pg_get_function_identity_arguments(p.oid)||')', CASE WHEN p.prokind IN('f','p') THEN pg_catalog.pg_get_functiondef(p.oid) END FROM pg_catalog.pg_proc p JOIN pg_catalog.pg_namespace n ON n.oid=p.pronamespace WHERE {} AND {SCHEMAS}", own("pg_proc", "p.oid")),
        format!("SELECT 'trigger', n.nspname, r.relname||'.'||g.tgname, pg_catalog.pg_get_triggerdef(g.oid) FROM pg_catalog.pg_trigger g JOIN pg_catalog.pg_class r ON r.oid=g.tgrelid JOIN pg_catalog.pg_namespace n ON n.oid=r.relnamespace WHERE NOT g.tgisinternal AND {SCHEMAS}"),
        "SELECT 'extension', 'public', e.extname, '' FROM pg_catalog.pg_extension e WHERE e.extname<>'plpgsql'".into(),
        format!("SELECT 'schema', 'public', n.nspname, '' FROM pg_catalog.pg_namespace n WHERE n.nspname<>'public' AND {SCHEMAS}"),
        "SELECT 'policy', p.schemaname, p.tablename||'.'||p.policyname, concat_ws(' ', p.permissive, p.roles, p.cmd, p.qual, p.with_check) FROM pg_catalog.pg_policies p".into(),
    ].join(" UNION ALL ")
}
fn quoted(n: &str) -> String { format!("\"{}\"", n.replace('"', "\"\"")) }
fn shown(schema: &str, name: &str) -> String { if schema == "public" { name.into() } else { format!("{schema}.{name}") } }

/// The server as the ground of a rehearsal.
pub(super) struct Real<'a> { line: Line, server: Server, version: u32, stop: Box<dyn Fn() -> bool + 'a> }
pub(super) fn real<'a>(stop: impl Fn() -> bool + 'a) -> R<Real<'a>> {
    let (bin, version) = installed().ok_or("POSTGRES_NOT_FOUND")?;
    let began = Instant::now();
    let server = start(&bin, &stop)?;
    let (dir, looked) = (server.dir.clone(), std::cell::Cell::new(Instant::now()));
    // The emergency stop, the time and the space on the disk all end it.
    let stop: Box<dyn Fn() -> bool + 'a> = Box::new(move || stop() || began.elapsed() > LONGEST || looked.get().elapsed() > Duration::from_millis(500) && { looked.set(Instant::now()); weight(&dir) > MOST_DISK });
    Ok(Real { line: Line::open(server.port, ROLE, ROLE, &server.key)?, server, version, stop })
}
impl Ground for Real<'_> {
    fn name(&self) -> String { format!("PostgreSQL {} database", self.version) }
    fn hint(&self) -> &'static str { "The test server has only the role that runs the script, no rights to files or programs, and no data but the sample rows." }
    fn run(&mut self, sql: &str) -> R<Result<(), String>> {
        for one in split(sql) {
            match self.line.tell(one, &*self.stop) {
                Ok(Ok(_)) => {}
                Ok(Err(e)) => return Ok(Err(files::clip(&e, 400))),
                Err("POSTGRES_STOPPED") => return Ok(Err("interrupted: it took too long, grew too large or was stopped.".into())),
                Err(e) => return Err(e),
            }
        }
        Ok(Ok(()))
    }
    fn open(&self) -> bool { self.line.open }
    fn undo(&mut self) -> R<()> { self.line.ask("ROLLBACK", &*self.stop).map(|_| ()) }
    fn look(&mut self) -> R<State> {
        // A second connection: settings of the script do not reach it.
        let mut l = Line::open(self.server.port, ROLE, ROLE, &self.server.key)?;
        let stop = &*self.stop;
        let mut s = State::default();
        let get = |r: &Row, n: usize| r.get(n).cloned().flatten().unwrap_or_default();
        let columns = l.ask(&format!("SELECT n.nspname, r.relname, a.attname, concat_ws(' ', pg_catalog.format_type(a.atttypid,a.atttypmod), CASE WHEN a.attnotnull THEN 'not null' END, pg_catalog.pg_get_expr(d.adbin,d.adrelid), a.attidentity, a.attgenerated) FROM pg_catalog.pg_class r JOIN pg_catalog.pg_namespace n ON n.oid=r.relnamespace LEFT JOIN pg_catalog.pg_attribute a ON a.attrelid=r.oid AND a.attnum>0 AND NOT a.attisdropped LEFT JOIN pg_catalog.pg_attrdef d ON d.adrelid=r.oid AND d.adnum=a.attnum WHERE r.relkind IN('r','p') AND {SCHEMAS} ORDER BY 1,2"), stop)?;
        let mut tables: std::collections::BTreeMap<(String, String), Table> = Default::default();
        for r in &columns { let t = tables.entry((get(r, 0), get(r, 1))).or_default(); if !get(r, 2).is_empty() { t.columns.insert(get(r, 2), get(r, 3).trim().to_lowercase()); } }
        for ((schema, name), mut t) in tables {
            let sums: String = t.columns.keys().map(|c| { let v = format!("coalesce('t'||({}::text),'n') COLLATE \"C\"", quoted(c)); format!(", md5(string_agg({v}, E'\\x01' ORDER BY {v}))") }).collect();
            let r = l.ask(&format!("SELECT count(*){sums} FROM {}.{}", quoted(&schema), quoted(&name)), stop)?;
            let r = r.first().ok_or("POSTGRES_FAILED")?;
            t.rows = get(r, 0).parse().map_err(|_| "POSTGRES_FAILED")?;
            t.values = t.columns.keys().enumerate().map(|(n, c)| (c.clone(), get(r, n + 1))).collect();
            s.tables.insert(shown(&schema, &name), t);
        }
        for r in l.ask(&others(), stop)? { s.other.insert(format!("{} {}", get(&r, 0), shown(&get(&r, 1), &get(&r, 2))), get(&r, 3)); }
        Ok(s)
    }
    fn broken(&mut self) -> R<Vec<String>> {
        let stop = &*self.stop;
        let mut l = Line::open(self.server.port, ROLE, ROLE, &self.server.key)?;
        let of = |rows: Vec<Row>, what: &str| rows.into_iter().filter_map(|mut r| r.pop().flatten()).map(|n| format!("{n} {what}")).collect::<Vec<_>>();
        let mut out = of(l.ask("SELECT conname FROM pg_catalog.pg_constraint WHERE NOT convalidated", stop)?, "is NOT VALID: the rows that exist were never checked against it");
        out.extend(of(l.ask("SELECT indexrelid::regclass::text FROM pg_catalog.pg_index WHERE NOT indisvalid", stop)?, "is an unusable index"));
        Ok(out)
    }
}
/// Rebuilds a database from its scripts and runs one more, all or nothing.
pub(super) fn replay(log: &[String], more: &str, stop: impl Fn() -> bool) -> R<Vec<migrate::Seen>> {
    let mut g = real(stop)?;
    for sql in log.iter().map(String::as_str).chain([more]) { if g.run(sql)?.is_err() || g.open() { return Err("STAGING_SCRIPT_FAILED") } }
    Ok(migrate::seen(g.look()?))
}

#[cfg(test)]
mod tests {
    use super::*;
    const SCHEMA: &str = "CREATE TYPE state AS ENUM ('new','paid'); CREATE TABLE people(id serial PRIMARY KEY, name text NOT NULL); CREATE TABLE orders(id bigserial PRIMARY KEY, person int NOT NULL REFERENCES people(id), state state DEFAULT 'new', extra jsonb DEFAULT '{}', made timestamptz);";
    const ROWS: &str = "INSERT INTO people(name) VALUES('Ana'),('O''Mar; x'); INSERT INTO orders(person,made) VALUES(1,'2026-01-01Z');";
    fn test(up: &str, down: &str) -> migrate::Report { migrate::rehearse_on(&mut real(|| false).unwrap(), &migrate::Plan { schema: vec![SCHEMA.into()], up: up.into(), down: down.into(), sample: ROWS.into() }).unwrap() }
    fn has(r: migrate::Report, what: &str) { assert!(!r.ok && r.text.contains(what), "{what}: {}", r.text) }
    #[test]
    fn a_script_is_cut_only_where_a_statement_ends() {
        let t = "-- a; b\nSELECT 'x;y', E'it\\'s;', \"a;b\"; /* c; /* d; */ e; */ CREATE FUNCTION f() RETURNS int AS $body$ BEGIN; RETURN 1; END $body$ LANGUAGE plpgsql;\nCREATE RULE r AS ON INSERT TO t DO (SELECT 1; SELECT 2);CREATE FUNCTION g() RETURNS int BEGIN ATOMIC SELECT CASE WHEN true THEN 1 END; SELECT 2; END; SELECT $1; -- end;";
        let all = split(t);
        assert_eq!(all.len(), 5, "{all:#?}");
        assert!(all[1].contains("END $body$ LANGUAGE") && all[3].trim_end().ends_with("END") && split(" ; ;-- x").is_empty() && split("SELECT 'open").len() == 1 && split("SELECT $").len() == 1);
        assert!(meant("id BIGSERIAL") && meant("a::int") && !meant("CREATE TABLE people(id INTEGER PRIMARY KEY, name TEXT); ALTER TABLE people ADD COLUMN mail TEXT;"));
    }
    /// Without an installed PostgreSQL there is nothing to start, and it says so.
    fn here() -> bool { let yes = installed().is_some(); if !yes { assert_eq!(real(|| false).err(), Some("POSTGRES_NOT_FOUND")); println!("no PostgreSQL on this computer: only the refusal was tested") } yes }
    #[test]
    fn a_sound_migration_goes_forward_and_back_on_a_real_server() {
        if !here() { return }
        let r = test("ALTER TABLE orders ADD COLUMN paid_at timestamptz DEFAULT now(); CREATE INDEX CONCURRENTLY by_person ON orders(person); CREATE FUNCTION twice(n int) RETURNS int LANGUAGE plpgsql AS $$ BEGIN RETURN n*2; END $$; CREATE VIEW names AS SELECT name FROM people;", "DROP VIEW names; DROP FUNCTION twice(int); DROP INDEX by_person; ALTER TABLE orders DROP COLUMN paid_at;");
        assert!(r.ok && ["orders.paid_at added", "index by_person added", "function twice(n integer) added", "view names added", "restored the same", "throwaway PostgreSQL"].iter().all(|w| r.text.contains(w)), "{}", r.text);
    }
    #[test]
    fn what_only_a_real_server_notices_is_reported() {
        if !here() { return }
        std::thread::scope(|s| {
            s.spawn(|| has(test("ALTER TYPE state ADD VALUE 'sent';", "SELECT 1;"), "type state changed"));
            s.spawn(|| has(test("ALTER TABLE orders ADD CONSTRAINT late CHECK (extra ? 'x') NOT VALID;", "ALTER TABLE orders DROP CONSTRAINT late;"), "late is NOT VALID"));
            s.spawn(|| has(test("ALTER TABLE people ALTER COLUMN name TYPE int USING length(name);", "ALTER TABLE people ALTER COLUMN name TYPE text;"), "values of people.name changed"));
        });
        std::thread::scope(|s| {
            s.spawn(|| has(test("ALTER TABLE people ADD COLUMN a int NOT NULL;", ""), "contains null values"));
            s.spawn(|| has(test("CREATE TABLE a(x int); ALTER TABLE nobody ADD COLUMN b int;", ""), "stopped halfway"));
            s.spawn(|| has(test("BEGIN; CREATE TABLE a(x int); ALTER TABLE nobody ADD COLUMN b int; COMMIT;", ""), "Nothing was left behind"));
        });
    }
    /// The script has no way to files, programs or the keeper's rights, and
    /// nothing of the server stays.
    #[test]
    fn a_script_cannot_leave_the_throwaway_server() {
        if !here() { return }
        let file = std::env::temp_dir().join(format!("dakzo-{}", store::id()));
        let mut g = real(|| false).unwrap();
        let dir = g.server.dir.clone();
        for sql in [format!("COPY (SELECT 1) TO '{}'", file.display()), "COPY people FROM PROGRAM 'id'".into(), "SELECT pg_read_file('postgresql.conf')".into(), "SET ROLE keeper".into(), "RESET ROLE; CREATE ROLE x SUPERUSER".into(), "ALTER SYSTEM SET fsync=on".into(), "CREATE EXTENSION dblink".into(), "CREATE EXTENSION file_fdw".into(), format!("\\! touch {}", file.display()), "SELECT lo_import('/etc/passwd')".into(), "SET session_replication_role=replica".into(), "SET temp_file_limit=-1".into()] {
            assert!(g.run(&sql).unwrap().is_err(), "{sql}");
        }
        assert!(!file.exists() && Line::open(g.server.port, "keeper", "postgres", "").is_err());
        assert!(dir.exists());
        let port = g.server.port;
        drop(g);
        assert!(!dir.exists() && TcpStream::connect(("127.0.0.1", port)).is_err());
        // Asked to stop, it ends at once and is gone as well.
        let halt = std::cell::Cell::new(false);
        let mut g = real(|| halt.get()).unwrap();
        halt.set(true);
        assert!(g.run("SELECT pg_sleep(60)").unwrap().unwrap_err().contains("interrupted"));
        assert_eq!(real(|| true).err(), Some("CANCELLED"));
    }
}
