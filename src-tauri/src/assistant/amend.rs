//! Changes a Word or Excel file somebody already has. Only the words or cells
//! that change are written; every other part is copied as it is, so fonts,
//! pictures, tables, headers and page layout stay. The owner's own file is
//! never touched: the result is a new file.
use super::{documents, office::{column, esc, formula, number}, store::R};
use serde_json::Value;
use std::io::{Cursor, Read, Write};

const PART: u64 = 32 << 20;
/// What went wrong, for the model, or the new file with a list of changes.
pub(super) type Outcome = Result<(Vec<u8>, Vec<String>), String>;

/// One tag of an XML text: where it is, its name, and how it opens or closes.
#[derive(Clone, Copy)]
struct Tag<'a> { from: usize, to: usize, name: &'a str, attrs: &'a str, close: bool, empty: bool }
impl<'a> Tag<'a> {
    fn local(&self) -> &'a str { self.name.rsplit(':').next().unwrap_or(self.name) }
    fn get(&self, key: &str) -> Option<String> {
        let mut rest = self.attrs;
        while let Some(eq) = rest.find('=') {
            let k = rest[..eq].trim();
            let after = rest[eq + 1..].trim_start();
            let q = after.chars().next().filter(|c| *c == '"' || *c == '\'')?;
            let end = after[1..].find(q)? + 1;
            if k == key { return Some(plain(&after[1..end])) }
            rest = &after[end + 1..];
        }
        None
    }
}
struct Tags<'a> { text: &'a str, at: usize }
fn tags(text: &str) -> Tags<'_> { Tags { text, at: 0 } }
impl<'a> Iterator for Tags<'a> {
    type Item = Tag<'a>;
    fn next(&mut self) -> Option<Tag<'a>> {
        loop {
            let from = self.at + self.text[self.at..].find('<')?;
            let rest = &self.text[from..];
            let skip = [("<!--", "-->"), ("<![CDATA[", "]]>"), ("<?", "?>"), ("<!", ">")].into_iter().find(|s| rest.starts_with(s.0));
            if let Some((_, end)) = skip { self.at = from + rest.find(end)? + end.len(); continue }
            // A quoted attribute may hold a ">".
            let (mut quote, mut end) = (None, None);
            for (i, c) in rest.char_indices() { match (quote, c) { (None, '>') => { end = Some(i); break } (None, '"' | '\'') => quote = Some(c), (Some(q), c) if q == c => quote = None, _ => {} } }
            let to = from + end? + 1;
            self.at = to;
            let inner = &self.text[from + 1..to - 1];
            let close = inner.starts_with('/');
            let empty = inner.ends_with('/');
            let inner = inner.trim_start_matches('/').trim_end_matches('/');
            let cut = inner.find(char::is_whitespace).unwrap_or(inner.len());
            return Some(Tag { from, to, name: &inner[..cut], attrs: &inner[cut..], close, empty });
        }
    }
}
fn plain(t: &str) -> String {
    let (mut out, mut rest) = (String::new(), t);
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        match rest[i..].find(';').filter(|e| *e < 12) { Some(e) => { out.push_str(&documents::entity(&rest[i + 1..i + e])); rest = &rest[i + e + 1..] } None => { out.push('&'); rest = &rest[i + 1..] } }
    }
    out + rest
}

// ---- Word ----

