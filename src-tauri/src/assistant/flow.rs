//! Follows values across the lines and functions of one file, and with
//! `links.rs` between files: where a value
//! comes from decides whether a dangerous use of it is proven, harmless or
//! only suspected. Text alone is read and nothing runs. When the way of a
//! value is not certain, the answer is "unknown", never a guess.
use std::{cell::RefCell, collections::{BTreeMap, BTreeSet, HashMap}};

#[derive(Clone, PartialEq, Debug)]
pub(super) enum Value { Fixed, Unknown, Outside(String) }
impl Value {
    fn join(self, other: Self) -> Self { match (self, other) { (Value::Outside(a), _) | (_, Value::Outside(a)) => Value::Outside(a), (Value::Fixed, Value::Fixed) => Value::Fixed, _ => Value::Unknown } }
}
fn word(c: char) -> bool { c.is_alphanumeric() || c == '_' || c == '$' }
const FROM: &[&str] = &["req.body", "req.query", "req.params", "request.args", "request.form", "request.json", "request.get", "$_get", "$_post", "$_request", "params[", "searchparams.get", "input(", "sys.argv", "process.argv"];
pub(super) fn outside(low: &str) -> Option<&'static str> { FROM.iter().copied().find(|k| low.match_indices(k).any(|(i, _)| !low[..i].ends_with(|c: char| word(c) || c == '.'))) }
/// A look at a value that may have limited it.
const LOOKS: &[&str] = &[".test(", ".includes(", ".has(", " in ", ".match(", "isdigit", "isalnum", "fullmatch(", "validate", "switch", "assert", "schema", "matches!(", ".contains("];
const NUMBERS: &[&str] = &["Number(", "parseInt(", "parseFloat(", "int(", "float(", "len(", "Math.floor(", "Math.round("];

/// The text without comments; texts in quotes stay, line numbers too.
pub(super) fn code(ext: &str, text: &str) -> Vec<String> {
    let hash = matches!(ext, "py" | "rb");
    let slash = !hash;
    let (mut out, mut block, mut open) = (Vec::new(), false, None::<&str>);
    for line in text.lines() {
        let (mut kept, mut at) = (String::new(), 0);
        while at < line.len() {
            let rest = &line[at..];
            if block { match rest.find("*/") { Some(i) => { at += i + 2; block = false } None => at = line.len() } continue }
            if let Some(q) = open {
                if q == "`" && rest.starts_with('\\') { let n = 1 + rest[1..].chars().next().map_or(0, char::len_utf8); kept.push_str(&rest[..n]); at += n; continue }
                if rest.starts_with(q) { kept.push_str(q); at += q.len(); open = None } else { let n = rest.chars().next().map_or(1, char::len_utf8); kept.push_str(&rest[..n]); at += n }
                continue;
            }
            if slash && rest.starts_with("/*") { block = true; at += 2; continue }
            if slash && rest.starts_with("//") || hash && rest.starts_with('#') || ext == "php" && rest.starts_with('#') { break }
            if hash { if let Some(q) = ["\"\"\"", "'''"].into_iter().find(|q| rest.starts_with(q)) { kept.push_str(q); at += 3; open = Some(q); continue } }
            let c = rest.chars().next().unwrap_or(' ');
            if c == '`' && slash && ext != "rs" { kept.push('`'); at += 1; open = Some("`"); continue }
            if c == '"' || c == '\'' && !(ext == "rs" && !rest[1..].chars().nth(1).is_some_and(|c| c == '\'')) {
                let mut skip = false;
                let end = rest.char_indices().skip(1).find(|(_, x)| { if skip { skip = false; return false } skip = *x == '\\'; *x == c }).map_or(rest.len(), |(i, _)| i + 1);
                kept.push_str(&rest[..end]); at += end; continue;
            }
            // `/x/` with a quote or `//` in it: taken as it stands.
            if c == '/' && matches!(ext, "js" | "jsx" | "ts" | "tsx" | "mjs" | "cjs") && kept.trim_end().ends_with(['(', '=', ',', '!', '&', '|', '?', ':']) {
                let (mut skip, mut set) = (false, false);
                if let Some((i, _)) = rest.char_indices().skip(1).find(|(_, x)| { if skip { skip = false; return false } match x { '\\' => skip = true, '[' => set = true, ']' => set = false, _ => {} } *x == '/' && !set }) { kept.push_str(&rest[..=i]); at += i + 1; continue }
            }
            kept.push(c); at += c.len_utf8();
        }
        out.push(kept.trim_end().to_owned());
    }
    out
}
/// Names a calculation reads, including those put into a text, and whether
/// there is anything but written-out text and numbers.
pub(super) fn reads(ext: &str, e: &str) -> Vec<String> {
    let (mut out, mut at) = (Vec::new(), 0);
    let chars: Vec<char> = e.chars().collect();
    let text = |from: usize, to: usize| chars[from..to].iter().collect::<String>();
    while at < chars.len() {
        let c = chars[at];
        if c == '"' || c == '`' || c == '\'' && ext != "rs" {
            let mut end = at + 1;
            while end < chars.len() && chars[end] != c { end += if chars[end] == '\\' { 2 } else { 1 } }
            let end = end.min(chars.len());
            let filled = c == '`' || ext == "py" && at > 0 && "fF".contains(chars[at - 1]) || ext == "rs" && e.contains("format!(") || ext == "php" && c == '"';
            if filled {
                let mut i = at + 1;
                while i < end {
                    if chars[i] == '{' && (c != '`' || chars[i - 1] == '$') {
                        let close = (i..end).find(|n| chars[*n] == '}').unwrap_or(end);
                        out.extend(reads(ext, &text(i + 1, close).split(if ext == "rs" { ":" } else { "\0" }).next().unwrap_or("").to_owned()));
                        i = close;
                    } else if ext == "php" && chars[i] == '$' { let stop = (i + 1..end).find(|n| !word(chars[*n])).unwrap_or(end); out.push(text(i, stop)); i = stop; continue }
                    i += 1;
                }
            }
            at = end + 1;
            continue;
        }
        if word(c) && !c.is_ascii_digit() {
            // A number is harmless, whatever it was made from.
            if at == 0 || !word(chars[at - 1]) && chars[at - 1] != '.' { if let Some(k) = NUMBERS.iter().find(|k| k.chars().eq(chars[at..].iter().copied().take(k.chars().count()))) { let rest = text(at + k.chars().count(), chars.len()); at += k.chars().count() + first(&rest, true).chars().count() + 1; continue } }
            let stop = (at..chars.len()).find(|n| !word(chars[*n])).unwrap_or(chars.len());
            let next = (stop..chars.len()).find(|n| !chars[*n].is_whitespace()).map(|n| chars[n]);
            let name = text(at, stop);
            let part = at > 0 && chars[at - 1] == '.' && !(at > 2 && chars[at - 2] == '.');
            let prefix = ext == "py" && stop < chars.len() && "\"'".contains(chars[stop]) && name.len() <= 2;
            let key = next == Some(':') && ext != "rs" && !text(0, at).contains('?');
            if !part && !prefix && !key && !["await", "new", "return", "typeof", "true", "false", "null", "None", "True", "False", "undefined", "str", "String", "as", "mut", "if", "else", "not", "and", "or"].contains(&name.as_str()) { out.push(if next == Some('(') { format!("{name}(") } else { name }) }
            at = stop;
            continue;
        }
        at += if c.is_ascii_digit() { (at..chars.len()).find(|n| !word(chars[*n]) && chars[*n] != '.').unwrap_or(chars.len()) - at } else { 1 };
    }
    out
}
/// From an open bracket to the end of its first entry, or to its close.
pub(super) fn first(e: &str, whole: bool) -> &str {
    let (mut deep, mut quote, mut skip) = (0, None, false);
    for (i, c) in e.char_indices() {
        if skip { skip = false; continue }
        if let Some(q) = quote { if c == '\\' { skip = true } else if c == q { quote = None } continue }
        match c { '"' | '`' | '\'' => quote = Some(c), '(' | '[' | '{' => deep += 1, ')' | ']' | '}' => { if deep == 0 { return &e[..i] } deep -= 1 } ',' if deep == 0 && !whole => return &e[..i], ';' if deep == 0 => return &e[..i], _ => {} }
    }
    e
}
/// Up to the bracket that closes what is open before this text.
fn first_inside(e: &str) -> &str {
    let (mut deep, mut quote, mut skip) = (0, None, false);
    for (i, c) in e.char_indices() {
        if skip { skip = false; continue }
        if let Some(q) = quote { if c == '\\' { skip = true } else if c == q || c == '\n' && q != '`' { quote = None } continue }
        match c { '"' | '`' | '\'' => quote = Some(c), '(' | '[' | '{' => deep += 1, ')' | ']' | '}' => { if deep == 0 { return &e[..i] } deep -= 1 } _ => {} }
    }
    e
}
/// Entries over several lines, each with how many lines further down it begins.
fn split(e: &str) -> Vec<(usize, String)> {
    let (mut out, mut from, mut deep, mut quote, mut skip) = (vec![], 0, 0, None, false);
    let mut put = |a: usize, b: usize| { let one = &e[a..b]; let t = one.trim_start(); if !t.trim().is_empty() { out.push((e[..a + one.len() - t.len()].matches('\n').count(), t.trim_end().to_owned())) } };
    for (i, c) in e.char_indices() {
        if skip { skip = false; continue }
        if let Some(q) = quote { if c == '\\' { skip = true } else if c == q || c == '\n' && q != '`' { quote = None } continue }
        match c { '"' | '`' | '\'' => quote = Some(c), '(' | '[' | '{' => deep += 1, ')' | ']' | '}' => deep -= 1, ',' if deep == 0 => { put(from, i); from = i + 1 } _ => {} }
    }
    put(from, e.len());
    out
}
/// `key: value`, where the name may be in quotes.
fn key_of(e: &str) -> Option<(String, &str)> {
    let end = match e.chars().next()? { q @ ('"' | '\'') => e[1..].find(q)? + 2, _ => e.find(|c: char| !word(c))? };
    Some((e[..end].trim_matches(['"', '\'']).to_owned(), e[end..].trim_start().strip_prefix(':')?.trim_start()))
}
fn entries(e: &str) -> Vec<&str> { let (mut out, mut rest) = (Vec::new(), e); loop { let one = first(rest, false); if !one.trim().is_empty() { out.push(one.trim()) } match rest[one.len()..].strip_prefix(',') { Some(r) => rest = r, None => return out } } }

/// A method is called `Class$$method` here, so that it is one name.
/// One written out where it is handed over (`list.forEach((v) => …)`) is
/// `inline`: its first line still belongs to the function around it.
struct Function { name: String, params: Vec<String>, from: usize, to: usize, shared: bool, inline: bool, typed: BTreeMap<String, String> }
/// A class of this file: what it extends and which class its fields hold.
struct Class { name: String, from: usize, to: usize, parent: Option<String>, fields: BTreeMap<String, String> }
/// Something put into a field: where, what, and whether nothing outside the
/// class can reach the field. No value means it is not known what came in.
struct Put { line: usize, value: Option<String>, own: bool }
/// One of the functions kept in a list or an object: under which name or
/// number, in which line, and what is written there.
struct Kept { key: String, line: usize, what: String }
/// What a text is looked for in: the name of a list or an object, and which
/// of its entries is meant if that is written out.
struct Entry<'a> { of: &'a str, key: Option<String> }
struct Given { name: String, line: usize, indent: usize, value: String, adds: bool }
pub(super) struct Flow { ext: String, pub lines: Vec<String>, seen: Vec<String>, spots: BTreeMap<String, Vec<(usize, usize)>>, known: RefCell<HashMap<(usize, String, usize), Value>>, read_as: RefCell<HashMap<(usize, String), String>>, meant: RefCell<HashMap<(String, String), Option<String>>>, classes: Vec<Class>, puts: BTreeMap<(String, String), Vec<Put>>, functions: Vec<Function>, around: Vec<Option<usize>>, given: Vec<Given>, named: HashMap<String, Vec<usize>>, params: BTreeMap<(usize, String), Value>, held: BTreeMap<(usize, String), BTreeSet<String>>, passed: BTreeMap<String, Vec<(usize, Vec<String>)>>, given_on: BTreeSet<(String, usize, String)>, loose: BTreeSet<String>, kept: BTreeMap<String, Vec<Kept>>, loops: Vec<(usize, String, String)>, pub far_held: BTreeMap<(String, usize), BTreeSet<String>>, pub far_fields: BTreeMap<(String, String), Value>, pub far_kin: BTreeMap<String, Vec<(String, String, Vec<String>)>>, far: BTreeMap<String, Value>, pub far_bodies: BTreeMap<String, String>, far_params: BTreeMap<(usize, String), Value> }
fn indent(l: &str) -> usize { l.len() - l.trim_start().len() }

