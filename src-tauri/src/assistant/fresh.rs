//! What DAKZO remembers of project files, so that a chat does not read every
//! file again for each search: which three-letter pieces occur in a file, but
//! never its text. A file that changed is read again; what the search shows
//! always comes from the file as it is now. A new commit or branch and the
//! passing of an hour also make it look again. Kept in memory only.
use super::{files::{self, Hit}, store::R};
use std::{collections::{HashMap, HashSet}, fs, path::{Path, PathBuf}, sync::{Arc, Mutex, OnceLock}, time::{Duration, Instant, SystemTime, UNIX_EPOCH}};

const HOUR: Duration = Duration::from_secs(3600);
const PROJECTS: usize = 6;
/// Size and times of a file: a cheap sign that it is still the same.
#[derive(Clone, PartialEq, Debug)]
struct Sign { size: u64, changed: u128, inner: i128 }
fn sign(m: &fs::Metadata) -> Option<Sign> {
    let changed = m.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_nanos();
    #[cfg(unix)] let inner = { use std::os::unix::fs::MetadataExt; i128::from(m.ctime()) * 1_000_000_000 + i128::from(m.ctime_nsec()) };
    #[cfg(not(unix))] let inner = 0;
    Some(Sign { size: m.len(), changed, inner })
}
struct Entry { sign: Option<Sign>, read: Instant, text: bool, bits: Box<[u64]> }
#[derive(Default)]
struct Index { files: HashMap<String, Entry>, head: String }
/// How much a search had to do.
#[derive(Default, Debug, PartialEq)]
pub(super) struct Did { pub files: usize, pub read: usize, pub cut: bool }

fn all() -> &'static Mutex<Vec<(PathBuf, Arc<Mutex<Index>>)>> { static ALL: OnceLock<Mutex<Vec<(PathBuf, Arc<Mutex<Index>>)>>> = OnceLock::new(); ALL.get_or_init(Mutex::default) }
fn of(root: &Path) -> Arc<Mutex<Index>> {
    let mut all = all().lock().unwrap_or_else(|e| e.into_inner());
    let found = all.iter().position(|x| x.0 == root).map(|i| all.remove(i)).unwrap_or_else(|| (root.to_path_buf(), Arc::default()));
    all.push(found.clone());
    if all.len() > PROJECTS { all.remove(0); }
    found.1
}
fn spots(a: char, b: char, c: char) -> [u64; 2] { let n = (a as u64) << 42 | (b as u64) << 21 | c as u64; let h = (n ^ n >> 29).wrapping_mul(0x9E37_79B9_7F4A_7C15); [h >> 20, (h ^ h >> 31).wrapping_mul(0xBF58_476D_1CE4_E5B9) >> 20] }
fn pieces(text: &str) -> HashSet<[u64; 2]> { let mut out = HashSet::new(); let (mut a, mut b) = (' ', ' '); for (n, c) in text.chars().enumerate() { if n >= 2 { out.insert(spots(a, b, c)); } (a, b) = (b, c) } out }
fn bits(text: &str) -> Box<[u64]> {
    // A search looks at one line at a time and in small letters.
    let mut all = HashSet::new();
    for l in text.lines() { all.extend(pieces(&l.to_lowercase())) }
    let mut out = vec![0u64; (all.len() / 6).next_power_of_two().clamp(16, 8192)];
    let most = out.len() as u64 * 64;
    for s in all.into_iter().flatten() { let s = s % most; out[(s / 64) as usize] |= 1 << (s % 64) }
    out.into()
}
/// Whether a word can be in the file. A yes may be wrong, a no never is.
fn maybe(e: &Entry, word: &HashSet<[u64; 2]>) -> bool { let most = e.bits.len() as u64 * 64; word.iter().flatten().all(|s| { let s = s % most; e.bits[(s / 64) as usize] >> (s % 64) & 1 == 1 }) }
/// The commit the folder stands on, read without starting Git.
fn head(root: &Path) -> String {
    if files::git_elsewhere(root) { return String::new() }
    let dir = root.join(".git");
    let dir = if dir.is_file() { fs::read_to_string(&dir).ok().and_then(|t| t.strip_prefix("gitdir:").map(|p| root.join(p.trim()))).unwrap_or(dir) } else { dir };
    let head = fs::read_to_string(dir.join("HEAD")).unwrap_or_default();
    let Some(name) = head.trim().strip_prefix("ref: ") else { return head.trim().into() };
    if files::inside(&dir, name).is_none() { return String::new() }
    let shared = fs::read_to_string(dir.join("commondir")).map(|p| dir.join(p.trim())).unwrap_or_else(|_| dir.clone());
    let at = [&dir, &shared].iter().find_map(|d| fs::read_to_string(d.join(name)).ok()).or_else(|| fs::read_to_string(shared.join("packed-refs")).ok()?.lines().find(|l| l.ends_with(&format!(" {name}"))).and_then(|l| l.split(' ').next()).map(str::to_owned));
    format!("{name} {}", at.unwrap_or_default().trim())
}
fn text(path: &Path) -> Option<String> { fs::read(path).ok().filter(|b| !b.contains(&0)).and_then(|b| String::from_utf8(b).ok()) }