struct Piece { from: usize, to: usize, text: String, fixed: bool }
#[derive(Default)]
struct Para { from: usize, to: usize, pieces: Vec<Piece>, copy: bool, cell: bool }
impl Para { fn text(&self) -> String { self.pieces.iter().map(|p| p.text.as_str()).collect() } }
/// Paragraphs with their words. `copy`: a second drawing of the same text box
/// for old programs; it changes along with the first.
fn paragraphs(x: &str) -> Vec<Para> {
    let w = x.find("<").and_then(|_| tags(x).next()).map_or("", |t| t.name.strip_suffix(t.local()).unwrap_or("")).to_owned();
    let is = |t: &Tag, n: &str| t.name.strip_prefix(w.as_str()) == Some(n);
    let (mut out, mut open, mut run, mut old, mut start): (Vec<Para>, Vec<Para>, usize, usize, Option<usize>) = (vec![], vec![], 0, 0, None);
    for t in tags(x) {
        if t.local() == "Fallback" && !t.empty { if t.close { old = old.saturating_sub(1) } else { old += 1 } }
        if is(&t, "p") {
            if t.close { if let Some(mut p) = open.pop() { p.to = t.to; p.cell = x[t.to..].trim_start().starts_with(&format!("</{w}tc>")); out.push(p) } }
            else if !t.empty { open.push(Para { from: t.from, copy: old > 0, ..Para::default() }) }
        } else if is(&t, "r") { if t.close { run = run.saturating_sub(1) } else if !t.empty { run += 1 } }
        else if is(&t, "t") && !t.empty {
            if t.close { if let (Some(from), Some(p)) = (start.take(), open.last_mut()) { p.pieces.push(Piece { from, to: t.from, text: plain(&x[from..t.from]), fixed: false }) } } else { start = Some(t.to) }
        } else if run > 0 && !t.close && ["tab", "br", "cr", "noBreakHyphen", "sym", "drawing", "pict", "object", "fldChar"].iter().any(|n| is(&t, n)) {
            let text = if is(&t, "tab") { "\t" } else if is(&t, "br") || is(&t, "cr") { "\n" } else if is(&t, "noBreakHyphen") { "-" } else { "" };
            if let Some(p) = open.last_mut() { p.pieces.push(Piece { from: t.from, to: t.to, text: text.into(), fixed: true }) }
        }
    }
    out.sort_by_key(|p| p.from);
    out
}
fn fold(c: char) -> char { match c { '\u{a0}' | '\u{202f}' => ' ', '‘' | '’' => '\'', '“' | '”' => '"', '–' | '‑' => '-', c => c } }
/// Where the words are, counted in letters. Typographic quotes and spaces that
/// do not break count as the plain ones a model writes.
fn places(text: &str, find: &str) -> Vec<usize> {
    let (t, f): (Vec<char>, Vec<char>) = (text.chars().map(fold).collect(), find.chars().map(fold).collect());
    let (mut out, mut n) = (Vec::new(), 0);
    while !f.is_empty() && n + f.len() <= t.len() { if t[n..n + f.len()] == f[..] { out.push(n); n += f.len() } else { n += 1 } }
    out
}
fn words(t: &str) -> String { esc(t).replace('\n', "\u{1}") }
/// Writes one replacement into the pieces of a paragraph.
fn put(x: &str, p: &Para, at: usize, find: &str, new: &str) -> Result<String, String> {
    let w = tags(x).next().map_or("", |t| t.name.strip_suffix(t.local()).unwrap_or(""));
    let old: Vec<char> = p.text().chars().skip(at).take(find.chars().count()).collect();
    let to: Vec<char> = new.chars().collect();
    // What stays the same keeps its own look, letter by letter.
    let same = |a: char, b: char| fold(a) == fold(b);
    let head = old.iter().zip(&to).take_while(|(a, b)| same(**a, **b)).count();
    let tail = old[head..].iter().rev().zip(to[head..].iter().rev()).take_while(|(a, b)| same(**a, **b)).count();
    let (from, end) = (at + head, at + old.len() - tail);
    let new: String = to[head..to.len() - tail].iter().collect();
    let (mut out, mut last, mut n, mut done) = (String::new(), 0, 0, new.is_empty());
    let count = p.pieces.len();
    for (i, piece) in p.pieces.iter().enumerate() {
        let len = piece.text.chars().count();
        let (a, b) = (n, n + len);
        n = b;
        let (s, e) = (from.max(a), end.min(b));
        let touched = s < e || !done && from == end && a <= from && from <= b && (!piece.fixed || i + 1 == count) || !done && from < end && s < e;
        if !touched { continue }
        if piece.fixed { return Err("The words go across a tab, a line break or a picture. Choose words on one side of it.".into()) }
        let c: Vec<char> = piece.text.chars().collect();
        let (s, e) = (s.clamp(a, b) - a, e.clamp(a, b) - a);
        let middle = if done { String::new() } else { done = true; new.clone() };
        let text = c[..s].iter().collect::<String>() + &middle + &c[e.max(s)..].iter().collect::<String>();
        // The start tag is written anew, so that spaces at the ends count.
        let open = x[..piece.from].rfind('<').ok_or("The document cannot be read.")?;
        out.push_str(&x[last..open]);
        out.push_str(&format!("<{w}t xml:space=\"preserve\">{}", words(&text).replace('\u{1}', &format!("</{w}t><{w}br/><{w}t xml:space=\"preserve\">"))));
        last = piece.to;
    }
    if !done { return Err("This paragraph has no words to write next to.".into()) }
    Ok(out + &x[last..])
}
/// The first element of this name inside, as it is written.
fn first<'a>(x: &'a str, name: &str) -> &'a str {
    let Some(open) = tags(x).find(|t| t.name == name && !t.close) else { return "" };
    if open.empty { return &x[open.from..open.to] }
    let mut deep = 0;
    for t in tags(&x[open.from..]) { if t.name == name && !t.empty { if t.close { deep -= 1; if deep == 0 { return &x[open.from..open.from + t.to] } } else { deep += 1 } } }
    ""
}
/// A new paragraph that looks like this one.
fn alike(x: &str, w: &str, text: &str) -> String {
    let look = first(x, &format!("{w}pPr"));
    let look = match first(look, &format!("{w}sectPr")) { "" => look.to_owned(), s => look.replacen(s, "", 1) };
    let run = tags(x).find(|t| t.name == format!("{w}r") && !t.close).map_or("", |t| first(&x[t.from..], &format!("{w}r")));
    let style = first(run, &format!("{w}rPr"));
    format!("<{w}p>{look}<{w}r>{style}<{w}t xml:space=\"preserve\">{}</{w}t></{w}r></{w}p>", esc(text))
}
/// The table row around a place in the text.
fn row(x: &str, w: &str, at: usize) -> Option<(usize, usize)> {
    let mut open = Vec::new();
    for t in tags(x).filter(|t| t.name == format!("{w}tr") && !t.empty) { if t.close { let from = open.pop()?; if from < at && at < t.to { return Some((from, t.to)) } } else { open.push(t.from) } }
    None
}
fn shown(t: &str) -> String { super::files::clip(&t.replace('\n', " "), 80) }
fn word(parts: &mut [(String, String)], c: &Value) -> Result<String, String> {
    let get = |k: &str| c[k].as_str().unwrap_or("");
    let (find, after) = (get("find").trim_matches('\n'), get("after").trim());
    let key = if after.is_empty() { find } else { after };
    if key.trim().is_empty() { return Err("Each change needs “find” with “replace”, or “after” with “add”.".into()) }
    if key.contains('\n') { return Err("Give one change for each paragraph.".into()) }
    let hits: Vec<(usize, usize, usize, bool)> = parts.iter().enumerate().flat_map(|(n, (_, x))| paragraphs(x).iter().enumerate().flat_map(|(i, p)| places(&p.text(), key).into_iter().map(|at| (n, i, at, p.copy)).collect::<Vec<_>>()).collect::<Vec<_>>()).collect();
    let count = hits.iter().filter(|h| !h.3).count();
    if count == 0 && hits.is_empty() { return Err(format!("“{}” is not in the document. Copy the words exactly as they are there.", shown(key))) }
    if !after.is_empty() {
        if count > 1 { return Err(format!("“{}” is there {count} times. Give more of the paragraph.", shown(key))) }
        let (n, i, ..) = hits[0];
        let x = &parts[n].1;
        let w = tags(x).next().map_or("", |t| t.name.strip_suffix(t.local()).unwrap_or("")).to_owned();
        let p = &paragraphs(x)[i];
        let add = get("add").trim_matches('\n');
        if add.trim().is_empty() { return Err("“add” is empty.".into()) }
        let (at, new) = match row(x, &w, p.from).filter(|_| add.contains('|')) {
            // "a | b" after a line of a table is a new line of it.
            Some((from, to)) => {
                let tr = &x[from..to];
                let cells: Vec<&str> = add.trim().trim_matches('|').split('|').map(str::trim).collect();
                let (mut out, mut last, mut deep, mut n, mut open) = (String::new(), 0, 0, 0, 0);
                for t in tags(tr).filter(|t| t.name == format!("{w}tc") && !t.empty) {
                    if !t.close { if deep == 0 { open = t.to } deep += 1; continue }
                    deep -= 1;
                    if deep > 0 { continue }
                    let inner = &tr[open..t.from];
                    if inner.contains(&format!("<{w}vMerge")) { return Err("This table line is part of a joined cell. Choose another line.".into()) }
                    out.push_str(&tr[last..open]);
                    out.push_str(first(inner, &format!("{w}tcPr")));
                    out.push_str(&alike(first(inner, &format!("{w}p")), &w, cells.get(n).copied().unwrap_or("")));
                    last = t.from;
                    n += 1;
                }
                if cells.len() != n { return Err(format!("A line of this table has {n} cells, not {}.", cells.len())) }
                (to, out + &tr[last..])
            }
            None => (p.to, add.split('\n').map(str::trim).filter(|l| !l.is_empty()).map(|l| alike(&x[p.from..p.to], &w, l)).collect()),
        };
        // Word knows paragraphs and lines by numbers that must not repeat.
        let new = unnumbered(&new);
        parts[n].1 = format!("{}{new}{}", &x[..at], &x[at..]);
        return Ok(format!("+ {}", shown(add)));
    }
    if count > 1 && c["all"] != true { return Err(format!("“{}” is there {count} times. Give more words around it, or set all to true.", shown(key))) }
    let new = get("replace").trim_matches('\n');
    // From the back, so that the places before stay right.
    for (n, i, at, _) in hits.into_iter().rev() {
        let x = &parts[n].1;
        let p = &paragraphs(x)[i];
        let whole = p.text().trim() == p.text().chars().skip(at).take(find.chars().count()).collect::<String>().trim();
        parts[n].1 = if new.is_empty() && whole && !p.cell && !x[p.from..p.to].contains("sectPr") && p.pieces.iter().all(|p| !p.fixed) { format!("{}{}", &x[..p.from], &x[p.to..]) } else { put(x, p, at, find, new)? };
    }
    Ok(format!("{} → {}", shown(find), if new.is_empty() { "—".into() } else { shown(new) }))
}
fn unnumbered(x: &str) -> String {
    ["w14:paraId=\"", "w14:textId=\""].iter().fold(x.to_owned(), |x, key| {
        let (mut out, mut rest) = (String::new(), x.as_str());
        while let Some(i) = rest.find(key) { let end = rest[i + key.len()..].find('"').map_or(rest.len(), |e| i + key.len() + e + 1); out.push_str(rest[..i].trim_end()); rest = &rest[end..] }
        out + rest
    })
}

