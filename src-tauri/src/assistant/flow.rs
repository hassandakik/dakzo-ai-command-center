//! Follows values across the lines and functions of one file, and with
//! `links.rs` between files: where a value
//! comes from decides whether a dangerous use of it is proven, harmless or
//! only suspected. Text alone is read and nothing runs. When the way of a
//! value is not certain, the answer is "unknown", never a guess.
use std::collections::{BTreeMap, BTreeSet};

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
fn entries(e: &str) -> Vec<&str> { let (mut out, mut rest) = (Vec::new(), e); loop { let one = first(rest, false); if !one.trim().is_empty() { out.push(one.trim()) } match rest[one.len()..].strip_prefix(',') { Some(r) => rest = r, None => return out } } }

struct Function { name: String, params: Vec<String>, from: usize, to: usize, shared: bool }
struct Given { name: String, line: usize, indent: usize, value: String, adds: bool }
pub(super) struct Flow { ext: String, pub lines: Vec<String>, functions: Vec<Function>, given: Vec<Given>, params: BTreeMap<(usize, String), Value>, pub far: BTreeMap<String, Value>, pub far_bodies: BTreeMap<String, String>, far_params: BTreeMap<(usize, String), Value> }
fn indent(l: &str) -> usize { l.len() - l.trim_start().len() }

