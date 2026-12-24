//! Solves merge conflicts where both changes can be kept without a decision,
//! and hands every other one to the owner with both versions. It starts from
//! the three versions Git stored, so nothing is guessed from the marked file.
use super::{files, within, store::{self, R}};
use std::path::{Path, PathBuf};

#[derive(PartialEq, Debug)]
enum Part { Same(String), Clash { ours: String, base: Option<String>, theirs: String } }

fn parse(text: &str) -> R<Vec<Part>> {
    let (mut out, mut same) = (Vec::new(), String::new());
    let mut lines = text.split_inclusive('\n');
    while let Some(line) = lines.next() {
        if !line.starts_with("<<<<<<< ") { same.push_str(line); continue }
        if !same.is_empty() { out.push(Part::Same(std::mem::take(&mut same))) }
        let (mut sides, mut at) = ([String::new(), String::new(), String::new()], 0);
        loop {
            let l = lines.next().ok_or("CONFLICT_UNREADABLE")?;
            if at == 0 && l.starts_with("||||||| ") { at = 1 }
            else if at < 2 && l.trim_end() == "=======" { if at == 0 { sides[1] = "\0".into() } at = 2 }
            else if at == 2 && l.starts_with(">>>>>>> ") { break }
            else if l.starts_with("<<<<<<< ") { return Err("CONFLICT_UNREADABLE") }
            else { sides[at].push_str(l) }
        }
        let [ours, base, theirs] = sides;
        out.push(Part::Clash { ours, base: (base != "\0").then_some(base), theirs });
    }
    if !same.is_empty() { out.push(Part::Same(same)) }
    Ok(out)
}
fn trimmed(text: &str) -> Vec<&str> { text.lines().map(str::trim_end).collect() }
fn lines(text: &str) -> Vec<String> { text.split_inclusive('\n').map(|l| if l.ends_with('\n') { l.to_owned() } else { format!("{l}\n") }).collect() }
/// Lines at the outermost level of a block; what is inside belongs to them.
fn outer(text: &str) -> impl Iterator<Item = &str> {
    let indent = |l: &str| l.len() - l.trim_start().len();
    let least = text.lines().filter(|l| !l.trim().is_empty()).map(indent).min().unwrap_or(0);
    text.lines().filter(move |l| !l.trim().is_empty() && indent(l) == least)
}
/// Additions that stand on their own: complete blocks that do not end the
/// surrounding code early.
fn standalone(added: &str) -> bool {
    let depth = |open: char, close: char| added.chars().try_fold(0i32, |n, c| { let n = n + i32::from(c == open) - i32::from(c == close); (n >= 0).then_some(n) }) == Some(0);
    let mut words = outer(added).filter_map(|l| l.split_whitespace().next());
    depth('{', '}') && depth('(', ')') && depth('[', ']') && !words.any(|w| ["return", "break", "continue", "throw", "raise", "else", "elif", "case", "default:"].contains(&w.trim_end_matches(';')))
}
/// What a line sets or defines, so two values for one name are never both kept.
fn subject(line: &str) -> Option<String> {
    let line = line.trim();
    if ["import ", "use ", "using ", "from ", "#include"].iter().any(|w| line.starts_with(w)) { return None }
    let end = line.find(['=', ':', '(', '{'])?;
    let name = line[..end].trim().trim_matches(['"', '\'', '?']);
    (!name.is_empty()).then(|| name.rsplit([' ', '.']).next().unwrap_or(name).trim_matches(['"', '\'']).to_lowercase())
}
/// The combined text, or nothing if somebody has to choose.
fn combine(path: &str, ours: &str, base: &str, theirs: &str) -> Option<String> {
    if trimmed(ours) == trimmed(theirs) { return Some(ours.into()) }
    if base.trim().is_empty() {
        if ours.trim().is_empty() || theirs.trim().is_empty() || !standalone(ours) || !standalone(theirs) { return None }
        let subjects = |t: &str| outer(t).filter_map(subject).collect::<std::collections::BTreeSet<_>>();
        if !subjects(ours).is_disjoint(&subjects(theirs)) { return None }
        return Some(lines(ours).concat() + &lines(theirs).concat());
    }
    // Neighbouring lines: every line was changed by one side at most,
    // or both changed parts of it that do not touch each other.
    let (o, b, t) = (lines(ours), lines(base), lines(theirs));
    if o.len() != b.len() || t.len() != b.len() { return None }
    (0..b.len()).map(|n| if o[n] == b[n] { Some(t[n].clone()) } else if t[n] == b[n] || t[n] == o[n] { Some(o[n].clone()) } else { within::both(path.rsplit_once('.').map_or("", |(_, e)| e), &o[n], &b[n], &t[n]) }).collect()
}

pub(super) enum Outcome { Solved { before: String, after: String, count: usize }, Owner(String) }

struct Temporary(Vec<PathBuf>);
impl Drop for Temporary { fn drop(&mut self) { for p in &self.0 { let _ = if p.is_dir() { std::fs::remove_dir_all(p) } else { std::fs::remove_file(p) }; } } }