/// Shows every file that can contain one of the words, by name or by text, as
/// it is now. `visit` ends the walk with `false`.
pub(super) fn each(root: &Path, words: &[String], stop: &dyn Fn() -> bool, visit: &mut dyn FnMut(&str, &str) -> bool) -> R<Did> {
    let shared = of(root);
    let mut index = shared.lock().unwrap_or_else(|e| e.into_inner());
    let now = head(root);
    if index.head != now {
        // Files that a commit, a branch or a merge brought are looked at again.
        let at = |h: &str| h.rsplit(' ').next().filter(|c| c.len() >= 40 && c.bytes().all(|b| b.is_ascii_hexdigit())).map(str::to_owned);
        let between = match (at(&index.head), at(&now)) { (Some(a), Some(b)) if a == b => Some(String::new()), (Some(a), Some(b)) => files::git(root, &["-c", "core.quotepath=off", "diff", "--name-only", "--no-renames", "--relative", &a, &b], false, stop).ok().filter(|o| o.ok && !o.text.contains("more bytes not shown]")).map(|o| o.text), _ => None };
        match between { Some(names) => for n in names.lines() { index.files.remove(n); }, None => index.files.clear() }
        index.head = now;
    }
    let wanted: Vec<(String, HashSet<[u64; 2]>)> = words.iter().map(|w| w.to_lowercase()).map(|w| { let p = pieces(&w); (w, p) }).collect();
    let (mut did, mut seen, mut ended) = (Did::default(), HashSet::new(), false);
    did.cut = files::walk_with(root, stop, &mut |path, full, meta| {
        if meta.len() > files::MAX_READ || stop() { return !stop() }
        seen.insert(path.to_owned());
        let is = sign(meta);
        let known = index.files.get(path).is_some_and(|e| is.is_some() && e.sign == is && e.read.elapsed() < HOUR);
        let mut now = None;
        if !known {
            now = text(full);
            did.read += 1;
            // Changed within the last moments: another change could look the same.
            let settled = is.filter(|s| SystemTime::now().duration_since(UNIX_EPOCH).is_ok_and(|t| t.as_nanos().saturating_sub(s.changed) > 2_000_000_000));
            index.files.insert(path.into(), Entry { sign: settled, read: Instant::now(), text: now.is_some(), bits: now.as_deref().map(bits).unwrap_or_default() });
        }
        let e = &index.files[path];
        if !e.text { return true }
        did.files += 1;
        let low = path.to_lowercase();
        if !wanted.iter().any(|(w, p)| maybe(e, p) || low.contains(w.as_str())) { return true }
        if known { now = text(full); did.read += 1 }
        let Some(now) = now else { return true };
        let more = visit(path, &now);
        ended |= !more;
        more
    })?;
    if stop() { return Err("CANCELLED") }
    if !did.cut && !ended { index.files.retain(|p, _| seen.contains(p)) }
    Ok(did)
}
/// Case-insensitive literal search with the same rules as `files::search`.
pub(super) fn search(root: &Path, query: &str, limit: usize, stop: &dyn Fn() -> bool) -> R<(Vec<Hit>, Did)> {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() || needle.len() > 200 { return Err("SEARCH_QUERY_REJECTED") }
    let mut hits = Vec::new();
    let did = each(root, std::slice::from_ref(&needle), stop, &mut |path, text| {
        for (i, line) in text.lines().enumerate() {
            if line.to_lowercase().contains(&needle) { hits.push(Hit { path: path.into(), line: i + 1, text: line.trim().chars().take(200).collect() }); if hits.len() >= limit { return false } }
        }
        true
    })?;
    Ok((hits, did))
}
/// What a chat has read of files, to notice when another program or chat
/// changes them while the task goes on.
#[derive(Default)]
pub(super) struct Seen { all: Vec<(usize, String, String)> }
impl Seen {
    pub(super) fn read(&mut self, at: usize, root: &Path, path: &str) { if let Some(sha) = now(root, path) { self.all.push((at, path.into(), sha)) } }
    /// The task's own change is known to it already.
    pub(super) fn own(&mut self, root: &Path, path: &str) { let sha = now(root, path); for s in self.all.iter_mut().filter(|s| s.1 == path) { if let Some(n) = &sha { s.2 = n.clone() } } }
    /// Places in the conversation whose text is no longer what the file says.
    pub(super) fn stale(&mut self, root: &Path) -> Vec<(usize, String)> {
        let mut known: HashMap<String, Option<String>> = HashMap::new();
        let mut out = Vec::new();
        self.all.retain(|(at, path, sha)| { let same = known.entry(path.clone()).or_insert_with(|| now(root, path)).as_ref() == Some(sha); if !same { out.push((*at, path.clone())) } same });
        self.all.retain(|s| !out.iter().any(|o| o.0 == s.0));
        out
    }
}
fn now(root: &Path, path: &str) -> Option<String> { files::read_bytes(root, path).ok().map(|b| files::sha(&b)) }

