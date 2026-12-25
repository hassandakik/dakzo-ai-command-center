//! Writes Word and Excel files from the plain text a model or the owner gives:
//! Markdown for .docx, comma-separated lines for .xlsx. No macros, no links to
//! other files; only simple formulas are written as formulas.
use super::store::R;
use std::io::{Cursor, Write};

pub(super) fn wanted(name: &str) -> bool { let n = name.to_ascii_lowercase(); n.ends_with(".docx") || n.ends_with(".xlsx") }
pub(super) fn make(name: &str, content: &str) -> R<Vec<u8>> {
    if content.trim().is_empty() || content.len() > 2_000_000 { return Err("OFFICE_REJECTED") }
    if name.to_ascii_lowercase().ends_with(".docx") { word(content) } else { excel(content) }
}
const HEAD: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
pub(super) fn esc(t: &str) -> String {
    let mut out = String::with_capacity(t.len());
    // Characters XML does not allow would make the file unreadable.
    for c in t.chars() { match c { '&' => out.push_str("&amp;"), '<' => out.push_str("&lt;"), '>' => out.push_str("&gt;"), '"' => out.push_str("&quot;"), c if c < ' ' && c != '\t' && c != '\n' || matches!(c, '\u{fffe}' | '\u{ffff}') => {} c => out.push(c) } }
    out
}
fn pack(parts: &[(String, String)]) -> R<Vec<u8>> {
    let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, text) in parts {
        z.start_file(name.as_str(), zip::write::SimpleFileOptions::default()).map_err(|_| "OFFICE_REJECTED")?;
        z.write_all(text.as_bytes()).map_err(|_| "OFFICE_REJECTED")?;
    }
    Ok(z.finish().map_err(|_| "OFFICE_REJECTED")?.into_inner())
}
fn rels(list: &[(&str, String)]) -> String { format!("{HEAD}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{}</Relationships>", list.iter().enumerate().map(|(n, (kind, to))| format!("<Relationship Id=\"rId{}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/{kind}\" Target=\"{to}\"/>", n + 1)).collect::<String>()) }
fn types(list: &[(String, &str)]) -> String { format!("{HEAD}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/>{}</Types>", list.iter().map(|(p, t)| format!("<Override PartName=\"/{p}\" ContentType=\"application/vnd.openxmlformats-officedocument.{t}+xml\"/>")).collect::<String>()) }