impl Flow {
    pub(super) fn read(ext: &str, text: &str) -> Self {
        let lines = code(ext, text);
        let mut f = Self { ext: ext.into(), functions: vec![], given: vec![], params: BTreeMap::new(), far: BTreeMap::new(), far_bodies: BTreeMap::new(), far_params: BTreeMap::new(), lines };
        for n in 0..f.lines.len() {
            let l = f.lines[n].trim().to_owned();
            if let Some((name, params)) = head(ext, &l) {
                let at = indent(&f.lines[n]);
                let to = (n + 1..f.lines.len()).find(|m| { let x = &f.lines[*m]; !x.trim().is_empty() && indent(x) <= at && !(ext != "py" && indent(x) == at && x.trim_start().starts_with([')', '{'])) }).unwrap_or(f.lines.len());
                let one_line = ext != "py" && l.contains("=>") && !l.ends_with(['{', '(']) || l.ends_with('}');
                f.functions.push(Function { shared: l.starts_with("export ") || l.starts_with("pub ") || ext == "py" && at == 0, name, params, from: n, to: if one_line { n } else { to } });
            }
            if let Some((names, value, adds)) = assignment(ext, &l) {
                let whole = if value.is_empty() { value } else { f.statement(n, &value) };
                for name in names { f.given.push(Given { name, line: n, indent: indent(&f.lines[n]), value: whole.clone(), adds }) }
            }
        }
        f.settle();
        f
    }
    /// What callers hand over; three rounds reach through helpers.
    fn settle(&mut self) {
        let f = self;
        for _ in 0..3 {
            let mut next = f.far_params.clone();
            for n in 0..f.lines.len() {
                for (k, g) in f.functions.iter().enumerate() {
                    if n == g.from || g.params.is_empty() { continue }
                    let l = &f.lines[n];
                    for (i, _) in l.match_indices(&format!("{}(", g.name)) {
                        if l[..i].ends_with(|c: char| word(c)) { continue }
                        let inside = f.statement(n, &l[i + g.name.len() + 1..]);
                        let args = entries(first(&inside, true));
                        for (p, a) in g.params.iter().zip(args) { let v = f.of(n, a); let k = (k, p.clone()); let old = next.remove(&k); next.insert(k, match old { Some(o) => o.join(v), None => v }); }
                    }
                }
            }
            for ((k, _), v) in &mut next { if f.functions[*k].shared && *v == Value::Fixed { *v = Value::Unknown } }
            if next == f.params { break }
            f.params = next;
        }
    }
    /// Whether other files can mean exactly one function by this name.
    pub(super) fn open(&self, name: &str) -> bool { let mut hit = self.functions.iter().filter(|f| f.name == name && indent(&self.lines[f.from]) == 0); hit.next().is_some() && hit.next().is_none() }
    pub(super) fn gives(&self, name: &str) -> Value { self.result(name, 0) }
    /// The parameters of a function and the lines it covers.
    pub(super) fn about(&self, name: &str) -> Option<(Vec<String>, usize, usize)> { self.functions.iter().find(|f| f.name == name).map(|f| (f.params.clone(), f.from, f.to.min(self.lines.len() - 1))) }
    /// What is handed to a function of another file, call by call.
    pub(super) fn handed(&self, name: &str) -> Vec<(usize, Vec<String>)> {
        let mut out = Vec::new();
        for (n, l) in self.lines.iter().enumerate() { for (i, _) in l.match_indices(&format!("{name}(")) {
            if l[..i].ends_with(|c: char| word(c) || c == '.') { continue }
            out.push((n, entries(first(&self.statement(n, &l[i + name.len() + 1..]), true)).into_iter().map(str::to_owned).collect()));
        } }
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
    fn within(&self, n: usize) -> Option<usize> { self.functions.iter().enumerate().filter(|(_, f)| f.from <= n && n <= f.to && (n != f.to || f.from == f.to || n + 1 == self.lines.len() && f.to == self.lines.len())).max_by_key(|(_, f)| f.from).map(|(k, _)| k) }
    /// The value of a calculation at this line.
    pub(super) fn of(&self, n: usize, e: &str) -> Value { self.value(n, e, 0) }
    fn value(&self, n: usize, e: &str, depth: usize) -> Value {
        let t = e.trim().trim_start_matches("await ").trim_end_matches([';', '}']).trim();
        if depth > 8 { return Value::Unknown }
        if NUMBERS.iter().any(|k| t.strip_prefix(k).is_some_and(|r| first(r, true).len() + 1 == r.len())) || t.contains(".parse::<") { return Value::Fixed }
        let clean = |s: &str| { let s = s.to_lowercase(); ["escape", "sanitize", "quote(", "purify", "encodeuri"].iter().any(|k| s.contains(k)) };
        if clean(t) { return Value::Unknown }
        let low = t.to_lowercase();
        if let Some(k) = outside(&low) { let i = low.find(k).unwrap_or(0); let end = low[i..].find(|c: char| !(word(c) || ".[]'\"".contains(c))).map_or(low.len(), |x| x + i); return Value::Outside(format!("{} ({})", t.get(i..end).unwrap_or(k).trim_end_matches(['.', '[']), n + 1)) }
        let mut all = Value::Fixed;
        // `db.find(` of another file is read as one name.
        let mut near = t.to_owned();
        for k in self.far.keys().filter(|k| k.contains('.')) { near = near.replace(&format!("{k}("), &format!("{}(", k.replace('.', "$$"))) }
        for name in reads(&self.ext, &near) {
            all = all.join(match name.strip_suffix('(') {
                Some("format" | "join" | "concat" | "trim" | "replace") => Value::Fixed,
                Some(f) => self.result(f, depth),
                None => self.named(n, &name, depth),
            });
            if matches!(all, Value::Outside(_)) { return all }
        }
        all
    }
    /// What a function of this file gives back.
    fn result(&self, name: &str, depth: usize) -> Value {
        let mut hit = self.functions.iter().filter(|f| f.name == name);
        let (Some(f), None) = (hit.next(), hit.next()) else { return self.far.get(&name.replace("$$", ".")).filter(|_| !self.functions.iter().any(|f| f.name == name)).cloned().unwrap_or(Value::Unknown) };
        let mut out = None::<Value>;
        for n in f.from..=f.to.min(self.lines.len() - 1) {
            let l = self.lines[n].trim();
            let given = if n == f.from { l.split_once("=>").map(|x| x.1.trim()).filter(|r| !r.starts_with('{') && !r.is_empty()) } else { l.strip_prefix("return ") };
            if let Some(e) = given { let v = self.value(n, &self.statement(n, e), depth + 1); out = Some(match out { Some(o) => o.join(v), None => v }) }
        }
        match out { Some(Value::Outside(t)) => Value::Outside(format!("{t} → {name}()")), Some(v) => v, None => Value::Unknown }
    }
    fn named(&self, n: usize, name: &str, depth: usize) -> Value {
        let me = self.within(n);
        let own: Vec<&Given> = self.given.iter().filter(|g| g.name == name && self.within(g.line) == me).collect();
        if own.is_empty() {
            if let Some(k) = me {
                if self.functions[k].params.iter().any(|p| p == name) {
                    return match self.params.get(&(k, name.to_owned())) { Some(Value::Outside(t)) if !self.looked_at(n, name) => Value::Outside(format!("{t} → {name} ({})", self.functions[k].from + 1)), Some(Value::Fixed) => Value::Fixed, _ => Value::Unknown };
                }
            }
        }
        let own = if own.is_empty() { self.given.iter().filter(|g| g.name == name && self.within(g.line).is_none_or(|k| self.functions[k].from <= n && n <= self.functions[k].to)).collect() } else { own };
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
        let from = self.within(n).map_or(0, |k| self.functions[k].from + 1);
        self.lines[from.min(n)..n].iter().any(|l| LOOKS.iter().any(|k| l.contains(k)) && l.split(|c| !word(c)).any(|w| w == name))
    }
    /// A text written out here, or one a name was given once.
    pub(super) fn written(&self, n: usize, e: &str) -> Option<String> {
        let e = e.trim();
        if e.starts_with(['"', '\'', '`']) { return Some(e.into()) }
        let mut given = self.given.iter().filter(|g| g.name == e && g.line < n);
        match (given.next(), given.next()) { (Some(g), None) if !g.adds => Some(g.value.clone()), _ => None }
    }
    /// Lines of a function of this file.
    pub(super) fn body(&self, name: &str) -> Option<String> { let Some(f) = self.functions.iter().find(|f| f.name == name) else { return self.far_bodies.get(name).cloned() }; Some(self.lines[f.from..=f.to.min(self.lines.len() - 1)].join("\n")) }
    pub(super) fn calls(&self, l: &str) -> BTreeSet<&str> { self.functions.iter().filter(|f| l.match_indices(&f.name).any(|(i, _)| !l[..i].ends_with(|c: char| word(c) || c == '.') && !l[i + f.name.len()..].starts_with(word))).map(|f| f.name.as_str()).chain(self.far_bodies.keys().map(String::as_str).filter(|k| l.match_indices(*k).any(|(i, _)| !l[..i].ends_with(|c: char| word(c) || c == '.') && !l[i + k.len()..].starts_with(word)))).collect() }
    pub(super) fn starts(&self, n: usize) -> bool { self.functions.iter().any(|f| f.from == n) }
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
        let names = l.split(|c| !word(c)).filter(|w| !w.is_empty() && !["for", "const", "let", "of", "in", "import", "from", "with", "as"].contains(w)).map(str::to_owned).collect();
        return Some((names, String::new(), false));
    }
    let at = r.char_indices().find(|(i, c)| *c == '=' && !r[..*i].ends_with(['=', '!', '<', '>']) && !r[i + 1..].starts_with(['=', '>']))?.0;
    let (left, value) = (r[..at].trim(), r[at + 1..].trim());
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
}
