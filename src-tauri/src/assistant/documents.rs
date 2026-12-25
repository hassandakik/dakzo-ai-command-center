//! Text from PDF, Word, Excel, PowerPoint and ZIP attachments. The files are
//! untrusted: every read is bounded and nothing inside them is ever executed.
use super::store::R;
use quick_xml::events::Event;
use std::{io::{Cursor, Read}, sync::mpsc, time::Duration};

/// Largest decompressed part, and largest text returned.
const PART: u64 = 32 * 1024 * 1024;
const TEXT: usize = 2_000_000;

pub(crate) fn readable(name: &str) -> bool { matches!(extension(name).as_str(), "pdf" | "docx" | "xlsx" | "pptx" | "zip") }
fn extension(name: &str) -> String { name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default() }

/// A separate process does the reading, so a hostile file can neither stop
/// DAKZO nor reach its data.
pub(crate) fn text(name: &str, bytes: Vec<u8>) -> R<String> { if cfg!(test) { here(name, bytes) } else { super::worker::document(name, &bytes) } }
/// Runs on its own thread so a hostile file cannot stall the worker.
pub(super) fn here(name: &str, bytes: Vec<u8>) -> R<String> {
    let kind = extension(name);
    let (tx, rx) = mpsc::channel();
    std::thread::Builder::new().name("dakzo-document".into()).spawn(move || { let _ = tx.send(extract(&kind, &bytes)); }).map_err(|_| "DOCUMENT_UNREADABLE")?;
    // A panic in a parser drops the sender and arrives here as an error.
    let mut text = rx.recv_timeout(Duration::from_secs(30)).map_err(|_| "DOCUMENT_UNREADABLE")??;
    if text.trim().is_empty() { return Err("DOCUMENT_HAS_NO_TEXT") }
    if text.len() > TEXT { text = super::files::clip(&text, TEXT) }
    Ok(text)
}
fn extract(kind: &str, bytes: &[u8]) -> R<String> {
    match kind {
        "pdf" => match pdf_extract::extract_text_from_mem(bytes) { Ok(text) if text.trim().is_empty() => super::scan::pages(bytes), r => r.map_err(|_| "DOCUMENT_UNREADABLE") },
        _ if super::scan::is_picture(&format!(".{kind}")) => super::scan::picture(bytes),
        "docx" => { let mut z = open(bytes)?; xml(&part(&mut z, "word/document.xml")?, &["t"], &["p", "br"], &["tab", "tc"]) }
        "pptx" => {
            let mut z = open(bytes)?;
            let mut out = String::new();
            for (n, name) in numbered(&z, "ppt/slides/slide").into_iter().enumerate() {
                out.push_str(&format!("\n--- Slide {} ---\n{}", n + 1, xml(&part(&mut z, &name)?, &["t"], &["p", "br"], &[])?));
                if out.len() > TEXT { break }
            }
            Ok(out)
        }
        "xlsx" => sheets(bytes),
        "zip" => archive(bytes),
        _ => Err("DOCUMENT_UNREADABLE"),
    }
}
type Zip<'a> = zip::ZipArchive<Cursor<&'a [u8]>>;
fn open(bytes: &[u8]) -> R<Zip<'_>> { zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| "DOCUMENT_UNREADABLE") }
fn part(z: &mut Zip, name: &str) -> R<Vec<u8>> {
    let mut out = Vec::new();
    z.by_name(name).map_err(|_| "DOCUMENT_UNREADABLE")?.take(PART + 1).read_to_end(&mut out).map_err(|_| "DOCUMENT_UNREADABLE")?;
    if out.len() as u64 > PART { Err("FILE_TOO_LARGE") } else { Ok(out) }
}
/// Parts named `<prefix><number>.xml`, in numeric order.
fn numbered(z: &Zip, prefix: &str) -> Vec<String> {
    let mut all: Vec<(u32, String)> = z.file_names().filter_map(|n| n.ok()).filter_map(|n| Some((n.strip_prefix(prefix)?.strip_suffix(".xml")?.parse().ok()?, n.to_string()))).collect();
    all.sort();
    all.into_iter().take(500).map(|(_, n)| n).collect()
}
pub(super) fn entity(name: &str) -> String {
    match name {
        "amp" => "&".into(), "lt" => "<".into(), "gt" => ">".into(), "quot" => "\"".into(), "apos" => "'".into(),
        _ => name.strip_prefix('#').and_then(|n| n.strip_prefix('x').map_or_else(|| n.parse().ok(), |h| u32::from_str_radix(h, 16).ok())).and_then(char::from_u32).map(String::from).unwrap_or_default(),
    }
}
/// Text of the `keep` elements; `line` elements end a line, `gap` ones add a tab.
fn xml(bytes: &[u8], keep: &[&str], line: &[&str], gap: &[&str]) -> R<String> {
    let mut reader = quick_xml::Reader::from_reader(bytes);
    let (mut out, mut inside) = (String::new(), 0usize);
    let is = |list: &[&str], name: &str| list.contains(&name);
    loop {
        match reader.read_event().map_err(|_| "DOCUMENT_UNREADABLE")? {
            Event::Start(e) if is(keep, e.local_name().as_ref()) => inside += 1,
            Event::Text(t) if inside > 0 => out.push_str(&t),
            Event::CData(t) if inside > 0 => out.push_str(&t),
            Event::GeneralRef(r) if inside > 0 => out.push_str(&entity(&r)),
            Event::End(e) => {
                let name = e.local_name();
                if is(keep, name.as_ref()) { inside = inside.saturating_sub(1) }
                if is(line, name.as_ref()) { out.push('\n') } else if is(gap, name.as_ref()) { out.push('\t') }
            }
            Event::Empty(e) => { let name = e.local_name(); if is(line, name.as_ref()) { out.push('\n') } else if is(gap, name.as_ref()) { out.push('\t') } }
            Event::Eof => return Ok(out),
            _ => {}
        }
        if out.len() > TEXT { return Ok(out) }
    }
}
fn sheets(bytes: &[u8]) -> R<String> {
    let mut z = open(bytes)?;
    // Shared strings: one per <si>, which may hold several styled runs.
    let shared: Vec<String> = match part(&mut z, "xl/sharedStrings.xml") { Ok(b) => xml(&b.iter().map(|c| if *c == b'\n' { b' ' } else { *c }).collect::<Vec<_>>(), &["t"], &["si"], &[])?.split('\n').map(str::to_owned).collect(), Err(_) => Vec::new() };
    let mut out = String::new();
    for (n, name) in numbered(&z, "xl/worksheets/sheet").into_iter().enumerate() {
        out.push_str(&format!("\n--- Sheet {} ---\n", n + 1));
        let data = part(&mut z, &name)?;
        let mut reader = quick_xml::Reader::from_reader(&data[..]);
        let (mut kind, mut value, mut inside, mut at) = (String::new(), String::new(), false, String::new());
        loop {
            match reader.read_event().map_err(|_| "DOCUMENT_UNREADABLE")? {
                Event::Start(e) => match e.local_name().as_ref() {
                    "c" => {
                        let get = |k: &str| e.try_get_attribute(k).ok().flatten().map(|a| a.value.into_owned()).unwrap_or_default();
                        (kind, at) = (get("t"), get("r"));
                        value.clear();
                    }
                    "v" | "t" => inside = true,
                    _ => {}
                },
                Event::Text(t) if inside => value.push_str(&t),
                Event::GeneralRef(r) if inside => value.push_str(&entity(&r)),
                Event::End(e) => match e.local_name().as_ref() {
                    "v" | "t" => inside = false,
                    "c" if !value.is_empty() => {
                        let shown = if kind == "s" { value.parse().ok().and_then(|i: usize| shared.get(i)).map_or("", String::as_str) } else { &value };
                        out.push_str(&format!("{at}={shown}\t"));
                    }
                    "row" => out.push('\n'),
                    _ => {}
                },
                Event::Eof => break,
                _ => {}
            }
            if out.len() > TEXT { return Ok(out) }
        }
    }
    Ok(out)
}
fn archive(bytes: &[u8]) -> R<String> {
    let mut z = open(bytes)?;
    let mut out = format!("Archive with {} entries:\n", z.len());
    let mut bodies = String::new();
    for i in 0..z.len().min(2000) {
        let Ok(f) = z.by_index(i) else { continue };
        let Ok(name) = f.name().map(|n| n.to_string()) else { continue };
        out.push_str(&format!("{name} ({} bytes)\n", f.size()));
        if f.is_dir() || f.size() > 200_000 || bodies.len() > TEXT / 2 || name.split(['/', '\\']).any(crate::development::project_access::secret_name) { continue }
        let mut data = Vec::new();
        if f.take(200_001).read_to_end(&mut data).is_err() || data.len() > 200_000 || data.contains(&0) { continue }
        if let Ok(text) = String::from_utf8(data) { bodies.push_str(&format!("\n--- {name} ---\n{text}\n")) }
    }
    Ok(out + &bodies)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    fn pack(files: &[(&str, &str)]) -> Vec<u8> {
        let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (n, t) in files { z.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap(); z.write_all(t.as_bytes()).unwrap() }
        z.finish().unwrap().into_inner()
    }
    #[test]
    fn office_documents_become_text() {
        let docx = pack(&[("word/document.xml", "<w:document xmlns:w='x'><w:p><w:r><w:t>Price &amp; tax</w:t></w:r></w:p><w:p><w:r><w:t>سعر &#233;</w:t></w:r></w:p></w:document>")]);
        assert_eq!(text("a.docx", docx).unwrap(), "Price & tax\nسعر é\n");
        let xlsx = pack(&[("xl/sharedStrings.xml", "<sst><si><t>Item</t></si><si><r><t>To</t></r><r><t>tal</t></r></si></sst>"),
            ("xl/worksheets/sheet1.xml", "<worksheet><sheetData><row><c r='A1' t='s'><v>0</v></c><c r='B1' t='s'><v>1</v></c></row><row><c r='A2'><v>4.5</v></c></row></sheetData></worksheet>")]);
        let t = text("b.xlsx", xlsx).unwrap();
        assert!(t.contains("A1=Item\tB1=Total\t\nA2=4.5"), "{t}");
        let pptx = pack(&[("ppt/slides/slide10.xml", "<p><a:p xmlns:a='x'><a:t>ten</a:t></a:p></p>"), ("ppt/slides/slide2.xml", "<p><a:p xmlns:a='x'><a:t>two</a:t></a:p></p>")]);
        let t = text("c.pptx", pptx).unwrap();
        assert!(t.find("two") < t.find("ten"), "{t}");
    }
    #[test]
    fn archives_list_everything_but_skip_secret_and_binary_files() {
        let t = text("a.zip", pack(&[("src/a.txt", "hello"), (".env", "TOKEN=abc"), ("b.bin", "\0\0")])).unwrap();
        assert!(t.contains("--- src/a.txt ---\nhello") && t.contains(".env (") && !t.contains("TOKEN"), "{t}");
    }
    #[test]
    fn damaged_documents_are_refused_without_stopping_the_app() {
        for name in ["a.pdf", "a.docx", "a.xlsx", "a.zip"] { assert_eq!(text(name, b"%PDF-1.4 broken".to_vec()), Err("DOCUMENT_UNREADABLE"), "{name}") }
    }
    #[test]
    fn a_simple_pdf_is_read() {
        let stream = "BT /F1 12 Tf 20 100 Td (Invoice total 42) Tj ET";
        let objects = ["<</Type/Catalog/Pages 2 0 R>>".to_owned(), "<</Type/Pages/Kids[3 0 R]/Count 1>>".into(),
            "<</Type/Page/Parent 2 0 R/MediaBox[0 0 300 200]/Contents 4 0 R/Resources<</Font<</F1 5 0 R>>>>>>".into(),
            format!("<</Length {}>>stream\n{stream}\nendstream", stream.len()), "<</Type/Font/Subtype/Type1/BaseFont/Helvetica/Encoding/WinAnsiEncoding>>".into()];
        let (mut pdf, mut at) = (String::from("%PDF-1.4\n"), Vec::new());
        for (i, o) in objects.iter().enumerate() { at.push(pdf.len()); pdf.push_str(&format!("{} 0 obj\n{o}\nendobj\n", i + 1)) }
        let start = pdf.len();
        pdf.push_str("xref\n0 6\n0000000000 65535 f \n");
        for a in at { pdf.push_str(&format!("{a:010} 00000 n \n")) }
        pdf.push_str(&format!("trailer<</Size 6/Root 1 0 R>>\nstartxref\n{start}\n%%EOF"));
        assert!(text("a.pdf", pdf.into_bytes()).unwrap().contains("Invoice total 42"));
    }
}