impl Flow {
    pub(super) fn read(ext: &str, text: &str) -> Self {
        let lines = code(ext, text);
        let mut f = Self { ext: ext.into(), seen: vec![], spots: BTreeMap::new(), known: RefCell::default(), read_as: RefCell::default(), meant: RefCell::default(), classes: vec![], puts: BTreeMap::new(), functions: vec![], around: vec![], given: vec![], named: HashMap::new(), params: BTreeMap::new(), held: BTreeMap::new(), passed: BTreeMap::new(), given_on: BTreeSet::new(), kept: BTreeMap::new(), loops: vec![], loose: BTreeSet::new(), far_held: BTreeMap::new(), far_fields: BTreeMap::new(), far_kin: BTreeMap::new(), far: BTreeMap::new(), far_bodies: BTreeMap::new(), far_params: BTreeMap::new(), lines };
        // Lines that only go on with the parameters of a function or with a call.
        let mut until = 0;
        for n in 0..f.lines.len() {
            let l = f.lines[n].trim().to_owned();
            let at = indent(&f.lines[n]);
            let end = |f: &Self| (n + 1..f.lines.len()).find(|m| { let x = &f.lines[*m]; !x.trim().is_empty() && indent(x) <= at && !(ext != "py" && indent(x) == at && x.trim_start().starts_with([')', '{'])) }).unwrap_or(f.lines.len());
            if let Some((name, parent)) = class(ext, &l) { let to = end(&f); f.classes.push(Class { name, from: n, to, parent, fields: BTreeMap::new() }) }
            // Directly in a class, not in one of its methods.
            let inside = f.classes.iter().rfind(|c| c.from < n && n < c.to).filter(|c| (c.from + 1..=n).find(|m| !f.lines[*m].trim().is_empty() && !f.lines[*m].trim_start().starts_with('{')).is_some_and(|m| indent(&f.lines[m]) == at)).map(|c| c.name.clone());
            let whole = f.opened(n, &l);
            let begins = match &inside { Some(c) => head(ext, &whole).or_else(|| method(ext, &whole)).map(|(name, mut p)| { if ext == "py" && p.first().is_some_and(|x| x == "cls") { p.remove(0); } (format!("{c}$${name}"), p) }), None => head(ext, &whole) };
            if let Some((name, params)) = begins {
                let to = end(&f);
                let one_line = ext != "py" && l.contains("=>") && !l.ends_with(['{', '(']) || l.ends_with('}');
                f.functions.push(Function { shared: inside.is_some() || l.starts_with("export ") || l.starts_with("pub ") || ext == "py" && at == 0, inline: false, typed: typed(&whole), name, params, from: n, to: if one_line { n } else { to } });
            }
            if f.functions.last().is_some_and(|x| x.from == n) { let mut whole = l.clone(); while whole.matches('(').count() > whole.matches(')').count() && until.max(n) < f.lines.len().min(n + 21) - 1 { until = until.max(n) + 1; whole.push_str(&f.lines[until]) } }
            let goes_on = n > 0 && n <= until || ext == "py" && f.lines[..n].iter().rfind(|x| !x.trim().is_empty()).is_some_and(|x| x.ends_with([',', '(', '[', '{']));
            if let Some((names, value, adds)) = assignment(ext, &l).filter(|_| !goes_on) {
                let whole = if value.is_empty() { value } else { f.statement(n, &value) };
                for name in names { f.given.push(Given { name, line: n, indent: indent(&f.lines[n]), value: whole.clone(), adds }) }
            }
            let all = inline(ext, &f.lines[n]);
            for (i, (params, block)) in all.iter().enumerate() {
                let to = if *block && i + 1 == all.len() { end(&f) } else { n };
                f.functions.push(Function { shared: false, inline: true, typed: BTreeMap::new(), name: format!("$at{}_{i}", n + 1), params: params.clone(), from: n, to });
            }
        }
        f.keep();
        // Asked very often, so it is worked out once.
        f.around = (0..=f.lines.len()).map(|n| f.find_within(n)).collect();
        for (i, g) in f.given.iter().enumerate() { f.named.entry(g.name.clone()).or_default().push(i) }
        f.fields();
        f.stored();
        f.ready();
        f.settle();
        f
    }
    /// Lists and objects that keep functions, and loops over them. A name that
    /// is given two of them is left out.
    fn keep(&mut self) {
        let py = self.ext == "py";
        if !py && !matches!(self.ext.as_str(), "js" | "jsx" | "ts" | "tsx" | "mjs" | "cjs" | "vue" | "svelte") { return }
        let mut twice = BTreeSet::new();
        for n in 0..self.lines.len() {
            let l = self.lines[n].clone();
            for (i, _) in l.match_indices(if py { "for " } else { "for (" }) {
                if l[..i].ends_with(word) { continue }
                let r = &l[i + if py { 4 } else { 5 }..];
                let Some((left, from)) = r.split_once(if py { " in " } else { " of " }) else { continue };
                let name = left.trim().trim_start_matches("const ").trim_start_matches("let ").trim_matches(['[', ']', '(', ')', ' ']).rsplit(',').next().unwrap_or("").trim().to_owned();
                let from = first(from, true).trim().trim_end_matches(':').split(" if ").next().unwrap_or("").trim().to_owned();
                if !name.is_empty() && name.chars().all(word) { self.loops.push((n, name, from)) }
            }
            let Some(at) = l.char_indices().find(|(i, c)| *c == '=' && !l[..*i].ends_with(['=', '!', '<', '>', '+']) && !l[i + 1..].starts_with(['=', '>'])).map(|x| x.0) else {
                // One more is put in later.
                for (k, named) in [(".push(", false), (".append(", false), (".set(", true)] { if let Some((a, b)) = l.trim().split_once(k) {
                    let (Some(name), all) = (self.keeper(n, a), entries(first(b, true))) else { continue };
                    if !self.kept.contains_key(&name) || all.len() < 1 + usize::from(named) { continue }
                    let key = if named { all[0].trim_matches(['"', '\'', '`']).to_owned() } else { self.kept[&name].len().to_string() };
                    let text = self.reach(n, l.find(k).unwrap_or(0) + k.len() - 1);
                    let one = split(&text).into_iter().nth(usize::from(named)).map(|x| x.1);
                    if let Some(one) = one { self.put_in(&name, key, n, &one) }
                } }
                continue;
            };
            let (left, right) = (&l[..at], l[at + 1..].trim_start());
            let skip = ["Object.freeze(", "new Map(", "new Set(", "list(", "dict(", "tuple("].iter().find(|k| right.starts_with(**k)).map_or(0, |k| k.len());
            let begin = l.len() - right.len() + skip;
            if l[begin..].starts_with(['{', '[']) || py && l[begin..].starts_with('(') {
                let Some(name) = self.keeper(n, left) else { continue };
                if !twice.insert(name.clone()) { self.kept.remove(&name); continue }
                let (text, map, object) = (self.reach(n, begin), right.starts_with("new Map("), l[begin..].starts_with('{'));
                self.kept.insert(name.clone(), vec![]);
                for (k, (line, one)) in split(&text).into_iter().enumerate() {
                    let line = n + line;
                    if map { if let Some([(_, key), (down, what)]) = one.strip_prefix('[').map(|x| split(first_inside(x))).as_deref() { self.put_in(&name, key.trim_matches(['"', '\'', '`']).into(), line + down, what) } continue }
                    if !object { self.put_in(&name, k.to_string(), line, &one); continue }
                    let word_only: String = one.trim_start_matches("async ").chars().take_while(|c| word(*c)).collect();
                    let after = one.trim_start_matches("async ")[word_only.len()..].trim_start();
                    if after.is_empty() { self.put_in(&name, word_only.clone(), line, &word_only) }
                    else if after.starts_with('(') && !py { self.put_in(&name, word_only, line, &format!("function {after}")) }
                    else if let Some((key, what)) = key_of(&one) { let down = one[..one.len() - what.len()].matches('\n').count(); self.put_in(&name, key, line + down, what) }
                }
                continue;
            }
            // `routes.find = go` and `ROUTES["find"] = go`.
            let left = left.trim();
            let Some((a, key)) = left.strip_suffix(']').and_then(|x| x.rsplit_once('[')).or_else(|| left.rsplit_once('.')) else { continue };
            let Some(name) = self.keeper(n, a).filter(|x| self.kept.contains_key(x)) else { continue };
            let text = self.statement_whole(n, begin);
            self.put_in(&name, key.trim_matches(['"', '\'', '`']).into(), n, &text);
        }
    }
    /// The one name of what an assignment gives something to: `routes`, or a
    /// field of the class around this line.
    fn keeper(&self, n: usize, left: &str) -> Option<String> {
        let mut t = left.trim();
        while let Some(x) = ["export ", "const ", "let ", "var ", "private ", "public ", "protected ", "readonly ", "static "].iter().find_map(|p| t.strip_prefix(p)) { t = x }
        let t = t.split(':').next().unwrap_or("").trim();
        let class = || self.classes.iter().rfind(|c| c.from < n && n < c.to);
        if let Some(f) = ["this.#", "this.", "self."].iter().find_map(|p| t.strip_prefix(p)) { return class().filter(|_| !f.is_empty() && f.chars().all(word)).map(|c| format!("{}$field${f}", c.name)) }
        if t.is_empty() || !t.trim_start_matches('#').chars().all(word) { return None }
        // Directly in a class it is a field too.
        match class().filter(|c| !self.functions.iter().any(|f| c.from < f.from && f.from < n && n < f.to)) { Some(c) => Some(format!("{}$field${}", c.name, t.trim_start_matches('#'))), None => Some(t.into()) }
    }
    /// The inside of a bracket that opens here, with its lines.
    fn reach(&self, n: usize, at: usize) -> String {
        let mut text = self.lines[n][at + 1..].to_owned();
        for l in self.lines.iter().skip(n + 1).take(400) { let end = first_inside(&text); if end.len() < text.len() { return end.to_owned() } text.push('\n'); text.push_str(l) }
        first_inside(&text).to_owned()
    }
    /// What is given in this line, over all lines a function there has.
    fn statement_whole(&self, n: usize, at: usize) -> String {
        let mut text = self.lines[n][at..].to_owned();
        for l in self.lines.iter().skip(n + 1).take(400) { let (mut rest, mut open) = (text.as_str(), false); while let Some(i) = rest.find(['(', '{', '[']) { let inside = first_inside(&rest[i + 1..]); if inside.len() == rest.len() - i - 1 { open = true; break } rest = &rest[i + inside.len() + 2..]; } if !open { break } text.push('\n'); text.push_str(l) }
        text
    }
    fn put_in(&mut self, of: &str, key: String, line: usize, what: &str) {
        let what = what.trim().trim_end_matches(';').trim_end();
        let params = if self.ext == "py" { what.strip_prefix("lambda").filter(|r| r.starts_with([' ', ':'])).and_then(|r| r.split_once(':')).map(|(p, _)| entries(p).into_iter().map(|p| p.split('=').next().unwrap_or("").trim().to_owned()).collect()) } else { head("js", &format!("const it = {}", what.replace('\n', " "))).map(|x| x.1) };
        let what = match params {
            None => what.to_owned(),
            Some(params) => {
                let to = (line + what.matches('\n').count()).min(self.lines.len() - 1);
                // Already known as one written out where it is handed over.
                if let Some(f) = self.functions.iter().find(|f| f.inline && f.from == line && f.params == params) { f.name.clone() } else {
                    let name = format!("{of}$${key}");
                    self.functions.push(Function { shared: true, inline: true, typed: BTreeMap::new(), name: name.clone(), params, from: line, to });
                    name
                }
            }
        };
        if let Some(all) = self.kept.get_mut(of) { all.push(Kept { key, line, what }) }
    }
    /// Whether a text names an entry of something: `routes.find`, `routes[kind]`, `ROUTES.get(kind)`.
    fn entry<'a>(&self, e: &'a str) -> Option<Entry<'a>> {
        let e = e.trim().trim_end_matches(['?', '.']);
        let base = &e[..e.find(|c: char| !word(c) && c != '.').unwrap_or(e.len())];
        let rest = &e[base.len()..];
        let written = |k: &str| { let k = k.trim(); if k.starts_with(['"', '\'', '`']) && !k.contains("${") { Some(k.trim_matches(['"', '\'', '`']).to_owned()) } else { (!k.is_empty() && k.chars().all(|c| c.is_ascii_digit())).then(|| k.to_owned()) } };
        if rest.is_empty() { let (of, key) = base.rsplit_once('.')?; return Some(Entry { of, key: Some(key.into()) }) }
        if let Some(k) = rest.strip_prefix('[').and_then(|r| r.strip_suffix(']')) { return Some(Entry { of: base.trim_end_matches(['?', '.']), key: written(k) }) }
        let (of, k) = (base.strip_suffix(".get")?, rest.strip_prefix('(')?.strip_suffix(')')?);
        Some(Entry { of, key: written(entries(k).first()?) })
    }
    /// The functions such an entry can be; all of them if it is not said which.
    fn among(&self, n: usize, e: &Entry, depth: usize) -> BTreeSet<String> {
        if depth > 3 || e.of.is_empty() || self.enclosing(n).into_iter().any(|k| self.functions[k].params.iter().any(|p| p == e.of)) { return BTreeSet::new() }
        let begin = format!("{}.", e.of);
        if let Some(all) = self.kept.get(e.of) { return all.iter().filter(|k| e.key.as_ref().is_none_or(|x| *x == k.key)).flat_map(|k| if self.functions.iter().any(|f| f.name == k.what) { BTreeSet::from([k.what.clone()]) } else { self.meant_by(k.line, &k.what, depth + 1) }).collect() }
        self.far_bodies.keys().filter(|k| k.strip_prefix(&begin).is_some_and(|r| !r.contains('.') && e.key.as_ref().is_none_or(|x| x == r))).map(|k| k.replace('.', "$$")).collect()
    }
    /// All functions of a list or an object, also as `Object.values(…)` or `.items()`.
    fn all_of(&self, n: usize, e: &str, depth: usize) -> BTreeSet<String> {
        let mut e = e.trim();
        for k in ["Object.values(", "Object.entries(", "list(", "reversed(", "sorted("] { if let Some(r) = e.strip_prefix(k) { e = r.strip_suffix(')').unwrap_or(r) } }
        for k in [".values()", ".items()", ".entries()"] { e = e.strip_suffix(k).unwrap_or(e) }
        self.among(n, &Entry { of: e, key: None }, depth)
    }
    /// Entries of a list or an object other files can take, by their names.
    pub(super) fn keeps(&self, name: &str) -> Option<Vec<(&str, &str)>> { self.kept.get(name).map(|l| l.iter().map(|k| (k.key.as_str(), k.what.as_str())).collect()) }
    /// A line with the lines its open round bracket reaches over.
    fn opened(&self, n: usize, l: &str) -> String {
        let open = |t: &str| t.matches('(').count() > t.matches(')').count();
        let mut out = l.to_owned();
        for more in self.lines.iter().skip(n + 1).take(20) { if !open(&out) { break } out.push(' '); out.push_str(more.trim()) }
        out
    }
    /// Which class a field holds, where it is made, handed in or declared.
    fn fields(&mut self) {
        for k in 0..self.classes.len() {
            let c = &self.classes[k];
            let mut out: BTreeMap<String, Option<String>> = BTreeMap::new();
            let mut put = |name: &str, class: Option<String>| { let e = out.entry(name.to_owned()).or_insert_with(|| class.clone()); if *e != class { *e = None } };
            for n in c.from + 1..c.to.min(self.lines.len()) {
                let mut l = self.lines[n].trim();
                if let Some((name, value)) = ["this.", "self."].iter().find_map(|p| l.strip_prefix(p)).and_then(|r| r.split_once('=')) {
                    let name = name.split(':').next().unwrap_or("").trim().trim_start_matches('#');
                    let value = value.trim().trim_end_matches(';');
                    if !name.is_empty() && name.chars().all(word) && !value.starts_with('=') { put(name, made(&self.ext, value).or_else(|| self.functions[self.within(n)?].typed.get(value).cloned())) }
                    continue;
                }
                if self.within(n).is_some() { continue }
                let mut declared = false;
                while let Some(x) = ["private ", "public ", "protected ", "readonly ", "static ", "declare ", "#"].iter().find_map(|p| l.strip_prefix(p)) { l = x; declared = true }
                let (left, value) = l.split_once('=').map_or((l, ""), |(a, b)| (a, b.trim()));
                let (name, kind) = left.split_once(':').map_or((left, ""), |(a, b)| (a, b));
                let name = name.trim().trim_end_matches(['?', '!', ';']);
                if name.is_empty() || !name.chars().all(word) || value.is_empty() && kind.is_empty() && !declared { continue }
                if let Some(c) = made(&self.ext, value).or_else(|| kind_of(kind)) { put(name, Some(c)) }
            }
            // `constructor(private store: Store)` declares a field too.
            if let Some(f) = self.functions.iter().find(|f| f.name == format!("{}$$constructor", c.name)) {
                let whole = self.opened(f.from, self.lines[f.from].trim());
                for p in whole.split(['(', ',']).map(str::trim).filter(|p| ["private ", "public ", "protected ", "readonly "].iter().any(|k| p.starts_with(k))) { if let Some((name, kind)) = p.split_once(':') { if let (Some(name), Some(kind)) = (name.split_whitespace().next_back(), kind_of(kind)) { put(name.trim_end_matches('?'), Some(kind)) } } }
            }
            self.classes[k].fields = out.into_iter().filter_map(|(k, v)| Some((k, v?))).collect();
        }
    }
    /// Notes every place that puts something into a field of a class here.
    fn stored(&mut self) {
        if self.classes.is_empty() { return }
        let mut out: BTreeMap<(String, String), Vec<Put>> = BTreeMap::new();
        for n in 0..self.lines.len() {
            let l = &self.lines[n];
            let Some(c) = self.classes.iter().rfind(|c| c.from < n && n < c.to) else {
                // `store.id = x`, where it is certain what `store` is.
                for (i, _) in l.match_indices('.') {
                    let who: String = { let mut w: Vec<char> = l[..i].chars().rev().take_while(|c| word(*c)).collect(); w.reverse(); w.into_iter().collect() };
                    let name: String = l[i + 1..].chars().take_while(|c| word(*c)).collect();
                    if name.is_empty() || !l[i + 1 + name.len()..].contains('=') { continue }
                    if let Some(v) = into(&l[i + 1 + name.len()..]) { if let Some(k) = self.instance(n, &who) { out.entry((k, name)).or_default().push(Put { line: n, value: v.map(|v| self.statement(n, v)), own: false }) } }
                }
                continue;
            };
            let class = c.name.clone();
            for (i, me) in ["this.", "self."].iter().flat_map(|k| l.match_indices(k)) {
                if l[..i].ends_with(|c: char| word(c) || c == '.') { continue }
                let rest = l[i + me.len()..].trim_start_matches('#');
                let name: String = rest.chars().take_while(|c| word(*c)).collect();
                let after = &rest[name.len()..];
                // Something is changed inside it, or it is one of several.
                let changed = [".push(", ".append(", ".add(", ".set(", ".unshift(", ".update(", ".extend(", ".insert(", ".setdefault("].iter().any(|k| after.starts_with(k)) || after.starts_with('[') && first(&after[1..], true).len() + 2 <= after.len() && into(&after[first(&after[1..], true).len() + 2..]).is_some()
                    || after.trim_start().starts_with([',', ']', '}', ')']) && after.contains('=') && !after.contains("==") && !after.contains("=>");
                if name.is_empty() { continue }
                let own = l[i + me.len()..].starts_with('#') || name.starts_with('_');
                if let Some(v) = into(after) { out.entry((class.clone(), name)).or_default().push(Put { line: n, value: v.map(|v| self.statement(n, v)), own }) } else if changed { out.entry((class.clone(), name)).or_default().push(Put { line: n, value: None, own }) }
            }
            // `id = ''` between the methods, and `constructor(private id: string)`.
            let marked = |l: &str| { let mut l = l; let mut own = false; while let Some(x) = ["private ", "public ", "protected ", "readonly ", "static ", "declare ", "#"].iter().find_map(|p| l.strip_prefix(p).map(|r| (r, *p == "private " || *p == "#"))) { l = x.0; own |= x.1 } (l.to_owned(), own) };
            if self.within(n).is_none() {
                let (l, own) = marked(l.trim());
                let name: String = l.chars().take_while(|c| word(*c)).collect();
                let rest = &l[name.len()..];
                let value = rest.trim_start_matches(['?', '!']).trim_start().strip_prefix(':').map_or(rest, |r| r.find('=').map_or("", |i| &r[i..]));
                if !name.is_empty() { if let Some(Some(v)) = into(value) { out.entry((class, name.clone())).or_default().push(Put { line: n, value: Some(self.statement(n, v)), own: own || name.starts_with('_') }) } }
            } else if self.functions.iter().any(|f| f.from == n && f.name == format!("{class}$$constructor")) {
                let whole = self.opened(n, l.trim());
                for p in whole.split_once('(').map_or(vec![], |x| entries(first(x.1, true))) {
                    let (q, own) = marked(p);
                    if q != p { let name: String = q.chars().take_while(|c| word(*c)).collect(); out.entry((class.clone(), name.clone())).or_default().push(Put { line: n, value: Some(name), own }) }
                }
            }
        }
        self.puts = out;
    }
    /// A class with those it extends and those that extend it, here in this
    /// file, and whether all it extends is here.
    fn kin(&self, class: &str) -> (Vec<&str>, bool) {
        let (mut out, mut whole) = (vec![], true);
        let mut at = Some(class);
        while let Some(c) = at.filter(|c| !out.contains(c)) { match self.classes.iter().find(|k| k.name == c) { Some(k) => { out.push(k.name.as_str()); at = k.parent.as_deref() } None => { whole = false; break } } }
        for _ in 0..5 { for c in &self.classes { if c.parent.as_deref().is_some_and(|p| out.contains(&p) && (p == class || !out[..out.len().min(1)].contains(&p) && self.below(&c.name, class))) && !out.contains(&c.name.as_str()) { out.push(&c.name) } } }
        (out, whole)
    }
    fn below(&self, name: &str, class: &str) -> bool { let mut at = name; for _ in 0..6 { if at == class { return true } match self.classes.iter().find(|c| c.name == at).and_then(|c| c.parent.as_deref()) { Some(p) => at = p, None => return false } } false }
    /// The field an object holds, as one name, if this file puts something into it.
    fn field(&self, class: &str, name: &str) -> Option<String> { self.kin(class).0.iter().any(|c| self.puts.contains_key(&((*c).to_owned(), name.to_owned()))).then(|| format!("{class}$field${name}")).or_else(|| self.far_fields.contains_key(&(class.to_owned(), name.to_owned())).then(|| format!("{class}$field${name}"))) }
    /// What a field holds. Any method may have run before, so it is only
    /// certain if all that is ever put into it is.
    fn holds(&self, n: usize, class: &str, name: &str, depth: usize) -> Value { self.kept(n, class, name, depth, true) }
    fn kept(&self, n: usize, class: &str, name: &str, depth: usize, far: bool) -> Value {
        let (kin, whole) = self.kin(class);
        let all: Vec<&Put> = kin.iter().filter_map(|c| self.puts.get(&((*c).to_owned(), name.to_owned()))).flatten().collect();
        // One look at it anywhere in the class may have limited it.
        let me = |l: &str| ["this.", "self.", "this.#"].iter().any(|k| l.match_indices(k).any(|(i, _)| l[i + k.len()..].strip_prefix(name).is_some_and(|r| !r.starts_with(word))));
        if self.classes.iter().filter(|c| kin.contains(&c.name.as_str())).any(|c| self.lines[c.from..c.to.min(self.lines.len())].iter().any(|l| LOOKS.iter().any(|k| l.contains(k)) && me(l))) { return Value::Unknown }
        let mut out = Value::Fixed;
        for p in &all {
            let Some(v) = &p.value else { return Value::Unknown };
            // Looked at after it was stored, in the method that stored it.
            let seen = self.within(p.line).is_some_and(|k| { let to = self.functions[k].to.min(self.lines.len() - 1); reads(&self.ext, v).iter().any(|w| self.looked_at(to, w)) });
            match self.value(p.line, v, depth + 1) {
                Value::Unknown => return Value::Unknown,
                Value::Outside(_) if seen => return Value::Unknown,
                Value::Outside(t) => { let step = format!("({})", p.line + 1); let own = if self.ext == "py" { "self" } else { "this" }; if !matches!(out, Value::Outside(_)) { out = Value::Outside(format!("{} → {own}.{name} {step}", t.strip_suffix(&step).unwrap_or(&t).trim_end())) } }
                Value::Fixed => {}
            }
        }
        match self.far_fields.get(&(class.to_owned(), name.to_owned())).filter(|_| far) { Some(Value::Outside(t)) if !matches!(out, Value::Outside(_)) => out = Value::Outside(t.clone()), Some(Value::Unknown) => return Value::Unknown, _ => {} }
        if !far && out == Value::Fixed { return out }
        if out == Value::Fixed && self.far_kin.contains_key(class) { return Value::Unknown }
        // Others could still put something else into it.
        let foreign = || self.lines.iter().any(|l| l.match_indices(&format!(".{name}")).any(|(i, _)| !["this", "self", "this.#"].iter().any(|k| l[..i].ends_with(k)) && into(&l[i + 1 + name.len()..]).is_some()));
        if out == Value::Fixed && !(whole && kin.len() == 1 && all.iter().any(|p| p.own) && !foreign() && all.iter().any(|p| p.line != n)) { return Value::Unknown }
        out
    }
    /// What this file alone puts into a field, for the files of its kin.
    pub(super) fn field_here(&self, class: &str, name: &str) -> Value { self.kept(usize::MAX, class, name, 0, false) }
    pub(super) fn fields_of(&self, class: &str) -> Vec<&str> { self.puts.keys().filter(|(c, _)| c == class).map(|(_, f)| f.as_str()).collect() }
    pub(super) fn extended(&self) -> Vec<(&str, Option<&str>)> { self.classes.iter().map(|c| (c.name.as_str(), c.parent.as_deref())).collect() }
    /// The beginning of an object: `new Store(…)`, in Python `Store(…)`.
    fn begins(&self, class: &str) -> Option<String> {
        let name = if self.ext == "py" { "__init__" } else { "constructor" };
        let mut at = class;
        for _ in 0..6 {
            if self.functions.iter().any(|f| f.name == format!("{at}$${name}")) || self.far_bodies.contains_key(&format!("{at}.{name}")) { return Some(format!("{}$${name}", at.replace('.', "$$"))) }
            at = self.classes.iter().find(|c| c.name == at)?.parent.as_deref()?;
        }
        None
    }
    /// Reads all lines again once more is known about other files.
    pub(super) fn ready(&mut self) {
        self.read_as.get_mut().clear();
        self.meant.get_mut().clear();
        self.seen = (0..self.lines.len()).map(|n| self.resolved(n, &self.lines[n])).collect();
        self.known.get_mut().clear();
        // Where each name is called, so that no line is searched for every function.
        self.spots.clear();
        for (n, l) in self.seen.iter().enumerate() { for (i, _) in l.match_indices('(') {
            let from = l[..i].char_indices().rev().take_while(|(_, c)| word(*c)).last().map_or(i, |x| x.0);
            if from < i { self.spots.entry(l[from..i].to_owned()).or_default().push((n, from)) }
        } }
        self.pass_on();
    }
    /// The functions around a line, the nearest first.
    fn enclosing(&self, n: usize) -> Vec<usize> {
        let mut all: Vec<usize> = self.functions.iter().enumerate().filter(|(_, f)| f.from <= n && n <= f.to && !(f.inline && f.from == n) && (n != f.to || f.from == f.to || n + 1 >= self.lines.len())).map(|(k, _)| k).collect();
        all.sort_by_key(|k| std::cmp::Reverse((self.functions[*k].from, *k)));
        all
    }
    /// The functions this text stands for where it is used as a value.
    fn meant_by(&self, n: usize, e: &str, depth: usize) -> BTreeSet<String> {
        let e = e.trim();
        let e = e.find(".bind(").map_or(e, |i| &e[..i]);
        let one = |s: &str| BTreeSet::from([s.to_owned()]);
        if e.is_empty() || depth > 3 { return BTreeSet::new() }
        if let Some((params, _)) = inline(&self.ext, &format!("({}", e.lines().next().unwrap_or(""))).first() {
            // The one of these lines that has this very beginning.
            let begin = e.split(if self.ext == "py" { ":" } else if e.contains("=>") { "=>" } else { ")" }).next().unwrap_or("").trim();
            return self.functions.iter().find(|f| f.inline && (n..=n + 20).contains(&f.from) && f.params == *params && self.seen[f.from].contains(begin)).map(|f| one(&f.name)).unwrap_or_default();
        }
        if let Some(x) = self.entry(e) { let all = self.among(n, &x, depth); if !all.is_empty() { return all } }
        if !e.chars().all(|c| word(c) || c == '.') { return BTreeSet::new() }
        if let Some((line, _, from)) = self.loops.iter().rfind(|(l, name, _)| *l <= n && name == e && self.within(*l).is_none_or(|k| self.functions[k].from <= n && n <= self.functions[k].to)) { let all = self.all_of(*line, from, depth + 1); if !all.is_empty() { return all } }
        // `list.forEach((f) => f(x))`, all in this line.
        if let Some(all) = self.functions.iter().position(|f| f.inline && f.from == n && f.to == n && f.params.iter().any(|p| p == e)).and_then(|k| self.held.get(&(k, e.to_owned()))) { return all.clone() }
        for k in self.enclosing(n) { if self.functions[k].params.iter().any(|p| p == e) { return self.held.get(&(k, e.to_owned())).cloned().unwrap_or_default() } }
        let mut hit = self.functions.iter().filter(|f| f.name == e);
        if let (Some(_), None) = (hit.next(), hit.next()) { return one(e) }
        if self.far_bodies.contains_key(&e.replace("$$", ".")) { return one(e) }
        let mut given = self.givens(e);
        match (given.next(), given.next()) { (Some(g), None) if !g.adds && g.line != n && (!g.value.contains('(') || self.entry(g.value.trim_end_matches(';')).is_some()) => self.meant_by(g.line, g.value.trim_end_matches(';'), depth + 1), _ => BTreeSet::new() }
    }
    /// What stands before `.map(`, also over the lines above.
    fn receiver(&self, n: usize, at: usize) -> String {
        let (mut text, mut n) = (self.seen[n][..at].trim_end_matches(['.', '?']).to_owned(), n);
        while text.trim().is_empty() || text.trim_start().starts_with('.') { if n == 0 { return String::new() } n -= 1; text = format!("{}{}", self.seen[n].trim_end(), text.trim_start()) }
        let (mut deep, mut from) = (0, 0);
        for (i, c) in text.char_indices().rev() {
            match c { ')' | ']' | '}' => deep += 1, '(' | '[' | '{' => { if deep == 0 { from = i + 1; break } deep -= 1 } c if deep == 0 && !word(c) && !['.', '?', '\'', '"', '`'].contains(&c) => { from = i + c.len_utf8(); break } _ => {} }
        }
        text[from..].to_owned()
    }
    /// Follows functions that are handed over as values: who calls them then,
    /// and with what. Also methods a class leaves to those that extend it.
    fn pass_on(&mut self) {
        let mut held: BTreeMap<(usize, String), BTreeSet<String>> = BTreeMap::new();
        for ((f, i), all) in &self.far_held { if let Some((k, p)) = self.functions.iter().position(|x| x.name == *f).and_then(|k| Some((k, self.functions[k].params.get(*i)?.clone()))) { held.insert((k, p), all.clone()); } }
        self.held = held;
        (self.passed, self.given_on, self.loose) = Default::default();
        if !matches!(self.ext.as_str(), "py" | "js" | "jsx" | "ts" | "tsx" | "mjs" | "cjs" | "vue" | "svelte") { return }
        let names: BTreeSet<&str> = self.functions.iter().filter(|f| !f.inline).map(|f| f.name.as_str()).collect();
        // Named without a call: somebody may call it with anything.
        let mut loose = BTreeSet::new();
        for (n, l) in self.seen.iter().enumerate() {
            let mut from = None;
            for (i, c) in l.char_indices().chain([(l.len(), ' ')]) {
                if word(c) { from = from.or(Some(i)); continue }
                if let Some(a) = from.take() { if names.contains(&l[a..i]) && c != '(' && !l[..a].ends_with('.') && !self.functions.iter().any(|f| f.from == n && f.name == l[a..i]) { loose.insert(l[a..i].to_owned()); } }
            }
        }
        let calls: Vec<(String, usize, usize, Vec<String>)> = self.spots.iter().flat_map(|(name, all)| all.iter().map(move |(n, i)| (name, *n, *i))).filter(|(name, n, _)| !["if", "for", "while", "switch", "catch", "function"].contains(&name.as_str()) && !self.functions.iter().any(|f| f.from == *n && !f.inline && f.name == **name)).map(|(name, n, i)| (name.clone(), n, i, entries(first(&self.statement(n, &self.seen[n][i + name.len() + 1..]), true)).into_iter().map(str::to_owned).collect())).collect();
        self.loose = loose;
        for _ in 0..3 {
            let mut held = self.held.clone();
            let mut passed: BTreeMap<String, Vec<(usize, Vec<String>)>> = BTreeMap::new();
            let mut on = BTreeSet::new();
            for (name, n, i, args) in &calls {
                let dot = self.seen[*n][..*i].ends_with('.');
                let own = if dot { None } else { self.functions.iter().position(|f| f.name == *name) };
                let far = if dot { let before: String = { let mut w: Vec<char> = self.seen[*n][..i - 1].chars().rev().take_while(|c| word(*c)).collect(); w.reverse(); w.into_iter().collect() }; format!("{before}.{name}") } else { name.replace("$$", ".") };
                for (j, a) in args.iter().enumerate() {
                    for f in self.meant_by(*n, a, 0) {
                        if let Some(k) = own { if let Some(p) = self.functions[k].params.get(j) { held.entry((k, p.clone())).or_default().insert(f); } }
                        else if self.far_bodies.contains_key(&far) { on.insert((far.clone(), j, f)); }
                        else if dot && j == 0 && ["map", "forEach", "filter", "flatMap", "some", "every", "find", "findIndex", "then"].contains(&name.as_str()) { passed.entry(f).or_default().push((*n, vec![self.receiver(*n, *i)])) }
                        else if self.ext == "py" && !dot && j == 0 && ["map", "filter"].contains(&name.as_str()) { passed.entry(f).or_default().push((*n, args[1..].to_vec())) }
                        else if let Some(skip) = match name.as_str() { "setTimeout" | "setInterval" => Some(2), "setImmediate" | "nextTick" | "partial" => Some(1), "call_later" if j == 1 => Some(2), _ => None }.filter(|s| j < *s) { passed.entry(f).or_default().push((*n, args.get(skip..).unwrap_or(&[]).to_vec())) }
                    }
                }
                // `list.forEach((f) => f(x))`: each of the list is called.
                if dot && ["map", "forEach", "filter", "flatMap", "some", "every", "find"].contains(&name.as_str()) { if let Some(a) = args.first() { for f in self.meant_by(*n, a, 0) { if let Some((k, p)) = self.functions.iter().position(|x| x.name == f).and_then(|k| Some((k, self.functions[k].params.first()?.clone()))) { let all = self.all_of(*n, &self.receiver(*n, *i), 0); if !all.is_empty() { held.entry((k, p)).or_default().extend(all) } } } } }
                if own.is_some() || self.far_bodies.contains_key(&far) { continue }
                if !dot { for f in self.meant_by(*n, name, 0) { passed.entry(f).or_default().push((*n, args.clone())) } continue }
                if ["call", "apply"].contains(&name.as_str()) {
                    let args = if name == "call" { args.get(1..).unwrap_or(&[]).to_vec() } else { args.get(1).and_then(|a| a.trim().strip_prefix('[')).map(|a| entries(first(a, true)).into_iter().map(str::to_owned).collect()).unwrap_or_default() };
                    for f in self.meant_by(*n, &self.receiver(*n, *i), 0) { passed.entry(f).or_default().push((*n, args.clone())) }
                    continue;
                }
                // `this.write(x)`, and only the classes that extend this one have it.
                if !["this.", "self."].iter().any(|k| self.seen[*n][..*i].ends_with(k)) { continue }
                let Some(c) = self.classes.iter().rfind(|c| c.from < *n && *n < c.to) else { continue };
                let (mut at, mut has) = (Some(c.name.as_str()), false);
                for _ in 0..6 { let Some(x) = at else { break }; has |= self.body(&format!("{x}$${name}")).is_some_and(|b| !b.contains("NotImplementedError") && !b.contains("ot implemented")); at = self.classes.iter().find(|c| c.name == x).and_then(|c| c.parent.as_deref()) }
                if has { continue }
                for d in self.classes.iter().filter(|d| d.name != c.name && self.below(&d.name, &c.name)) { let f = format!("{}$${name}", d.name); if names.contains(f.as_str()) { passed.entry(f).or_default().push((*n, args.clone())) } }
                for (file, class, own) in self.far_kin.get(&c.name).into_iter().flatten() { if own.contains(name) { passed.entry(format!("@{file}\n{class}$${name}")).or_default().push((*n, args.clone())) } }
            }
            // `routes[kind](x)` and `ROUTES.get(kind)(x)`.
            for (n, l) in self.seen.iter().enumerate() { for (i, _) in l.match_indices('(').filter(|(i, _)| l[..*i].trim_end_matches(['?', '.']).ends_with([']', ')'])) {
                let who = self.receiver(n, i);
                let Some(e) = self.entry(&who) else { continue };
                let all = self.among(n, &e, 0);
                if all.is_empty() { continue }
                let args: Vec<String> = entries(first(&self.statement(n, &l[i + 1..]), true)).into_iter().map(str::to_owned).collect();
                for f in all { passed.entry(f).or_default().push((n, args.clone())) }
            } }
            let done = held == self.held;
            (self.held, self.passed, self.given_on) = (held, passed, on);
            if done { break }
        }
    }
    /// Calls of functions of other files that were handed over, with their file.
    pub(super) fn sent(&self) -> impl Iterator<Item = (&str, &str, usize, &Vec<String>)> { self.passed.iter().filter_map(|(k, all)| Some((k.strip_prefix('@')?.split_once('\n')?, all))).flat_map(|((file, name), all)| all.iter().map(move |(n, args)| (file, name, *n, args))) }
    /// Functions handed to functions of other files: which, at which place, what.
    pub(super) fn hands_on(&self) -> impl Iterator<Item = &(String, usize, String)> { self.given_on.iter() }
    /// Works everything out again after `far_held` or `far_fields` changed.
    pub(super) fn again(&mut self) { self.known.get_mut().clear(); self.pass_on(); self.settle() }
    /// The class an object at this line was made from, if there is only one.
    fn instance(&self, n: usize, name: &str) -> Option<String> {
        if let Some(c) = self.functions.iter().filter(|f| f.from <= n && n <= f.to && f.params.iter().any(|p| p == name)).max_by_key(|f| f.from) { return c.typed.get(name).cloned() }
        let me = self.within(n);
        let own: Vec<&Given> = self.givens(name).filter(|g| self.within(g.line) == me).collect();
        let own = if own.is_empty() { self.givens(name).filter(|g| self.within(g.line).is_none_or(|k| self.functions[k].from <= n && n <= self.functions[k].to)).collect() } else { own };
        let first = made(&self.ext, &own.first()?.value)?;
        own.iter().all(|g| made(&self.ext, &g.value).as_ref() == Some(&first)).then_some(first)
    }
    /// The class of a name other files can take: itself, or what it was made from.
    pub(super) fn class_of(&self, name: &str) -> Option<String> {
        if let Some(c) = name.strip_prefix("new ") { return Some(c.into()) }
        if self.classes.iter().any(|c| c.name == name) { return Some(name.into()) }
        self.given.iter().any(|g| g.name == name && g.indent == 0).then(|| self.instance(self.lines.len(), name)).flatten()
    }
    /// Methods a class of this file defines, and what it extends.
    pub(super) fn methods(&self, class: &str) -> Option<(Vec<&str>, Option<&str>)> {
        let c = self.classes.iter().find(|c| c.name == class)?;
        let begin = format!("{class}$$");
        Some((self.functions.iter().filter_map(|f| f.name.strip_prefix(begin.as_str())).collect(), c.parent.as_deref()))
    }
    /// The one name of a method, looked for in what the class extends too.
    fn method(&self, class: &str, name: &str, depth: usize) -> Option<String> {
        let key = (class.to_owned(), name.to_owned());
        if let Some(v) = self.meant.borrow().get(&key) { return v.clone() }
        let v = self.find_method(class, name, depth);
        if depth == 0 { self.meant.borrow_mut().insert(key, v.clone()); }
        v
    }
    fn find_method(&self, class: &str, name: &str, depth: usize) -> Option<String> {
        let full = format!("{class}$${name}");
        // A class that replaces this method makes it uncertain which one runs.
        if self.far_kin.get(class).is_some_and(|k| k.iter().any(|(_, _, own)| own.iter().any(|m| m == name))) && name != "constructor" && name != "__init__" { return None }
        if self.classes.iter().any(|c| c.parent.as_deref() == Some(class) && self.functions.iter().any(|f| f.name == format!("{}$${name}", c.name))) { return None }
        if self.functions.iter().any(|f| f.name == full) || self.far_bodies.contains_key(&format!("{class}.{name}")) { return Some(full.replace('.', "$$")) }
        if depth > 5 { return None }
        self.method(self.classes.iter().find(|c| c.name == class)?.parent.as_deref()?, name, depth + 1)
    }
    /// The text with calls of methods written as one name, where it is certain
    /// which class is meant: `this.find(`, `store.find(`, `this.store.find(`.
    fn resolved(&self, n: usize, text: &str) -> String {
        if text.trim_start().trim_start_matches("export ").trim_start_matches("default ").trim_start_matches("abstract ").starts_with("class ") || !text.contains(['.', '(']) || self.classes.is_empty() && self.kept.is_empty() && !self.far_bodies.keys().any(|k| k.contains('.')) { return text.into() }
        let (mut out, mut at) = (String::new(), 0);
        while at < text.len() {
            let rest = &text[at..];
            let c = rest.chars().next().unwrap_or(' ');
            if !(c.is_alphabetic() || c == '_' || c == '$') || text[..at].ends_with(|c: char| word(c) || c == '.') { out.push(c); at += c.len_utf8(); continue }
            if let Some(up) = rest.strip_prefix("super().__init__(").and_then(|_| self.classes.iter().rfind(|c| c.from < n && n < c.to)?.parent.as_deref()).and_then(|p| self.begins(p)) { out.push_str(&up); at += "super().__init__".len(); continue }
            let made = rest.strip_prefix("new ").and_then(|r| { let name: String = r.chars().take_while(|c| word(*c)).collect(); r[name.len()..].starts_with("().").then_some(name) });
            let chain: String = match &made { Some(m) => { let skip = 4 + m.len() + 3; format!("{}{}", &rest[..skip], rest[skip..].chars().take_while(|c| word(*c)).collect::<String>()) } None => rest.chars().take_while(|c| word(*c) || *c == '.' || *c == '#').collect() };
            let after = rest[chain.len()..].trim_start();
            let parts: Vec<&str> = match &made { Some(m) => vec![m.as_str(), &chain[4 + m.len() + 3..]], None => chain.split('.').map(|p| p.trim_start_matches('#')).collect() };
            let (parts, tail) = if parts.len() > 2 && parts.last() == Some(&"bind") { (&parts[..parts.len() - 1], ".bind") } else { (&parts[..], "") };
            let mine = || self.classes.iter().rfind(|c| c.from < n && n < c.to);
            let found = if after.starts_with('=') && !after.starts_with("==") { None } else { match parts {
                ["this" | "self" | "cls", m] => mine().and_then(|c| self.method(&c.name, m, 0)),
                ["super", m] => mine().and_then(|c| self.method(c.parent.as_deref()?, m, 0)),
                ["this" | "self", f, m] => mine().and_then(|c| self.method(c.fields.get(*f)?, m, 0)),
                [x, m] => self.instance(n, x).or_else(|| Some((*x).to_owned())).and_then(|c| self.method(&c, m, 0)),
                ["super"] if after.starts_with('(') => mine().and_then(|c| self.begins(c.parent.as_deref()?)),
                [c] if after.starts_with('(') && c.starts_with(char::is_uppercase) && (self.ext == "py" || out.ends_with("new ")) => self.begins(c),
                // `new models.Store(…)`, a class of a whole file taken in.
                [.., c] if after.starts_with('(') && c.starts_with(char::is_uppercase) && (self.ext == "py" || out.ends_with("new ")) => self.begins(&parts.join(".")),
                _ => None,
            } };
            // `this.id`, `this.id.trim(`, `store.id`: what the field holds.
            let found = found.or_else(|| {
                if made.is_some() || parts.len() < 2 || parts.len() == 2 && after.starts_with('(') || into(after).is_some() && parts.len() == 2 { return None }
                let inside = ["this", "self"].contains(&parts[0]);
                let class = if inside { mine().map(|c| c.name.clone()) } else { self.instance(n, parts[0]) }?;
                let rest = || parts[2..].iter().map(|p| format!(".{p}")).collect::<String>();
                // `this.req = req`: the request itself.
                if inside && ["req", "request"].contains(&parts[1]) && parts.len() > 2 && self.puts.get(&(class.clone(), parts[1].to_owned())).is_some_and(|l| l.iter().all(|p| p.value.as_deref().map(|v| v.trim().trim_end_matches(';')) == Some(parts[1]))) { return Some(format!("{}{}", parts[1], rest())) }
                self.field(&class, parts[1]).map(|f| f + &rest())
            });
            // `routes.find(x)` calls what is kept there under this name.
            let found = if after.starts_with('(') && !self.kept.is_empty() && made.is_none() { let one = found.as_deref().unwrap_or(&chain); one.rsplit_once('.').and_then(|(of, key)| { let mut hit = self.kept.get(of)?.iter().filter(|k| k.key == key); let (Some(k), None) = (hit.next(), hit.next()) else { return None }; (!self.functions.iter().any(|f| f.from <= n && n <= f.to && f.params.iter().any(|p| p == of)) && (self.functions.iter().filter(|f| f.name == k.what).count() == 1 || self.far_bodies.contains_key(&k.what))).then(|| k.what.clone()) }).or(found) } else { found };
            match found { Some(f) => { out.push_str(&f); out.push_str(tail) } None => out.push_str(&chain) }
            at += chain.len();
        }
        out
    }
    /// What callers hand over; three rounds reach through helpers.
    fn settle(&mut self) {
        let f = self;
        for _ in 0..3 {
            let mut next = f.far_params.clone();
            for (k, g) in f.functions.iter().enumerate().filter(|(_, g)| !g.params.is_empty()) {
                for &(n, i) in f.spots.get(&g.name).into_iter().flatten().filter(|s| s.0 != g.from && !f.seen[s.0][..s.1].ends_with('.')) {
                    let inside = f.statement(n, &f.seen[n][i + g.name.len() + 1..]);
                    let args = entries(first(&inside, true));
                    for (p, a) in g.params.iter().zip(args) { let v = f.of(n, a); let k = (k, p.clone()); let old = next.remove(&k); next.insert(k, match old { Some(o) => o.join(v), None => v }); }
                }
                for (n, args) in f.passed.get(&g.name).into_iter().flatten() {
                    for (p, a) in g.params.iter().zip(args) { let v = f.of(*n, a); let k = (k, p.clone()); let old = next.remove(&k); next.insert(k, match old { Some(o) => o.join(v), None => v }); }
                }
            }
            for ((k, _), v) in &mut next { if (f.functions[*k].shared || f.functions[*k].inline || f.loose.contains(&f.functions[*k].name)) && *v == Value::Fixed { *v = Value::Unknown } }
            if next == f.params { break }
            f.params = next;
            f.known.get_mut().clear();
        }
    }
    /// What a function of another file gives back; says whether that is new.
    pub(super) fn learn(&mut self, name: String, v: Value) -> bool {
        if self.far.get(&name) == Some(&v) { return false }
        self.far.insert(name, v);
        self.known.get_mut().clear();
        true
    }
    /// Whether other files can mean exactly one function by this name.
    pub(super) fn open(&self, name: &str) -> bool { let mut hit = self.functions.iter().filter(|f| f.name == name && (name.contains("$$") || indent(&self.lines[f.from]) == 0)); hit.next().is_some() && hit.next().is_none() }
    pub(super) fn gives(&self, name: &str) -> Value { self.result(name, 0) }
    /// The parameters of a function and the lines it covers.
    pub(super) fn about(&self, name: &str) -> Option<(Vec<String>, usize, usize)> { self.functions.iter().find(|f| f.name == name).map(|f| (f.params.clone(), f.from, f.to.min(self.lines.len() - 1))) }
    /// What is handed to a function of another file, call by call.
    pub(super) fn handed(&self, name: &str) -> Vec<(usize, Vec<String>)> {
        let mut out = Vec::new();
        let one = name.replace('.', "$$");
        let (before, last) = name.rsplit_once('.').map_or(("", name), |(a, b)| (a, b));
        let all = [(before, last), ("", one.as_str())];
        for (before, last) in all.into_iter().take(if one == name { 1 } else { 2 }) { for &(n, i) in self.spots.get(last).into_iter().flatten() {
            let l = &self.seen[n];
            let front = if before.is_empty() { &l[..i] } else { match l[..i].strip_suffix('.').and_then(|x| x.strip_suffix(before)) { Some(x) => x, None => continue } };
            if front.ends_with(|c: char| word(c) || c == '.') { continue }
            out.push((n, entries(first(&self.statement(n, &l[i + last.len() + 1..]), true)).into_iter().map(str::to_owned).collect()));
        } }
        for k in [name, one.as_str()].into_iter().take(if one == name { 1 } else { 2 }) { out.extend(self.passed.get(k).into_iter().flatten().cloned()) }
        out.sort();
        out
    }
    /// Takes what other files hand over; says whether that changed anything.
    pub(super) fn receive(&mut self, all: Vec<(String, usize, Value)>) -> bool {
        let mut new: BTreeMap<(usize, String), Value> = BTreeMap::new();
        for (name, i, v) in all {
            let Some((k, p)) = self.functions.iter().position(|f| f.name == name).and_then(|k| Some((k, self.functions[k].params.get(i)?.clone()))) else { continue };
            // Safe values prove nothing here: callers may have been missed.
            if matches!(v, Value::Outside(_)) { new.entry((k, p)).or_insert(v); }
        }
        if new == self.far_params { return false }
        self.far_params = new;
        self.known.get_mut().clear();
        self.settle();
        true
    }
    /// The rest of a statement that goes on over the next lines.
    pub(super) fn statement(&self, n: usize, start: &str) -> String {
        let mut out = start.to_owned();
        for l in self.lines.iter().skip(n + 1).take(20) {
            let (mut deep, mut quote, mut skip) = (0i32, None, false);
            for c in out.chars() { if skip { skip = false; continue } if let Some(q) = quote { if c == '\\' { skip = true } else if c == q { quote = None } continue } match c { '"' | '`' | '\'' if self.ext != "rs" || c == '"' => quote = Some(c), '(' | '[' | '{' => deep += 1, ')' | ']' | '}' => deep -= 1, _ => {} } }
            let joined = out.trim_end().ends_with(['+', '=', '.', ',']) && deep >= 0 || l.trim_start().starts_with("+ ") || l.trim_start().starts_with('.');
            if quote.is_none() && deep <= 0 && !joined { break }
            // A block that opens here belongs to other lines.
            if quote.is_none() && out.trim_end().ends_with('{') && !out.trim_end().ends_with("({") { break }
            out.push('\n'); out.push_str(l.trim());
        }
        out
    }
    fn within(&self, n: usize) -> Option<usize> { self.around.get(n).copied().flatten() }
    fn givens<'a>(&'a self, name: &str) -> impl Iterator<Item = &'a Given> { self.named.get(name).into_iter().flatten().map(|i| &self.given[*i]) }
    fn find_within(&self, n: usize) -> Option<usize> { self.functions.iter().enumerate().filter(|(_, f)| f.from <= n && n <= f.to && !(f.inline && f.from == n) && (n != f.to || f.from == f.to || n + 1 == self.lines.len() && f.to == self.lines.len())).max_by_key(|(_, f)| f.from).map(|(k, _)| k) }
    /// The value of a calculation at this line.
    pub(super) fn of(&self, n: usize, e: &str) -> Value { self.value(n, e, 0) }
    fn value(&self, n: usize, e: &str, depth: usize) -> Value {
        let key = (n, e.to_owned());
        let old = self.read_as.borrow().get(&key).cloned();
        let all = old.unwrap_or_else(|| { let v = self.resolved(n, e); self.read_as.borrow_mut().insert(key, v.clone()); v });
        let t = all.trim().trim_start_matches("await ").trim_end_matches([';', '}']).trim();
        if depth > 8 { return Value::Unknown }
        if NUMBERS.iter().any(|k| t.strip_prefix(k).is_some_and(|r| first(r, true).len() + 1 == r.len())) || t.contains(".parse::<") { return Value::Fixed }
        let clean = |s: &str| { let s = s.to_lowercase(); ["escape", "sanitize", "quote(", "purify", "encodeuri"].iter().any(|k| s.contains(k)) };
        if clean(t) { return Value::Unknown }
        let low = t.to_lowercase();
        if let Some(k) = outside(&low) { let i = low.find(k).unwrap_or(0); let end = low[i..].find(|c: char| !(word(c) || ".[]'\"".contains(c))).map_or(low.len(), |x| x + i); return Value::Outside(format!("{} ({})", t.get(i..end).unwrap_or(k).trim_end_matches(['.', '[']), n + 1)) }
        let mut all = Value::Fixed;
        // `db.find(` of another file is read as one name.
        let mut near = t.to_owned();
        for k in self.far.keys().filter(|k| k.contains('.') && t.contains(k.as_str())) { near = near.replace(&format!("{k}("), &format!("{}(", k.replace('.', "$$"))) }
        for name in reads(&self.ext, &near) {
            all = all.join(match name.strip_suffix('(') {
                Some("format" | "join" | "concat" | "trim" | "replace") => Value::Fixed,
                Some(f) => match self.meant_by(n, f, 0) { all if !all.is_empty() && !all.contains(f) => all.iter().map(|f| self.result(f, depth)).reduce(Value::join).unwrap_or(Value::Unknown), _ => self.result(f, depth) },
                None => self.named(n, &name, depth),
            });
            if matches!(all, Value::Outside(_)) { return all }
        }
        all
    }
    /// What a function of this file gives back.
    fn result(&self, name: &str, depth: usize) -> Value { self.once(usize::MAX, name, depth, || self.gives_back(name, depth)) }
    fn named(&self, n: usize, name: &str, depth: usize) -> Value { self.once(n, name, depth, || self.name(n, name, depth)) }
    /// The same question is answered once; long files ask it very often.
    fn once(&self, n: usize, name: &str, depth: usize, find: impl Fn() -> Value) -> Value {
        let key = (n, name.to_owned(), depth);
        if let Some(v) = self.known.borrow().get(&key) { return v.clone() }
        let v = find();
        self.known.borrow_mut().insert(key, v.clone());
        v
    }
    fn gives_back(&self, name: &str, depth: usize) -> Value {
        let mut hit = self.functions.iter().filter(|f| f.name == name);
        let (Some(f), None) = (hit.next(), hit.next()) else { return self.far.get(&name.replace("$$", ".")).filter(|_| !self.functions.iter().any(|f| f.name == name)).cloned().unwrap_or(Value::Unknown) };
        let mut out = None::<Value>;
        for n in f.from..=f.to.min(self.lines.len() - 1) {
            let l = self.lines[n].trim();
            // Several in one line: which one gives what is not told apart.
            if f.inline && f.from == f.to && l.matches("=>").count() > 1 { return Value::Unknown }
            let given = if n == f.from && self.ext == "py" { l.split_once("lambda").filter(|_| f.inline).and_then(|x| x.1.split_once(':')).map(|x| first(x.1, false).trim()) } else if n == f.from { l.split_once("=>").map(|x| x.1.trim()).filter(|r| !r.starts_with('{') && !r.is_empty()) } else { l.strip_prefix("return ") };
            if let Some(e) = given { let v = self.value(n, &self.statement(n, e), depth + 1); out = Some(match out { Some(o) => o.join(v), None => v }) }
        }
        match out { Some(Value::Outside(t)) => Value::Outside(format!("{t} → {}()", name.replace("$$", "."))), Some(v) => v, None => Value::Unknown }
    }
    fn name(&self, n: usize, name: &str, depth: usize) -> Value {
        if let Some((c, f)) = name.split_once("$field$") { return if depth > 8 { Value::Unknown } else { self.holds(n, c, f, depth) } }
        let mut own: Vec<&Given> = self.givens(name).filter(|g| self.within(g.line) == self.within(n)).collect();
        if own.is_empty() {
            let param = |k: usize, limited: bool| match self.params.get(&(k, name.to_owned())) { Some(Value::Outside(t)) if !limited => Value::Outside(format!("{t} → {name} ({})", self.functions[k].from + 1)), Some(Value::Fixed) => Value::Fixed, _ => Value::Unknown };
            // `list.forEach((v) => run(v))`, all in this line.
            if let Some(k) = self.functions.iter().position(|f| f.inline && f.from == n && f.to == n && f.params.iter().any(|p| p == name)) { return param(k, LOOKS.iter().any(|k| self.lines[n].contains(k))) }
            for k in self.enclosing(n) {
                own = self.givens(name).filter(|g| self.within(g.line) == Some(k)).collect();
                if !own.is_empty() { break }
                if self.functions[k].params.iter().any(|p| p == name) { return param(k, self.looked_at(n, name)) }
            }
        }
        let own = if own.is_empty() { self.givens(name).filter(|g| self.within(g.line).is_none_or(|k| self.functions[k].from <= n && n <= self.functions[k].to)).collect() } else { own };
        // Another way to get this name, such as an import or a loop.
        if own.is_empty() || own.iter().any(|g| g.value.is_empty()) { return Value::Unknown }
        let mut reach: Vec<&Given> = Vec::new();
        for g in own.iter().filter(|g| g.line < n) { if !g.adds { reach.retain(|o| o.indent < g.indent); } reach.push(g) }
        let (mut out, mut all) = (Value::Fixed, true);
        for g in &own { if self.value(g.line, &g.value, depth + 1) != Value::Fixed { all = false } }
        if all { return Value::Fixed }
        for g in reach { out = out.join(self.value(g.line, &g.value, depth + 1)); }
        match out {
            Value::Outside(_) if self.looked_at(n, name) => Value::Unknown,
            Value::Outside(t) => { let line = own.iter().rfind(|g| g.line < n).map_or(0, |g| g.line + 1); let step = format!("({line})"); Value::Outside(if t.ends_with(&step) { t.replace(&format!(" {step}"), &format!(" → {name} {step}")) } else { format!("{t} → {name} {step}") }) }
            _ => Value::Unknown,
        }
    }
    /// Whether an earlier line of the same function may have limited the value.
    fn looked_at(&self, n: usize, name: &str) -> bool {
        // From where the name is known: a function around this one may have looked.
        let from = self.enclosing(n).into_iter().find(|k| self.functions[*k].params.iter().any(|p| p == name) || self.givens(name).any(|g| self.within(g.line) == Some(*k))).map_or(0, |k| self.functions[k].from + 1);
        self.lines[from.min(n)..n].iter().any(|l| LOOKS.iter().any(|k| l.contains(k)) && l.split(|c| !word(c)).any(|w| w == name))
    }
    /// A text written out here, or one a name was given once.
    pub(super) fn written(&self, n: usize, e: &str) -> Option<String> {
        let e = e.trim();
        if e.starts_with(['"', '\'', '`']) { return Some(e.into()) }
        let mut given = self.givens(e).filter(|g| g.line < n);
        match (given.next(), given.next()) { (Some(g), None) if !g.adds => Some(g.value.clone()), _ => None }
    }
    /// Lines of a function of this file.
    pub(super) fn body(&self, name: &str) -> Option<String> { let Some(f) = self.functions.iter().find(|f| f.name == name) else { return self.far_bodies.get(&name.replace("$$", ".")).cloned() }; Some(self.lines[f.from..=f.to.min(self.lines.len() - 1)].join("\n")) }
    /// Functions named in this line, of this file or of others.
    pub(super) fn calls(&self, n: usize) -> BTreeSet<&str> {
        let l = self.seen[n].as_str();
        let named = |k: &str| l.match_indices(k).any(|(i, _)| !l[..i].ends_with(|c: char| word(c) || c == '.') && !l[i + k.len()..].starts_with(word));
        self.functions.iter().map(|f| f.name.as_str()).filter(|k| named(k)).chain(self.far_bodies.keys().map(String::as_str).filter(|k| named(k) || k.contains('.') && named(&k.replace('.', "$$")))).collect()
    }
    pub(super) fn starts(&self, n: usize) -> bool { self.functions.iter().any(|f| f.from == n && !f.inline) }
}
/// Functions written out as an argument in this line: their parameters, and
/// whether a block with more lines begins there.
fn inline(ext: &str, l: &str) -> Vec<(Vec<String>, bool)> {
    let named = |t: &str| -> Option<Vec<String>> { entries(t).into_iter().map(|p| { let p = p.split([':', '=']).next().unwrap_or("").trim().trim_start_matches("...").trim_end_matches('?'); (!p.is_empty() && p.chars().all(word)).then(|| p.to_owned()).or_else(|| Some("_".into())) }).collect() };
    let mut out = Vec::new();
    if ext == "py" { for (i, _) in l.match_indices("lambda ") { if l[..i].trim_end().ends_with(['(', ',', '=']) { if let Some((p, _)) = l[i + 7..].split_once(':') { out.extend(named(p).map(|p| (p, false))) } } } return out }
    if !matches!(ext, "js" | "jsx" | "ts" | "tsx" | "mjs" | "cjs" | "vue" | "svelte") { return out }
    let block = |rest: &str| rest.trim_end().ends_with('{');
    for (i, _) in l.match_indices("=>") {
        let left = l[..i].trim_end();
        let from = if left.ends_with(')') { let mut deep = 0; let Some((from, _)) = left.char_indices().rev().find(|(_, c)| { match c { ')' => deep += 1, '(' => deep -= 1, _ => {} } deep == 0 }) else { continue }; from } else { left.char_indices().rev().take_while(|(_, c)| word(*c)).last().map_or(left.len(), |x| x.0) };
        let before = left[..from].trim_end().trim_end_matches("async").trim_end();
        let inside = left[from..].trim_start_matches('(').trim_end_matches(')');
        if from == left.len() || !(before.is_empty() || before.ends_with(['(', ','])) { continue }
        out.extend(named(inside).map(|p| (p, block(&l[i + 2..]) && l[i + 2..].trim_start().starts_with('{'))));
    }
    for (i, _) in l.match_indices("function") {
        let before = l[..i].trim_end().trim_end_matches("async").trim_end();
        let r = l[i + 8..].trim_start_matches(|c| word(c) || c == ' ' || c == '*');
        if before.ends_with(['(', ',']) { if let Some(r) = r.strip_prefix('(') { let p = first(r, true); out.extend(named(p).map(|x| (x, block(&r[p.len()..])))) } }
    }
    out
}
/// What an assignment after a name puts there: nothing if it is none, and an
/// empty one if it only adds or cannot be told.
fn into(after: &str) -> Option<Option<&str>> {
    let t = after.trim_start();
    if let Some(r) = t.strip_prefix('=') { return (!r.starts_with(['=', '>'])).then_some(Some(first(r, false)).filter(|v| !v.trim().is_empty())) }
    if let Some(r) = t.strip_prefix(':') { if let Some((k, v)) = r.split_once('=') { if !v.starts_with(['=', '>']) && k.trim().chars().all(|c| word(c) || "[].|, ".contains(c)) { return Some(Some(first(v, false))) } } return None }
    ["+=", "||=", "??=", "&&=", "|="].iter().any(|k| t.starts_with(k)).then_some(None)
}
/// Name of a class and what it extends if this line begins one.
fn class(ext: &str, l: &str) -> Option<(String, Option<String>)> {
    if !matches!(ext, "py" | "js" | "jsx" | "ts" | "tsx" | "mjs" | "cjs" | "vue" | "svelte") { return None }
    let mut r = l;
    while let Some(x) = ["export ", "default ", "abstract "].iter().find_map(|p| r.strip_prefix(p)) { r = x }
    let r = r.strip_prefix("class ")?;
    let name: String = r.chars().take_while(|c| word(*c)).collect();
    let rest = &r[name.len()..];
    let up = if ext == "py" { rest.strip_prefix('(') } else { rest.split_once("extends ").map(|x| x.1) };
    let parent: Option<String> = up.map(|u| u.trim().chars().take_while(|c| word(*c) || *c == '.').collect::<String>()).filter(|p| !p.is_empty() && p != "object");
    (!name.is_empty()).then_some((name, parent))
}
/// Name and parameters of a method of a JavaScript or TypeScript class.
fn method(ext: &str, l: &str) -> Option<(String, Vec<String>)> {
    if ext == "py" { return None }
    let mut r = l;
    while let Some(x) = ["public ", "private ", "protected ", "static ", "override ", "readonly ", "async ", "get ", "set ", "#", "*"].iter().find_map(|p| r.strip_prefix(p)) { r = x.trim_start() }
    let name: String = r.chars().take_while(|c| word(*c)).collect();
    if name.is_empty() || ["if", "for", "while", "switch", "catch", "return", "super", "function"].contains(&name.as_str()) { return None }
    let rest = r[name.len()..].trim_start();
    if rest.starts_with(['(', '<']) && !l.ends_with(';') { return head("js", &format!("function {name}{rest}")) }
    if rest.starts_with(['=', ':']) && l.contains("=>") { return head("js", &format!("const {name} {rest}")) }
    None
}
/// The class something is made from here: `new Store(…)`, in Python `Store(…)`.
fn made(ext: &str, e: &str) -> Option<String> {
    let e = e.trim().trim_end_matches(';');
    let r = if ext == "py" { e } else { e.strip_prefix("new ")? };
    let name: String = r.chars().take_while(|c| word(*c) || *c == '.').collect();
    let rest = r[name.len()..].trim_start();
    // Nothing may follow the call: `Store(x).name` is something else.
    (name.rsplit('.').next().is_some_and(|n| n.starts_with(|c: char| c.is_uppercase())) && (rest.is_empty() && ext != "py" || rest.strip_prefix('(').is_some_and(|x| first(x, true).len() + 1 == x.len()))).then_some(name)
}
fn kind_of(t: &str) -> Option<String> { let t = t.trim().trim_end_matches([';', ',', ')', '{', ' ']); (t.starts_with(|c: char| c.is_uppercase()) && t.chars().all(word)).then(|| t.to_owned()) }
/// Parameters whose class is written next to them.
fn typed(l: &str) -> BTreeMap<String, String> {
    let Some(i) = l.find('(') else { return BTreeMap::new() };
    entries(first(&l[i + 1..], true)).into_iter().filter_map(|p| { let (name, kind) = p.split('=').next()?.split_once(':')?; Some((name.split_whitespace().next_back()?.trim_end_matches('?').to_owned(), kind_of(kind)?)) }).collect()
}
/// Name and parameters if this line begins a function.
fn head(ext: &str, l: &str) -> Option<(String, Vec<String>)> {
    let mut r = l;
    while let Some(x) = ["export ", "default ", "async ", "static ", "pub(crate) ", "pub(super) ", "pub ", "private ", "public "].iter().find_map(|p| r.strip_prefix(p)) { r = x }
    let (name, rest) = match ext {
        "py" | "rs" | "go" => { let r = r.strip_prefix(match ext { "py" => "def ", "rs" => "fn ", _ => "func " })?; r.split_at(r.find(['(', '<'])?) }
        "php" => { let r = r.strip_prefix("function ")?; r.split_at(r.find('(')?) }
        "js" | "jsx" | "ts" | "tsx" | "mjs" | "cjs" | "vue" | "svelte" => {
            if let Some(r) = r.strip_prefix("function ") { r.split_at(r.find(['(', '<'])?) }
            else if let Some(r) = ["const ", "let ", "var "].iter().find_map(|p| r.strip_prefix(p)) {
                let (name, r) = r.split_once('=')?;
                let r = r.trim().trim_start_matches("async ").trim_start_matches("function").trim();
                if !r.contains("=>") && !l.contains("function") { return None }
                let name = name.split(':').next()?.trim();
                if !r.starts_with('(') { let p = r.split("=>").next()?.trim(); return (!p.is_empty() && p.chars().all(word)).then(|| (name.into(), vec![p.into()])) }
                (name, r)
            } else { return None }
        }
        _ => return None,
    };
    let name = name.trim();
    if name.is_empty() || !name.chars().all(word) { return None }
    let inside = first(&rest[rest.find('(')? + 1..], true);
    Some((name.into(), entries(inside).iter().map(|p| { let p = p.split([':', '=']).next().unwrap_or("").trim().trim_start_matches("...").trim_start_matches("mut "); p.split_whitespace().next_back().unwrap_or("").to_owned() }).filter(|p| p != "self" && p != "&self").collect()))
}
/// Names a line sets, the calculation, and whether it only adds to them. An
/// empty calculation means the value comes from somewhere not followed here.
fn assignment(ext: &str, l: &str) -> Option<(Vec<String>, String, bool)> {
    let mut r = l;
    while let Some(x) = ["export ", "const ", "let ", "var ", "static ", "mut ", "final ", "pub "].iter().find_map(|p| r.strip_prefix(p)) { r = x }
    if l.starts_with("for ") || l.starts_with("for(") || l.starts_with("import ") || l.starts_with("from ") || l.starts_with("with ") {
        // The place an import names is no name of this file.
        let l = if l.starts_with("import ") { l.find(['"', '\'']).map_or(l, |i| &l[..i]) } else { l };
        let names = l.split(|c| !word(c)).filter(|w| !w.is_empty() && !["for", "const", "let", "of", "in", "import", "from", "with", "as"].contains(w)).map(str::to_owned).collect();
        return Some((names, String::new(), false));
    }
    if ext == "py" && ["def ", "async def ", "class "].iter().any(|k| l.starts_with(k)) { return None }
    let at = r.char_indices().find(|(i, c)| *c == '=' && !r[..*i].ends_with(['=', '!', '<', '>']) && !r[i + 1..].starts_with(['=', '>']))?.0;
    let (left, value) = (r[..at].trim(), r[at + 1..].trim());
    // `run(a, b=1)` names what it hands over.
    if left.matches('(').count() > left.matches(')').count() { return None }
    let adds = left.ends_with(['+', '|', '.', '-', '*']);
    let left = left.trim_end_matches(['+', '|', '.', '-', '*', '?', '&', ':', '/', ' ']);
    if left.starts_with(['{', '[', '(']) || left.contains(',') && ext == "py" {
        let names: Vec<String> = left.trim_matches(['{', '}', '[', ']', '(', ')']).split(',').map(|p| p.split('=').next().unwrap_or("").rsplit(':').next().unwrap_or("").trim().trim_start_matches("...").to_owned()).filter(|p| !p.is_empty() && p.chars().all(word)).collect();
        return Some((names, value.into(), false));
    }
    let name = left.split(':').next()?.trim();
    (!name.is_empty() && name.chars().all(word) && !value.is_empty()).then(|| (vec![name.into()], value.into(), adds))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn at(ext: &str, text: &str, line: usize, e: &str) -> Value { Flow::read(ext, text).of(line - 1, e) }
    #[test]
    fn values_are_followed_through_lines_and_functions() {
        let out = |s: &str| Value::Outside(s.into());
        assert_eq!(at("js", "const id = req.query.id;\nconst q = `a ${id}`;\nrun(q);\n", 3, "q"), out("req.query.id → id (1) → q (2)"));
        assert_eq!(at("js", "const T = 'users';\nconst q = `a ${T}`;\nrun(q);\n", 3, "q"), Value::Fixed);
        assert_eq!(at("js", "function go(name) {\n  run(name);\n}\ngo(req.body.name);\ngo('x');\n", 2, "name"), out("req.body.name (4) → name (1)"));
        assert_eq!(at("js", "function go(name) {\n  run(name);\n}\ngo('y');\ngo('x');\n", 2, "name"), Value::Fixed);
        assert_eq!(at("js", "export function go(name) {\n  run(name);\n}\ngo('y');\n", 2, "name"), Value::Unknown, "others may call it");
        assert_eq!(at("js", "const read = () => req.query.x;\nconst a = read();\nrun(a);\n", 3, "a"), out("req.query.x (1) → read() → a (2)"));
        assert_eq!(at("py", "def who():\n    return request.args['n']\n\ndef go():\n    n = who()\n    run(f'hi {n}')\n", 6, "f'hi {n}'"), out("request.args['n'] (2) → who() → n (5)"));
        // Limited, turned into a number, replaced, or not certain.
        for (t, l, want) in [("let id = req.query.id;\nif (!OK.includes(id)) return;\nrun(id);\n", 3, Value::Unknown), ("const id = Number(req.query.id);\nrun(id);\n", 2, Value::Fixed), ("let id = req.query.id;\nid = 'x';\nrun(id);\n", 3, Value::Unknown), ("let id = 'x';\nif (a) {\n  id = req.query.id;\n}\nrun(id);\n", 5, out("req.query.id → id (3)")), ("for (const id of all) {\n  run(id);\n}\n", 2, Value::Unknown), ("import id from './x';\nrun(id);\n", 2, Value::Unknown), ("const id = escapeHtml(req.query.id);\nrun(id);\n", 2, Value::Unknown)] { assert_eq!(at("js", t, l, "id"), want, "{t}") }
    }
    #[test]
    fn comments_are_left_out_and_texts_stay() {
        assert_eq!(code("js", "a('//x'); // b\n/* c\n d */ e(`\n// f`)\nr = /['\"]/.test(x) // g"), ["a('//x');", "", " e(`", "// f`)", "r = /['\"]/.test(x)"]);
        assert_eq!(code("py", "a = '#' # b\n'''\n# in\n'''"), ["a = '#'", "'''", "# in", "'''"]);
        assert_eq!(code("rs", "fn a<'x>(b: &'x str) {} // c"), ["fn a<'x>(b: &'x str) {}"]);
        assert_eq!(reads("js", "`a ${b.c} ${d(e)}` + f['g'] + h.i"), ["b", "d(", "e", "f", "h"]);
        assert_eq!(first("a(b, c), d)", false), "a(b, c)");
    }
    #[test]
    fn methods_of_classes_are_followed_where_the_class_is_certain() {
        let out = |s: &str| Value::Outside(s.into());
        let store = "class Base {\n  clean(v) {\n    return v;\n  }\n}\nexport class Store extends Base {\n  constructor(private db: Pool, private log: Log) {}\n  async find(\n    id: string,\n    more = 1,\n  ): Promise<Row> {\n    return this.run(id);\n  }\n  private run(q) {\n    return this.db.query(q);\n  }\n  who() {\n    return this.clean(req.query.name);\n  }\n}\nclass Log {\n  write(line) {\n    exec(line);\n  }\n}\n";
        let t = format!("{store}const store = new Store();\nstore.find(req.body.id);\nconst w = store.who();\nother.find(req.body.x);\nfunction go(l: Log) {{\n  l.write(req.body.y);\n}}\n");
        assert_eq!(at("ts", &t, 12, "id"), out("req.body.id (27) → id (8)"));
        assert_eq!(at("ts", &t, 15, "q"), out("req.body.id (27) → id (8) → q (14)"));
        assert_eq!(at("ts", &t, 29, "w"), out("req.query.name (18) → Store.who() → w (28)"));
        assert_eq!(at("ts", &t, 23, "line"), out("req.body.y (31) → line (22)"));
        // Another object with a method of the same name proves nothing.
        assert_eq!(at("ts", &format!("{store}const s = pick();\ns.find(req.body.id);\n"), 15, "q"), Value::Unknown);
        assert_eq!(at("ts", &format!("{store}let s = new Store();\ns = pick();\ns.find(req.body.id);\n"), 15, "q"), Value::Unknown);
        assert_eq!(at("js", "class A {\n  go(v) {\n    run(v);\n  }\n  all() {\n    this.go(req.query.x);\n  }\n}\nclass B extends A {\n  go(v) {}\n}\n", 3, "v"), Value::Unknown, "the other class may answer");
        let py = "class Store:\n    def __init__(self, path):\n        self.path = path\n        self.log = Log()\n\n    def find(self, name):\n        run(name)\n        self.log.write(name)\n\n    @classmethod\n    def make(cls, v):\n        return v\n\nclass Log:\n    def write(self, line):\n        run(line)\n\ns = Store('x')\ns.find(request.args['n'])\nz = Store.make(input())\n";
        assert_eq!(at("py", py, 7, "name"), out("request.args['n'] (19) → name (6)"));
        assert_eq!(at("py", py, 16, "line"), out("request.args['n'] (19) → name (6) → line (15)"));
        assert_eq!(at("js", "class A {\n  static go(v) {\n    run(v);\n  }\n  #in(v) {\n    run(v);\n  }\n  b = async (v) => {\n    this.#in(v);\n  }\n}\nA.go(req.query.a);\nnew A().b(req.query.b);\n", 3, "v"), out("req.query.a (12) → v (2)"));
        assert_eq!(at("js", "class A {\n  #in(v) {\n    run(v);\n  }\n  b = async (v) => {\n    this.#in(v);\n  }\n}\nnew A().b(req.query.b);\n", 3, "v"), out("req.query.b (9) → v (5) → v (2)"));
    }
    #[test]
    fn values_stored_in_a_field_are_followed_into_other_methods() {
        let out = |s: &str| Value::Outside(s.into());
        let class = |body: &str, after: &str| format!("export class Search {{\n{body}}}\n{after}");
        let run = "  go() {\n    run(this.word);\n  }\n";
        let store = "  constructor(word) {\n    this.word = word;\n  }\n";
        assert_eq!(at("js", &class(&format!("{store}{run}"), "new Search(req.query.q).go();\n"), 6, "this.word"), out("req.query.q (9) → word (2) → this.word (3)"));
        assert_eq!(at("ts", &class(&format!("  word = '';\n  set() {{\n    this.word = req.query.q;\n  }}\n{run}"), ""), 7, "`a ${this.word}`"), out("req.query.q → this.word (4)"));
        assert_eq!(at("ts", &class(&format!("  constructor(private word: string) {{}}\n{run}"), "const s = new Search(req.query.q);\n"), 4, "this.word.trim()"), out("req.query.q (7) → word → this.word (2)"));
        // Another object of the class, a field set from outside, a second value nobody knows.
        assert_eq!(at("js", &class(run, "const s = new Search();\ns.word = req.query.q;\n"), 3, "this.word"), out("req.query.q → this.word (7)"));
        assert_eq!(at("js", &class(&format!("{store}  other() {{\n    this.word = load();\n  }}\n{run}"), "new Search(req.query.q);\n"), 9, "this.word"), Value::Unknown);
        for look in ["    if (!/^a+$/.test(this.word)) throw 1;\n", "    validate(word);\n"] { assert_eq!(at("js", &class(&format!("  constructor(word) {{\n    this.word = word;\n{look}  }}\n{run}"), "new Search(req.query.q);\n"), 7, "this.word"), Value::Unknown, "{look}") }
        // Only what nobody else can change is certain to stay what is written there.
        assert_eq!(at("ts", &class("  private table = 'users';\n  go() {\n    run(this.table);\n  }\n", ""), 4, "this.table"), Value::Fixed);
        assert_eq!(at("js", &class("  #table = 'users';\n  go() {\n    run(this.#table);\n  }\n", ""), 4, "this.#table"), Value::Fixed);
        for (body, line) in [("  table = 'users';\n  go() {\n    run(this.table);\n  }\n", 4), ("  private table = 'users';\n  add(x) {\n    this.table += x;\n  }\n  go() {\n    run(this.table);\n  }\n", 7), ("  private table = ['users'];\n  add(x) {\n    this.table.push(x);\n  }\n  go() {\n    run(this.table);\n  }\n", 7)] { assert_eq!(at("ts", &class(body, ""), line, "this.table"), Value::Unknown, "{body}") }
        // The request itself is kept; a class it extends stores the value.
        assert_eq!(at("js", &class("  constructor(req) {\n    this.req = req;\n  }\n  go() {\n    run(this.req.query.q);\n  }\n", ""), 6, "this.req.query.q"), out("req.query.q (6)"));
        let py = "class Base:\n    def __init__(self, word):\n        self.word = word\n\nclass Search(Base):\n    def __init__(self, word):\n        super().__init__(word)\n        self._table = 'users'\n\n    def go(self):\n        run(f\"{self.word}\")\n        run(self._table)\n\nSearch(request.args['q']).go()\n";
        assert_eq!(at("py", py, 11, "f\"{self.word}\""), out("request.args['q'] (14) → word (6) → word (2) → self.word (3)"));
        assert_eq!(at("py", py, 12, "self._table"), Value::Unknown, "a class it extends could change it");
        assert_eq!(at("py", "class A:\n    def __init__(self):\n        self._t = 'x'\n\n    def go(self):\n        run(self._t)\n", 6, "self._t"), Value::Fixed);
    }
    #[test]
    fn functions_handed_over_as_values_are_followed() {
        let out = |s: &str| Value::Outside(s.into());
        let run = "function go(v) {\n  run(v);\n}\n";
        for (rest, want) in [
            ("req.query.ids.forEach(go);\n", "req.query.ids (4) → v (1)"),
            ("function each(x, fn) {\n  fn(x);\n}\neach(req.query.id, go);\n", "req.query.id (7) → x (4) → v (1)"),
            ("function a(x, fn) {\n  b(x, fn);\n}\nfunction b(y, f) {\n  f(y);\n}\na(req.query.id, go);\n", "req.query.id (10) → x (4) → y (7) → v (1)"),
            ("const other = go;\nother(req.query.id);\n", "req.query.id (5) → v (1)"),
            ("setTimeout(go, 10, req.query.id);\n", "req.query.id (4) → v (1)"),
            ("go.call(null, req.query.id);\n", "req.query.id (4) → v (1)"),
            ("load(req.query.id)\n  .then(go);\n", "req.query.id (5) → v (1)"),
        ] { assert_eq!(at("js", &format!("{run}{rest}"), 2, "v"), out(want), "{rest}") }
        // Written out where it is handed over, in one line or several.
        assert_eq!(at("js", "req.body.names.forEach((n) => run(n));\n", 1, "n"), out("req.body.names (1) → n (1)"));
        assert_eq!(at("ts", "function each(x, fn) {\n  fn(x);\n}\neach(req.query.id, async (v: string) => {\n  const q = `a ${v}`;\n  run(q);\n});\n", 6, "q"), out("req.query.id (4) → x (1) → v (4) → q (5)"));
        assert_eq!(at("js", "each(1, function (v) {\n  run(v);\n});\nfunction each(x, fn) {\n  fn(req.query.a);\n}\n", 2, "v"), out("req.query.a (5) → v (1)"));
        assert_eq!(at("py", "def go(v):\n    run(v)\n\nlist(map(go, request.args['n']))\n", 2, "v"), out("request.args['n'] (4) → v (1)"));
        // What it gives back comes back through the one that called it.
        assert_eq!(at("js", "const read = () => req.query.a;\nfunction with2(fn) {\n  const x = fn();\n  run(x);\n}\nwith2(read);\n", 4, "x"), out("req.query.a (1) → read() → x (3)"));
        // A value of the function around it stays the same value, looked at or not.
        assert_eq!(at("js", "function a(id) {\n  all.forEach((x) => {\n    run(id);\n  });\n}\na(req.query.id);\n", 3, "id"), out("req.query.id (6) → id (1)"));
        for (t, l, e) in [("function a(id) {\n  if (!OK.has(id)) return;\n  all.forEach((x) => {\n    run(id);\n  });\n}\na(req.query.id);\n", 4, "id"), ("req.query.ids.filter((x) => OK.has(x)).forEach((x) => run(x));\n", 1, "x"), ("function go(v) {\n  run(v);\n}\ngo('a');\nlist.forEach(go);\n", 2, "v"), ("function go(v) {\n  run(v);\n}\ngo('a');\nmodule.exports = { go };\n", 2, "v"), ("function each(x, fn) {\n  pick().go(x);\n}\nfunction go(v) {\n  run(v);\n}\neach(req.query.a, go);\n", 5, "v"), ("each(req.query.id, (v) => {\n  run(v);\n});\n", 2, "v")] { assert_eq!(at("js", t, l, e), Value::Unknown, "{t}") }
        // Two handlers of one file do not mix their names.
        assert_eq!(at("js", "app.get('/a', (req, res) => {\n  const id = req.query.id;\n  res.send('x');\n});\napp.get('/b', (req, res) => {\n  const id = 'x';\n  run(id);\n});\n", 7, "id"), Value::Fixed);
        // What a class leaves to those that extend it.
        assert_eq!(at("js", "class Base {\n  start(q) {\n    this.go(q);\n  }\n}\nclass A extends Base {\n  go(v) {\n    run(v);\n  }\n}\nnew A().start(req.query.x);\n", 8, "v"), out("req.query.x (11) → q (2) → v (7)"));
        assert_eq!(inline("ts", "a.b((x: string, { y }) => x, async z => {"), [(vec!["x".to_owned(), "_".into()], false), (vec!["z".into()], true)]);
    }
    #[test]
    fn functions_kept_in_a_list_or_an_object_are_followed() {
        let out = |s: &str| Value::Outside(s.into());
        let run = "function go(v) {\n  run(v);\n}\n";
        for rest in [
            "const all = {go, stop: halt};\nall.go(req.query.id);\n",
            "const all = {\n  'x': go,\n};\nall['x'](req.query.id);\n",
            "const all = {x: go, y: halt};\nall[req.params.kind](req.query.id);\n",
            "const all = [halt, go];\nfor (const f of all) f(req.query.id);\n",
            "const all = [go];\nall.forEach((f) => f(req.query.id));\n",
            "const all = [];\nall.push(go);\nall[0](req.query.id);\n",
            "const all = {};\nall.x = go;\nconst f = all[kind];\nf(req.query.id);\n",
            "const all = new Map([['x', go]]);\nall.get(kind)(req.query.id);\n",
            "const all = {x: go};\nfor (const [k, f] of Object.entries(all)) {\n  f(req.query.id);\n}\n",
            "class A {\n  all = {x: go};\n  start(kind) {\n    this.all[kind](req.query.id);\n  }\n}\n",
            "class A {\n  constructor() {\n    this.all = {x: go};\n  }\n  start() {\n    this.all.x(req.query.id);\n  }\n}\n",
        ] { let t = format!("{run}{rest}"); let line = t.lines().position(|l| l.contains("req.query.id")).unwrap() + 1; assert_eq!(at("js", &t, 2, "v"), out(&format!("req.query.id ({line}) → v (1)")), "{rest}") }
        // Written out where they are kept, over one line or several.
        let t = "const all = {\n  save(v) {\n    run(v);\n  },\n  drop: (w) => {\n    run(w);\n  },\n  'a-b': async (x) => run(x),\n  read: () => req.query.name,\n};\nall.save(req.query.a);\nall.drop(req.query.b);\nall['a-b'](req.query.c);\nconst n = all.read();\nrun(n);\n";
        assert_eq!([at("js", t, 3, "v"), at("js", t, 6, "w"), at("js", t, 8, "x"), at("js", t, 15, "n")], [out("req.query.a (11) → v (2)"), out("req.query.b (12) → w (5)"), out("req.query.c (13) → x (8)"), out("req.query.name (9) → all.read() → n (14)")]);
        for (rest, line) in [("ALL = {'x': go, 'y': lambda w: run(w)}\nALL['x'](request.args['n'])\n", 5), ("ALL = {\n    'x': go,\n}\nALL.get(kind)(request.args['n'])\n", 7), ("ALL = [go]\nfor f in ALL:\n    f(request.args['n'])\n", 6), ("ALL = dict()\nALL2 = {}\nALL2['x'] = go\nfor k, f in ALL2.items():\n    f(request.args['n'])\n", 8)] { assert_eq!(at("py", &format!("def go(v):\n    run(v)\n\n{rest}"), 2, "v"), out(&format!("request.args['n'] ({line}) → v (1)")), "{rest}") }
        assert_eq!(at("py", "ALL = {'y': lambda w: run(w)}\nALL['y'](request.args['n'])\n", 1, "w"), out("request.args['n'] (2) → w (1)"));
        // Another entry, another thing of the same name, one looked at, and one only kept: nothing is claimed.
        for rest in ["const all = {go, x: halt};\nall.x(req.query.id);\n", "const all = {x: go};\nfunction b(all) {\n  all.x(req.query.id);\n}\n", "const all = {go};\nall.go('a');\n", "const all = {x: go};\nfunction c() {\n  const all = {x: halt};\n  all.x(req.query.id);\n}\n"] { assert_eq!(at("js", &format!("{run}{rest}"), 2, "v"), Value::Unknown, "{rest}") }
        assert_eq!(at("js", "const all = {x(v) {\n  if (!OK.has(v)) return;\n  run(v);\n}};\nall.x(req.query.id);\n", 3, "v"), Value::Unknown);
    }
    #[test]
    fn a_default_or_a_named_argument_is_no_value_of_the_name() {
        for t in ["def go(a, cmd, env=None):\n    run(cmd)\n", "def go(cmd):\n    prepare(cmd, cmd=1)\n    run(cmd)\n", "def go(cmd):\n    prepare(\n        cmd=1,\n    )\n    run(cmd)\n", "def go(\n    a,\n    cmd=1,\n):\n    run(cmd)\n"] { let n = t.lines().count(); assert_eq!(at("py", t, n, "cmd"), Value::Unknown, "{t}") }
        assert_eq!(at("ts", "export function go(\n  a,\n  cmd = 1,\n) {\n  run(cmd);\n}\n", 5, "cmd"), Value::Unknown);
        assert_eq!(at("py", "a, cmd = 1, 'x'\nrun(cmd)\n", 2, "cmd"), Value::Fixed);
    }
}
