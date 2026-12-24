//! Backup, restore, power and memory awareness, start with Windows, quiet
//! hours and the support report. None of this touches the controller journal
//! or the emergency stop.
use super::{files, vault, store::{self, R}, Assistant, Inner};
use rusqlite::{Connection, OpenFlags};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

const KEEP: usize = 7;
const DAY: i64 = 86_400_000;
/// Files stored beside the database that belong in a backup.
pub(super) const STORES: [&str; 3] = ["attachments", "artifacts", "backups"];

pub(crate) fn downloads() -> R<PathBuf> {
    let dir = super::home().map(|h| h.join("Downloads")).ok_or("DOWNLOADS_UNAVAILABLE")?;
    std::fs::create_dir_all(&dir).map_err(|_| "DOWNLOADS_UNAVAILABLE")?;
    Ok(dir)
}
/// Creates a new file in Downloads without replacing an existing one.
pub(crate) fn to_downloads(name: &str, write: impl FnOnce(std::fs::File) -> std::io::Result<()>) -> R<Value> {
    let (dir, name) = (downloads()?, super::file_name(name)?);
    let (stem, extension) = name.rsplit_once('.').map_or((name.as_str(), String::new()), |(s, e)| (s, format!(".{e}")));
    for n in 0..1000 {
        let target = dir.join(if n == 0 { name.clone() } else { format!("{stem} ({n}){extension}") });
        match std::fs::OpenOptions::new().create_new(true).write(true).open(&target) {
            Ok(f) => { write(f).map_err(|_| "DOWNLOAD_FAILED")?; return Ok(json!({"path":super::plain(&target)})) }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(_) => return Err("DOWNLOAD_FAILED"),
        }
    }
    Err("DOWNLOAD_FAILED")
}

fn stamp(db: &Connection) -> R<String> { db.query_row("SELECT strftime('%Y%m%d-%H%M%S','now','localtime')", [], |r| r.get(0)).map_err(store::db_err) }
fn backup_name(name: &str) -> bool { name.starts_with("dakzo-") && name.ends_with(".dakzo") && name.len() < 120 && !name.contains(['/', '\\', ':']) }

/// One self-contained file: a consistent database copy plus stored files.
pub(super) fn write_backup(inner: &Inner, label: &str) -> R<PathBuf> {
    let dir = inner.dir.join("saves");
    std::fs::create_dir_all(&dir).map_err(|_| "BACKUP_FAILED")?;
    let (name, partial) = {
        let db = inner.db()?;
        // Two in the same second must not collide.
        let at = stamp(&db)?;
        let name = (1..100).map(|n| if n == 1 { format!("dakzo-{at}-{label}.dakzo") } else { format!("dakzo-{at}.{n}-{label}.dakzo") }).find(|n| !dir.join(n).exists()).ok_or("BACKUP_FAILED")?;
        let partial = dir.join(format!("{}.partial", store::id()));
        db.execute("VACUUM INTO ?1", [partial.to_string_lossy()]).map_err(|_| "BACKUP_FAILED")?;
        (name, partial)
    };
    let target = dir.join(name);
    let result = (|| -> R<()> {
        let mut copy = vault::connect(&partial).map_err(|_| "BACKUP_FAILED")?;
        copy.execute_batch("DELETE FROM app_lock; VACUUM;").map_err(|_| "BACKUP_FAILED")?;
        let t = copy.transaction().map_err(|_| "BACKUP_FAILED")?;
        t.execute_batch("CREATE TABLE bundle(kind TEXT NOT NULL, id TEXT NOT NULL, sha256 TEXT NOT NULL, data BLOB NOT NULL)").map_err(|_| "BACKUP_FAILED")?;
        for kind in STORES {
            for entry in std::fs::read_dir(inner.dir.join(kind)).into_iter().flatten().flatten() {
                let Ok(id) = super::uuid(&entry.file_name().to_string_lossy()) else { continue };
                // A chat deleted meanwhile takes its files with it.
                let Ok(data) = vault::read(&entry.path()) else { continue };
                t.execute("INSERT INTO bundle VALUES(?1,?2,?3,?4)", rusqlite::params![kind, id, files::sha(&data), data]).map_err(|_| "BACKUP_FAILED")?;
            }
        }
        t.commit().map_err(|_| "BACKUP_FAILED")?;
        drop(copy);
        verify(&partial)?;
        std::fs::File::options().write(true).open(&partial).and_then(|f| f.sync_all()).map_err(|_| "BACKUP_FAILED")?;
        if target.exists() { return Err("BACKUP_FAILED") }
        std::fs::rename(&partial, &target).map_err(|_| "BACKUP_FAILED")
    })();
    if let Err(code) = result { let _ = std::fs::remove_file(&partial); return Err(code) }
    Ok(target)
}
/// Accepts only an undamaged file with exactly the structure of its version, so a
/// foreign file cannot bring triggers, views or unexpected tables with it.
fn verify(path: &Path) -> R<Connection> {
    let db = vault::connect_with(path, OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX).map_err(|_| "BACKUP_DAMAGED")?;
    db.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA cell_size_check=ON;").map_err(|_| "BACKUP_DAMAGED")?;
    let version: i64 = db.query_row("PRAGMA user_version", [], |r| r.get(0)).map_err(|_| "BACKUP_DAMAGED")?;
    // Backups began with version 2. Older ones are upgraded when they are opened.
    if !(2..=store::VERSION).contains(&version) { return Err("BACKUP_OTHER_VERSION") }
    if store::shape(&db).map_err(|_| "BACKUP_DAMAGED")? != store::shape(&store::blank(version)?)? { return Err("BACKUP_DAMAGED") }
    let whole: String = db.query_row("PRAGMA integrity_check(1)", [], |r| r.get(0)).map_err(|_| "BACKUP_DAMAGED")?;
    let broken = !store::rows(&db, "PRAGMA foreign_key_check", &[]).map_err(|_| "BACKUP_DAMAGED")?.is_empty();
    if whole != "ok" || broken { return Err("BACKUP_DAMAGED") }
    {
        let mut all = db.prepare("SELECT kind,id,sha256,data FROM bundle").map_err(|_| "BACKUP_DAMAGED")?;
        let mut found = all.query([]).map_err(|_| "BACKUP_DAMAGED")?;
        while let Some(r) = found.next().map_err(|_| "BACKUP_DAMAGED")? {
            let (kind, id, sha, data) = (|| Ok::<_, rusqlite::Error>((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, Vec<u8>>(3)?)))().map_err(|_| "BACKUP_DAMAGED")?;
            if !STORES.contains(&kind.as_str()) || super::uuid(&id).ok().as_deref() != Some(&id) || files::sha(&data) != sha { return Err("BACKUP_DAMAGED") }
        }
    }
    Ok(db)
}