#[cfg(test)]
mod tests {
    use super::*;
    fn temp() -> PathBuf { let p = std::env::temp_dir().join(format!("dakzo-fresh-{}", super::super::store::id())); fs::create_dir_all(p.join("src")).unwrap(); fs::canonicalize(p).unwrap() }
    fn old(p: &Path, back: u64) { fs::File::options().append(true).open(p).unwrap().set_modified(SystemTime::now() - Duration::from_secs(back)).unwrap() }
    fn ask(root: &Path, q: &str) -> (Vec<String>, Did) { let (h, d) = search(root, q, 60, &|| false).unwrap(); (h.iter().map(|h| format!("{}:{}", h.path, h.line)).collect(), d) }
    #[test]
    fn only_changed_files_are_read_again_and_results_are_never_old() {
        let root = temp();
        for n in 0..30 { let f = root.join(format!("src/{n:02}.js")); fs::write(&f, format!("export const value{n} = {n};\n")).unwrap(); old(&f, 100) }
        let first = ask(&root, "VALUE7 ");
        assert_eq!((first.0, first.1.files, first.1.read), (vec!["src/07.js:1".to_owned()], 30, 30));
        assert_eq!(ask(&root, "value7 ").1.read, 1, "only the file that has it");
        assert_eq!(ask(&root, "nowhere").1, Did { files: 30, read: 0, cut: false });
        // Changed, removed and new files.
        fs::write(root.join("src/07.js"), "export const other = 7;\n").unwrap(); old(&root.join("src/07.js"), 50);
        fs::remove_file(root.join("src/08.js")).unwrap();
        fs::write(root.join("src/new.js"), "value7 = 1\n").unwrap();
        assert_eq!(ask(&root, "value7 ").0, ["src/new.js:1"]);
        assert_eq!(ask(&root, "value8 ").0, Vec::<String>::new());
        // A change of the same length right after reading is not missed.
        fs::write(root.join("src/new.js"), "value9 = 1\n").unwrap();
        assert_eq!((ask(&root, "value7 ").0, ask(&root, "value9 = 1").0.len()), (vec![], 1));
        // Short words and other alphabets are found as before.
        fs::write(root.join("src/ar.md"), "حساب الخصم\nÉTÉ\n").unwrap();
        assert_eq!((ask(&root, "الخصم").0, ask(&root, "été").0, ask(&root, "é").0.len()), (vec!["src/ar.md:1".into()], vec!["src/ar.md:2".into()], 1));
        // The same answers as reading everything.
        for q in ["value1", "const", "= 2", ";", "É"] { let (a, _, _) = files::search(&root, q, 500, &|| false).unwrap(); let (b, _) = search(&root, q, 500, &|| false).unwrap(); assert_eq!(a.iter().map(|h| (&h.path, h.line, &h.text)).collect::<Vec<_>>(), b.iter().map(|h| (&h.path, h.line, &h.text)).collect::<Vec<_>>(), "{q}") }
        assert!(search(&root, " ", 5, &|| false).is_err() && search(&root, "x", 5, &|| true).is_err());
        let _ = fs::remove_dir_all(root);
    }
    #[test]
    fn a_commit_or_another_branch_makes_it_look_again() {
        let root = temp();
        let run = |args: &[&str]| assert!(std::process::Command::new("git").arg("-C").arg(&root).args(["-c", "user.name=T", "-c", "user.email=t@localhost", "-c", "commit.gpgsign=false"]).args(args).output().unwrap().status.success(), "{args:?}");
        let f = root.join("src/a.js");
        run(&["init", "-qb", "main"]);
        fs::write(&f, "first = 1\n").unwrap(); fs::write(root.join("b.js"), "stays = 1\n").unwrap();
        run(&["add", "."]); run(&["commit", "-qm", "1"]); run(&["checkout", "-qb", "two"]);
        fs::write(&f, "other = 1\n").unwrap(); run(&["commit", "-qam", "2"]);
        old(&f, 100); old(&root.join("b.js"), 100);
        assert_eq!(ask(&root, "other").0.len(), 1);
        assert_eq!(ask(&root, "nowhere").1.read, 0);
        run(&["checkout", "-q", "main"]);
        // Same length and the same time as before: only Git tells.
        old(&f, 100);
        let now = ask(&root, "first");
        assert_eq!((now.0, now.1.read), (vec!["src/a.js:1".to_owned()], 1), "b.js is not read again");
        let _ = fs::remove_dir_all(root);
    }
}