/// Arabic and Hebrew text runs from the right.
fn rtl(t: &str) -> bool { t.chars().find(|c| c.is_alphabetic()).is_some_and(|c| matches!(c, '\u{590}'..='\u{8ff}' | '\u{fb1d}'..='\u{fdff}' | '\u{fe70}'..='\u{feff}')) }
/// Bold, italic and code inside one line; every other mark stays as written.
fn runs(text: &str, bold: bool) -> String {
    let (mut out, mut rest, side) = (String::new(), text, if rtl(text) { "<w:rtl/>" } else { "" });
    let run = |t: &str, style: &str| if t.is_empty() { String::new() } else { format!("<w:r><w:rPr>{}{style}{side}</w:rPr><w:t xml:space=\"preserve\">{}</w:t></w:r>", if bold { "<w:b/>" } else { "" }, esc(t)) };
    while !rest.is_empty() {
        let next = [("**", "<w:b/>"), ("`", "<w:rFonts w:ascii=\"Consolas\" w:hAnsi=\"Consolas\"/>"), ("*", "<w:i/>")].into_iter().filter_map(|(m, s)| {
            let from = rest.find(m)?;
            let body = from + m.len();
            let to = rest[body..].find(m)? + body;
            (to > body && !rest[body..].starts_with(' ')).then_some((from, body, to, m.len(), s))
        }).min_by_key(|x| x.0);
        let Some((from, body, to, len, style)) = next else { break };
        out.push_str(&run(&rest[..from], ""));
        out.push_str(&run(&rest[body..to], style));
        rest = &rest[to + len..];
    }
    out + &run(rest, "")
}
fn paragraph(text: &str, style: &str, extra: &str) -> String { format!("<w:p><w:pPr>{}{}{extra}</w:pPr>{}</w:p>", if style.is_empty() { String::new() } else { format!("<w:pStyle w:val=\"{style}\"/>") }, if rtl(text) { "<w:bidi/>" } else { "" }, runs(text, false)) }
fn cells(line: &str) -> Vec<String> { line.trim().trim_start_matches('|').trim_end_matches('|').split('|').map(|c| c.trim().to_owned()).collect() }
fn word(text: &str) -> R<Vec<u8>> {
    let lines: Vec<&str> = text.lines().collect();
    let (mut body, mut n, mut code) = (String::new(), 0, false);
    while n < lines.len() {
        let (line, t) = (lines[n], lines[n].trim());
        n += 1;
        if t.starts_with("```") { code = !code; continue }
        if code { body.push_str(&format!("<w:p><w:pPr><w:spacing w:after=\"0\"/></w:pPr><w:r><w:rPr><w:rFonts w:ascii=\"Consolas\" w:hAnsi=\"Consolas\"/></w:rPr><w:t xml:space=\"preserve\">{}</w:t></w:r></w:p>", esc(line))); continue }
        if t.is_empty() { continue }
        let level = t.chars().take_while(|c| *c == '#').count();
        if (1..=6).contains(&level) && t[level..].starts_with(' ') { body.push_str(&paragraph(t[level..].trim(), &format!("Heading{}", level.min(3)), "")); continue }
        // A table is a line of cells followed by a line of dashes.
        if t.starts_with('|') && lines.get(n).is_some_and(|l| l.contains('-') && l.trim().chars().all(|c| "|-: ".contains(c))) {
            let mut rows = vec![cells(t)];
            n += 1;
            while let Some(l) = lines.get(n).filter(|l| l.trim().starts_with('|')) { rows.push(cells(l)); n += 1 }
            let wide = rows[0].len();
            let side = |s: &str| format!("<w:{s} w:val=\"single\" w:sz=\"4\" w:color=\"999999\"/>");
            body.push_str(&format!("<w:tbl><w:tblPr><w:tblW w:w=\"5000\" w:type=\"pct\"/><w:tblBorders>{}</w:tblBorders></w:tblPr><w:tblGrid>{}</w:tblGrid>", ["top", "left", "bottom", "right", "insideH", "insideV"].map(side).concat(), "<w:gridCol/>".repeat(wide)));
            for (at, row) in rows.iter().enumerate() { body.push_str(&format!("<w:tr>{}</w:tr>", (0..wide).map(|c| { let v = row.get(c).map_or("", String::as_str); format!("<w:tc><w:tcPr/><w:p>{}{}</w:p></w:tc>", if rtl(v) { "<w:pPr><w:bidi/></w:pPr>" } else { "" }, runs(v, at == 0)) }).collect::<String>())) }
            body.push_str("</w:tbl><w:p/>");
            continue;
        }
        let deep = (line.len() - line.trim_start().len()).min(12) / 2;
        let indent = format!("<w:ind w:start=\"{}\" w:hanging=\"280\"/>", 360 * (deep + 1));
        if let Some(item) = ["- ", "* ", "+ "].iter().find_map(|m| t.strip_prefix(m)) { body.push_str(&paragraph(&format!("•  {item}"), "", &indent)); continue }
        if t.split_once(['.', ')']).is_some_and(|(a, b)| !a.is_empty() && a.len() < 4 && a.bytes().all(|c| c.is_ascii_digit()) && b.starts_with(' ')) { body.push_str(&paragraph(t, "", &indent)); continue }
        body.push_str(&paragraph(t, "", ""));
    }
    let heading = |n: u8, size: u8| format!("<w:style w:type=\"paragraph\" w:styleId=\"Heading{n}\"><w:name w:val=\"heading {n}\"/><w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/><w:pPr><w:keepNext/><w:spacing w:before=\"240\" w:after=\"80\"/><w:outlineLvl w:val=\"{}\"/></w:pPr><w:rPr><w:b/><w:sz w:val=\"{size}\"/></w:rPr></w:style>", n - 1);
    let space = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"";
    pack(&[("[Content_Types].xml".into(), types(&[("word/document.xml".into(), "wordprocessingml.document.main"), ("word/styles.xml".into(), "wordprocessingml.styles")])),
        ("_rels/.rels".into(), rels(&[("officeDocument", "word/document.xml".into())])), ("word/_rels/document.xml.rels".into(), rels(&[("styles", "styles.xml".into())])),
        ("word/styles.xml".into(), format!("{HEAD}<w:styles {space}><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii=\"Calibri\" w:hAnsi=\"Calibri\" w:cs=\"Arial\"/><w:sz w:val=\"22\"/><w:szCs w:val=\"22\"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after=\"120\"/></w:pPr></w:pPrDefault></w:docDefaults><w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Normal\"><w:name w:val=\"Normal\"/></w:style>{}{}{}</w:styles>", heading(1, 32), heading(2, 28), heading(3, 24))),
        ("word/document.xml".into(), format!("{HEAD}<w:document {space}><w:body>{body}<w:sectPr/></w:body></w:document>"))])
}
/// Cells of one line; quotes may hold separators and line breaks.
fn table(text: &str) -> Vec<Vec<String>> {
    let first = text.lines().next().unwrap_or("");
    let split = [',', ';', '\t'].into_iter().max_by_key(|c| (first.matches(*c).count(), *c == ',')).unwrap_or(',');
    let (mut rows, mut row, mut cell, mut quoted) = (Vec::new(), Vec::new(), String::new(), false);
    let mut all = text.chars().peekable();
    while let Some(c) = all.next() {
        match c {
            '"' if quoted => if all.peek() == Some(&'"') { cell.push('"'); all.next(); } else { quoted = false },
            '"' if cell.trim().is_empty() => { cell.clear(); quoted = true }
            c if c == split && !quoted => row.push(std::mem::take(&mut cell)),
            '\r' if !quoted => {}
            '\n' if !quoted => { row.push(std::mem::take(&mut cell)); rows.push(std::mem::take(&mut row)) }
            c => cell.push(c),
        }
    }
    if !cell.is_empty() || !row.is_empty() { row.push(cell); rows.push(row) }
    rows
}
pub(super) fn column(mut n: usize) -> String { let mut s = String::new(); loop { s.insert(0, (b'A' + (n % 26) as u8) as char); if n < 26 { return s } n = n / 26 - 1 } }
/// Only sums and the like over cells of the same sheet; anything else is text.
pub(super) fn formula(t: &str) -> Option<&str> {
    let f = t.strip_prefix('=')?;
    let ok = !f.is_empty() && f.len() < 300 && f.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || " +-*/(),.:$<>=".contains(c));
    let named = f.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| w.starts_with(|c: char| c.is_ascii_alphabetic()) && !w.ends_with(|c: char| c.is_ascii_digit()));
    (ok && named.clone().all(|w| w.len() <= 3 && f.contains(':') && !f.contains(&format!("{w}(")) || ["SUM", "AVERAGE", "MIN", "MAX", "COUNT", "COUNTA", "IF", "ROUND", "ABS"].contains(&w))).then_some(f)
}
pub(super) fn number(t: &str) -> bool {
    let d = t.strip_prefix('-').unwrap_or(t);
    // A leading zero or many digits means a code, a phone or a card number.
    d.len() <= 15 && d.starts_with(|c: char| c.is_ascii_digit()) && !d.ends_with('.') && !(d.len() > 1 && d.starts_with('0') && !d.starts_with("0.")) && d.chars().all(|c| c.is_ascii_digit() || c == '.') && d.matches('.').count() <= 1
}
fn excel(text: &str) -> R<Vec<u8>> {
    // Further sheets begin with a line such as: --- Costs ---
    let mut sheets: Vec<(String, String)> = Vec::new();
    for line in text.lines() {
        let title = line.trim().strip_prefix("--- ").and_then(|l| l.strip_suffix(" ---")).map(|t| t.chars().filter(|c| !"[]:*?/\\'".contains(*c)).take(31).collect::<String>());
        match title { Some(t) if !t.trim().is_empty() => sheets.push((t.trim().to_owned(), String::new())), _ => { if sheets.is_empty() { if line.trim().is_empty() { continue } sheets.push(("Sheet 1".into(), String::new())) } if let Some(s) = sheets.last_mut() { s.1.push_str(line); s.1.push('\n') } } }
    }
    let names: std::collections::BTreeSet<String> = sheets.iter().map(|s| s.0.to_lowercase()).collect();
    if sheets.is_empty() || sheets.len() > 50 || names.len() != sheets.len() { return Err("OFFICE_REJECTED") }
    let space = "xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"";
    let mut parts = Vec::new();
    for (n, (_, csv)) in sheets.iter().enumerate() {
        let rows = table(csv);
        if rows.len() > 100_000 || rows.iter().any(|r| r.len() > 1000) { return Err("OFFICE_REJECTED") }
        let data: String = rows.iter().enumerate().map(|(y, row)| format!("<row r=\"{}\">{}</row>", y + 1, row.iter().enumerate().filter(|(_, c)| !c.is_empty()).map(|(x, c)| {
            let (at, t, head) = (format!("{}{}", column(x), y + 1), c.trim(), if y == 0 && rows.len() > 1 { " s=\"1\"" } else { "" });
            if let Some(f) = formula(t) { format!("<c r=\"{at}\"><f>{}</f></c>", esc(f)) } else if number(t) { format!("<c r=\"{at}\"{head}><v>{t}</v></c>") } else { format!("<c r=\"{at}\"{head} t=\"inlineStr\"><is><t xml:space=\"preserve\">{}</t></is></c>", esc(c)) }
        }).collect::<String>())).collect();
        let right = rows.iter().flatten().find(|c| c.chars().any(char::is_alphabetic)).is_some_and(|c| rtl(c));
        parts.push((format!("xl/worksheets/sheet{}.xml", n + 1), format!("{HEAD}<worksheet {space}><sheetViews><sheetView workbookViewId=\"0\"{}/></sheetViews><sheetFormatPr defaultRowHeight=\"15\"/><cols><col min=\"1\" max=\"{}\" width=\"18\" customWidth=\"1\"/></cols><sheetData>{data}</sheetData></worksheet>", if right { " rightToLeft=\"1\"" } else { "" }, rows.iter().map(Vec::len).max().unwrap_or(1).max(1))));
    }
    let mut kinds = vec![("xl/workbook.xml".to_owned(), "spreadsheetml.sheet.main"), ("xl/styles.xml".to_owned(), "spreadsheetml.styles")];
    kinds.extend(parts.iter().map(|p| (p.0.clone(), "spreadsheetml.worksheet")));
    let mut links: Vec<(&str, String)> = (1..=sheets.len()).map(|n| ("worksheet", format!("worksheets/sheet{n}.xml"))).collect();
    links.push(("styles", "styles.xml".into()));
    let list: String = sheets.iter().enumerate().map(|(n, s)| format!("<sheet name=\"{}\" sheetId=\"{}\" r:id=\"rId{}\"/>", esc(&s.0), n + 1, n + 1)).collect();
    let mut all = vec![("[Content_Types].xml".to_owned(), types(&kinds)), ("_rels/.rels".into(), rels(&[("officeDocument", "xl/workbook.xml".into())])), ("xl/_rels/workbook.xml.rels".into(), rels(&links)),
        ("xl/workbook.xml".into(), format!("{HEAD}<workbook {space} xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><bookViews><workbookView/></bookViews><sheets>{list}</sheets><calcPr calcId=\"0\" fullCalcOnLoad=\"1\"/></workbook>")),
        ("xl/styles.xml".into(), format!("{HEAD}<styleSheet {space}><fonts count=\"2\"><font><sz val=\"11\"/><name val=\"Calibri\"/></font><font><b/><sz val=\"11\"/><name val=\"Calibri\"/></font></fonts><fills count=\"2\"><fill><patternFill patternType=\"none\"/></fill><fill><patternFill patternType=\"gray125\"/></fill></fills><borders count=\"1\"><border><left/><right/><top/><bottom/><diagonal/></border></borders><cellStyleXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/></cellStyleXfs><cellXfs count=\"2\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\"/><xf numFmtId=\"0\" fontId=\"1\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyFont=\"1\"/></cellXfs></styleSheet>"))];
    all.extend(parts);
    pack(&all)
}
#[cfg(test)]
mod tests {
    use super::*;
    use super::super::documents;
    #[test]
    fn a_written_document_is_read_back_with_its_words_in_order() {
        let b = make("A.docx", "# Plan\n\nBuy **milk** & `tea` for 2 * 3 < 7.\n\n- one\n  - two\n\n| Name | Price |\n|---|---|\n| شاي | 4 |\n\n```\na <b>\n```\n").unwrap();
        let t = documents::text("A.docx", b).unwrap();
        for part in ["Plan\n", "Buy milk & tea for 2 * 3 < 7.\n", "•  one\n", "•  two\n", "Name", "شاي", "a <b>\n"] { assert!(t.contains(part), "{part}: {t}") }
    }
    #[test]
    fn a_written_sheet_keeps_text_numbers_and_only_harmless_formulas() {
        let b = make("A.xlsx", "Item,Price,Code\n\"Tea, green\",4.50,007\nSum,=SUM(B2:B2),\"=HYPERLINK(\"\"http://x\"\")\"\n--- Costs ---\nA;B\n1;-2\n").unwrap();
        let t = documents::text("A.xlsx", b).unwrap();
        for part in ["A1=Item\tB1=Price", "A2=Tea, green\tB2=4.50\tC2=007", "C3==HYPERLINK", "--- Sheet 2 ---\nA1=A\tB1=B", "A2=1\tB2=-2"] { assert!(t.contains(part), "{part}: {t}") }
        assert_eq!((formula("=SUM(A1:B2)*2"), formula("=A:A"), formula("=CMD|'x'"), formula("=WEBSERVICE(A1)"), column(27)), (Some("SUM(A1:B2)*2"), Some("A:A"), None, None, "AB".into()));
        assert_eq!(make("A.xlsx", "--- X ---\n1\n--- x ---\n2"), Err("OFFICE_REJECTED"));
    }
}