pub(super) fn solve(root: &Path, path: &str, stop: &dyn Fn() -> bool) -> R<Outcome> {
    let before = files::read_text(root, path)?;
    let marked = parse(&before)?;
    if !marked.iter().any(|p| matches!(p, Part::Clash { .. })) { return Err("NO_CONFLICT") }
    let work = std::env::temp_dir().join(format!("dakzo-merge-{}", store::id()));
    let mut temporary = Temporary(vec![work.clone()]);
    std::fs::create_dir(&work).map_err(|_| "CONFLICT_UNREADABLE")?;
    // Git writes the stored versions beside the project with the usual line endings.
    let listed = files::git(root, &["checkout-index", "--stage=all", "--temp", "--", path], false, stop)?;
    let names: Vec<&str> = listed.text.lines().next().and_then(|l| l.split('\t').next()).unwrap_or("").split(' ').collect();
    temporary.0.extend(names.iter().filter(|n| n.starts_with(".merge_file_") && !n.contains(['/', '\\'])).map(|n| root.join(n)));
    let [base, ours, theirs] = names.as_slice() else { return Err("CONFLICT_UNREADABLE") };
    // One side added or deleted the whole file: that is a decision.
    if !listed.ok || [base, ours, theirs].iter().any(|n| !n.starts_with(".merge_file_")) { return Ok(Outcome::Owner("One side added, deleted or renamed the whole file.".into())) }
    // Git writes them with its own line ends; the file may use the others throughout.
    let (all, windows) = (before.matches('\n').count(), before.matches("\r\n").count());
    let versions = [ours, base, theirs].map(|n| std::fs::read(root.join(n)).map(|b| match String::from_utf8(b) {
        Ok(t) if windows == 0 || windows == all => { let t = t.replace("\r\n", "\n"); if windows == 0 { t } else { t.replace('\n', "\r\n") }.into_bytes() }
        Ok(t) => t.into_bytes(),
        Err(e) => e.into_bytes(),
    }));
    let merged = |style: &[&str]| -> R<Vec<Part>> {
        let at = ["ours", "base", "theirs"].map(|n| work.join(n));
        for (to, text) in at.iter().zip(&versions) { std::fs::write(to, text.as_ref().map_err(|_| "CONFLICT_UNREADABLE")?).map_err(|_| "CONFLICT_UNREADABLE")? }
        let at = at.map(|p| p.to_string_lossy().into_owned());
        // The exit code is the number of conflicts, so the result is judged by its content.
        files::git(root, &[&["merge-file", "--quiet"], style, &[at[0].as_str(), at[1].as_str(), at[2].as_str()]].concat(), false, stop)?;
        parse(&std::fs::read_to_string(&at[0]).map_err(|_| "NOT_TEXT")?)
    };
    // Work the owner already did in this file must not be lost.
    if merged(&[])? != marked { return Err("CONFLICT_ALREADY_EDITED") }
    let (mut after, mut count, mut hard) = (String::new(), 0, String::new());
    for part in merged(&["--diff3"])? {
        match part {
            Part::Same(t) => after.push_str(&t),
            Part::Clash { ours, base, theirs } => match base.and_then(|b| combine(path, &ours, &b, &theirs)) {
                Some(t) => { after.push_str(&t); count += 1 }
                None => hard.push_str(&format!("This branch:\n{}\nThe other branch:\n{}\n", files::clip(&ours, 3000), files::clip(&theirs, 3000))),
            },
        }
    }
    if !hard.is_empty() { return Ok(Outcome::Owner(hard)) }
    if count == 0 || parse(&after)?.iter().any(|p| matches!(p, Part::Clash { .. })) { return Err("CONFLICT_UNREADABLE") }
    Ok(Outcome::Solved { before, after, count })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_changes_that_need_no_decision_are_combined() {
        assert_eq!(combine("a.js", "a();  \n", "x\n", "a();\n").as_deref(), Some("a();  \n"));
        assert_eq!(combine("a.js", "import a from 'a';\n", "", "import b from 'b';\n").as_deref(), Some("import a from 'a';\nimport b from 'b';\n"));
        assert_eq!(combine("a.js", "function a() {\n  return 1;\n}\n", "", "function b() {\n  return 2;\n}\n").as_deref(), Some("function a() {\n  return 1;\n}\nfunction b() {\n  return 2;\n}\n"));
        assert_eq!(combine("a.js", "one\nTWO\n", "one\ntwo\n", "ONE\ntwo\n").as_deref(), Some("ONE\nTWO\n"));
        for (ours, base, theirs) in [
            ("rate = 1\n", "", "rate = 2\n"), ("const Rate: u8 = 1;\n", "", "const RATE = 2;\n"), ("  return 1;\n", "", "  log();\n"), ("if (a) {\n", "", "if (b) {\n"), ("}\n{\n", "", "x\n"), ("  def a():\n    pass\n", "", "  def a():\n    go()\n"),
            ("price * 2\n", "price\n", "price * 3\n"), ("a\n", "a\nb\n", "a\nc\n"), ("", "x\n", "y\n"),
        ] { assert_eq!(combine("a.js", ours, base, theirs), None, "{ours:?} {theirs:?}") }
    }
    #[test]
    fn damaged_markers_are_refused() {
        assert_eq!(parse("a\n<<<<<<< x\nb\n=======\nc\n"), Err("CONFLICT_UNREADABLE"));
        assert_eq!(parse("<<<<<<< x\nb\n||||||| y\n=======\nc\n>>>>>>> z\n"), Ok(vec![Part::Clash { ours: "b\n".into(), base: Some(String::new()), theirs: "c\n".into() }]));
    }
}
