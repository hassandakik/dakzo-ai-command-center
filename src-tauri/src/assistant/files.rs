//! Project-scoped file and Git access for the assistant.
//! Every path is re-resolved under the connected project root. Credential-named
//! files, redirects and oversized files are refused before any byte is read.
use crate::development::project_access as access;
use sha2::{Digest, Sha256};
use std::{fs, io::Read, path::{Component, Path, PathBuf}, process::Stdio, time::{Duration, Instant}};

type R<T> = Result<T, &'static str>;
pub(crate) const MAX_READ: u64 = 512 * 1024;
const MAX_OUTPUT: usize = 24 * 1024;
const MAX_WALK: usize = 20_000;

/// Of a file of any size, without holding it in memory.
pub(crate) fn sha_file(path: &Path) -> Option<String> {
    let (mut file, mut hash, mut buffer) = (fs::File::open(path).ok()?, Sha256::new(), vec![0; 1 << 16]);
    loop { match file.read(&mut buffer).ok()? { 0 => return Some(format!("{:x}", hash.finalize())), n => hash.update(&buffer[..n]) } }
}
pub(crate) fn sha(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

pub(crate) fn root(path: &str) -> R<PathBuf> {
    if path.is_empty() || path.len() > 1024 || path.trim() != path || !Path::new(path).is_absolute() {
        return Err("PROJECT_PATH_REJECTED");
    }
    let canonical = fs::canonicalize(path).map_err(|_| "PROJECT_UNAVAILABLE")?;
    if !canonical.is_dir() {
        return Err("PROJECT_UNAVAILABLE");
    }
    if canonical.parent().is_none() {
        return Err("PROJECT_ROOT_TOO_BROAD");
    }
    Ok(canonical)
}

/// Lexically validate a relative path, then refuse any redirect on the way.
pub(crate) fn resolve(root: &Path, relative: &str) -> R<PathBuf> {
    let clean = relative.trim().replace('\\', "/");
    let clean = clean.trim_start_matches("./");
    if clean.len() > 1024 || clean.contains('\0') || clean.contains(':') {
        return Err("PATH_REJECTED");
    }
    let mut full = root.to_path_buf();
    for part in Path::new(clean).components() {
        match part {
            Component::Normal(name) => {
                let name = name.to_str().ok_or("PATH_REJECTED")?;
                // Windows strips trailing dots/spaces, which would alias a denied name.
                if name.ends_with(['.', ' ']) || name.eq_ignore_ascii_case(".git") {
                    return Err("PATH_REJECTED");
                }
                if access::secret_name(name) {
                    return Err("SECRET_FILE_REFUSED");
                }
                full.push(name);
            }
            Component::CurDir => {}
            _ => return Err("PATH_REJECTED"),
        }
    }
    let mut check = root.to_path_buf();
    for part in full.strip_prefix(root).map_err(|_| "PATH_REJECTED")?.components() {
        check.push(part);
        match fs::symlink_metadata(&check) {
            Ok(meta) if access::is_redirect(&meta) => return Err("PATH_REDIRECT_REFUSED"),
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => break,
            Err(_) => return Err("PATH_REJECTED"),
        }
    }
    Ok(full)
}

pub(crate) fn read_bytes(root: &Path, relative: &str) -> R<Vec<u8>> { read_upto(root, relative, MAX_READ) }
pub(crate) fn read_upto(root: &Path, relative: &str, most: u64) -> R<Vec<u8>> {
    let path = resolve(root, relative)?;
    let meta = fs::symlink_metadata(&path).map_err(|_| "FILE_NOT_FOUND")?;
    if !meta.is_file() {
        return Err("NOT_A_FILE");
    }
    if meta.len() > most {
        return Err("FILE_TOO_LARGE");
    }
    let mut bytes = Vec::new();
    fs::File::open(&path)
        .and_then(|f| f.take(most + 1).read_to_end(&mut bytes))
        .map_err(|_| "FILE_READ_FAILED")?;
    if bytes.len() as u64 > most {
        return Err("FILE_TOO_LARGE");
    }
    Ok(bytes)
}
pub(crate) fn read_text(root: &Path, relative: &str) -> R<String> {
    let text = String::from_utf8(read_bytes(root, relative)?).map_err(|_| "NOT_TEXT")?;
    if text.contains('\0') { Err("NOT_TEXT") } else { Ok(text) }
}

/// Numbered excerpt; 1-based inclusive lines, at most 400.
pub(crate) fn read_range(root: &Path, relative: &str, start: usize, end: usize) -> R<(String, usize, usize, usize)> {
    let text = read_text(root, relative)?;
    let lines: Vec<_> = text.lines().collect();
    let start = start.max(1);
    let end = end.max(start).min(start + 399).min(lines.len());
    if start > lines.len() && !lines.is_empty() {
        return Err("LINE_RANGE_OUTSIDE_FILE");
    }
    let mut out = String::new();
    let mut last = start.saturating_sub(1);
    for (i, line) in lines.iter().enumerate().take(end).skip(start - 1) {
        let row = format!("{}: {}\n", i + 1, line);
        if out.len() + row.len() > MAX_OUTPUT {
            break;
        }
        out.push_str(&row);
        last = i + 1;
    }
    Ok((out, start, last, lines.len()))
}

pub(super) fn walk(root: &Path, stop: &dyn Fn() -> bool, visit: &mut dyn FnMut(&str, &Path, u64) -> bool) -> R<bool> { walk_with(root, stop, &mut |path, full, meta| visit(path, full, meta.len())) }
pub(super) fn walk_with(root: &Path, stop: &dyn Fn() -> bool, visit: &mut dyn FnMut(&str, &Path, &fs::Metadata) -> bool) -> R<bool> {
    let mut pending = vec![(root.to_path_buf(), String::new())];
    let mut seen = 0usize;
    while let Some((dir, prefix)) = pending.pop() {
        if stop() {
            return Err("CANCELLED");
        }
        let Ok(entries) = fs::read_dir(&dir) else { continue };
        let mut entries: Vec<_> = entries.flatten().collect();
        entries.sort_by_key(|e| std::cmp::Reverse(e.file_name()));
        for entry in entries {
            seen += 1;
            if seen > MAX_WALK {
                return Ok(true);
            }
            let Some(name) = entry.file_name().to_str().map(str::to_owned) else { continue };
            let Ok(meta) = fs::symlink_metadata(entry.path()) else { continue };
            if access::is_redirect(&meta) || access::secret_name(&name) {
                continue;
            }
            let relative = if prefix.is_empty() { name.clone() } else { format!("{prefix}/{name}") };
            if meta.is_dir() {
                if !access::ignored_dir(&name) {
                    pending.push((entry.path(), relative));
                }
            } else if meta.is_file() && !visit(&relative, &entry.path(), &meta) {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

pub(crate) fn list(root: &Path, relative: &str, stop: &dyn Fn() -> bool) -> R<(Vec<String>, bool)> {
    let start = resolve(root, relative)?;
    if !start.is_dir() {
        return Err("NOT_A_DIRECTORY");
    }
    let mut names = Vec::new();
    let truncated = walk(&start, stop, &mut |path, _, _| {
        names.push(path.to_owned());
        names.len() < 400
    })?;
    names.sort();
    Ok((names, truncated))
}

pub(crate) struct Hit { pub path: String, pub line: usize, pub text: String }
/// Case-insensitive literal search; returns hits, files searched, truncated.
pub(crate) fn search(root: &Path, query: &str, limit: usize, stop: &dyn Fn() -> bool) -> R<(Vec<Hit>, usize, bool)> {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() || needle.len() > 200 {
        return Err("SEARCH_QUERY_REJECTED");
    }
    let mut hits = Vec::new();
    let mut files = 0;
    let truncated = walk(root, stop, &mut |relative, path, size| {
        if size > MAX_READ || stop() {
            return !stop();
        }
        let Some(text) = fs::read(path).ok().filter(|b| !b.contains(&0)).and_then(|b| String::from_utf8(b).ok()) else { return true };
        files += 1;
        for (i, line) in text.lines().enumerate() {
            if line.to_lowercase().contains(&needle) {
                hits.push(Hit { path: relative.into(), line: i + 1, text: line.trim().chars().take(200).collect() });
                if hits.len() >= limit {
                    return false;
                }
            }
        }
        true
    })?;
    if stop() { return Err("CANCELLED"); }
    Ok((hits, files, truncated))
}

/// Every readable text file of the project; returns how many there were.
pub(crate) fn each_text(root: &Path, stop: &dyn Fn() -> bool, each: &mut dyn FnMut(&str, &str)) -> R<usize> {
    let mut files = 0;
    walk(root, stop, &mut |relative, path, size| {
        if size > MAX_READ || stop() { return !stop() }
        if let Some(text) = fs::read(path).ok().filter(|b| !b.contains(&0)).and_then(|b| String::from_utf8(b).ok()) { files += 1; each(relative, &text) }
        true
    })?;
    if stop() { return Err("CANCELLED") }
    Ok(files)
}

/// Replace a file only if its current bytes still equal the approved preimage.
pub(crate) fn write_checked(root: &Path, relative: &str, expected: Option<&str>, bytes: &[u8]) -> R<()> {
    let path = resolve(root, relative)?;
    let current = match fs::symlink_metadata(&path) {
        Ok(meta) if meta.is_file() => Some(sha(&read_upto(root, relative, 16 << 20)?)),
        Ok(_) => return Err("NOT_A_FILE"),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(_) => return Err("FILE_READ_FAILED"),
    };
    if current.as_deref() != expected {
        return Err("FILE_CHANGED_SINCE_APPROVAL");
    }
    let parent = path.parent().ok_or("PATH_REJECTED")?;
    fs::create_dir_all(parent).map_err(|_| "FILE_WRITE_FAILED")?;
    resolve(root, relative)?;
    let temp = parent.join(format!(".dakzo-{}.tmp", uuid::Uuid::new_v4()));
    let result = (|| {
        use std::io::Write;
        let mut file = fs::OpenOptions::new().create_new(true).write(true).open(&temp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        if let Ok(meta) = fs::metadata(&path) {
            let _ = fs::set_permissions(&temp, meta.permissions());
        }
        if expected.is_none() {
            // Never overwrite a file that appeared after approval.
            fs::hard_link(&temp, &path).or_else(|e| if e.kind() == std::io::ErrorKind::AlreadyExists { Err(e) } else { fs::rename(&temp, &path) })
        } else {
            fs::rename(&temp, &path)
        }
    })();
    let _ = fs::remove_file(&temp);
    result.map_err(|_| "FILE_WRITE_FAILED")
}

/// Bounded LCS line diff for the approval card.
pub(crate) fn diff(before: &str, after: &str) -> String {
    let a: Vec<_> = before.lines().collect();
    let b: Vec<_> = after.lines().collect();
    let head = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let tail = a[head..].iter().rev().zip(b[head..].iter().rev()).take_while(|(x, y)| x == y).count();
    let (am, bm) = (&a[head..a.len() - tail], &b[head..b.len() - tail]);
    let mut out = String::new();
    let from = head.saturating_sub(3);
    out.push_str(&format!("@@ line {} @@\n", from + 1));
    for line in &a[from..head] { out.push_str(&format!(" {line}\n")); }
    if am.len() * bm.len() <= 1_000_000 {
        let w = bm.len() + 1;
        let mut t = vec![0u32; (am.len() + 1) * w];
        for i in (0..am.len()).rev() {
            for j in (0..bm.len()).rev() {
                t[i * w + j] = if am[i] == bm[j] { t[(i + 1) * w + j + 1] + 1 } else { t[(i + 1) * w + j].max(t[i * w + j + 1]) };
            }
        }
        let (mut i, mut j) = (0, 0);
        while i < am.len() || j < bm.len() {
            if i < am.len() && j < bm.len() && am[i] == bm[j] { out.push_str(&format!(" {}\n", am[i])); i += 1; j += 1; }
            else if i < am.len() && (j == bm.len() || t[(i + 1) * w + j] >= t[i * w + j + 1]) { out.push_str(&format!("-{}\n", am[i])); i += 1; }
            else { out.push_str(&format!("+{}\n", bm[j])); j += 1; }
        }
    } else {
        for line in am { out.push_str(&format!("-{line}\n")); }
        for line in bm { out.push_str(&format!("+{line}\n")); }
    }
    for line in &a[a.len() - tail..(a.len() - tail + 3).min(a.len())] { out.push_str(&format!(" {line}\n")); }
    out
}

pub(crate) struct GitOutput { pub ok: bool, pub text: String }
/// Runs one fixed-shape Git command with hooks, pagers, external diff and
/// filesystem monitors disabled. `network` keeps the owner's credential helper.
/// A place in the project named by a text that anyone may have written, such as
/// a link or a configuration. Windows contacts another computer, and offers it
/// the sign-in, as soon as a path like `\\server\share` is only looked at.
pub(crate) fn inside(root: &Path, path: &str) -> Option<PathBuf> {
    (!path.starts_with('/') && !path.contains(['\\', ':', '\0']) && !path.split('/').any(|p| p == "..")).then(|| root.join(path))
}
/// A path that names another computer.
fn remote(path: &str) -> bool { let mut c = path.trim().chars(); let slash = |c: Option<char>| matches!(c, Some('/' | '\\')); slash(c.next()) && slash(c.next()) }
/// Whether the Git data of this folder sends Git to another computer, which
/// only happens in a folder that was prepared for it. A project that lies on
/// the network itself may do so.
pub(crate) fn git_elsewhere(root: &Path) -> bool {
    if remote(crate::assistant::plain(root).as_str()) { return false }
    let git = root.join(".git");
    let first = |p: PathBuf| fs::metadata(&p).ok().filter(|m| m.is_file() && m.len() < 1 << 16).and_then(|_| fs::read_to_string(p).ok());
    let mut dir = git.clone();
    if let Some(t) = first(git) {
        let to = t.trim().strip_prefix("gitdir:").unwrap_or("").trim().to_owned();
        if remote(&to) { return true }
        dir = root.join(to);
    }
    let shared = first(dir.join("commondir")).unwrap_or_default();
    if remote(&shared) { return true }
    first(dir.join(shared.trim()).join("objects/info/alternates")).is_some_and(|t| t.lines().any(remote))
}
pub(crate) fn git(root: &Path, args: &[&str], network: bool, stop: &dyn Fn() -> bool) -> R<GitOutput> {
    if git_elsewhere(root) { return Err("GIT_ELSEWHERE") }
    let mut command = access::git_command(root)?;
    // Without optional locks, only looking never gets in the way of the owner's own commit.
    command.args(["--no-pager", "--no-optional-locks", "-c", "core.fsmonitor=false", "-c", "commit.gpgsign=false", "-c",
        if cfg!(windows) { "core.hooksPath=NUL" } else { "core.hooksPath=/dev/null" }]);
    // Git refuses to commit or merge until it knows a name. Where the owner never
    // set one, the change is signed as DAKZO, in this command only.
    if args.iter().any(|a| ["commit", "merge", "revert"].contains(a)) && !args.contains(&"--abort") && !git(root, &["var", "GIT_COMMITTER_IDENT"], false, stop)?.ok { command.args(["-c", "user.name=DAKZO", "-c", "user.email=dakzo@localhost.invalid"]); }
    command.args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = command.spawn().map_err(|_| "GIT_UNAVAILABLE")?;
    let read = |stream: Option<Box<dyn Read + Send>>| std::thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(mut s) = stream {
            let mut buffer = [0u8; 8192];
            // Drain everything so the child cannot block; keep a bounded prefix.
            while let Ok(n) = s.read(&mut buffer) {
                if n == 0 { break }
                let room = (MAX_OUTPUT * 8usize).saturating_sub(bytes.len());
                bytes.extend_from_slice(&buffer[..n.min(room)]);
            }
        }
        bytes
    });
    let out = read(child.stdout.take().map(|s| Box::new(s) as _));
    let err = read(child.stderr.take().map(|s| Box::new(s) as _));
    let deadline = Instant::now() + Duration::from_secs(if network { 120 } else { 30 });
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if !stop() && Instant::now() < deadline => std::thread::sleep(Duration::from_millis(15)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(if stop() { "CANCELLED" } else { "GIT_TIMEOUT" });
            }
        }
    };
    let mut text = String::from_utf8_lossy(&out.join().unwrap_or_default()).into_owned();
    let errors = err.join().unwrap_or_default();
    if !status.success() || network { text.push_str(&String::from_utf8_lossy(&errors)); }
    Ok(GitOutput { ok: status.success(), text: clip(&super::redact::redact(text.trim_end()), MAX_OUTPUT) })
}

pub(crate) fn clip(text: &str, limit: usize) -> String {
    if text.len() <= limit { return text.into() }
    let mut end = limit;
    while !text.is_char_boundary(end) { end -= 1 }
    format!("{}\n… [{} more bytes not shown]", &text[..end], text.len() - end)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn temp() -> PathBuf {
        let p = std::env::temp_dir().join(format!("dakzo-files-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(p.join("src")).unwrap();
        fs::canonicalize(p).unwrap()
    }
    /// On Windows a look is enough to offer the owner's sign-in to that computer.
    #[test]
    fn no_text_of_a_project_leads_to_another_computer() {
        let root = temp();
        // Windows can hold a file for a moment after Git has ended.
        let free = |f: &dyn Fn() -> std::io::Result<()>| { let until = std::time::Instant::now() + std::time::Duration::from_secs(if cfg!(windows) { 10 } else { 0 }); while let Err(e) = f() { assert!(std::time::Instant::now() < until, "{e}"); std::thread::sleep(std::time::Duration::from_millis(100)) } };
        for p in ["\\\\evil\\share\\a.md", "//evil/share", "/etc/passwd", "C:/a", "C:a", "a\\..\\b", "../a", "a/../../b", "a\0"] { assert_eq!(inside(&root, p), None, "{p}") }
        assert_eq!(inside(&root, "docs/a b.md"), Some(root.join("docs/a b.md")));
        let run = |args: &[&str]| git(&root, args, false, &|| false).map(|o| o.ok);
        assert_eq!(run(&["init", "-q"]), Ok(true));
        let kept = root.join(".git/objects/info/alternates");
        for (file, text) in [(kept.clone(), "/here\n//evil/share\n"), (root.join(".git/commondir"), "\\\\evil\\share\n")] {
            fs::write(&file, text).unwrap();
            assert_eq!(run(&["status"]), Err("GIT_ELSEWHERE"));
            free(&|| fs::remove_file(&file));
        }
        assert_eq!(run(&["status"]), Ok(true));
        free(&|| fs::rename(root.join(".git"), root.join("kept")));
        for (text, ok) in [("gitdir: kept\n", Ok(true)), ("gitdir: //evil/share/.git\n", Err("GIT_ELSEWHERE")), ("gitdir: \\\\evil\\share\n", Err("GIT_ELSEWHERE"))] { fs::write(root.join(".git"), text).unwrap(); assert_eq!(run(&["status"]), ok) }
        free(&|| fs::remove_dir_all(&root));
    }
    #[test]
    fn a_commit_works_without_a_name_in_git_and_keeps_the_owners() {
        let root = std::env::temp_dir().join(format!("dakzo-ident-{}", super::super::store::id()));
        fs::create_dir_all(&root).unwrap();
        let root = root_of(&root);
        let run = |args: &[&str]| { let o = git(&root, args, false, &|| false).unwrap(); assert!(o.ok, "{args:?} {}", o.text); o.text };
        run(&["init", "-q"]);
        // An empty name counts as none, whatever this computer has set.
        run(&["config", "user.name", ""]);
        run(&["commit", "--allow-empty", "-m", "one"]);
        assert_eq!(run(&["log", "-1", "--format=%an <%ae>"]), "DAKZO <dakzo@localhost.invalid>");
        run(&["config", "user.name", "Owner"]); run(&["config", "user.email", "owner@example.invalid"]);
        run(&["commit", "--allow-empty", "-m", "two"]);
        assert_eq!(run(&["log", "-1", "--format=%an <%ae>"]), "Owner <owner@example.invalid>");
        let _ = fs::remove_dir_all(root);
    }
    fn root_of(p: &Path) -> PathBuf { fs::canonicalize(p).unwrap() }
    #[test]
    fn looking_at_a_repository_leaves_its_index_alone() {
        let root = temp();
        let run = |args: &[&str]| assert!(git(&root, args, false, &|| false).unwrap().ok, "{args:?}");
        fs::write(root.join("a.txt"), "1").unwrap();
        for args in [&["init", "-q"][..], &["add", "-A"], &["-c", "user.name=t", "-c", "user.email=t@example.invalid", "commit", "-qm", "x"]] { run(args) }
        // Same text, new time: an ordinary status would lock and rewrite the index.
        fs::write(root.join("a.txt"), "1").unwrap();
        fs::File::options().write(true).open(root.join("a.txt")).unwrap().set_modified(std::time::SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000)).unwrap();
        let before = fs::read(root.join(".git/index")).unwrap();
        run(&["status", "--porcelain"]);
        assert_eq!(fs::read(root.join(".git/index")).unwrap(), before);
    }
    #[test]
    fn paths_stay_inside_the_project_and_secrets_are_refused() {
        let root = temp();
        fs::write(root.join(".env"), "A=1").unwrap();
        for bad in ["../x", "/etc/passwd", "a/../../b", "C:/x", "src/a.txt:stream", ".git/config", ".GIT/config"] {
            assert!(resolve(&root, bad).is_err(), "{bad}");
        }
        assert_eq!(read_text(&root, ".env"), Err("SECRET_FILE_REFUSED"));
        assert_eq!(read_text(&root, ".env."), Err("PATH_REJECTED"));
        #[cfg(unix)] {
            std::os::unix::fs::symlink("/etc", root.join("link")).unwrap();
            assert_eq!(read_text(&root, "link/hostname"), Err("PATH_REDIRECT_REFUSED"));
            assert!(list(&root, "", &|| false).unwrap().0.iter().all(|p| !p.starts_with("link")));
        }
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn write_requires_the_approved_preimage() {
        let root = temp();
        fs::write(root.join("src/a.txt"), "one\n").unwrap();
        let approved = sha(b"one\n");
        fs::write(root.join("src/a.txt"), "changed\n").unwrap();
        assert_eq!(write_checked(&root, "src/a.txt", Some(&approved), b"two\n"), Err("FILE_CHANGED_SINCE_APPROVAL"));
        assert_eq!(fs::read(root.join("src/a.txt")).unwrap(), b"changed\n");
        assert_eq!(write_checked(&root, "src/a.txt", None, b"two\n"), Err("FILE_CHANGED_SINCE_APPROVAL"));
        write_checked(&root, "src/a.txt", Some(&sha(b"changed\n")), b"two\n").unwrap();
        write_checked(&root, "new/b.txt", None, b"b").unwrap();
        assert_eq!(fs::read(root.join("src/a.txt")).unwrap(), b"two\n");
        assert_eq!(fs::read_dir(root.join("src")).unwrap().count(), 1);
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn diff_shows_only_changed_lines_with_context() {
        let d = diff("a\nb\nc\nd\n", "a\nB\nc\nd\n");
        assert_eq!(d, "@@ line 1 @@\n a\n-b\n+B\n c\n d\n");
        assert!(diff("", "x\ny").ends_with("+x\n+y\n"));
    }
    #[test]
    fn search_is_bounded_and_cancellable() {
        let root = temp();
        fs::write(root.join("src/a.rs"), "fn Alpha(){}\nfn alpha2(){}\n").unwrap();
        fs::create_dir_all(root.join("node_modules")).unwrap();
        fs::write(root.join("node_modules/x.js"), "alpha").unwrap();
        let (hits, files, cut) = search(&root, "ALPHA", 10, &|| false).unwrap();
        assert_eq!((hits.len(), files, cut), (2, 1, false));
        assert!(search(&root, "alpha", 1, &|| false).unwrap().2);
        assert!(search(&root, "alpha", 1, &|| true).is_err());
        fs::remove_dir_all(root).unwrap();
    }
}