/// Puts the stored files of a verified backup in their places.
fn unpack(inner: &Inner, new: &Connection) -> R<()> {
    let mut all = new.prepare("SELECT kind,id,data FROM bundle").map_err(|_| "RESTORE_FAILED")?;
    let mut found = all.query([]).map_err(|_| "RESTORE_FAILED")?;
    while let Some(r) = found.next().map_err(|_| "RESTORE_FAILED")? {
        let get = |i| r.get::<_, String>(i).map_err(|_| "RESTORE_FAILED");
        let (dir, id) = (inner.dir.join(get(0)?), get(1)?);
        let data: Vec<u8> = r.get(2).map_err(|_| "RESTORE_FAILED")?;
        std::fs::create_dir_all(&dir).and_then(|_| vault::write(&dir.join(id), &data)).map_err(|_| "RESTORE_FAILED")?;
    }
    Ok(())
}
/// Brings older data up to date. Restored work never starts by itself.
pub(super) fn settle(staged: &Path) -> R<()> {
    let new = store::open(staged).map_err(|_| "RESTORE_FAILED")?;
    new.execute_batch("UPDATE schedules SET enabled=0; UPDATE goals SET status='paused' WHERE status='running'; UPDATE checks SET every=0;").map_err(|_| "RESTORE_FAILED")?;
    new.execute_batch(super::services::AFTER_RESTORE).map_err(|_| "RESTORE_FAILED")?;
    // The numbers for the search by meaning belong to the replaced chats.
    new.execute("DELETE FROM settings WHERE key=?1", [super::meaning::MODEL]).map_err(|_| "RESTORE_FAILED")?;
    new.close().map_err(|_| "RESTORE_FAILED")
}
/// A verified backup as the start of a rescue. What was deleted since then
/// stays deleted if the damaged file can still tell.
pub(super) fn from_backup(inner: &Inner, name: &str, staged: &Path, old: &Connection) -> R<()> {
    if !backup_name(name) { return Err("NOT_FOUND") }
    let source = inner.dir.join("saves").join(name);
    if !std::fs::symlink_metadata(&source).is_ok_and(|m| m.is_file()) { return Err("NOT_FOUND") }
    std::fs::copy(source, staged).map_err(|_| "RESTORE_FAILED")?;
    let new = verify(staged)?;
    let _ = super::keeping::after_restore(old, &new, true);
    unpack(inner, &new)?;
    new.execute_batch("DROP TABLE bundle; VACUUM;").map_err(|_| "RESTORE_FAILED")?;
    new.close().map_err(|_| "RESTORE_FAILED")
}

