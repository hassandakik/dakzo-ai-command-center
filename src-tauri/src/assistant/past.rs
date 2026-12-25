//! A project as it was at an earlier moment, read from its Git history without
//! changing anything in the folder. A search can so be judged on the files
//! that were there when the question was asked. Changes that had not been
//! committed at that time are not in the history.
use super::{files, store::R};
use crate::development::project_access as access;
use std::{io::{BufRead, BufReader, Read, Write}, path::Path, process::Stdio};

/// The newest commit of the present branch made before this moment.
pub(super) fn at(root: &Path, ms: i64, stop: &dyn Fn() -> bool) -> Option<String> {
    if ms <= 0 { return None }
    let o = files::git(root, &["rev-list", "-1", &format!("--before={}", ms / 1000), "HEAD"], false, stop).ok().filter(|o| o.ok)?;
    let c = o.text.trim().to_owned();
    (c.len() >= 40 && c.bytes().all(|b| b.is_ascii_hexdigit())).then_some(c)
}
fn start(root: &Path, args: &[&str]) -> R<std::process::Child> { if super::files::git_elsewhere(root) { return Err("GIT_ELSEWHERE") } access::git_command(root)?.args(["--no-pager", "--no-optional-locks", "-c", "core.fsmonitor=false"]).args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|_| "GIT_UNAVAILABLE") }
/// Every text file of that commit that a search may see today.
pub(super) fn each(root: &Path, commit: &str, stop: &dyn Fn() -> bool, visit: &mut dyn FnMut(&str, &str)) -> R<usize> {
    let mut list = start(root, &["ls-tree", "-r", "-z", "--long", commit])?;
    drop(list.stdin.take());
    let mut names = Vec::new();
    let read = list.stdout.take().ok_or("GIT_UNAVAILABLE")?.take(32 << 20).read_to_end(&mut names);
    let _ = list.kill();
    let _ = list.wait();
    read.map_err(|_| "GIT_UNAVAILABLE")?;
    let wanted: Vec<(String, String)> = String::from_utf8_lossy(&names).split('\0').filter_map(|l| {
        let (about, path) = l.split_once('\t')?;
        let mut w = about.split_whitespace();
        let (mode, kind, sha, size) = (w.next()?, w.next()?, w.next()?, w.next()?.parse::<u64>().ok()?);
        let parts: Vec<&str> = path.split('/').collect();
        let (name, folders) = parts.split_last()?;
        (kind == "blob" && mode != "120000" && size <= files::MAX_READ && !parts.iter().any(|p| access::secret_name(p)) && !folders.iter().any(|p| access::ignored_dir(p)) && !name.is_empty()).then(|| (sha.to_owned(), path.to_owned()))
    }).take(20_000).collect();
    let mut cat = start(root, &["cat-file", "--batch"])?;
    let (mut input, out) = (cat.stdin.take().ok_or("GIT_UNAVAILABLE")?, cat.stdout.take().ok_or("GIT_UNAVAILABLE")?);
    let asked: String = wanted.iter().map(|w| format!("{}\n", w.0)).collect();
    let writer = std::thread::spawn(move || { let _ = input.write_all(asked.as_bytes()); });
    let mut out = BufReader::new(out);
    let result = (|| -> R<usize> {
        let mut count = 0;
        for (sha, path) in &wanted {
            if stop() { return Err("CANCELLED") }
            let mut line = String::new();
            out.read_line(&mut line).map_err(|_| "GIT_UNAVAILABLE")?;
            let size: usize = line.trim().strip_prefix(&format!("{sha} blob ")).and_then(|n| n.parse().ok()).ok_or("GIT_UNAVAILABLE")?;
            let mut bytes = vec![0; size + 1];
            out.read_exact(&mut bytes).map_err(|_| "GIT_UNAVAILABLE")?;
            bytes.pop();
            if bytes.contains(&0) { continue }
            if let Ok(t) = String::from_utf8(bytes) { count += 1; visit(path, &t) }
        }
        Ok(count)
    })();
    let _ = cat.kill();
    let _ = cat.wait();
    let _ = writer.join();
    result
}
