//! Two changes inside one line. They count as independent only when the line
//! holds a list of named things — imported names, or keys with plain values —
//! and each side touched other names, or when one side changed nothing but
//! spaces. Order, removals, computed values and everything else are decided
//! by the owner.
use std::collections::BTreeSet;

fn word(c: char) -> bool { c.is_alphanumeric() || c == '_' || c == '$' }
/// Parts of a line with their place, or nothing if a text does not end here.
fn tokens(line: &str, hash: bool) -> Option<Vec<(usize, &str)>> {
    let (mut out, mut at) = (Vec::new(), 0);
    while let Some(c) = line[at..].chars().next() {
        let rest = &line[at..];
        let len = if c.is_whitespace() { at += c.len_utf8(); continue }
            else if rest.starts_with("//") && !hash || c == '#' && hash { rest.trim_end().len() }
            else if "\"'`".contains(c) {
                let mut skip = false;
                1 + rest.char_indices().skip(1).find(|(_, x)| { if skip { skip = false; return false } skip = *x == '\\'; *x == c })?.0
            }
            else if word(c) { rest.find(|x| !word(x)).unwrap_or(rest.len()) }
            else { c.len_utf8() };
        out.push((at, &line[at..at + len]));
        at += len;
    }
    Some(out)
}
fn texts<'a>(t: &[(usize, &'a str)]) -> Vec<&'a str> { t.iter().map(|x| x.1).collect() }
fn indent(l: &str) -> &str { &l[..l.len() - l.trim_start().len()] }
/// Languages whose spaces inside a line mean nothing and whose lists are read here.
fn known(ext: &str) -> Option<bool> {
    match ext { "py" => Some(true), "js" | "jsx" | "ts" | "tsx" | "mjs" | "cjs" | "rs" | "json" | "go" | "java" | "kt" | "cs" => Some(false), _ => None }
}
pub(super) fn only_spaces(ext: &str, a: &str, b: &str) -> bool {
    known(ext).is_some_and(|h| a != b && indent(a) == indent(b) && tokens(a, h).zip(tokens(b, h)).is_some_and(|(a, b)| texts(&a) == texts(&b)))
}
/// Index of the bracket that closes the one at `open`.
fn close(t: &[(usize, &str)], open: usize) -> Option<usize> {
    let mut deep = Vec::new();
    for (n, (_, x)) in t.iter().enumerate().skip(open) {
        match *x { "(" => deep.push(")"), "[" => deep.push("]"), "{" => deep.push("}"), ")" | "]" | "}" => { if deep.pop() != Some(*x) { return None } if deep.is_empty() { return Some(n) } } _ => {} }
    }
    None
}
/// One entry of a list: its name, its value as parts, and where it stands.
#[derive(Clone)]
struct Item<'a> { name: String, value: Vec<&'a str>, from: usize, to: usize }
/// Whether a value is written out and depends on nothing.
fn plain(v: &[&str]) -> bool {
    let v = if v.first() == Some(&"-") { &v[1..] } else { v };
    match v {
        [x] if x.starts_with(['"', '\'']) => true,
        [x] => x.starts_with(|c: char| c.is_ascii_digit()) || ["true", "false", "null", "None", "True", "False"].contains(x),
        [a, ".", b] => [a, b].iter().all(|x| x.starts_with(|c: char| c.is_ascii_digit())),
        _ => false,
    }
}
fn items<'a>(t: &[(usize, &'a str)], names: bool) -> Option<Vec<Item<'a>>> {
    let (mut out, mut start, mut deep) = (Vec::new(), 0, 0);
    for n in 0..=t.len() {
        if let Some((_, x)) = t.get(n) { match *x { "(" | "[" | "{" => deep += 1, ")" | "]" | "}" => deep -= 1, _ => {} } if deep > 0 || *x != "," { continue } }
        let part = &t[start..n];
        start = n + 1;
        if part.is_empty() { if n == t.len() { continue } return None }
        let all = texts(part);
        let (name, value) = if names {
            // `a`, `type a`, `a as b`: the name used in this file must be its own.
            if !all.iter().all(|x| x.chars().all(word)) { return None }
            match all.as_slice() { [a] => (a.to_string(), vec![]), ["type", a] => (a.to_string(), vec![]), [_, "as", b] => (b.to_string(), vec![]), _ => return None }
        } else {
            let key = all[0].trim_matches(['"', '\'']);
            if all.len() < 3 || ![":", "="].contains(&all[1]) || all[2] == "=" || key.is_empty() || !all[0].starts_with(['"', '\'']) && !all[0].chars().all(word) { return None }
            (key.to_owned(), all[2..].to_vec())
        };
        let last = part[part.len() - 1];
        out.push(Item { name, value, from: part[0].0, to: last.0 + last.1.len() });
    }
    let unique: BTreeSet<&String> = out.iter().map(|i| &i.name).collect();
    (unique.len() == out.len()).then_some(out)
}
/// The line with both changes, or nothing if somebody has to choose.
pub(super) fn both(ext: &str, ours: &str, base: &str, theirs: &str) -> Option<String> {
    let hash = known(ext)?;
    if only_spaces(ext, ours, base) { return Some(theirs.into()) }
    if only_spaces(ext, theirs, base) { return Some(ours.into()) }
    if indent(ours) != indent(base) || indent(theirs) != indent(base) { return None }
    let (o, b, t) = (tokens(ours, hash)?, tokens(base, hash)?, tokens(theirs, hash)?);
    let from_import = hash && b.first().is_some_and(|x| x.1 == "from") && b.iter().any(|x| x.1 == "import") && !b.iter().any(|x| x.1 == "(");
    let mut groups: Vec<(usize, usize, bool)> = Vec::new();
    if from_import { let at = b.iter().position(|x| x.1 == "import")?; groups.push((at, b.len(), true)) }
    let first = b.first()?.1;
    let import = !hash && (["import", "use"].contains(&first) || first == "export" && b.get(1).is_some_and(|x| x.1 == "{") || first == "pub" && b.get(1).is_some_and(|x| x.1 == "use"));
    for n in 0..b.len() { if ["{", "("].contains(&b[n].1) { if let Some(end) = close(&b, n) { groups.push((n, end, import && b[n].1 == "{" || hash && first == "from")) } } }
    groups.sort_by_key(|g| g.1 - g.0);
    groups.into_iter().find_map(|(open, end, names)| {
        let tail = b.len() - end;
        let same = |x: &[(usize, &str)]| x.len() >= open + 1 + tail && texts(&x[..=open]) == texts(&b[..=open]) && texts(&x[x.len() - tail..]) == texts(&b[end..]) && (tail == 0 || close(x, open) == Some(x.len() - tail));
        if !same(&o) || !same(&t) { return None }
        let inside = |x: &[(usize, &'_ str)]| x.len() - tail;
        let (oi, bi, ti) = (items(&o[open + 1..inside(&o)], names)?, items(&b[open + 1..end], names)?, items(&t[open + 1..inside(&t)], names)?);
        let find = |all: &[Item], name: &str| all.iter().position(|i| i.name == name);
        // Something that is gone may be used elsewhere by the other side.
        if bi.is_empty() || bi.iter().any(|i| find(&oi, &i.name).is_none() || find(&ti, &i.name).is_none()) { return None }
        let kept = |all: &[Item]| all.iter().filter(|i| find(&bi, &i.name).is_some()).map(|i| i.name.clone()).collect::<Vec<_>>();
        if kept(&oi) != kept(&bi) || kept(&ti) != kept(&bi) { return None }
        let changed = |all: &[Item]| -> Option<BTreeSet<String>> {
            let mut out = BTreeSet::new();
            for i in all { let old = find(&bi, &i.name).map(|n| &bi[n]); if old.is_some_and(|b| b.value == i.value) { continue } if !names && !(plain(&i.value) && old.is_none_or(|b| plain(&b.value))) { return None } out.insert(i.name.clone()); }
            Some(out)
        };
        let (ours_changed, theirs_changed) = (changed(&oi)?, changed(&ti)?);
        if ours_changed.is_empty() || theirs_changed.is_empty() || !ours_changed.is_disjoint(&theirs_changed) { return None }
        let mut line = ours.to_owned();
        let last = oi.last()?.to;
        let more: String = ti.iter().filter(|i| find(&bi, &i.name).is_none()).map(|i| format!(", {}", &theirs[i.from..i.to])).collect();
        line.insert_str(last, &more);
        for i in oi.iter().rev().filter(|i| theirs_changed.contains(&i.name)) { let to = &ti[find(&ti, &i.name)?]; line.replace_range(i.from..i.to, &theirs[to.from..to.to]) }
        Some(line)
    })
}
/// Takes lines off both lists that live on in a line holding both changes.
pub(super) fn found_again(path: &str, base: &str, merged: &str, ours: &mut Vec<String>, theirs: &mut Vec<String>) {
    let ext = path.rsplit_once('.').map_or("", |(_, e)| e);
    if known(ext).is_none() { return }
    let now: BTreeSet<&str> = merged.lines().map(str::trim).collect();
    let old: Vec<&str> = base.lines().map(str::trim).filter(|l| !l.is_empty() && !now.contains(l)).take(2000).collect();
    let (mut a, mut b) = (BTreeSet::new(), BTreeSet::new());
    for l in &old {
        for o in ours.iter().take(200) { if only_spaces(ext, o, l) { a.insert(o.clone()); } for t in theirs.iter().take(200) { if both(ext, o, l, t).is_some_and(|m| now.contains(m.trim())) { a.insert(o.clone()); b.insert(t.clone()); } } }
        for t in theirs.iter().take(200) { if only_spaces(ext, t, l) { b.insert(t.clone()); } }
    }
    ours.retain(|l| !a.contains(l));
    theirs.retain(|l| !b.contains(l));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_independent_changes_inside_a_line_are_joined() {
        for (ext, ours, base, theirs, want) in [
            ("js", "import { a, b, c } from 'x';\n", "import { a, b } from 'x';\n", "import { a, b, d } from 'x';\n", "import { a, b, c, d } from 'x';\n"),
            ("ts", "import {a, type C} from 'x'", "import {a} from 'x'", "import {a, d as e,} from 'x'", "import {a, type C, d as e} from 'x'"),
            ("py", "from x import a, b\n", "from x import a\n", "from x import a, c\n", "from x import a, b, c\n"),
            ("rs", "    pub use x::{a, B};\n", "    pub use x::{a};\n", "    pub use x::{a, c};\n", "    pub use x::{a, B, c};\n"),
            ("js", "const o = f({ rate: 2, name: 'x' }); // so\n", "const o = f({ rate: 1, name: 'x' }); // so\n", "const o = f({ rate: 1, name: 'y', on: true }); // so\n", "const o = f({ rate: 2, name: 'y', on: true }); // so\n"),
            ("py", "  go(size=5, speed=1.5, at=now())\n", "  go(size=4, speed=1.5, at=now())\n", "  go(size=4, speed=-2, at=now())\n", "  go(size=5, speed=-2, at=now())\n"),
            ("json", "  \"a\": { \"x\": 1, \"y\": \"q\" },\n", "  \"a\": { \"x\": 0, \"y\": \"q\" },\n", "  \"a\": { \"x\": 0, \"y\": \"w, }\" },\n", "  \"a\": { \"x\": 1, \"y\": \"w, }\" },\n"),
            ("js", "  go( a );\n", "  go(a);\n", "  go(b);\n", "  go(b);\n"),
        ] { assert_eq!(both(ext, ours, base, theirs).as_deref(), Some(want)); assert!(both(ext, theirs, base, ours).is_some()); }
        for (ext, ours, base, theirs) in [
            ("js", "f({ rate: 2 })", "f({ rate: 1 })", "f({ rate: 3 })"), ("js", "f(2, 1)", "f(1, 1)", "f(1, 2)"), ("js", "[2, 1]", "[1, 1]", "[1, 2]"),
            ("js", "import { b } from 'x'", "import { a, b } from 'x'", "import { a, b, c } from 'x'"), ("js", "import { a, c } from 'x'", "import { a } from 'x'", "import { a, d as c } from 'x'"),
            ("js", "f({ a: 1, b: g() })", "f({ a: 1, b: 2 })", "f({ a: 3, b: 2 })"), ("js", "f({ ...x, a: 2, b: 1 })", "f({ ...x, a: 1, b: 1 })", "f({ ...x, a: 1, b: 2 })"),
            ("js", "f({ a: 2, b: 1 })", "f({ a: 1, b: 1 })", "g({ a: 1, b: 2 })"), ("py", "    f(a)", "  f(a)", "  f(b)"), ("js", "a = b + 2", "a = b + 1", "a = c + 1"),
            ("md", "f({ a: 2, b: 1 })", "f({ a: 1, b: 1 })", "f({ a: 1, b: 2 })"), ("js", "f({ a: `${x}`, b: 1 })", "f({ a: 1, b: 1 })", "f({ a: 1, b: 2 })"), ("js", "x = { b: 1, a: 1 }", "x = { a: 1, b: 1 }", "x = { a: 1, b: 2 }"),
        ] { assert_eq!(both(ext, ours, base, theirs), None, "{ours} | {theirs}") }
    }
}