impl Assistant {
    pub(super) fn backup(&self, label: &str) -> R<Value> {
        let path = write_backup(&self.inner, label)?;
        if label == "auto" {
            let mut old: Vec<PathBuf> = std::fs::read_dir(self.inner.dir.join("saves")).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.to_string_lossy().ends_with("-auto.dakzo")).collect();
            old.sort();
            for extra in old.iter().rev().skip(KEEP) { let _ = std::fs::remove_file(extra); }
            self.trim_saves()?;
        }
        Ok(json!({"name":path.file_name().map(|n| n.to_string_lossy().into_owned())}))
    }
    /// Daily while DAKZO runs, counted from the newest existing backup.
    pub(super) fn backup_if_due(&self, now: i64) -> R<bool> {
        {
            let db = self.inner.db()?;
            if store::setting(&db, "auto_backup").as_deref() == Some("0") || store::conversations(&db, "")?.is_empty() { return Ok(false) }
        }
        let newest = self.backups_here()?.iter().filter_map(|b| b["modified_ms"].as_i64()).max();
        if newest.is_some_and(|t| now - t < DAY) { return Ok(false) }
        self.backup("auto").map(|_| true)
    }
    pub(super) fn backups(&self) -> R<Vec<Value>> {
        let mut all = self.backups_here()?;
        all.extend(Self::found(&[("downloads", super::home().map(|h| h.join("Downloads"))), ("outside", super::outside::folder(&self.inner))]));
        all.sort_by_key(|b| std::cmp::Reverse(b["modified_ms"].as_i64()));
        Ok(all)
    }
    /// Without the other places, which can be slow or away.
    pub(super) fn backups_here(&self) -> R<Vec<Value>> {
        let mut all = Self::found(&[("dakzo", Some(self.inner.dir.join("saves")))]);
        all.sort_by_key(|b| std::cmp::Reverse(b["modified_ms"].as_i64()));
        Ok(all)
    }
    fn found(places: &[(&str, Option<PathBuf>)]) -> Vec<Value> {
        let mut all = Vec::new();
        for (place, dir) in places {
            for e in dir.as_ref().and_then(|d| std::fs::read_dir(d).ok()).into_iter().flatten().flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                let Some(meta) = e.metadata().ok().filter(|m| m.is_file() && backup_name(&name)) else { continue };
                let modified = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis() as i64);
                all.push(json!({"name":name,"place":place,"size":meta.len(),"modified_ms":modified,"sealed":super::sealed::is(&e.path())}));
            }
        }
        all
    }
    fn backup_path(&self, place: &str, name: &str) -> R<PathBuf> {
        if !backup_name(name) { return Err("NOT_FOUND") }
        let path = match place { "dakzo" => self.inner.dir.join("saves"), "downloads" => downloads()?, "outside" => super::outside::folder(&self.inner).ok_or("NOT_FOUND")?, _ => return Err("NOT_FOUND") }.join(name);
        if std::fs::symlink_metadata(&path).is_ok_and(|m| m.is_file()) { Ok(path) } else { Err("NOT_FOUND") }
    }
    /// A checked copy under a password, still beside the data; the caller moves it on and deletes it.
    pub(super) fn sealed_copy(&self, name: &str, password: &str) -> R<PathBuf> {
        let beside = || self.inner.dir.join("saves").join(format!("{}.partial", store::id()));
        let (source, partial, bare) = (self.backup_path("dakzo", name)?, beside(), beside());
        let result = (|| {
            // An encrypted backup opens only here, so its content is taken out of it first.
            let here = vault::on(&self.inner.dir);
            if here { vault::portable(&source, &bare)?; }
            let from = std::fs::File::open(if here { &bare } else { &source }).map_err(|_| "BACKUP_FAILED")?;
            let out = std::fs::File::create(&partial).map_err(|_| "BACKUP_FAILED")?;
            super::sealed::seal(from, &out, password)?;
            super::sealed::open(std::fs::File::open(&partial).map_err(|_| "BACKUP_FAILED")?, std::io::sink(), password)
        })();
        let _ = std::fs::remove_file(&bare);
        if let Err(code) = result { let _ = std::fs::remove_file(&partial); return Err(code) }
        Ok(partial)
    }
    /// A copy for another disk, normally protected by a password.
    pub(super) fn export_backup(&self, name: &str, password: Option<&str>) -> R<Value> {
        let mut from = std::fs::File::open(self.backup_path("dakzo", name)?).map_err(|_| "NOT_FOUND")?;
        // Encrypted backups open only here; a copy for elsewhere needs its own password.
        if vault::on(&self.inner.dir) && password.is_none() { return Err("BACKUP_NEEDS_PASSWORD") }
        if let Some(password) = password {
            let partial = self.sealed_copy(name, password)?;
            let result = std::fs::File::open(&partial).map_err(|_| "BACKUP_FAILED").and_then(|mut done| to_downloads(&name.replace(".dakzo", "-protected.dakzo"), |mut f| std::io::copy(&mut done, &mut f).and_then(|_| f.sync_all())));
            let _ = std::fs::remove_file(&partial);
            return result;
        }
        to_downloads(name, |mut f| std::io::copy(&mut from, &mut f).and_then(|_| f.sync_all()))
    }
    pub(super) fn delete_backup(&self, name: &str) -> R<Value> {
        std::fs::remove_file(self.backup_path("dakzo", name)?).map_err(|_| "NOT_FOUND")?;
        Ok(Value::Null)
    }
    /// Replaces chats, memory, files and settings with a verified backup. The
    /// current data is backed up first, and is put back if anything fails.
    pub(super) fn restore(&self, place: &str, name: &str, password: &str, delete_again: bool) -> R<Value> {
        let inner = &self.inner;
        // Held throughout, so no task can start on data that is being replaced.
        let active = inner.active.lock().unwrap_or_else(|e| e.into_inner());
        if !active.is_empty() { return Err("TASKS_RUNNING") }
        let source = self.backup_path(place, name)?;
        let staged = inner.dir.join("restore.partial");
        let _ = std::fs::remove_file(&staged);
        let result = (|| -> R<Value> {
            if super::sealed::is(&source) {
                let (from, to) = (std::fs::File::open(&source).map_err(|_| "NOT_FOUND")?, std::fs::File::create(&staged).map_err(|_| "RESTORE_FAILED")?);
                super::sealed::open(from, to, password)?;
            } else { std::fs::copy(&source, &staged).map_err(|_| "RESTORE_FAILED")?; }
            let new = verify(&staged)?;
            let safety = write_backup(inner, "before-restore")?;
            let mut held = inner.store.lock().unwrap_or_else(|e| e.into_inner());
            super::keeping::after_restore(held.as_ref().map_err(|e| *e)?, &new, delete_again).map_err(|_| "RESTORE_FAILED")?;
            unpack(inner, &new)?;
            new.execute_batch("DROP TABLE bundle; VACUUM;").map_err(|_| "RESTORE_FAILED")?;
            new.close().map_err(|_| "RESTORE_FAILED")?;
            {
                settle(&staged)?;
                let new = store::open(&staged).map_err(|_| "RESTORE_FAILED")?;
                super::lock::carry(held.as_ref().map_err(|e| *e)?, &new).map_err(|_| "RESTORE_FAILED")?;
                super::policy::carry(held.as_ref().map_err(|e| *e)?, &new).map_err(|_| "RESTORE_FAILED")?;
                new.close().map_err(|_| "RESTORE_FAILED")?;
            }
            vault::fit(&inner.dir, &staged).map_err(|_| "RESTORE_FAILED")?;
            // The backup itself already keeps the older form.
            for v in 2..store::VERSION { let _ = std::fs::remove_file(staged.with_extension(format!("v{v}.sqlite"))); }
            let (live, aside) = (inner.dir.join("assistant.sqlite"), inner.dir.join("assistant.replaced.sqlite"));
            let side = |p: &Path, s: &str| PathBuf::from(format!("{}{s}", p.display()));
            *held = Err("ASSISTANT_STORE_FAILED");
            let _ = std::fs::remove_file(&aside);
            let swapped = std::fs::rename(&live, &aside).and_then(|_| std::fs::rename(&staged, &live));
            // The closed database already folded these into the main file.
            for s in ["-wal", "-shm"] { let _ = std::fs::remove_file(side(&live, s)); }
            *held = if swapped.is_ok() { store::open(&live) } else { Err("RESTORE_FAILED") };
            if held.is_err() {
                if aside.exists() { let _ = std::fs::remove_file(&live); let _ = std::fs::rename(&aside, &live); }
                *held = store::open(&live);
                return Err("RESTORE_FAILED");
            }
            let _ = std::fs::remove_file(&aside);
            Ok(json!({"safety":safety.file_name().map(|n| n.to_string_lossy().into_owned())}))
        })();
        let _ = std::fs::remove_file(&staged);
        result
    }

    /// Why background work should wait now. Chats the owner starts never wait.
    pub(super) fn defer_background(&self) -> R<Option<&'static str>> {
        let (floor, saver, aside) = {
            let db = self.inner.db()?;
            (store::setting(&db, "battery_floor").and_then(|v| v.parse().ok()).unwrap_or(30u8), store::setting(&db, "power_profile").as_deref() == Some("saver") || super::pace::hours(&db), store::setting(&db, "step_aside").as_deref() != Some("0"))
        };
        if let Some(why) = defer(&machine(), floor, saver) { return Ok(Some(why)) }
        if self.inner.disk.lock().unwrap_or_else(|e| e.into_inner()).short { return Ok(Some("LOW_DISK")) }
        if self.inner.heat.lock().unwrap_or_else(|e| e.into_inner()).hot { return Ok(Some("TOO_HOT")) }
        if aside && full_screen() { return Ok(Some("FULL_SCREEN_APP")) }
        Ok((aside && self.inner.load.lock().unwrap_or_else(|e| e.into_inner()).busy).then_some("COMPUTER_BUSY"))
    }
    /// Runs on the scheduler thread, which owns the request to stay awake: the
    /// system drops it by itself when that thread or DAKZO ends.
    pub(super) fn watch_machine(&self) {
        // DAKZO's own work also uses the processor and must not count against itself.
        let working = !self.inner.active.lock().unwrap_or_else(|e| e.into_inner()).is_empty();
        self.inner.load.lock().unwrap_or_else(|e| e.into_inner()).add(processor_times(), working);
        let want = self.stay_awake(&machine(), store::now_ms()).unwrap_or(false);
        self.inner.awake.store(keep_awake(want) && want, std::sync::atomic::Ordering::Release);
    }
    pub(super) fn watch_heat(&self) {
        let working = !self.inner.active.lock().unwrap_or_else(|e| e.into_inner()).is_empty();
        let limit = self.inner.db().ok().and_then(|db| store::setting(&db, "heat_limit")).and_then(|v| v.parse().ok()).unwrap_or(90);
        let limit = super::pace::heat(limit, self.inner.night());
        let reading = if limit > 0 { super::heat::read(working) } else { None };
        self.inner.heat.lock().unwrap_or_else(|e| e.into_inner()).add(reading, limit);
    }
    /// Only if the owner chose it, on mains power, and while there is work that
    /// can continue without the owner.
    pub(super) fn stay_awake(&self, m: &Machine, now: i64) -> R<bool> {
        if m.plugged != Some(true) || (self.inner.fence)().is_err() { return Ok(false) }
        let db = self.inner.db()?;
        if store::setting(&db, "power_profile").as_deref() != Some("unattended") && !super::pace::hours(&db) { return Ok(false) }
        db.query_row("SELECT EXISTS(SELECT 1 FROM runs WHERE status IN('queued','running') AND ended_ms IS NULL) OR EXISTS(SELECT 1 FROM schedules WHERE enabled=1 AND next_ms<=?1)", [now + 12 * 3_600_000], |r| r.get(0)).map_err(store::db_err)
    }
    pub(crate) fn quiet_now(&self) -> bool { self.inner.db().is_ok_and(|db| quiet(&db)) }

    /// Facts for support. Never includes chats, memory, file names or paths.
    pub(super) fn report(&self) -> R<Value> {
        let health = self.call(super::Request::Health {})?;
        let db = self.inner.db()?;
        let count = |t: &str| db.query_row(&format!("SELECT count(*) FROM {t}"), [], |r| r.get::<_, i64>(0)).unwrap_or(-1);
        let settings: serde_json::Map<_, _> = store::rows(&db, "SELECT key,value FROM settings", &[])?.into_iter().filter_map(|r| Some((r["key"].as_str()?.to_owned(), r["value"].clone()))).filter(|(k, _)| !["instructions", "dashboard", "dashboards"].contains(&k.as_str()) && super::SETTINGS.iter().any(|(known, _)| known == k)).collect();
        let counts: serde_json::Map<String, Value> = ["projects", "conversations", "runs", "memories", "schedules", "artifacts", "goals"].iter().map(|t| ((*t).to_owned(), count(t).into())).collect();
        let report = json!({
            "report": "DAKZO support report", "created_ms": store::now_ms(), "version": env!("CARGO_PKG_VERSION"), "platform": std::env::consts::OS, "store_version": store::VERSION,
            "execution": health["execution"], "ollama": health["ollama"], "sandbox": health["sandbox"], "git": health["git"], "machine": self.vitals(),
            "models": health["models"].as_array().map(|m| m.iter().map(|m| json!({"name":m["name"],"size":m["size"]})).collect::<Vec<_>>()),
            "settings": settings,
            "counts": counts,
            // Error text can quote a file or command, so only plain codes are listed.
            "run_errors": store::rows(&db, "SELECT error,mode,model,COUNT(*) AS times,MAX(ended_ms) AS last_ms FROM runs WHERE error IS NOT NULL AND error NOT GLOB '*[^A-Z0-9_]*' GROUP BY error,mode,model ORDER BY last_ms DESC LIMIT 50", &[])?,
            "tool_errors": store::rows(&db, "SELECT tool,error,COUNT(*) AS times FROM activities WHERE error IS NOT NULL AND error NOT GLOB '*[^A-Z0-9_]*' GROUP BY tool,error ORDER BY times DESC LIMIT 50", &[])?,
        });
        let name = format!("dakzo-support-{}.json", stamp(&db)?);
        drop(db);
        let body = super::redact::redact(&serde_json::to_string_pretty(&report).map_err(|_| "DOWNLOAD_FAILED")?);
        to_downloads(&name, |mut f| std::io::Write::write_all(&mut f, body.as_bytes()))
    }
}

