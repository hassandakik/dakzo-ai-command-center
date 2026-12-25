//! Helps a small model to reach the right place in a file. Real models search
//! with several words, copy text with other spacing and give up on a bare
//! error code; all three were seen in trials with models of two gigabytes.
use super::files;
use rusqlite::Connection;
use std::path::Path;

/// How the answer to an edit begins that the model can correct itself.
pub(super) const MISSED: &str = "ERROR: Nothing was changed. ";

/// Whether something in this chat may be worth remembering: the owner speaks of
/// a habit or a rule, or something was tested. Without that a small model calls the
/// memory instead of doing its work.
pub(super) fn lasting(db: &Connection, conversation: &str) -> bool {
    const SIGNS: &[&str] = &["remember", "always", "never", "prefer", "from now on", "in future", "keep in mind", "don't forget", "my name", "i like", "i want you to", "we use", "our rule", "lesson", "learn",
        "retiens", "souviens", "rappelle", "toujours", "jamais", "préfèr", "désormais", "à l'avenir", "à l’avenir", "n'oublie", "n’oublie", "je m'appelle", "je m’appelle", "j'aime", "j’aime", "nous utilisons", "leçon",
        "تذكر", "تذكّر", "دائما", "دائمًا", "أبدا", "أبدًا", "أفضل", "أفضّل", "من الآن", "لا تنس", "اسمي", "أحب", "نستخدم", "درس"];
    let told: String = db.query_row("SELECT group_concat(content,' ') FROM (SELECT content FROM messages WHERE conversation_id=?1 AND role='user' ORDER BY created_ms DESC,rowid DESC LIMIT 3)", [conversation], |r| r.get::<_, Option<String>>(0)).ok().flatten().unwrap_or_default().to_lowercase();
    SIGNS.iter().any(|w| told.contains(w)) || db.query_row("SELECT EXISTS(SELECT 1 FROM activities a JOIN runs r ON r.id=a.run_id WHERE r.conversation_id=?1 AND a.kind='test')", [conversation], |r| r.get(0)).unwrap_or(false)
}
/// Files a request names, by path or by a name that only one file has.
pub(super) fn named(root: &Path, text: &str, room: usize, stop: &dyn Fn() -> bool) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut names: Vec<String> = Vec::new();
    for word in text.split(|c: char| c.is_whitespace() || "\"'`<>()[]{},;:*!?،؛؟“”«»".contains(c)).take(2000) {
        let w = word.trim_end_matches('.').trim_start_matches("./").replace('\\', "/");
        let Some((stem, end)) = w.rsplit('/').next().and_then(|n| n.rsplit_once('.')) else { continue };
        if w.len() > 200 || w.starts_with('/') || end.is_empty() || end.len() > 5 || !end.chars().all(|c| c.is_ascii_alphanumeric()) || !end.starts_with(|c: char| c.is_ascii_alphabetic()) || stem.is_empty() { continue }
        if files::resolve(root, &w).is_ok_and(|p| p.is_file()) { if !out.contains(&w) { out.push(w) } } else if !w.contains('/') && names.len() < 5 && !names.contains(&w) { names.push(w) }
    }
    if !names.is_empty() {
        let mut found: Vec<Vec<String>> = vec![Vec::new(); names.len()];
        let _ = files::walk_with(root, stop, &mut |path, _, _| { let last = path.rsplit('/').next().unwrap_or(path); if let Some(n) = names.iter().position(|n| n == last) { found[n].push(path.into()) } true });
        for f in found { if let [one] = &f[..] { if !out.contains(one) { out.push(one.clone()) } } }
    }
    let mut left = room as u64;
    out.retain(|p| { let size = files::resolve(root, p).ok().and_then(|f| f.metadata().ok()).map_or(u64::MAX, |m| m.len()); let fits = size <= left; if fits { left -= size } fits });
    out.truncate(3);
    out
}
fn indent(l: &str) -> &str { &l[..l.len() - l.trim_start().len()] }
/// Without a number in front, as reading a file shows it.
fn bare(l: &str) -> &str { let t = l.trim_start(); let rest = t.trim_start_matches(|c: char| c.is_ascii_digit()); if rest.len() < t.len() { rest.strip_prefix(": ").or_else(|| rest.strip_prefix('\t')).or_else(|| rest.strip_prefix(" | ")).unwrap_or(l) } else { l } }
/// The file after an edit whose text only differs in spacing at the start and
/// end of its lines, or by line numbers. It must fit exactly one place.
pub(super) fn loosely(before: &str, find: &str, replacement: &str) -> Option<String> {
    let numbered = find.lines().filter(|l| !l.trim().is_empty()).all(|l| bare(l) != l);
    let plain = |t: &str| -> Vec<String> { let mut v: Vec<String> = t.lines().map(|l| if numbered { bare(l) } else { l }.trim_end().to_owned()).collect(); while v.last().is_some_and(|l| l.is_empty()) { v.pop(); } let lead = v.iter().take_while(|l| l.is_empty()).count(); v.drain(..lead); v };
    let (want, new) = (plain(find), plain(replacement));
    let lines: Vec<&str> = before.split_inclusive('\n').collect();
    if want.is_empty() || want.len() > lines.len() || want.iter().map(|w| w.trim().len()).sum::<usize>() < 4 { return None }
    let mut at = lines.windows(want.len()).enumerate().filter(|(_, w)| w.iter().zip(&want).all(|(a, b)| a.trim() == b.trim())).map(|(n, _)| n);
    let start = at.next()?;
    if at.next().is_some() { return None }
    let (have, wrote) = (indent(lines[start]), indent(&want[0]));
    let end = if before.contains("\r\n") { "\r\n" } else { "\n" };
    let last = lines[start + want.len() - 1];
    let mut out: String = lines[..start].concat();
    for (n, l) in new.iter().enumerate() {
        if !l.is_empty() { out.push_str(have); out.push_str(l.strip_prefix(wrote).unwrap_or_else(|| l.trim_start())) }
        if n + 1 < new.len() || last.ends_with('\n') { out.push_str(end) }
    }
    out.push_str(&lines[start + want.len()..].concat());
    Some(out)
}
/// Whether an edit only gives a name another name.
pub(super) fn renames(find: &str, replacement: &str) -> bool { let name = |t: &str| t.chars().count() > 2 && !t.starts_with(|c: char| c.is_ascii_digit()) && t.chars().all(|c| c.is_alphanumeric() || c == '_'); name(find) && name(replacement) }
/// Every place at once. A name is only replaced where it stands alone, and a
/// name of its own is not mixed up with the same one of another object:
/// `find(x)` is renamed, `list.find(x)` is not.
pub(super) fn everywhere(before: &str, find: &str, replacement: &str) -> String {
    let part = |c: char| c.is_alphanumeric() || c == '_';
    if !find.chars().all(part) { return before.replace(find, replacement) }
    let own = ["function ", "function* ", "const ", "let ", "var ", "def ", "fn ", "func ", "class "].iter().any(|k| before.match_indices(&format!("{k}{find}")).any(|(n, m)| !before[n + m.len()..].starts_with(part) && !before[..n].ends_with(part)));
    let other = |n: usize| own && before[..n].ends_with('.') && !["this.", "self.", "exports."].iter().any(|k| before[..n].ends_with(k));
    let (mut out, mut at) = (String::with_capacity(before.len()), 0);
    for (n, _) in before.match_indices(find) {
        let end = n + find.len();
        if before[..n].ends_with(part) || before[end..].starts_with(part) || other(n) { continue }
        out.push_str(&before[at..n]);
        out.push_str(replacement);
        at = end;
    }
    out + &before[at..]
}
/// What the file really says near the text that was meant.
pub(super) fn explain(now: &str, path: &str, find: &str, code: &str) -> String {
    let lines: Vec<&str> = now.lines().collect();
    let words: Vec<String> = find.split(|c: char| !(c.is_alphanumeric() || c == '_')).filter(|w| w.len() > 2).map(str::to_lowercase).collect();
    let score = |l: &str| { let l = l.to_lowercase(); words.iter().filter(|w| l.contains(w.as_str())).count() };
    let (from, to) = if lines.len() <= 80 { (0, lines.len()) } else {
        let sums: Vec<usize> = lines.iter().map(|l| score(l)).collect();
        let best = (0..lines.len()).max_by_key(|n| (sums[*n..(n + 12).min(sums.len())].iter().sum::<usize>(), std::cmp::Reverse(*n))).unwrap_or(0);
        (best.saturating_sub(14), (best + 26).min(lines.len()))
    };
    let why = if code == "FIND_TEXT_NOT_UNIQUE" { "The text to find stands in several places. To rename it everywhere in this file, set all to true. To change one place, include more of the lines around it." } else { "The text to find is not in the file." };
    format!("Nothing was changed. {why} Call edit_file again with text copied exactly from here. {path}, lines {} to {} of {}:\n{}", from + 1, to, lines.len(), files::clip(&lines[from..to].join("\n"), 6000))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn an_edit_may_differ_in_spacing_but_fits_one_place_only() {
        let f = "function a() {\n  if (x) {\n    go();\n  }\n}\nstop();\nstop();\n";
        assert_eq!(loosely(f, "if (x) {\n  go();\n}", "if (x) {\n  go(1);\n}").unwrap(), f.replace("go()", "go(1)"));
        assert_eq!(loosely(f, "    if (x) {\n      go();\n    }", "    if (y) {\n      go();\n    }").unwrap(), f.replace("(x)", "(y)"));
        assert_eq!(loosely(f, "3: go();", "3: run();").unwrap(), f.replace("go()", "run()"));
        assert_eq!(loosely(&f.replace('\n', "\r\n"), "go();  ", "go();\ngo2();").unwrap(), f.replace("go();", "go();\n    go2();").replace('\n', "\r\n"));
        assert_eq!([loosely(f, "stop();", "x"), loosely(f, " stop();", "x"), loosely(f, "go(2);", "x"), loosely(f, "}", "x"), loosely(f, "", "x")], [None, None, None, None, None]);
        assert_eq!(loosely("a = 1", " a = 1 ", " a = 2").unwrap(), "a = 2");
    }
    #[test]
    fn a_name_is_replaced_everywhere_but_not_inside_others() {
        assert_eq!(everywhere("find(x); refind(); users.find(y); find_all", "find", "findUser"), "findUser(x); refind(); users.findUser(y); find_all");
        assert!(renames("find", "findUser") && !renames("find", "find(x)") && !renames("5", "6") && !renames("return sum", "x"));
        // Went wrong with a real model: the list has a function of the same name.
        assert_eq!(everywhere("export const find = n => users.find(u => u.n === n); this.find; find(2)", "find", "findUser"), "export const findUser = n => users.find(u => u.n === n); this.findUser; findUser(2)");
        assert_eq!(everywhere("a.b a.b", "a.b", "c"), "c c");
        assert!(explain("find\nfind", "a", "find", "FIND_TEXT_NOT_UNIQUE").contains("set all to true"));
    }
    #[test]
    fn a_failed_edit_is_answered_with_the_right_part_of_the_file() {
        let mut f: String = (0..300).map(|n| format!("line {n}\n")).collect();
        f.insert_str(f.find("line 200").unwrap(), "const taxRate = 3;\n");
        let t = explain(&f, "a.js", "let taxRate = 4", "FIND_TEXT_NOT_FOUND");
        assert!(t.contains("const taxRate = 3;") && t.contains("line 199") && !t.contains("line 20\n") && t.len() < 1200, "{t}");
    }
}
