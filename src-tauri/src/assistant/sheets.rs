//! Bigger changes of an Excel file: a new sheet, a new column or row, looks
//! and pictures. A new column moves everything behind it, so every formula,
//! name, chart and rule of the whole file that points there is moved along.
//! Where that cannot be done with certainty, nothing is changed and it says why.
use super::{amend::{cell, get, grid, joined, place, tags, Book, Pack}, looks, office::{column, esc}, store::R};

type Told = Result<String, String>;
const BAD: &str = "The sheet cannot be read.";

/// One place where something is put in: before this column or row (from 0).
#[derive(Clone, Copy, PartialEq)]
pub(super) struct Gap { pub row: bool, pub at: usize }
impl Gap {
    fn x(&self, x: usize) -> usize { x + usize::from(!self.row && x >= self.at) }
    fn y(&self, y: usize) -> usize { y + usize::from(self.row && y >= self.at) }
}
/// One end of a reference: `$C$4`, `$C` or `4`. Column and row from 0.
#[derive(Clone, Copy)]
struct End { x: Option<(bool, usize)>, y: Option<(bool, usize)> }
fn end(t: &str) -> Option<(End, usize)> {
    let b = t.as_bytes();
    let mut n = 0;
    let dollar = |n: &mut usize| if b.get(*n) == Some(&b'$') { *n += 1; true } else { false };
    let a = dollar(&mut n);
    let from = n;
    while b.get(n).is_some_and(u8::is_ascii_alphabetic) { n += 1 }
    let letters = &t[from..n];
    if letters.len() > 3 { return None }
    let x = letters.bytes().fold(0, |s, c| s * 26 + (c.to_ascii_uppercase() - b'A') as usize + 1);
    let c = if letters.is_empty() { a } else { dollar(&mut n) };
    let from = n;
    while b.get(n).is_some_and(u8::is_ascii_digit) { n += 1 }
    let y: Option<usize> = if from == n { None } else { Some(t[from..n].parse().ok().filter(|y| (1..=1_048_576).contains(y))?) };
    if letters.is_empty() && y.is_none() || x > 16384 || c && y.is_none() { return None }
    // Part of a longer word, or a function such as LOG10(…).
    if t[n..].chars().next().is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '(' || c == '.' || c == '!' || c == '\\') { return None }
    Some((End { x: (!letters.is_empty()).then(|| (a, x - 1)), y: y.map(|y| (c, y - 1)) }, n))
}
fn write(e: End) -> String {
    format!("{}{}", e.x.map_or(String::new(), |(a, x)| format!("{}{}", if a { "$" } else { "" }, column(x))), e.y.map_or(String::new(), |(a, y)| format!("{}{}", if a { "$" } else { "" }, y + 1)))
}
/// Goes through a formula and hands every reference to `change`, with the
/// sheet it names. Texts, names and table parts stay as they are.
fn refs(f: &str, change: &mut dyn FnMut(Option<&str>, End) -> End) -> Result<String, String> {
    let (mut out, mut n, mut sheet, mut word): (String, usize, Option<String>, bool) = (String::new(), 0, None, false);
    let upper = f.to_ascii_uppercase();
    if ["INDIRECT(", "OFFSET(", "ADDRESS("].iter().any(|k| upper.contains(k)) { return Err("A formula in this file works out its cells itself (INDIRECT, OFFSET or ADDRESS), so it cannot be moved along with certainty.".into()) }
    while n < f.len() {
        let rest = &f[n..];
        let c = rest.chars().next().unwrap_or(' ');
        if c == '"' { let e = rest[1..].find('"').map_or(rest.len(), |e| e + 2); out.push_str(&rest[..e]); n += e; word = false; continue }
        if c == '[' { let mut deep = 0; let e = rest.char_indices().find(|(_, c)| { if *c == '[' { deep += 1 } if *c == ']' { deep -= 1 } deep == 0 }).map_or(rest.len(), |(i, _)| i + 1); out.push_str(&rest[..e]); n += e; word = true; continue }
        if c == '\'' {
            // 'Sheet with ''quotes'''!
            let mut e = 1;
            while let Some(i) = rest[e..].find('\'') { e += i + 1; if rest[e..].starts_with('\'') { e += 1 } else { break } }
            let name = rest[1..e.max(2) - 1].replace("''", "'");
            out.push_str(&rest[..e]); n += e;
            if f[n..].starts_with('!') { if name.contains(':') { return Err("A formula goes across several sheets at once. It cannot be moved along with certainty.".into()) } out.push('!'); n += 1; sheet = Some(name) }
            word = false;
            continue;
        }
        if !word && (c == '$' || c.is_ascii_alphanumeric()) {
            if let Some((a, len)) = end(rest) {
                let b = rest[len..].strip_prefix(':').and_then(end).filter(|b| b.0.x.is_some() == a.x.is_some() && b.0.y.is_some() == a.y.is_some());
                // A lone column or row is a word or a number.
                if a.x.is_some() && a.y.is_some() || b.is_some() {
                    out.push_str(&write(change(sheet.as_deref(), a)));
                    n += len;
                    if let Some((b, m)) = b { out.push(':'); out.push_str(&write(change(sheet.as_deref(), b))); n += 1 + m }
                    sheet = None;
                    continue;
                }
            }
            let e = rest.find(|c: char| !(c.is_alphanumeric() || "_.\\$".contains(c))).unwrap_or(rest.len()).max(1);
            if rest[e..].starts_with('!') { if out.ends_with(':') { return Err("A formula goes across several sheets at once. It cannot be moved along with certainty.".into()) } sheet = Some(rest[..e].to_owned()); out.push_str(&rest[..=e]); n += e + 1; continue }
            out.push_str(&rest[..e]); n += e; sheet = None;
            continue;
        }
        word = c.is_alphanumeric() || c == '_';
        if !word { sheet = None }
        out.push(c);
        n += c.len_utf8();
    }
    Ok(out)
}
/// The formula after the gap. `here`: it stands in the sheet that has it.
fn moved(f: &str, sheet: &str, here: bool, gap: Gap) -> Result<String, String> {
    refs(f, &mut |s, e| if s.map_or(here, |s| s.to_lowercase() == sheet.to_lowercase()) { End { x: e.x.map(|(a, x)| (a, gap.x(x))), y: e.y.map(|(a, y)| (a, gap.y(y))) } } else { e })
}
/// `A1:C3 E5` with every part moved.
fn range(r: &str, gap: Gap) -> String {
    r.split(' ').map(|r| r.split(':').map(|p| end(p).filter(|e| e.1 == p.len()).map_or(p.to_owned(), |(e, _)| write(End { x: e.x.map(|(a, x)| (a, gap.x(x))), y: e.y.map(|(a, y)| (a, gap.y(y))) }))).collect::<Vec<_>>().join(":")).collect::<Vec<_>>().join(" ")
}
/// Rewrites attributes and the text of elements; `None` keeps them.
fn map(x: &str, attr: &dyn Fn(&str, &str, &str) -> Option<String>, text: &mut dyn FnMut(&str, &str) -> Result<Option<String>, String>) -> Result<String, String> {
    let (mut out, mut last) = (String::new(), 0);
    let mut open: Option<(usize, &str)> = None;
    for t in tags(x) {
        if t.close { if let Some((from, n)) = open.take() { if n == t.local() { if let Some(new) = text(n, &super::amend::plain(&x[from..t.from]))? { out.push_str(&x[last..from]); out.push_str(&esc(&new)); last = t.from } } } continue }
        open = (!t.empty).then_some((t.to, t.local()));
        let head = &x[t.from..t.to];
        let mut new = head.to_owned();
        let mut rest = t.attrs;
        while let Some(eq) = rest.find('=') {
            let key = rest[..eq].trim();
            let after = rest[eq + 1..].trim_start();
            let Some(q) = after.chars().next().filter(|c| *c == '"' || *c == '\'') else { break };
            let Some(e) = after[1..].find(q).map(|e| e + 1) else { break };
            if let Some(v) = attr(t.local(), key.rsplit(':').next().unwrap_or(key), &super::amend::plain(&after[1..e])) { new = new.replacen(&format!("{key}={q}{}{q}", &after[1..e]), &format!("{key}={q}{}{q}", esc(&v)), 1) }
            rest = &after[e + 1..];
        }
        if new != head { out.push_str(&x[last..t.from]); out.push_str(&new); last = t.to }
    }
    Ok(out + &x[last..])
}
/// Formulas that several cells share are written out, one in each cell.
fn unshared(x: &str) -> Result<String, String> {
    if !x.contains("shared") { return Ok(x.into()) }
    let g = grid(x).ok_or(BAD)?;
    let mut first: std::collections::HashMap<String, (usize, usize, String)> = Default::default();
    let (mut out, mut last) = (String::new(), 0);
    for r in &g.rows { for c in &r.cells {
        let body = &x[c.body.0..c.body.1];
        let Some(f) = tags(body).find(|t| t.local() == "f" && !t.close) else { continue };
        if get(&f, "t").as_deref() != Some("shared") { continue }
        let id = get(&f, "si").ok_or(BAD)?;
        let (text, to) = if f.empty { (String::new(), f.to) } else { let e = tags(&body[f.to..]).next().ok_or(BAD)?; (super::amend::plain(&body[f.to..f.to + e.from]), f.to + e.to) };
        let text = if text.is_empty() {
            let (x0, y0, base) = first.get(&id).ok_or(BAD)?;
            let (dx, dy) = (c.x as i64 - *x0 as i64, r.y as i64 - *y0 as i64);
            let go = |p: Option<(bool, usize)>, d: i64| p.map(|(a, v)| (a, if a { v } else { (v as i64 + d).max(0) as usize }));
            refs(base, &mut |_, e| End { x: go(e.x, dx), y: go(e.y, dy) })?
        } else { first.insert(id, (c.x, r.y, text.clone())); text };
        out.push_str(&x[last..c.body.0 + f.from]);
        out.push_str(&format!("<{0}f>{1}</{0}f>", g.prefix, esc(&text)));
        last = c.body.0 + to;
    } }
    Ok(out + &x[last..])
}
/// Every relation of a part: kind (last word) and file.
fn relations(pack: &mut Pack, path: &str) -> R<Vec<(String, String)>> {
    let (dir, file) = path.rsplit_once('/').unwrap_or(("", path));
    let rels = pack.get(&format!("{dir}/_rels/{file}.rels"))?.unwrap_or_default();
    Ok(tags(&rels).filter(|t| t.local() == "Relationship" && get(t, "TargetMode").as_deref() != Some("External")).filter_map(|t| Some((get(&t, "Type")?.rsplit('/').next()?.to_owned(), joined(dir, &get(&t, "Target")?)))).collect())
}
/// Puts an empty column or row into a sheet.
pub(super) fn gap(pack: &mut Pack, sheets: &[(String, String)], sheet: usize, at: &str) -> R<Told> {
    let (name, path) = sheets[sheet].clone();
    let at = at.trim().trim_start_matches("column ").trim_start_matches("row ").trim();
    let gap = match end(at) { Some((End { x: Some((_, x)), y: None }, _)) => Gap { row: false, at: x }, Some((End { x: None, y: Some((_, y)) }, _)) => Gap { row: true, at: y }, _ => return Ok(Err("“insert” is the letter of the column, such as C, or the number of the row, such as 5, that the new one comes before.".into())) };
    macro_rules! or { ($e:expr) => { match $e { Ok(v) => v, Err(why) => return Ok(Err(why.into())) } } }
    let own = relations(pack, &path)?;
    if let Some((k, _)) = own.iter().find(|k| !["table", "drawing", "hyperlink", "printerSettings", "image"].contains(&k.0.as_str())) { return Ok(Err(format!("This sheet has something that cannot be moved along with certainty ({}). Insert the {} in Excel.", if k == "comments" || k == "vmlDrawing" { "comments" } else { k.as_str() }, if gap.row { "row" } else { "column" }))) }
    for n in pack.names().into_iter().filter(|n| n.starts_with("xl/pivotCache/pivotCacheDefinition")) { if pack.get(&n)?.is_some_and(|x| tags(&x).any(|t| t.local() == "worksheetSource" && get(&t, "sheet").as_deref() == Some(&name))) { return Ok(Err("A pivot table takes its numbers from this sheet. Insert it in Excel.".into())) } }
    let x = pack.get(&path)?.ok_or("DOCUMENT_UNREADABLE")?;
    let inside = |r: &str| { let (a, b) = r.split_once(':').unwrap_or((r, r)); match (place(a), place(b)) { (Some(a), Some(b)) => if gap.row { a.1 - 1 < gap.at && gap.at < b.1 } else { a.0 < gap.at && gap.at <= b.0 }, _ => true } };
    for t in tags(&x).filter(|t| t.local() == "f" && !t.close) { if let (Some("array" | "dataTable"), Some(r)) = (get(&t, "t").as_deref(), get(&t, "ref")) { if inside(&r) { return Ok(Err(format!("The cells {r} hold one formula together. Nothing can be put in between."))) } } }
    if tags(&x).any(|t| t.local() == "sheetProtection" && !t.close && get(&t, "sheet").is_some_and(|v| v == "1" || v == "true")) { return Ok(Err("This sheet is protected. Its owner has to remove the protection first.".into())) }
    let mut tables = Vec::new();
    for (_, t) in own.iter().filter(|k| k.0 == "table") {
        let text = pack.get(t)?.ok_or("DOCUMENT_UNREADABLE")?;
        let r = tags(&text).find(|t| t.local() == "table").and_then(|t| get(&t, "ref")).unwrap_or_default();
        if !gap.row && inside(&r) { return Ok(Err(format!("The column would go through the table in {r}. Choose one beside it, or insert it in Excel."))) }
        tables.push(t.clone());
    }
    // The sheet itself: rows and cells, then everything that names a place.
    let x = or!(unshared(&x));
    let g = grid(&x).ok_or("DOCUMENT_UNREADABLE")?;
    let p = g.prefix.clone();
    let (mut out, mut last) = (String::new(), 0);
    let blank = |x: usize, y: usize, s: &Option<String>| s.as_ref().map_or(String::new(), |s| format!("<{p}c r=\"{}{y}\" s=\"{}\"/>", column(x), esc(s)));
    for r in &g.rows {
        let y = gap.y(r.y - 1) + 1;
        if gap.row && r.y - 1 >= gap.at && !out.contains('\u{1}') {
            // The new row looks like the one above it.
            out.push_str(&x[last..r.from]); last = r.from;
            if let Some(up) = g.rows.iter().find(|u| u.y == gap.at) { out.push_str(&format!("<{p}row r=\"{}\">{}</{p}row>", gap.at + 1, up.cells.iter().map(|c| blank(c.x, gap.at + 1, &c.style)).collect::<String>())) }
            out.push('\u{1}');
        }
        let head = &x[r.from..r.open];
        let t = tags(head).next().ok_or("DOCUMENT_UNREADABLE")?;
        let mut head2 = head.to_owned();
        if let Some(s) = get(&t, "spans") { head2 = head2.replace(&format!(" spans=\"{s}\""), "") }
        head2 = match get(&t, "r") { Some(o) => head2.replacen(&format!(" r=\"{o}\""), &format!(" r=\"{y}\""), 1), None => { let c = 1 + t.name.len(); format!("{} r=\"{y}\"{}", &head2[..c], &head2[c..]) } };
        out.push_str(&x[last..r.from]); out.push_str(&head2); last = r.open;
        let mut put = gap.row;
        for c in &r.cells {
            out.push_str(&x[last..c.from]);
            if !put && c.x >= gap.at { put = true; if gap.at > 0 { out.push_str(&blank(gap.at, y, &r.cells.iter().find(|l| l.x + 1 == gap.at).and_then(|l| l.style.clone()))) } }
            let t = tags(&x[c.from..c.to]).next().ok_or("DOCUMENT_UNREADABLE")?;
            let open = &x[c.from..c.from + t.to];
            let r2 = format!("{}{y}", column(gap.x(c.x)));
            out.push_str(&match get(&t, "r") { Some(o) => open.replacen(&format!(" r=\"{o}\""), &format!(" r=\"{r2}\""), 1), None => { let n = 1 + t.name.len(); format!("{} r=\"{r2}\"{}", &open[..n], &open[n..]) } });
            last = c.from + open.len();
        }
    }
    let x = (out + &x[last..]).replace('\u{1}', "");
    let names = |local: &str, key: &str, v: &str| match key {
        "ref" | "sqref" | "activeCell" | "topLeftCell" if local != "table" || key == "ref" => Some(range(v, gap)),
        "location" => moved(v, &name, false, gap).ok(),
        "min" | "max" if local == "col" && !gap.row => v.parse::<usize>().ok().map(|n| (if n > gap.at { n + 1 } else { n }).min(16384).to_string()),
        _ => None,
    };
    // Conditional rules, lists to choose from and small charts in cells.
    let formula = ["f", "formula", "formula1", "formula2"];
    let x = or!(map(&x, &names, &mut |n, t| if n == "sqref" { Ok(Some(range(t, gap))) } else if formula.contains(&n) { moved(t, &name, true, gap).map(Some) } else { Ok(None) }));
    let x = match tags(&x).find(|t| t.local() == "dimension") { Some(t) if t.empty => format!("{}{}", &x[..t.from], &x[t.to..]), _ => x };
    pack.set(&path, x);
    for t in tables { let text = pack.get(&t)?.unwrap_or_default(); let new = or!(map(&text, &names, &mut |n, v| if n == "calculatedColumnFormula" || n == "totalsRowFormula" { moved(v, &name, false, gap).map(Some) } else { Ok(None) })); pack.set(&t, new) }
    // Every other sheet, the names of the file, and every chart.
    for (n, p) in sheets.iter().filter(|s| s.1 != path) { let _ = n; let text = pack.get(p)?.unwrap_or_default(); let new = or!(map(&text, &|_, k, v| if k == "location" { moved(v, &name, false, gap).ok() } else { None }, &mut |n, v| if formula.contains(&n) { moved(v, &name, false, gap).map(Some) } else { Ok(None) })); if new != text { pack.set(p, new) } }
    let book = pack.get("xl/workbook.xml")?.unwrap_or_default();
    pack.set("xl/workbook.xml", or!(map(&book, &|_, _, _| None, &mut |n, v| if n == "definedName" { moved(v, &name, false, gap).map(Some) } else { Ok(None) })));
    for n in pack.names().into_iter().filter(|n| n.starts_with("xl/charts/chart") && n.ends_with(".xml")) { let text = pack.get(&n)?.unwrap_or_default(); let new = or!(map(&text, &|_, _, _| None, &mut |n, v| if n == "f" { moved(v, &name, false, gap).map(Some) } else { Ok(None) })); if new != text { pack.set(&n, new) } }
    // Pictures and charts stay beside the cells they stood on.
    for (_, d) in own.iter().filter(|k| k.0 == "drawing") {
        let text = pack.get(d)?.unwrap_or_default();
        let key = if gap.row { "row" } else { "col" };
        let new = or!(map(&text, &|_, _, _| None, &mut |n, v| Ok(if n == key { v.trim().parse::<usize>().ok().filter(|v| *v >= gap.at).map(|v| (v + 1).to_string()) } else { None })));
        pack.set(d, new);
    }
    Ok(Ok(if gap.row { format!("{name}: + {}", gap.at + 1) } else { format!("{name}: + {}", column(gap.at)) }))
}
/// Adds a part to the list of kinds, by its name or by its ending.
pub(super) fn kind(pack: &mut Pack, key: &str, value: &str, kind: &str) -> R<()> {
    let x = pack.get("[Content_Types].xml")?.ok_or("DOCUMENT_UNREADABLE")?;
    let list = if key == "Extension" { "Default" } else { "Override" };
    if tags(&x).any(|t| t.local() == list && get(&t, key).is_some_and(|v| v.eq_ignore_ascii_case(value))) { return Ok(()) }
    let root = tags(&x).find(|t| t.local() == "Types" && !t.close).ok_or("DOCUMENT_UNREADABLE")?;
    let p = root.name.strip_suffix("Types").unwrap_or("").to_owned();
    let new = format!("{}<{p}{list} {key}=\"{}\" ContentType=\"{kind}\"/>{}", &x[..root.to], esc(value), &x[root.to..]);
    pack.set("[Content_Types].xml", new);
    Ok(())
}
const LINK: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
/// A new relation of a part; its number.
pub(super) fn related(pack: &mut Pack, path: &str, what: &str, target: &str) -> R<String> {
    let (dir, file) = path.rsplit_once('/').unwrap_or(("", path));
    let at = format!("{dir}/_rels/{file}.rels");
    let x = pack.get(&at)?.unwrap_or_else(|| "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"></Relationships>".into());
    let used: Vec<String> = tags(&x).filter_map(|t| get(&t, "Id")).collect();
    let id = (1..).map(|n| format!("rId{n}")).find(|i| !used.contains(i)).unwrap_or_default();
    let root = tags(&x).find(|t| t.local() == "Relationships" && !t.close).ok_or("DOCUMENT_UNREADABLE")?;
    let p = root.name.strip_suffix("Relationships").unwrap_or("").to_owned();
    let one = format!("<{p}Relationship Id=\"{id}\" Type=\"{LINK}/{what}\" Target=\"{}\"/>", esc(target));
    let new = if root.empty { format!("{}>{one}</{}>{}", x[..root.to].trim_end_matches('>').trim_end_matches('/'), root.name, &x[root.to..]) } else { let e = x.rfind(&format!("</{}>", root.name)).ok_or("DOCUMENT_UNREADABLE")?; format!("{}{one}{}", &x[..e], &x[e..]) };
    pack.set(&at, new);
    Ok(id)
}
fn free(pack: &Pack, start: &str, end: &str) -> String { let all = pack.names(); (1..).map(|n| format!("{start}{n}{end}")).find(|n| !all.contains(n)).unwrap_or_default() }
/// Puts the bytes of a picture into the file; the relation to it.
pub(super) fn media(pack: &mut Pack, path: &str, folder: &str, bytes: &[u8], ext: &str) -> R<String> {
    let at = free(pack, &format!("{folder}/media/dakzo"), &format!(".{ext}"));
    pack.add(&at, bytes.to_vec());
    kind(pack, "Extension", ext, &format!("image/{ext}"))?;
    // From the folder of the part to the picture beside or above it.
    let from = path.rsplit_once('/').map_or("", |p| p.0);
    let target = if from == folder { at[folder.len() + 1..].to_owned() } else { format!("../{}", &at[folder.len() + 1..]) };
    related(pack, path, "image", &target)
}
pub(super) fn sheet(pack: &mut Pack, sheets: &mut Vec<(String, String)>, name: &str) -> R<Told> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 31 || name.contains(['[', ']', ':', '*', '?', '/', '\\']) || name.starts_with('\'') || name.ends_with('\'') { return Ok(Err("The name of a sheet has up to 31 letters and none of [ ] : * ? / \\.".into())) }
    if sheets.iter().any(|s| s.0.to_lowercase() == name.to_lowercase()) { return Ok(Err(format!("There is already a sheet “{name}”."))) }
    let book = pack.get("xl/workbook.xml")?.ok_or("DOCUMENT_UNREADABLE")?;
    if tags(&book).any(|t| t.local() == "workbookProtection" && get(&t, "lockStructure").is_some_and(|v| v == "1" || v == "true")) { return Ok(Err("The sheets of this file are protected. Its owner has to remove the protection first.".into())) }
    let path = free(pack, "xl/worksheets/sheet", ".xml");
    pack.add(&path, format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:r=\"{LINK}\"><sheetFormatPr defaultRowHeight=\"15\"/><sheetData/></worksheet>").into_bytes());
    kind(pack, "PartName", &format!("/{path}"), "application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml")?;
    let rel = related(pack, "xl/workbook.xml", "worksheet", &path[3..])?;
    let id = tags(&book).filter(|t| t.local() == "sheet").filter_map(|t| get(&t, "sheetId")?.parse::<u32>().ok()).max().unwrap_or(0) + 1;
    let end = tags(&book).find(|t| t.local() == "sheets" && t.close).ok_or("DOCUMENT_UNREADABLE")?;
    let p = end.name.strip_suffix("sheets").unwrap_or("");
    let new = format!("{}<{p}sheet xmlns:r=\"{LINK}\" name=\"{}\" sheetId=\"{id}\" r:id=\"{rel}\"/>{}", &book[..end.from], esc(name), &book[end.from..]);
    pack.set("xl/workbook.xml", new);
    sheets.push((name.into(), path));
    Ok(Ok(format!("+ {name}")))
}
/// The cells a text such as `B2:C9` names.
fn area(t: &str) -> Option<((usize, usize), (usize, usize))> {
    let (a, b) = t.trim().split_once(':').unwrap_or((t.trim(), t.trim()));
    let (a, b) = (place(a)?, place(b)?);
    (a.0 <= b.0 && a.1 <= b.1 && (b.0 - a.0 + 1) * (b.1 - a.1 + 1) <= 5000).then_some((a, b))
}
pub(super) fn look(pack: &mut Pack, path: &str, at: &str, style: &str) -> R<Told> {
    let look = match looks::read(style) { Ok(l) => l, Err(why) => return Ok(Err(why)) };
    if look.style.is_some() { return Ok(Err("Headings and titles are styles of Word. In Excel use bold and a size, such as “bold, 14 pt”.".into())) }
    let Some((a, b)) = area(at) else { return Ok(Err("“cell” is one cell such as B4 or an area such as B2:C9, with up to 5000 cells.".into())) };
    let mut x = pack.get(path)?.ok_or("DOCUMENT_UNREADABLE")?;
    let mut styles = pack.get("xl/styles.xml")?.ok_or("DOCUMENT_UNREADABLE")?;
    let mut known: std::collections::HashMap<usize, usize> = Default::default();
    if tags(&x).any(|t| t.local() == "sheetProtection" && !t.close && get(&t, "sheet").is_some_and(|v| v == "1" || v == "true")) { return Ok(Err("This sheet is protected. Its owner has to remove the protection first.".into())) }
    let info = Book { shared: vec![], late: false };
    let inside = |c: usize, y: usize| (a.0..=b.0).contains(&c) && (a.1..=b.1).contains(&y);
    let there: std::collections::HashSet<(usize, usize)> = grid(&x).ok_or("DOCUMENT_UNREADABLE")?.rows.iter().flat_map(|r| r.cells.iter().map(|c| (c.x, r.y))).collect();
    let empty: Vec<(usize, usize)> = (a.1..=b.1).flat_map(|y| (a.0..=b.0).map(move |c| (c, y))).filter(|p| !there.contains(p)).collect();
    if empty.len() > 500 { return Ok(Err("Most of these cells are empty. Choose the area that holds something.".into())) }
    for at in empty { match cell(&x, at, "", &[], &info) { Ok(t) => x = t.0, Err(why) => return Ok(Err(why)) } }
    let (mut out, mut last) = (String::new(), 0);
    for r in grid(&x).ok_or("DOCUMENT_UNREADABLE")?.rows { for c in r.cells.iter().filter(|c| inside(c.x, r.y)) {
        let base = c.style.as_deref().and_then(|s| s.parse().ok()).unwrap_or(0);
        let n = match known.get(&base) { Some(n) => *n, None => { let Some((t, n)) = look.cell(&styles, base) else { return Err("DOCUMENT_UNREADABLE") }; styles = t; known.insert(base, n); n } };
        let t = tags(&x[c.from..c.to]).next().ok_or("DOCUMENT_UNREADABLE")?;
        let open = &x[c.from..c.from + t.to];
        out.push_str(&x[last..c.from]);
        out.push_str(&match &c.style { Some(s) => open.replacen(&format!(" s=\"{s}\""), &format!(" s=\"{n}\""), 1), None => { let i = 1 + t.name.len(); format!("{} s=\"{n}\"{}", &open[..i], &open[i..]) } });
        last = c.from + t.to;
    } }
    let x = out + &x[last..];
    pack.set(path, x);
    pack.set("xl/styles.xml", styles);
    Ok(Ok(format!("{at}: {style}")))
}
const TAIL: [&str; 7] = ["legacyDrawing", "legacyDrawingHF", "picture", "oleObjects", "controls", "webPublishItems", "tableParts"];
pub(super) fn picture(pack: &mut Pack, path: &str, at: &str, name: &str, bytes: &[u8], width: Option<f64>) -> R<Told> {
    let Some((col, row)) = place(at.trim()) else { return Ok(Err("“cell” is the cell where the picture begins, such as E2.".into())) };
    let Some((ext, w, h)) = looks::picture(bytes) else { return Ok(Err(format!("“{name}” is no PNG, JPEG or GIF picture."))) };
    let had = relations(pack, path)?.into_iter().find(|r| r.0 == "drawing").map(|r| r.1);
    let drawing = match had { Some(d) => d, None => {
        let d = free(pack, "xl/drawings/drawing", ".xml");
        pack.add(&d, b"<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<xdr:wsDr xmlns:xdr=\"http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\"></xdr:wsDr>".to_vec());
        kind(pack, "PartName", &format!("/{d}"), "application/vnd.openxmlformats-officedocument.drawing+xml")?;
        let id = related(pack, path, "drawing", &format!("../{}", &d[3..]))?;
        let x = pack.get(path)?.ok_or("DOCUMENT_UNREADABLE")?;
        let root = tags(&x).find(|t| t.local() == "worksheet" && !t.close).ok_or("DOCUMENT_UNREADABLE")?;
        let p = root.name.strip_suffix("worksheet").unwrap_or("");
        // Its place is fixed: behind the page settings, before the tables.
        let mut deep = 0;
        let before = tags(&x).find(|t| { let top = deep == 1; if t.close { deep -= 1 } else if !t.empty { deep += 1 } top && !t.close && (TAIL.contains(&t.local()) || t.local() == "extLst") }).map_or_else(|| x.rfind(&format!("</{}>", root.name)), |t| Some(t.from)).ok_or("DOCUMENT_UNREADABLE")?;
        let new = format!("{}<{p}drawing xmlns:r=\"{LINK}\" r:id=\"{id}\"/>{}", &x[..before], &x[before..]);
        pack.set(path, new);
        d
    } };
    let rel = media(pack, &drawing, "xl", bytes, ext)?;
    let x = pack.get(&drawing)?.ok_or("DOCUMENT_UNREADABLE")?;
    let id = tags(&x).filter(|t| t.local() == "cNvPr").filter_map(|t| get(&t, "id")?.parse::<u32>().ok()).max().unwrap_or(0) + 1;
    let root = tags(&x).find(|t| t.local() == "wsDr" && !t.close).ok_or("DOCUMENT_UNREADABLE")?;
    let size = looks::sized((w, h), width, 40.0);
    let one = format!("<xdr:oneCellAnchor xmlns:xdr=\"http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"{LINK}\"><xdr:from><xdr:col>{col}</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>{}</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from><xdr:ext cx=\"{}\" cy=\"{}\"/><xdr:pic>{}</xdr:pic><xdr:clientData/></xdr:oneCellAnchor>", row - 1, size.0, size.1, looks::drawn(&rel, id, name, size, "xdr"));
    let new = if root.empty { format!("{}>{one}</{}>{}", x[..root.to].trim_end_matches('>').trim_end_matches('/'), root.name, &x[root.to..]) } else { let e = x.rfind(&format!("</{}>", root.name)).ok_or("DOCUMENT_UNREADABLE")?; format!("{}{one}{}", &x[..e], &x[e..]) };
    pack.set(&drawing, new);
    Ok(Ok(format!("{}: + {name}", at.trim())))
}
/// Writes lines such as `Tea | 4` below the last line that holds anything.
pub(super) fn lines(x: &str, text: &str) -> Option<Vec<((usize, usize), String)>> {
    let g = grid(x)?;
    let used = |r: &super::amend::Row| r.cells.iter().filter(|c| !x[c.body.0..c.body.1].trim().is_empty()).map(|c| c.x).min();
    let last = g.rows.iter().filter(|r| used(r).is_some()).max_by_key(|r| r.y);
    let (y, first) = last.map_or((0, 0), |r| (r.y, used(r).unwrap_or(0)));
    Some(text.lines().map(str::trim).filter(|l| !l.is_empty()).enumerate().flat_map(|(n, l)| l.trim_matches('|').split('|').map(|c| c.trim().to_owned()).enumerate().filter(|c| !c.1.is_empty()).map(move |(i, c)| ((first + i, y + 1 + n), c)).collect::<Vec<_>>()).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_formula_moves_along_and_nothing_else_in_it_changes() {
        let c = Gap { row: false, at: 2 };
        let go = |f: &str| moved(f, "My Costs", true, c).unwrap();
        assert_eq!(go("SUM(B2:C9)+$C$4*D1&\"C4\""), "SUM(B2:D9)+$D$4*E1&\"C4\"");
        assert_eq!(go("Other!C3+'My Costs'!C3+'My Costs'!C:D"), "Other!C3+'My Costs'!D3+'My Costs'!D:E");
        assert_eq!(go("LOG10(C1)+C_total+Table1[C1]+SUM(3:4)+ABC"), "LOG10(D1)+C_total+Table1[C1]+SUM(3:4)+ABC");
        assert_eq!(moved("My!C3+C3", "My", false, c).unwrap(), "My!D3+C3");
        assert_eq!(moved("SUM(A3:A5)+$A$4+A2", "x", true, Gap { row: true, at: 3 }).unwrap(), "SUM(A3:A6)+$A$5+A2");
        assert_eq!(moved("SUM(3:5)", "x", true, Gap { row: true, at: 3 }).unwrap(), "SUM(3:6)");
        assert!(moved("SUM(A:B!C1)", "x", true, c).is_err() && moved("SUM('A:B'!C1)", "x", true, c).is_err() && moved("INDIRECT(\"C1\")", "x", true, c).is_err());
        assert_eq!(range("A1:C3 E5 $C$1", c), "A1:D3 F5 $D$1");
    }
    #[test]
    fn shared_formulas_are_written_out_for_each_cell() {
        let x = "<worksheet><sheetData><row r=\"2\"><c r=\"B2\"><f t=\"shared\" ref=\"B2:B3\" si=\"0\">A2*$A$1</f><v>1</v></c></row><row r=\"3\"><c r=\"B3\"><f t=\"shared\" si=\"0\"/><v>2</v></c></row></sheetData></worksheet>";
        assert_eq!(unshared(x).unwrap(), "<worksheet><sheetData><row r=\"2\"><c r=\"B2\"><f>A2*$A$1</f><v>1</v></c></row><row r=\"3\"><c r=\"B3\"><f>A3*$A$1</f><v>2</v></c></row></sheetData></worksheet>");
    }
}