/// Local wall-clock check; a range such as 22:00–07:00 crosses midnight.
/// Nights of the overnight profile are quiet as well.
pub(crate) fn quiet(db: &Connection) -> bool { between(db, "quiet_from", "quiet_to") || super::pace::hours(db) }
pub(super) fn between(db: &Connection, from: &str, to: &str) -> bool {
    let (Some(from), Some(to)) = (store::setting(db, from).filter(|v| v.len() == 5), store::setting(db, to).filter(|v| v.len() == 5)) else { return false };
    let Ok(now) = db.query_row("SELECT strftime('%H:%M','now','localtime')", [], |r| r.get::<_, String>(0)) else { return false };
    within(&now, &from, &to)
}
fn within(now: &str, from: &str, to: &str) -> bool { if from <= to { now >= from && now < to } else { now >= from || now < to } }

#[derive(Default, Clone, Debug)]
pub(crate) struct Machine { pub battery: Option<u8>, pub plugged: Option<bool>, pub memory_total: Option<u64>, pub memory_free: Option<u64> }
fn defer(m: &Machine, floor: u8, saver: bool) -> Option<&'static str> {
    if saver && m.plugged == Some(false) { return Some("ON_BATTERY") }
    if m.plugged == Some(false) && m.battery.is_some_and(|b| b < floor) { return Some("LOW_BATTERY") }
    if m.memory_free.is_some_and(|f| f < 1 << 30) { return Some("LOW_MEMORY") }
    None
}
/// Busy after half a minute of high use by other programs, free again after one
/// clearly calmer reading, so short peaks change nothing.
#[derive(Default)]
pub(crate) struct Load { last: Option<(u64, u64)>, pub used: Option<u64>, high: u8, pub busy: bool }
impl Load {
    fn add(&mut self, now: Option<(u64, u64)>, own_work: bool) {
        let before = std::mem::replace(&mut self.last, now);
        if let (Some((i, a)), Some((ib, ab))) = (now, before) { let all = a.saturating_sub(ab); if all > 0 { self.used = Some(100 - (i.saturating_sub(ib) * 100 / all).min(100)) } }
        let (Some((idle, all)), Some((idle_before, all_before)), false) = (now, before, own_work) else { (self.high, self.busy) = (0, false); return };
        let (idle, all) = (idle.saturating_sub(idle_before), all.saturating_sub(all_before));
        if all == 0 { return }
        let used = 100 - (idle * 100 / all).min(100);
        if used >= 80 { self.high = (self.high + 1).min(6); self.busy |= self.high == 6 }
        else if used < 60 { (self.high, self.busy) = (0, false) }
        else { self.high = 0 }
    }
}
/// One task always; each further one needs four processor cores and 8 GB of
/// memory in the computer, and that memory, processor and power allow it now.
fn fits(m: &Machine, processor: Option<u64>, cores: usize) -> usize {
    const GB: u64 = 1 << 30;
    let (Some(total), Some(free)) = (m.memory_total, m.memory_free) else { return 1 };
    if m.plugged == Some(false) || processor.is_some_and(|p| p >= 85) || free < (total / 8).max(3 * GB) { return 1 }
    // A computer sold with 16 GB reports a little less.
    (cores / 4).min(((total + GB) / (8 * GB)) as usize).clamp(1, 4)
}
pub(crate) const CAN_STAY_AWAKE: bool = cfg!(windows);
#[cfg(windows)]
fn keep_awake(on: bool) -> bool {
    #[link(name = "kernel32")]
    extern "system" { fn SetThreadExecutionState(flags: u32) -> u32; }
    // SAFETY: takes flags only. Continuous, plus system-required while on; the
    // screen may still turn off and no Windows setting is changed.
    unsafe { SetThreadExecutionState(0x8000_0000 | u32::from(on)) != 0 }
}
#[cfg(not(windows))]
fn keep_awake(_: bool) -> bool { false }
/// A game, video or presentation fills the screen.
#[cfg(windows)]
fn full_screen() -> bool {
    #[link(name = "shell32")]
    extern "system" { fn SHQueryUserNotificationState(state: *mut i32) -> i32; }
    let mut state = 0;
    // SAFETY: only fills the integer passed to it.
    unsafe { SHQueryUserNotificationState(&mut state) == 0 && (2..=4).contains(&state) }
}
#[cfg(not(windows))]
fn full_screen() -> bool { false }
/// Idle and total processor time since the computer started.
#[cfg(windows)]
fn processor_times() -> Option<(u64, u64)> {
    #[repr(C)] #[derive(Default)] struct Time { low: u32, high: u32 }
    #[link(name = "kernel32")]
    extern "system" { fn GetSystemTimes(idle: *mut Time, kernel: *mut Time, user: *mut Time) -> i32; }
    let (mut idle, mut kernel, mut user) = (Time::default(), Time::default(), Time::default());
    // SAFETY: only fills the three structures. Kernel time includes idle time.
    if unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) } == 0 { return None }
    let n = |t: &Time| u64::from(t.high) << 32 | u64::from(t.low);
    Some((n(&idle), n(&kernel) + n(&user)))
}
#[cfg(not(windows))]
fn processor_times() -> Option<(u64, u64)> {
    let stat = std::fs::read_to_string("/proc/stat").ok()?;
    let n: Vec<u64> = stat.lines().next()?.split_whitespace().skip(1).take(8).filter_map(|v| v.parse().ok()).collect();
    Some((n.get(3)? + n.get(4)?, n.iter().sum()))
}
impl Assistant {
    /// How many tasks fit at once. Running ones are never stopped for this; it
    /// only decides whether another one may begin.
    pub(super) fn room(&self) -> usize {
        let used = self.inner.load.lock().unwrap_or_else(|e| e.into_inner()).used;
        fits(&machine(), used, std::thread::available_parallelism().map_or(1, |n| n.get()))
    }
    pub(super) fn vitals(&self) -> Value {
        let m = machine();
        let (used, free) = (self.inner.load.lock().unwrap_or_else(|e| e.into_inner()).used, self.inner.disk.lock().unwrap_or_else(|e| e.into_inner()).free);
        json!({"battery":m.battery,"plugged":m.plugged,"memory_total":m.memory_total,"memory_free":m.memory_free,"processor":used,"disk_free":free})
    }
}