// ---- Excel ----

fn place(at: &str) -> Option<(usize, usize)> {
    let at = at.replace('$', "").to_ascii_uppercase();
    let cut = at.find(|c: char| c.is_ascii_digit())?;
    let (col, row) = (&at[..cut], at[cut..].parse::<usize>().ok()?);
    if col.is_empty() || col.len() > 3 || !col.bytes().all(|b| b.is_ascii_uppercase()) || !(1..=1_048_576).contains(&row) { return None }
    let x = col.bytes().fold(0, |n, b| n * 26 + (b - b'A') as usize + 1) - 1;
    (x < 16384).then_some((x, row))
}
fn within(range: &str, (x, y): (usize, usize)) -> Option<bool> {
    let (a, b) = range.split_once(':').unwrap_or((range, range));
    let ((ax, ay), (bx, by)) = (place(a)?, place(b)?);
    Some((ax..=bx).contains(&x) && (ay..=by).contains(&y))
}
struct Cell { from: usize, to: usize, x: usize, style: Option<String>, kind: String, body: (usize, usize) }
struct Row { from: usize, to: usize, y: usize, open: usize, cells: Vec<Cell> }
struct Sheet { rows: Vec<Row>, prefix: String, data: (usize, usize, bool) }
/// Rows and cells with their places. Numbers that are left out go on by one.
fn grid(x: &str) -> Option<Sheet> {
    let (mut rows, mut data, mut prefix): (Vec<Row>, Option<(usize, usize, bool)>, String) = (vec![], None, String::new());
    let mut cell: Option<Cell> = None;
    for t in tags(x) {
        match t.local() {
            "sheetData" if t.empty => { prefix = t.name.strip_suffix("sheetData")?.into(); data = Some((t.from, t.to, true)); break }
            "sheetData" if t.close => { data = data.map(|d| (d.0, t.from, false)); break }
            "sheetData" => { prefix = t.name.strip_suffix("sheetData")?.into(); data = Some((t.to, t.to, false)) }
            "row" if data.is_some() => if t.close { rows.last_mut()?.to = t.to } else {
                let y = match t.get("r") { Some(r) => r.parse().ok()?, None => rows.last().map_or(1, |r| r.y + 1) };
                rows.push(Row { from: t.from, to: t.to, y, open: t.to, cells: vec![] });
            },
            "c" if data.is_some() => if t.close { let mut c = cell.take()?; c.body.1 = t.from; c.to = t.to; rows.last_mut()?.cells.push(c) } else {
                let r = rows.last()?;
                let at = match t.get("r") { Some(a) => place(&a)?.0, None => r.cells.last().map_or(0, |c| c.x + 1) };
                let c = Cell { from: t.from, to: t.to, x: at, style: t.get("s"), kind: t.get("t").unwrap_or_default(), body: (t.to, t.to) };
                if t.empty { rows.last_mut()?.cells.push(c) } else { cell = Some(c) }
            },
            _ => {}
        }
    }
    Some(Sheet { rows, prefix, data: data? })
}
fn inner(x: &str, name: &str) -> Option<String> { let open = tags(x).find(|t| t.local() == name && !t.close && !t.empty)?; let end = tags(&x[open.to..]).find(|t| t.local() == name && t.close)?; Some(plain(&x[open.to..open.to + end.from])) }
/// Days since 1900 as Excel counts them, for a date like 2026-12-24.
fn day(t: &str, late: bool) -> Option<i64> {
    let mut p = t.splitn(3, '-').map(|n| n.parse::<i64>().ok());
    let (y, m, d) = (p.next()??, p.next()??, p.next()??);
    if t.len() != 10 || !(1901..=9999).contains(&y) || !(1..=12).contains(&m) || !(1..=31).contains(&d) { return None }
    let (a, b) = (if m <= 2 { y - 1 } else { y }, (m + 9) % 12);
    Some(365 * a + a / 4 - a / 100 + a / 400 + (b * 306 + 5) / 10 + d - 1 - 693_899 - if late { 1462 } else { 0 })
}
struct Book { shared: Vec<String>, late: bool }
fn cell(x: &str, at: (usize, usize), value: &str, headers: &[String], book: &Book) -> Result<(String, String), String> {
    let name = format!("{}{}", column(at.0), at.1);
    if tags(x).any(|t| t.local() == "sheetProtection" && !t.close && t.get("sheet").is_some_and(|v| v == "1" || v == "true")) { return Err("This sheet is protected. Its owner has to remove the protection first.".into()) }
    for t in tags(x).filter(|t| t.local() == "mergeCell") { if let Some(r) = t.get("ref") { if within(&r, at) == Some(true) && place(r.split(':').next().unwrap_or("")) != Some(at) { return Err(format!("{name} belongs to the joined cell {r}. Use its first cell.")) } } }
    if headers.iter().any(|r| within(r, at) == Some(true)) { return Err(format!("{name} is a heading of a table. Changing it would damage the table.")) }
    let g = grid(x).ok_or("The sheet cannot be read.")?;
    let p = &g.prefix;
    let row = g.rows.iter().find(|r| r.y == at.1);
    let old = row.and_then(|r| r.cells.iter().find(|c| c.x == at.0));
    let body = old.map_or("", |c| &x[c.body.0..c.body.1]);
    if tags(body).any(|t| t.local() == "f" && !t.close && (t.get("t").is_some_and(|k| k == "array" || k == "dataTable") || t.get("t").as_deref() == Some("shared") && t.get("ref").is_some())) { return Err(format!("Other cells take their formula from {name}. It cannot be changed here.")) }
    let had = inner(body, "f").map(|f| format!("={f}"));
    let was = had.clone().unwrap_or_else(|| { let v = inner(body, "v").or_else(|| inner(body, "t")).unwrap_or_default(); if old.is_some_and(|c| c.kind == "s") { v.parse::<usize>().ok().and_then(|n| book.shared.get(n).cloned()).unwrap_or_default() } else { v } });
    let numeric = old.is_some_and(|c| (c.kind.is_empty() || c.kind == "n") && had.is_none() && !body.is_empty());
    // A new cell looks like the one above it.
    let style = old.map(|c| c.style.clone()).unwrap_or_else(|| g.rows.iter().find(|r| r.y + 1 == at.1).and_then(|r| r.cells.iter().find(|c| c.x == at.0)).and_then(|c| c.style.clone()));
    let v = value.trim();
    let percent = v.strip_suffix('%').map(str::trim).filter(|n| numeric && number(n)).and_then(|n| n.parse::<f64>().ok()).map(|n| format!("{}", (n * 1e10).round() / 1e12));
    let (kind, inside) = if v.is_empty() { ("", String::new()) }
        else if let Some(f) = v.strip_prefix('=') { formula(v).ok_or(format!("“={f}” is not allowed. Only SUM, AVERAGE, MIN, MAX, COUNT, COUNTA, IF, ROUND, ABS and calculations with cells of the same sheet."))?; ("", format!("<{p}f>{}</{p}f>", esc(f))) }
        else if let Some(n) = percent { ("", format!("<{p}v>{n}</{p}v>")) }
        else if number(v) { ("", format!("<{p}v>{v}</{p}v>")) }
        else if let Some(d) = day(v, book.late).filter(|_| numeric || old.is_none() && style.is_some()) { ("", format!("<{p}v>{d}</{p}v>")) }
        else if numeric && v.starts_with(|c: char| c.is_ascii_digit() || c == '-') { return Err(format!("{name} holds a number. Write it plainly, such as 1200.5, or a date as 2026-12-24.")) }
        else { (" t=\"inlineStr\"", format!("<{p}is><{p}t xml:space=\"preserve\">{}</{p}t></{p}is>", esc(value))) };
    let look = style.map_or(String::new(), |s| format!(" s=\"{}\"", esc(&s)));
    let new = if inside.is_empty() { format!("<{p}c r=\"{name}\"{look}/>") } else { format!("<{p}c r=\"{name}\"{look}{kind}>{inside}</{p}c>") };
    let text = match (row, old) {
        (_, Some(c)) => format!("{}{new}{}", &x[..c.from], &x[c.to..]),
        (Some(r), None) => {
            let open = &x[r.from..r.open];
            // The hint about used columns may be wrong now; it may be left out.
            let bare = tags(open).next().and_then(|t| t.get("spans")).map_or(open.to_owned(), |s| open.replace(&format!(" spans=\"{s}\""), ""));
            if bare.trim_end().ends_with("/>") { format!("{}{}>{new}</{p}row>{}", &x[..r.from], bare.trim_end().trim_end_matches("/>").trim_end(), &x[r.to..]) }
            else { let at = r.cells.iter().find(|c| c.x > at.0).map_or_else(|| r.to - format!("</{p}row>").len(), |c| c.from); format!("{}{bare}{}{new}{}", &x[..r.from], &x[r.open..at], &x[at..]) }
        }
        (None, None) => {
            let line = format!("<{p}row r=\"{}\">{new}</{p}row>", at.1);
            if g.data.2 { format!("{}<{p}sheetData>{line}</{p}sheetData>{}", &x[..g.data.0], &x[g.data.1..]) }
            else { let at = g.rows.iter().find(|r| r.y > at.1).map_or(g.data.1, |r| r.from); format!("{}{line}{}", &x[..at], &x[at..]) }
        }
    };
    // The noted size of the sheet may be too small now; without it programs look themselves.
    let text = match tags(&text).find(|t| t.local() == "dimension") { Some(t) if old.is_none() => { let end = if t.empty { t.to } else { tags(&text[t.to..]).next().map_or(t.to, |c| t.to + c.to) }; format!("{}{}", &text[..t.from], &text[end..]) } _ => text };
    Ok((text, format!("{name}: {} → {}", if was.is_empty() { "—".into() } else { shown(&was) }, if v.is_empty() { "—".into() } else { shown(v) })))
}
/// Results that were worked out before the change are taken out, so that no
/// program shows an old sum.
fn unsummed(x: &str) -> String {
    let (mut out, mut last) = (String::new(), 0);
    for r in grid(x).map(|g| g.rows).unwrap_or_default() { for c in r.cells {
        let body = &x[c.body.0..c.body.1];
        if !tags(body).any(|t| t.local() == "f" && !t.close) { continue }
        let Some(v) = tags(body).find(|t| t.local() == "v" && !t.close && !t.empty) else { continue };
        let Some(end) = tags(&body[v.to..]).find(|t| t.local() == "v" && t.close) else { continue };
        out.push_str(&x[last..c.body.0 + v.from]);
        last = c.body.0 + v.to + end.to;
    } }
    out + &x[last..]
}