#[cfg(windows)]
pub(crate) fn machine() -> Machine {
    #[repr(C)] #[derive(Default)] struct Power { ac: u8, flag: u8, percent: u8, saver: u8, left: u32, full: u32 }
    #[repr(C)] #[derive(Default)] struct Memory { size: u32, load: u32, total: u64, free: u64, page_total: u64, page_free: u64, virtual_total: u64, virtual_free: u64, extended: u64 }
    #[link(name = "kernel32")]
    extern "system" { fn GetSystemPowerStatus(p: *mut Power) -> i32; fn GlobalMemoryStatusEx(m: *mut Memory) -> i32; }
    let (mut p, mut m) = (Power::default(), Memory { size: std::mem::size_of::<Memory>() as u32, ..Default::default() });
    // SAFETY: both calls only fill the correctly sized structures passed to them.
    let (power, memory) = unsafe { (GetSystemPowerStatus(&mut p) != 0, GlobalMemoryStatusEx(&mut m) != 0) };
    Machine {
        // Flag 128 means no battery; 255 means unknown.
        battery: (power && p.percent <= 100 && p.flag != 255 && p.flag & 128 == 0).then_some(p.percent),
        plugged: (power && p.ac <= 1).then_some(p.ac == 1),
        memory_total: memory.then_some(m.total), memory_free: memory.then_some(m.free),
    }
}
#[cfg(not(windows))]
pub(crate) fn machine() -> Machine {
    let info = std::fs::read_to_string("/proc/meminfo").unwrap_or_default();
    let memory = |key: &str| info.lines().find_map(|l| l.strip_prefix(key)?.split_whitespace().next()?.parse::<u64>().ok()).map(|k| k * 1024);
    let read = |p: PathBuf| std::fs::read_to_string(p).ok().map(|s| s.trim().to_owned());
    let supplies: Vec<PathBuf> = std::fs::read_dir("/sys/class/power_supply").into_iter().flatten().flatten().map(|e| e.path()).collect();
    let battery = supplies.iter().find(|p| read(p.join("type")).as_deref() == Some("Battery"));
    Machine { battery: battery.and_then(|p| read(p.join("capacity"))?.parse().ok()), plugged: battery.and_then(|p| read(p.join("status"))).map(|s| s != "Discharging"), memory_total: memory("MemTotal:"), memory_free: memory("MemAvailable:") }
}

/// Start with Windows uses the signed-in user's own Run entry. It needs no
/// administrator rights and is removed by the same switch.
#[cfg(all(windows, not(debug_assertions)))]
mod autostart {
    use std::os::windows::ffi::OsStrExt;
    const USER: isize = 0x8000_0001u32 as i32 as isize;
    #[link(name = "advapi32")]
    extern "system" {
        fn RegSetKeyValueW(key: isize, sub: *const u16, name: *const u16, kind: u32, data: *const u16, size: u32) -> i32;
        fn RegDeleteKeyValueW(key: isize, sub: *const u16, name: *const u16) -> i32;
        fn RegGetValueW(key: isize, sub: *const u16, name: *const u16, flags: u32, kind: *mut u32, data: *mut u16, size: *mut u32) -> i32;
    }
    fn wide(s: &std::ffi::OsStr) -> Vec<u16> { s.encode_wide().chain([0]).collect() }
    fn names() -> (Vec<u16>, Vec<u16>) { (wide("Software\\Microsoft\\Windows\\CurrentVersion\\Run".as_ref()), wide("DAKZO".as_ref())) }
    fn command() -> Option<Vec<u16>> {
        let mut c: std::ffi::OsString = "\"".into();
        c.push(std::env::current_exe().ok()?);
        c.push("\" --background");
        Some(wide(&c))
    }
    /// On only when the entry starts this exact installation.
    pub(super) fn get() -> Option<bool> {
        let ((key, name), mut data) = (names(), vec![0u16; 2048]);
        let mut size = (data.len() * 2) as u32;
        // SAFETY: strings are NUL-terminated and `size` is the buffer's byte length.
        let code = unsafe { RegGetValueW(USER, key.as_ptr(), name.as_ptr(), 2, std::ptr::null_mut(), data.as_mut_ptr(), &mut size) };
        match code { 0 => { data.truncate(size as usize / 2); Some(command()? == data) } 2 => Some(false), _ => None }
    }
    pub(super) fn set(on: bool) -> bool {
        let (key, name) = names();
        let Some(data) = command() else { return false };
        // SAFETY: as above; the registry call copies the data before returning.
        let code = unsafe { if on { RegSetKeyValueW(USER, key.as_ptr(), name.as_ptr(), 1, data.as_ptr(), (data.len() * 2) as u32) } else { RegDeleteKeyValueW(USER, key.as_ptr(), name.as_ptr()) } };
        code == 0 || !on && code == 2
    }
}
#[cfg(not(all(windows, not(debug_assertions))))]
mod autostart { pub(super) fn get() -> Option<bool> { None } pub(super) fn set(_: bool) -> bool { false } }