// ---- both ----

pub(super) fn change(name: &str, bytes: &[u8], changes: &[Value]) -> R<Outcome> {
    let mut z = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| "DOCUMENT_UNREADABLE")?;
    let names: Vec<String> = z.file_names().filter_map(|n| n.ok()).map(|n| n.to_string()).collect();
    if names.iter().any(|n| n.starts_with("_xmlsignatures/")) { return Ok(Err("This file carries a digital signature, which any change would break. Nothing was changed.".into())) }
    if changes.is_empty() || changes.len() > 100 { return Ok(Err("Give 1 to 100 changes.".into())) }
    let mut read = |n: &str| -> R<Option<String>> {
        let Ok(f) = z.by_name(n) else { return Ok(None) };
        let mut b = Vec::new();
        f.take(PART + 1).read_to_end(&mut b).map_err(|_| "DOCUMENT_UNREADABLE")?;
        if b.len() as u64 > PART { return Err("FILE_TOO_LARGE") }
        String::from_utf8(b).map(|t| Some(t.trim_start_matches('\u{feff}').to_owned())).map_err(|_| "DOCUMENT_UNREADABLE")
    };
    let (mut parts, mut gone, mut told): (Vec<(String, String)>, Vec<String>, Vec<String>) = (vec![], vec![], vec![]);
    if name.to_ascii_lowercase().ends_with(".docx") {
        if read("word/settings.xml")?.is_some_and(|s| tags(&s).any(|t| t.local() == "documentProtection" && t.attrs.contains("enforcement=\"1\""))) { return Ok(Err("This document is protected against changes. Its owner has to remove the protection first.".into())) }
        let mut all: Vec<&String> = names.iter().filter(|n| n.as_str() == "word/document.xml" || ["word/header", "word/footer", "word/footnotes", "word/endnotes"].iter().any(|s| n.starts_with(s)) && n.ends_with(".xml")).collect();
        all.sort_by_key(|n| (n.as_str() != "word/document.xml", n.to_string()));
        for n in all { if let Some(t) = read(n)? { parts.push((n.clone(), t)) } }
        if parts.is_empty() { return Err("DOCUMENT_UNREADABLE") }
        for c in changes { match word(&mut parts, c) { Ok(t) => told.push(t), Err(why) => return Ok(Err(why)) } }
    } else {
        let (Some(book), Some(links)) = (read("xl/workbook.xml")?, read("xl/_rels/workbook.xml.rels")?) else { return Err("DOCUMENT_UNREADABLE") };
        let target = |rels: &str, id: &str, base: &str| tags(rels).find(|t| t.local() == "Relationship" && t.get("Id").as_deref() == Some(id)).and_then(|t| t.get("Target")).map(|t| joined(base, &t));
        let sheets: Vec<(String, String)> = tags(&book).filter(|t| t.local() == "sheet" && !t.close).filter_map(|t| { let id = t.attrs.split_whitespace().find_map(|a| a.split_once('=').filter(|(k, _)| k.ends_with(":id")).map(|(_, v)| v.trim_matches(['"', '\'', '/']).to_owned()))?; Some((t.get("name")?, target(&links, &id, "xl")?)) }).collect();
        // Reading a file counts the sheets by the number in their file name.
        let mut counted: Vec<(u32, &String)> = sheets.iter().filter_map(|s| Some((s.1.strip_prefix("xl/worksheets/sheet")?.strip_suffix(".xml")?.parse().ok()?, &s.1))).collect();
        counted.sort();
        let strings = read("xl/sharedStrings.xml")?.unwrap_or_default();
        let (mut shared, mut open) = (Vec::new(), None);
        for t in tags(&strings) { match (t.local(), t.close) { ("si", false) => shared.push(String::new()), ("t", false) if !t.empty => open = Some(t.to), ("t", true) => if let (Some(f), Some(s)) = (open.take(), shared.last_mut()) { s.push_str(&plain(&strings[f..t.from])) }, _ => {} } }
        let info = Book { shared, late: tags(&book).any(|t| t.local() == "workbookPr" && t.get("date1904").is_some_and(|v| v == "1" || v == "true")) };
        let mut headers: std::collections::BTreeMap<String, Vec<String>> = Default::default();
        for c in changes {
            let want = c["sheet"].as_str().map(str::to_owned).unwrap_or_else(|| c["sheet"].as_i64().map(|n| n.to_string()).unwrap_or_default());
            let want = want.trim();
            let bare = want.trim_matches('-').trim();
            let found = if want.is_empty() && sheets.len() == 1 { Some(sheets[0].1.clone()) } else { sheets.iter().find(|s| s.0.to_lowercase() == want.to_lowercase()).map(|s| s.1.clone()).or_else(|| { let n: usize = bare.strip_prefix("Sheet ").or_else(|| bare.strip_prefix("sheet ")).unwrap_or(bare).parse().ok()?; counted.get(n.checked_sub(1)?).map(|s| s.1.clone()) }) };
            let Some(path) = found else { return Ok(Err(format!("Say which sheet: {}.", sheets.iter().map(|s| s.0.as_str()).collect::<Vec<_>>().join(", ")))) };
            let Some(at) = place(c["cell"].as_str().unwrap_or("").trim()) else { return Ok(Err("“cell” is one cell such as B4.".into())) };
            let value = match &c["value"] { Value::String(s) => s.clone(), Value::Number(n) => n.to_string(), Value::Null => return Ok(Err("“value” is missing. Use an empty text to clear a cell.".into())), v => v.to_string() };
            if value.chars().count() > 32_000 { return Ok(Err("This text is too long for one cell.".into())) }
            if !parts.iter().any(|p| p.0 == path) { parts.push((path.clone(), read(&path)?.ok_or("DOCUMENT_UNREADABLE")?)) }
            if !headers.contains_key(&path) {
                let (dir, file) = path.rsplit_once('/').unwrap_or(("", &path));
                let rels = read(&format!("{dir}/_rels/{file}.rels"))?.unwrap_or_default();
                let mut all = Vec::new();
                for t in tags(&rels).filter(|t| t.local() == "Relationship" && t.get("Type").is_some_and(|k| k.ends_with("/table"))) {
                    let Some(table) = t.get("Target").map(|t| read(&joined(dir, &t))).transpose()?.flatten() else { continue };
                    if let Some(r) = tags(&table).find(|t| t.local() == "table").filter(|t| t.get("headerRowCount").as_deref() != Some("0")).and_then(|t| t.get("ref")) { if let Some(((ax, ay), (bx, _))) = r.split_once(':').and_then(|(a, b)| Some((place(a)?, place(b)?))) { all.push(format!("{}{ay}:{}{ay}", column(ax), column(bx))) } }
                }
                headers.insert(path.clone(), all);
            }
            let Some(p) = parts.iter_mut().find(|p| p.0 == path) else { return Err("DOCUMENT_UNREADABLE") };
            match cell(&p.1, at, &value, &headers[&path], &info) { Ok((t, said)) => { p.1 = t; told.push(said) } Err(why) => return Ok(Err(why)) }
        }
        for (_, path) in &sheets { if !parts.iter().any(|p| p.0 == *path) { if let Some(t) = read(path)? { parts.push((path.clone(), t)) } } }
        for p in &mut parts { p.1 = unsummed(&p.1) }
        // Excel works everything out again and makes its own order of doing so.
        parts.push(("xl/workbook.xml".into(), recount(&book)));
        if names.iter().any(|n| n == "xl/calcChain.xml") {
            gone.push("xl/calcChain.xml".into());
            parts.push(("xl/_rels/workbook.xml.rels".into(), without(&links, "Relationship", "Target", "calcChain.xml")));
            if let Some(t) = read("[Content_Types].xml")? { parts.push(("[Content_Types].xml".into(), without(&t, "Override", "PartName", "calcChain.xml"))) }
        }
    }
    let mut out = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let mut z = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| "DOCUMENT_UNREADABLE")?;
    for n in 0..z.len() {
        let f = z.by_index_raw(n).map_err(|_| "DOCUMENT_UNREADABLE")?;
        let name = f.name().map_err(|_| "DOCUMENT_UNREADABLE")?.to_string();
        if gone.contains(&name) { continue }
        match parts.iter().find(|p| p.0 == name) {
            Some((_, t)) => out.start_file(name.as_str(), zip::write::SimpleFileOptions::default()).map_err(|_| "OFFICE_REJECTED").and_then(|_| out.write_all(t.as_bytes()).map_err(|_| "OFFICE_REJECTED"))?,
            None => out.raw_copy_file(f).map_err(|_| "OFFICE_REJECTED")?,
        }
    }
    let new = out.finish().map_err(|_| "OFFICE_REJECTED")?.into_inner();
    // It must be readable again before anybody gets it.
    documents::here(name, new.clone()).or_else(|e| if e == "DOCUMENT_HAS_NO_TEXT" { Ok(String::new()) } else { Err(e) })?;
    Ok(Ok((new, told)))
}
fn joined(base: &str, to: &str) -> String {
    if let Some(t) = to.strip_prefix('/') { return t.into() }
    let mut all: Vec<&str> = base.split('/').filter(|p| !p.is_empty()).collect();
    for p in to.split('/') { match p { ".." => { all.pop(); } "." | "" => {} p => all.push(p) } }
    all.join("/")
}
fn without(x: &str, tag: &str, key: &str, end: &str) -> String { match tags(x).find(|t| t.local() == tag && t.empty && t.get(key).is_some_and(|v| v.ends_with(end))) { Some(t) => format!("{}{}", &x[..t.from], &x[t.to..]), None => x.into() } }
fn recount(book: &str) -> String {
    if let Some(t) = tags(book).find(|t| t.local() == "calcPr" && !t.close) {
        let tag = &book[t.from..t.to];
        if t.get("fullCalcOnLoad").is_some() { return format!("{}{}{}", &book[..t.from], tag.replace("fullCalcOnLoad=\"0\"", "fullCalcOnLoad=\"1\"").replace("fullCalcOnLoad=\"false\"", "fullCalcOnLoad=\"1\""), &book[t.to..]) }
        let cut = t.from + 1 + t.name.len();
        return format!("{} fullCalcOnLoad=\"1\"{}", &book[..cut], &book[cut..]);
    }
    // Its place is fixed: behind the sheets and the names.
    let Some(after) = tags(book).filter(|t| (t.close || t.empty) && ["sheets", "functionGroups", "externalReferences", "definedNames"].contains(&t.local())).last() else { return book.into() };
    let p = after.name.strip_suffix(after.local()).unwrap_or("");
    format!("{}<{p}calcPr fullCalcOnLoad=\"1\"/>{}", &book[..after.to], &book[after.to..])
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn pack(parts: &[(&str, &str)]) -> Vec<u8> {
        let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (n, t) in parts { z.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap(); z.write_all(t.as_bytes()).unwrap() }
        z.finish().unwrap().into_inner()
    }
    fn get(b: &[u8], n: &str) -> Option<String> { let mut z = zip::ZipArchive::new(Cursor::new(b)).unwrap(); let mut t = String::new(); z.by_name(n).ok()?.read_to_string(&mut t).unwrap(); Some(t) }
    const DOC: &str = r#"<?xml version="1.0"?><w:document xmlns:w="w"><w:body><w:p w14:paraId="0A"><w:pPr><w:pStyle w:val="Title"/></w:pPr><w:r><w:t>Offer</w:t></w:r></w:p><w:p><w:r><w:t xml:space="preserve">Price: </w:t></w:r><w:r><w:rPr><w:b/></w:rPr><w:t>100 EUR</w:t></w:r><w:r><w:t xml:space="preserve"> for “tea” &amp; cups</w:t></w:r><w:r><w:tab/><w:t>End</w:t></w:r></w:p><w:tbl><w:tr><w:tc><w:tcPr><w:tcW w:w="5"/></w:tcPr><w:p w14:paraId="0B"><w:r><w:rPr><w:i/></w:rPr><w:t>Tea</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>4</w:t></w:r></w:p></w:tc></w:tr></w:tbl><w:p><w:r><w:drawing>pic</w:drawing></w:r></w:p><w:p><w:r><w:t>Old line</w:t></w:r></w:p><w:sectPr/></w:body></w:document>"#;
    fn doc(changes: Value) -> Result<(String, Vec<String>), String> {
        let head = r#"<w:hdr xmlns:w="w"><w:p><w:r><w:t>Year 2025</w:t></w:r></w:p></w:hdr>"#;
        let b = pack(&[("word/document.xml", DOC), ("word/header1.xml", head), ("word/media/a.png", "\u{1}picture")]);
        change("a.DOCX", &b, changes.as_array().unwrap()).unwrap().map(|(b, t)| { assert_eq!(get(&b, "word/media/a.png").unwrap(), "\u{1}picture"); (format!("{}{}", get(&b, "word/document.xml").unwrap(), get(&b, "word/header1.xml").unwrap()), t) })
    }
    #[test]
    fn words_change_and_everything_around_them_stays() {
        let (t, told) = doc(json!([{"find":"Price: 100 EUR for \"tea\"","replace":"Price: 120 EUR for \"tea\""},{"find":"2025","replace":"2026"},{"find":"Old line","replace":""}])).unwrap();
        assert_eq!(told, ["Price: 100 EUR for \"tea\" → Price: 120 EUR for \"tea\"", "2025 → 2026", "Old line → —"]);
        // Only the changed letter was written, in its bold run.
        assert_eq!(t.replace("<w:t xml:space=\"preserve\">120 EUR<", "<w:t>100 EUR<").replace("<w:t xml:space=\"preserve\">Year 2026<", "<w:t>Year 2025<"), format!("{}{}", DOC.replace("<w:p><w:r><w:t>Old line</w:t></w:r></w:p>", ""), r#"<w:hdr xmlns:w="w"><w:p><w:r><w:t>Year 2025</w:t></w:r></w:p></w:hdr>"#));
        let (t, _) = doc(json!([{"after":"Offer","add":"For <you>\nToday"},{"after":"Tea","add":"| Cups | 9 |"},{"find":"cups","replace":"mugs\nand more"}])).unwrap();
        assert!(t.contains(r#"<w:p><w:pPr><w:pStyle w:val="Title"/></w:pPr><w:r><w:t xml:space="preserve">For &lt;you&gt;</w:t></w:r></w:p><w:p><w:pPr>"#), "{t}");
        assert!(t.contains(r#"</w:tr><w:tr><w:tc><w:tcPr><w:tcW w:w="5"/></w:tcPr><w:p><w:r><w:rPr><w:i/></w:rPr><w:t xml:space="preserve">Cups</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t xml:space="preserve">9</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#) && t.contains(r#"mugs</w:t><w:br/><w:t xml:space="preserve">and more"#), "{t}");
        assert_eq!(t.matches("paraId").count(), 2);
        for (c, why) in [(json!([{"find":"Milk","replace":"x"}]), "not in the document"), (json!([{"find":"e","replace":"x"}]), "times"), (json!([{"find":"cups\tEnd","replace":"x"}]), "across a tab"), (json!([{"after":"Tea","add":"a | b | c"}]), "has 2 cells"), (json!([{"replace":"x"}]), "needs"), (json!([]), "1 to 100")] { let e = doc(c).unwrap_err(); assert!(e.contains(why), "{e}") }
        assert_eq!(doc(json!([{"find":"e","replace":"E","all":true}])).unwrap().0.matches('E').count(), DOC.matches('E').count() + 6);
        let locked = pack(&[("word/document.xml", DOC), ("word/settings.xml", r#"<w:settings xmlns:w="w"><w:documentProtection w:edit="readOnly" w:enforcement="1"/></w:settings>"#)]);
        assert!(change("a.docx", &locked, &[json!({"find":"Offer","replace":"x"})]).unwrap().unwrap_err().contains("protected"));
        assert!(change("a.docx", &pack(&[("_xmlsignatures/a.xml", "")]), &[json!({})]).unwrap().unwrap_err().contains("signature"));
        assert_eq!(change("a.docx", b"no", &[json!({})]).unwrap_err(), "DOCUMENT_UNREADABLE");
    }
    const SHEET: &str = r#"<worksheet><dimension ref="A1:C4"/><sheetData><row r="1" spans="1:3"><c r="A1" t="s"><v>0</v></c><c r="B1" t="s"><v>1</v></c></row><row r="2" spans="1:3" ht="30"><c r="A2" s="3" t="s"><v>2</v></c><c r="B2" s="4"><v>5</v></c><c r="C2" s="7"><v>45000</v></c></row><row r="4"><c r="A4"/><c r="B4" s="9"><f>SUM(B2:B3)</f><v>5</v></c></row></sheetData><mergeCells count="1"><mergeCell ref="A5:B6"/></mergeCells></worksheet>"#;
    fn book(changes: Value) -> Result<(Vec<u8>, Vec<String>), String> {
        let b = pack(&[("[Content_Types].xml", r#"<Types><Override PartName="/xl/workbook.xml" ContentType="b"/><Override PartName="/xl/calcChain.xml" ContentType="c"/></Types>"#),
            ("xl/workbook.xml", r#"<workbook xmlns:r="r"><sheets><sheet name="Costs" sheetId="1" r:id="rId1"/><sheet name="Notes" sheetId="2" r:id="rId2"/></sheets><definedNames/><calcPr calcId="1"/></workbook>"#),
            ("xl/_rels/workbook.xml.rels", r#"<Relationships><Relationship Id="rId1" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Target="/xl/worksheets/sheet2.xml"/><Relationship Id="rId3" Target="calcChain.xml"/></Relationships>"#),
            ("xl/sharedStrings.xml", "<sst><si><t>Item</t></si><si><t>Price</t></si><si><r><t>T</t></r><r><t>ea</t></r></si></sst>"), ("xl/calcChain.xml", "<calcChain/>"), ("xl/styles.xml", "<styles/>"),
            ("xl/worksheets/sheet1.xml", SHEET), ("xl/worksheets/sheet2.xml", r#"<x:worksheet xmlns:x="m"><x:sheetData/><x:tableParts/></x:worksheet>"#),
            ("xl/worksheets/_rels/sheet1.xml.rels", r#"<Relationships><Relationship Id="rId1" Type="http://x/table" Target="../tables/table1.xml"/></Relationships>"#), ("xl/tables/table1.xml", r#"<table ref="A1:B3"/>"#)]);
        change("a.xlsx", &b, changes.as_array().unwrap()).unwrap()
    }
    #[test]
    fn cells_change_with_their_look_and_sums_are_worked_out_again() {
        let (b, told) = book(json!([{"sheet":"costs","cell":"B2","value":"7.5"},{"sheet":"Sheet 1","cell":"$a$3","value":"Cups & more"},{"sheet":"1","cell":"B3","value":3},{"sheet":"Costs","cell":"C2","value":"2026-12-24"},{"sheet":"Notes","cell":"C2","value":"=SUM(A1:B1)"},{"sheet":"Costs","cell":"D2","value":"x"},{"sheet":"Costs","cell":"A4","value":"Sum"}])).unwrap();
        assert_eq!(told, ["B2: 5 → 7.5", "A3: — → Cups & more", "B3: — → 3", "C2: 45000 → 2026-12-24", "C2: — → =SUM(A1:B1)", "D2: — → x", "A4: — → Sum"]);
        let t = get(&b, "xl/worksheets/sheet1.xml").unwrap();
        for part in [r#"<worksheet><sheetData>"#, r#"<row r="2" ht="30">"#, r#"<c r="B2" s="4"><v>7.5</v></c><c r="C2" s="7"><v>46380</v></c><c r="D2" t="inlineStr"><is><t xml:space="preserve">x</t></is></c></row>"#, r#"<row r="3"><c r="A3" s="3" t="inlineStr"><is><t xml:space="preserve">Cups &amp; more</t></is></c><c r="B3" s="4"><v>3</v></c></row><row r="4">"#, r#"<c r="B4" s="9"><f>SUM(B2:B3)</f></c>"#, "<mergeCells"] { assert!(t.contains(part), "{part}\n{t}") }
        assert_eq!(get(&b, "xl/worksheets/sheet2.xml").unwrap(), r#"<x:worksheet xmlns:x="m"><x:sheetData><x:row r="2"><x:c r="C2"><x:f>SUM(A1:B1)</x:f></x:c></x:row></x:sheetData><x:tableParts/></x:worksheet>"#);
        assert!(get(&b, "xl/calcChain.xml").is_none() && !get(&b, "[Content_Types].xml").unwrap().contains("calcChain") && !get(&b, "xl/_rels/workbook.xml.rels").unwrap().contains("calcChain"));
        assert!(get(&b, "xl/workbook.xml").unwrap().contains(r#"<calcPr fullCalcOnLoad="1" calcId="1"/>"#) && get(&b, "xl/styles.xml").unwrap() == "<styles/>");
        for (c, why) in [(json!([{"cell":"B2","value":"1"}]), "Costs, Notes"), (json!([{"sheet":"1","cell":"B1","value":"x"}]), "heading of a table"), (json!([{"sheet":"1","cell":"B5","value":"x"}]), "joined cell"), (json!([{"sheet":"1","cell":"B2","value":"1,200 EUR"}]), "holds a number"), (json!([{"sheet":"1","cell":"B2","value":"=WEBSERVICE(A1)"}]), "not allowed"), (json!([{"sheet":"1","cell":"9","value":"x"}]), "one cell"), (json!([{"sheet":"1","cell":"B2"}]), "missing")] { let e = book(c).unwrap_err(); assert!(e.contains(why), "{e}") }
        assert_eq!((day("1970-01-01", false), day("2000-03-01", false), day("2026-13-01", false), day("2026-12-24", true)), (Some(25569), Some(36586), None, Some(46380 - 1462)));
    }
}