pub(crate) fn autostart() -> Option<bool> { autostart::get() }
pub(crate) fn set_autostart(on: bool) -> R<Value> {
    if autostart::get().is_none() { return Err("AUTOSTART_UNAVAILABLE") }
    if autostart::set(on) && autostart::get() == Some(on) { Ok(json!({"on":on})) } else { Err("AUTOSTART_FAILED") }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn background_work_waits_only_for_real_shortages() {
        let m = |battery, plugged, free| Machine { battery, plugged, memory_total: Some(16 << 30), memory_free: free };
        assert_eq!(defer(&m(Some(20), Some(false), None), 30, false), Some("LOW_BATTERY"));
        assert_eq!(defer(&m(Some(20), Some(true), None), 30, false), None);
        assert_eq!(defer(&m(Some(20), Some(false), None), 0, false), None);
        assert_eq!(defer(&m(None, None, Some(500 << 20)), 30, false), Some("LOW_MEMORY"));
        assert_eq!(defer(&Machine::default(), 30, false), None);
    }
    /// Run by the guided Windows test: what this computer really reports.
    #[test]
    #[ignore = "prints the readings of the computer it runs on"]
    fn readings_of_this_computer() {
        let (m, heat) = (machine(), super::super::heat::read(true));
        let awake = keep_awake(true) && keep_awake(false);
        println!("READING {}", json!({"battery":m.battery,"plugged":m.plugged,"memory_gb":m.memory_total.map(|b| b >> 30),"free_gb":m.memory_free.map(|b| b >> 30),"celsius":heat.map(|h| h.0),"sensor":heat.map(|h| h.1),"full_screen":full_screen(),"stays_awake":awake,"browser":super::super::browser::find().map(|b| b.0),"text_recognition":super::super::scan::tests::state()}));
    }
    #[test]
    fn battery_protection_waits_for_mains_power() {
        let m = |plugged| Machine { battery: Some(95), plugged, ..Default::default() };
        assert_eq!((defer(&m(Some(false)), 30, true), defer(&m(Some(true)), 30, true), defer(&m(None), 30, true)), (Some("ON_BATTERY"), None, None));
    }
    #[test]
    fn only_lasting_load_from_other_programs_counts_as_busy() {
        let (mut l, mut at) = (Load::default(), (0u64, 0u64));
        let mut run = |l: &mut Load, used: u64, times: usize, own: bool| { for _ in 0..times { at = (at.0 + 100 - used, at.1 + 100); l.add(Some(at), own) } l.busy };
        assert!(!run(&mut l, 95, 6, false), "the first reading has nothing to compare with");
        assert!(run(&mut l, 95, 1, false) && run(&mut l, 70, 3, false), "stays busy until it is clearly calmer");
        assert!(!run(&mut l, 20, 1, false) && !run(&mut l, 95, 5, false) && !run(&mut l, 10, 1, false));
        assert!(!run(&mut l, 100, 20, true), "own work");
        l.add(None, false);
        assert!(!l.busy && processor_times().is_some_and(|(idle, all)| idle <= all && all > 0));
    }
    #[test]
    fn the_number_of_tasks_follows_the_computer() {
        const GB: u64 = 1 << 30;
        let m = |total: u64, free: u64, plugged| Machine { memory_total: Some(total * GB), memory_free: Some(free * GB), plugged, ..Default::default() };
        assert_eq!(fits(&m(32, 20, None), Some(30), 16), 4);
        assert_eq!(fits(&m(15, 9, Some(true)), None, 8), 2);
        assert_eq!(fits(&m(64, 50, None), None, 2), 1, "few cores");
        assert_eq!(fits(&m(32, 3, None), None, 16), 1, "little memory left");
        assert_eq!(fits(&m(32, 20, Some(false)), None, 16), 1, "on battery");
        assert_eq!(fits(&m(32, 20, None), Some(90), 16), 1, "processor busy");
        assert_eq!(fits(&Machine::default(), None, 16), 1, "unknown");
    }
    #[test]
    fn quiet_hours_may_cross_midnight() {
        assert!(within("23:10", "22:00", "07:00") && within("06:59", "22:00", "07:00") && !within("07:00", "22:00", "07:00"));
        assert!(within("13:00", "12:00", "14:00") && !within("11:59", "12:00", "14:00") && !within("12:00", "12:00", "12:00"));
    }
    #[test]
    fn this_machine_reports_plausible_memory() {
        let m = machine();
        assert!(m.memory_total.unwrap() >= m.memory_free.unwrap() && m.memory_free.unwrap() > 0);
    }
}
