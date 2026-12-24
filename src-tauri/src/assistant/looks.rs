//! How words and cells look, and pictures, for Word and Excel files that are
//! changed. An order such as "bold, red, 14 pt" is read once here and written
//! the way each of the two programs keeps it.
use super::{amend::{first, get, tags}, office::esc};

#[derive(Default, Clone, PartialEq, Debug)]
pub(super) struct Look { pub bold: Option<bool>, pub italic: Option<bool>, pub under: Option<bool>, pub strike: Option<bool>, pub colour: Option<String>, pub fill: Option<String>, pub size: Option<f64>, pub align: Option<&'static str>, pub format: Option<String>, pub style: Option<String> }
fn colour(t: &str) -> Option<String> {
    if let Some(h) = t.strip_prefix('#') { return (h.len() == 6 && h.chars().all(|c| c.is_ascii_hexdigit())).then(|| h.to_ascii_uppercase()) }
    [("red", "C00000"), ("green", "2E7D32"), ("blue", "1F4E9E"), ("yellow", "FFFF00"), ("orange", "ED7D31"), ("grey", "808080"), ("gray", "808080"), ("light grey", "E7E6E6"), ("light gray", "E7E6E6"), ("black", "000000"), ("white", "FFFFFF")].iter().find(|c| c.0 == t).map(|c| c.1.into())
}
pub(super) const KNOWN: &str = "bold, italic, underline, strike, plain, left, centre, right, a colour such as red or #1F4E9E, fill yellow, 14 pt; in Word also heading 1, title, normal; in Excel also 0.00, 1,000.00, percent, date, EUR, USD";
pub(super) fn read(t: &str) -> Result<Look, String> {
    let mut l = Look::default();
    // The comma in 1,000.00 separates nothing.
    for w in t.to_lowercase().replace("1,000.00", "thousands").split([',', ';']).map(str::trim).filter(|w| !w.is_empty()) {
        match w {
            "bold" => l.bold = Some(true), "italic" => l.italic = Some(true), "underline" | "underlined" => l.under = Some(true), "strike" => l.strike = Some(true),
            "plain" => { l.bold = Some(false); l.italic = Some(false); l.under = Some(false); l.strike = Some(false) }
            "left" => l.align = Some("left"), "centre" | "center" | "centered" => l.align = Some("center"), "right" => l.align = Some("right"),
            "0.00" => l.format = Some("0.00".into()), "0" => l.format = Some("0".into()), "thousands" => l.format = Some("#,##0.00".into()), "percent" => l.format = Some("0%".into()), "date" => l.format = Some("yyyy-mm-dd".into()),
            "eur" => l.format = Some("#,##0.00 \"EUR\"".into()), "usd" => l.format = Some("#,##0.00 \"USD\"".into()),
            "title" | "normal" | "subtitle" => l.style = Some(w.into()),
            _ if w.strip_prefix("heading ").is_some_and(|n| n.len() == 1 && ('1'..='9').contains(&n.chars().next().unwrap_or(' '))) => l.style = Some(w.into()),
            _ => if let Some(c) = w.strip_prefix("fill ").or_else(|| w.strip_prefix("highlight ")).and_then(|c| colour(c.trim())) { l.fill = Some(c) }
                else if let Some(c) = colour(w) { l.colour = Some(c) }
                else if let Some(n) = w.strip_suffix("pt").and_then(|n| n.trim().parse::<f64>().ok()).filter(|n| (4.0..=200.0).contains(n)) { l.size = Some((n * 2.0).round() / 2.0) }
                else { return Err(format!("“{w}” is no known style. Known: {KNOWN}.")) },
        }
    }
    if l == Look::default() { return Err(format!("“style” is empty. Known: {KNOWN}.")) }
    Ok(l)
}
/// The elements directly inside `x`, which is one element with its contents.
pub(super) fn children(x: &str) -> Vec<(String, String)> {
    let (mut deep, mut from, mut out) = (0, 0, Vec::new());
    for t in tags(x) {
        if t.empty { if deep == 1 { out.push((t.local().to_owned(), x[t.from..t.to].to_owned())) } continue }
        if t.close { deep -= 1; if deep == 1 { out.push((t.local().to_owned(), x[from..t.to].to_owned())) } } else { if deep == 1 { from = t.from } deep += 1 }
    }
    out
}
/// Puts these elements into the list, each in its fixed place. An empty text
/// takes the element out.
pub(super) fn placed(had: Vec<(String, String)>, new: Vec<(&str, String)>, order: &[&str]) -> String {
    let mut all: Vec<(String, String)> = had.into_iter().filter(|h| !new.iter().any(|n| n.0 == h.0)).collect();
    let rank = |n: &str| order.iter().position(|o| *o == n);
    for (n, t) in new.into_iter().filter(|n| !n.1.is_empty()) {
        let at = rank(n).and_then(|r| all.iter().position(|a| rank(&a.0).is_none_or(|x| x > r))).unwrap_or(all.len());
        all.insert(at, (n.into(), t));
    }
    all.into_iter().map(|a| a.1).collect()
}

// ---- Word ----
const RUN: &[&str] = &["rStyle", "rFonts", "b", "bCs", "i", "iCs", "caps", "smallCaps", "strike", "dstrike", "outline", "shadow", "emboss", "imprint", "noProof", "snapToGrid", "vanish", "webHidden", "color", "spacing", "w", "kern", "position", "sz", "szCs", "highlight", "u", "effect", "bdr", "shd", "fitText", "vertAlign", "rtl", "cs", "em", "lang", "eastAsianLayout", "specVanish", "oMath"];
const PARA: &[&str] = &["pStyle", "keepNext", "keepLines", "pageBreakBefore", "framePr", "widowControl", "numPr", "suppressLineNumbers", "pBdr", "shd", "tabs", "suppressAutoHyphens", "kinsoku", "wordWrap", "overflowPunct", "topLinePunct", "autoSpaceDE", "autoSpaceDN", "bidi", "adjustRightInd", "snapToGrid", "spacing", "ind", "contextualSpacing", "mirrorIndents", "suppressOverlap", "jc", "textDirection", "textAlignment", "textboxTightWrap", "outlineLvl", "divId", "cnfStyle", "rPr", "sectPr", "pPrChange"];
impl Look {
    pub(super) fn of_words(&self) -> bool { self.bold.is_some() || self.italic.is_some() || self.under.is_some() || self.strike.is_some() || self.colour.is_some() || self.fill.is_some() || self.size.is_some() }
    pub(super) fn of_paragraph(&self) -> bool { self.align.is_some() || self.style.is_some() }
    /// The look of a run with this one added. `old` is its `rPr`, or empty.
    pub(super) fn run(&self, w: &str, old: &str) -> String {
        let on = |n: &str, v: Option<bool>| v.map(|v| if v { format!("<{w}{n}/>") } else { format!("<{w}{n} {w}val=\"0\"/>") });
        let mut new = Vec::new();
        for (n, v) in [("b", self.bold), ("i", self.italic), ("strike", self.strike)] { if let Some(t) = on(n, v) { new.push((n, t)) } }
        if let Some(v) = self.bold { new.push(("bCs", on("bCs", Some(v)).unwrap_or_default())) }
        if let Some(v) = self.italic { new.push(("iCs", on("iCs", Some(v)).unwrap_or_default())) }
        if let Some(v) = self.under { new.push(("u", format!("<{w}u {w}val=\"{}\"/>", if v { "single" } else { "none" }))) }
        if let Some(c) = &self.colour { new.push(("color", format!("<{w}color {w}val=\"{c}\"/>"))) }
        if let Some(c) = &self.fill { new.push(("shd", format!("<{w}shd {w}val=\"clear\" {w}color=\"auto\" {w}fill=\"{c}\"/>"))) }
        if let Some(n) = self.size { for k in ["sz", "szCs"] { new.push((k, format!("<{w}{k} {w}val=\"{}\"/>", (n * 2.0) as i64))) } }
        if new.is_empty() { return old.into() }
        format!("<{w}rPr>{}</{w}rPr>", placed(children(old), new, RUN))
    }
    /// The same for a paragraph; `style` is the name this file has for it.
    pub(super) fn paragraph(&self, w: &str, old: &str, style: Option<&str>) -> String {
        let mut new = Vec::new();
        if let Some(s) = style { new.push(("pStyle", if s.is_empty() { String::new() } else { format!("<{w}pStyle {w}val=\"{}\"/>", esc(s)) })) }
        if let Some(a) = self.align { new.push(("jc", format!("<{w}jc {w}val=\"{a}\"/>"))) }
        if new.is_empty() { return old.into() }
        format!("<{w}pPr>{}</{w}pPr>", placed(children(old), new, PARA))
    }
}
/// The name a Word file has for a style. Word keeps the English names, whatever
/// the language of the program.
fn style_of(styles: &str, want: &str) -> Option<String> {
    let mut id = None;
    for t in tags(styles) {
        if t.local() == "style" { id = if !t.close && attr(&t, "type").as_deref() == Some("paragraph") { attr(&t, "styleId") } else { None } }
        if t.local() == "name" && id.is_some() && attr(&t, "val").is_some_and(|n| n.to_lowercase() == want) { return id }
    }
    None
}
/// An attribute, whatever is written before its name.
fn attr(t: &super::amend::Tag, key: &str) -> Option<String> { let p = t.name.strip_suffix(t.local()).unwrap_or(""); get(t, &format!("{p}{key}")).or_else(|| get(t, key)) }
/// The same, and a file that has no such heading or title yet gets it, as Word
/// does when it is used for the first time.
pub(super) fn styles_with(pack: &mut super::amend::Pack, want: &str) -> super::store::R<String> {
    let x = match pack.get("word/styles.xml")? {
        Some(x) => x,
        None if want == "normal" => return Ok(String::new()),
        // Some programs write files without a list of styles.
        None => {
            let x = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:styles xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Normal\"><w:name w:val=\"Normal\"/><w:qFormat/></w:style></w:styles>".to_owned();
            pack.add("word/styles.xml", x.clone().into_bytes());
            super::sheets::kind(pack, "PartName", "/word/styles.xml", "application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml")?;
            super::sheets::related(pack, "word/document.xml", "styles", "styles.xml")?;
            x
        }
    };
    if let Some(id) = style_of(&x, want) { return Ok(id) }
    let Some(root) = tags(&x).find(|t| t.local() == "styles" && !t.close && !t.empty) else { return if want == "normal" { Ok(String::new()) } else { Err("DOCUMENT_UNREADABLE") } };
    if want == "normal" { return Ok(String::new()) }
    let w = root.name.strip_suffix("styles").unwrap_or("").to_owned();
    let used: Vec<String> = tags(&x).filter(|t| t.local() == "style").filter_map(|t| attr(&t, "styleId")).collect();
    let id = (0..).map(|n| format!("{}{}", want.split(' ').map(|p| { let mut c = p.chars(); c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str()) }).collect::<String>(), if n == 0 { String::new() } else { format!("x{n}") })).find(|i| !used.contains(i)).unwrap_or_default();
    let level = want.strip_prefix("heading ").and_then(|n| n.parse::<u32>().ok());
    let size = match level { Some(1) => 32, Some(2) => 26, Some(_) => 24, None if want == "title" => 56, None => 28 };
    let normal = style_of(&x, "normal");
    let base = normal.map_or(String::new(), |n| format!("<{w}basedOn {w}val=\"{0}\"/><{w}next {w}val=\"{0}\"/>", esc(&n)));
    let one = format!("<{w}style {w}type=\"paragraph\" {w}styleId=\"{id}\"><{w}name {w}val=\"{want}\"/>{base}<{w}qFormat/><{w}pPr><{w}keepNext/><{w}spacing {w}before=\"240\" {w}after=\"80\"/>{}</{w}pPr><{w}rPr><{w}b/><{w}bCs/><{w}sz {w}val=\"{size}\"/><{w}szCs {w}val=\"{size}\"/></{w}rPr></{w}style>", level.map_or(String::new(), |n| format!("<{w}outlineLvl {w}val=\"{}\"/>", n - 1)));
    let end = x.rfind(&format!("</{w}styles>")).ok_or("DOCUMENT_UNREADABLE")?;
    pack.set("word/styles.xml", format!("{}{one}{}", &x[..end], &x[end..]));
    Ok(id)
}

// ---- Excel ----
const FONT: &[&str] = &["b", "i", "strike", "condense", "extend", "outline", "shadow", "u", "vertAlign", "sz", "color", "name", "family", "charset", "scheme"];
/// Adds one entry to a list such as `<fonts count="2">` and tells its number.
fn listed(x: &str, list: &str, one: &str) -> Option<(String, usize)> {
    let whole = tags(x).find(|t| t.local() == list && !t.close)?;
    let p = whole.name.strip_suffix(list)?;
    let text = first(&x[whole.from..], whole.name);
    let had = children(text);
    if let Some(n) = had.iter().position(|h| h.1 == one) { return Some((x.into(), n)) }
    let open = &x[whole.from..whole.to];
    let open = match get(&whole, "count") { Some(c) => open.replacen(&format!("count=\"{c}\""), &format!("count=\"{}\"", had.len() + 1), 1), None => open.into() };
    let inner = had.iter().map(|h| h.1.as_str()).collect::<String>();
    Some((format!("{}{}{inner}{one}</{p}{list}>{}", &x[..whole.from], open.trim_end_matches('>').trim_end_matches('/').to_owned() + ">", &x[whole.from + text.len()..]), had.len()))
}
fn with(tag: &str, key: &str, value: &str) -> String {
    let t = match tags(tag).next() { Some(t) => t, None => return tag.into() };
    let head = &tag[..t.to];
    let new = match get(&t, key) { Some(v) => [format!(" {key}=\"{}\"", esc(&v)), format!(" {key}='{}'", esc(&v))].iter().fold(head.to_owned(), |h, o| h.replacen(o.as_str(), &format!(" {key}=\"{value}\""), 1)), None => { let cut = 1 + t.name.len(); format!("{} {key}=\"{value}\"{}", &head[..cut], &head[cut..]) } };
    new + &tag[t.to..]
}
impl Look {
    /// The number of a cell style that is the one numbered `base` with this
    /// look added. The styles of the file grow; no other cell changes.
    pub(super) fn cell(&self, styles: &str, base: usize) -> Option<(String, usize)> {
        let part = |x: &str, list: &str| -> Option<Vec<(String, String)>> { let t = tags(x).find(|t| t.local() == list && !t.close)?; Some(children(first(&x[t.from..], t.name))) };
        let p = tags(styles).find(|t| t.local() == "styleSheet")?.name.strip_suffix("styleSheet")?.to_owned();
        let mut x = styles.to_owned();
        let mut xf = part(&x, "cellXfs")?.get(base)?.1.clone();
        let number = |xf: &str, k: &str| tags(xf).next().and_then(|t| get(&t, k)).and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
        if self.bold.is_some() || self.italic.is_some() || self.under.is_some() || self.strike.is_some() || self.colour.is_some() || self.size.is_some() {
            let had = children(&part(&x, "fonts")?.get(number(&xf, "fontId"))?.1);
            let mut new = Vec::new();
            let on = |n: &str, v: bool| if v { format!("<{p}{n}/>") } else { String::new() };
            for (n, v) in [("b", self.bold), ("i", self.italic), ("strike", self.strike), ("u", self.under)] { if let Some(v) = v { new.push((n, on(n, v))) } }
            if let Some(c) = &self.colour { new.push(("color", format!("<{p}color rgb=\"FF{c}\"/>"))) }
            if let Some(n) = self.size { new.push(("sz", format!("<{p}sz val=\"{n}\"/>"))) }
            let (t, n) = listed(&x, "fonts", &format!("<{p}font>{}</{p}font>", placed(had, new, FONT)))?;
            x = t;
            xf = with(&with(&xf, "fontId", &n.to_string()), "applyFont", "1");
        }
        if let Some(c) = &self.fill {
            let (t, n) = listed(&x, "fills", &format!("<{p}fill><{p}patternFill patternType=\"solid\"><{p}fgColor rgb=\"FF{c}\"/><{p}bgColor indexed=\"64\"/></{p}patternFill></{p}fill>"))?;
            x = t;
            xf = with(&with(&xf, "fillId", &n.to_string()), "applyFill", "1");
        }
        if let Some(f) = &self.format {
            let id = match f.as_str() { "0" => 1, "0.00" => 2, "#,##0.00" => 4, "0%" => 9, _ => {
                let had: Vec<(usize, String)> = tags(&x).filter(|t| t.local() == "numFmt" && !t.close).filter_map(|t| Some((get(&t, "numFmtId")?.parse().ok()?, get(&t, "formatCode")?))).collect();
                match had.iter().find(|h| h.1 == *f) { Some(h) => h.0, None => {
                    let id = had.iter().map(|h| h.0 + 1).max().unwrap_or(164).max(164);
                    let one = format!("<{p}numFmt numFmtId=\"{id}\" formatCode=\"{}\"/>", esc(f));
                    x = if part(&x, "numFmts").is_some() { listed(&x, "numFmts", &one)?.0 } else { let t = tags(&x).find(|t| t.local() == "styleSheet")?.to; format!("{}<{p}numFmts count=\"1\">{one}</{p}numFmts>{}", &x[..t], &x[t..]) };
                    id
                } }
            } };
            xf = with(&with(&xf, "numFmtId", &id.to_string()), "applyNumberFormat", "1");
        }
        if let Some(a) = self.align {
            let kids = children(&xf);
            let one = kids.iter().find(|k| k.0 == "alignment").map_or(format!("<{p}alignment horizontal=\"{a}\"/>"), |k| with(&k.1, "horizontal", a));
            let open = { let t = tags(&xf).next()?; xf[..t.to].trim_end_matches('>').trim_end_matches('/').to_owned() + ">" };
            xf = with(&format!("{open}{}</{p}xf>", placed(kids, vec![("alignment", one)], &["alignment", "protection", "extLst"])), "applyAlignment", "1");
        }
        listed(&x, "cellXfs", &xf)
    }
}

// ---- pictures ----
/// Kind and size in points of the screen of a PNG, JPEG or GIF.
pub(super) fn picture(b: &[u8]) -> Option<(&'static str, u32, u32)> {
    let be = |i: usize| -> Option<u32> { Some(u32::from_be_bytes(b.get(i..i + 4)?.try_into().ok()?)) };
    if b.starts_with(b"\x89PNG\r\n\x1a\n") { return Some(("png", be(16)?, be(20)?)).filter(|p| p.1 > 0 && p.2 > 0) }
    if b.starts_with(b"GIF8") { return Some(("gif", u32::from(*b.get(6)?) + (u32::from(*b.get(7)?) << 8), u32::from(*b.get(8)?) + (u32::from(*b.get(9)?) << 8))).filter(|p| p.1 > 0 && p.2 > 0) }
    if !b.starts_with(&[0xff, 0xd8]) { return None }
    let mut n = 2;
    loop {
        while *b.get(n)? == 0xff { n += 1 }
        let mark = b[n];
        let len = usize::from(*b.get(n + 1)?) << 8 | usize::from(*b.get(n + 2)?);
        if (0xc0..=0xcf).contains(&mark) && ![0xc4, 0xc8, 0xcc].contains(&mark) { let two = |i: usize| Some(u32::from(*b.get(i)?) << 8 | u32::from(*b.get(i + 1)?)); return Some(("jpeg", two(n + 6)?, two(n + 4)?)).filter(|p| p.1 > 0 && p.2 > 0) }
        if mark == 0xda || len < 2 { return None }
        n += 1 + len;
    }
}
/// Its size on the page in the unit Office counts in: as wide as asked for in
/// centimetres, else as on the screen, never wider than `most`.
pub(super) fn sized(px: (u32, u32), width: Option<f64>, most: f64) -> (u64, u64) {
    let cm = width.filter(|w| *w >= 0.5).unwrap_or(f64::from(px.0) / 96.0 * 2.54).min(most);
    let x = (cm * 360_000.0) as u64;
    (x, ((x as f64) * f64::from(px.1) / f64::from(px.0)).max(1.0) as u64)
}
/// The drawing itself, the same in both programs.
pub(super) fn drawn(rel: &str, id: u32, name: &str, (x, y): (u64, u64), space: &str) -> String {
    let name = esc(name);
    format!("<{space}:nvPicPr><{space}:cNvPr id=\"{id}\" name=\"{name}\" descr=\"{name}\"/><{space}:cNvPicPr><a:picLocks noChangeAspect=\"1\"/></{space}:cNvPicPr></{space}:nvPicPr><{space}:blipFill><a:blip r:embed=\"{rel}\"/><a:stretch><a:fillRect/></a:stretch></{space}:blipFill><{space}:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{x}\" cy=\"{y}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></{space}:spPr>")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_style_is_read_from_plain_words_and_added_to_what_is_there() {
        let l = read("Bold, #1f4e9e, 14 pt, centre, 1,000.00, fill yellow").unwrap();
        assert_eq!((l.bold, l.colour.as_deref(), l.size, l.align, l.format.as_deref(), l.fill.as_deref()), (Some(true), Some("1F4E9E"), Some(14.0), Some("center"), Some("#,##0.00"), Some("FFFF00")));
        assert!(read("shiny").unwrap_err().contains("no known style") && read(" ").is_err() && read("#12").is_err());
        assert_eq!(read("bold, red").unwrap().run("w:", "<w:rPr><w:rFonts w:ascii=\"A\"/><w:color w:val=\"111111\"/><w:lang w:val=\"en\"/></w:rPr>"), "<w:rPr><w:rFonts w:ascii=\"A\"/><w:b/><w:bCs/><w:color w:val=\"C00000\"/><w:lang w:val=\"en\"/></w:rPr>");
        assert_eq!(read("right").unwrap().paragraph("w:", "<w:pPr><w:pStyle w:val=\"A\"/><w:rPr><w:b/></w:rPr></w:pPr>", Some("B")), "<w:pPr><w:pStyle w:val=\"B\"/><w:jc w:val=\"right\"/><w:rPr><w:b/></w:rPr></w:pPr>");
        let styles = "<w:styles><w:style w:type=\"paragraph\" w:styleId=\"berschrift1\"><w:name w:val=\"heading 1\"/></w:style><w:style w:type=\"character\" w:styleId=\"x\"><w:name w:val=\"heading 2\"/></w:style></w:styles>";
        assert_eq!((style_of(styles, "heading 1").as_deref(), style_of(styles, "heading 2")), (Some("berschrift1"), None));
    }
    #[test]
    fn a_cell_style_is_added_and_every_other_one_stays() {
        let s = "<styleSheet><fonts count=\"1\"><font><sz val=\"11\"/><color theme=\"1\"/><name val=\"C\"/></font></fonts><fills count=\"2\"><fill/><fill/></fills><cellXfs count=\"2\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" xfId=\"0\"/><xf numFmtId=\"14\" fontId=\"0\" fillId=\"0\" applyFont=\"0\"><protection locked=\"0\"/></xf></cellXfs></styleSheet>";
        let (t, n) = read("bold, red, eur, centre").unwrap().cell(s, 1).unwrap();
        assert_eq!(n, 2);
        for part in ["<numFmts count=\"1\"><numFmt numFmtId=\"164\" formatCode=\"#,##0.00 &quot;EUR&quot;\"/></numFmts>", "<fonts count=\"2\">", "<font><b/><sz val=\"11\"/><color rgb=\"FFC00000\"/><name val=\"C\"/></font></fonts>", "<cellXfs count=\"3\">", "fontId=\"1\"", "applyFont=\"1\"", "<alignment horizontal=\"center\"/><protection locked=\"0\"/></xf></cellXfs>"] { assert!(t.contains(part), "{part}\n{t}") }
        // The same again needs nothing new.
        assert_eq!(read("bold, red, eur, centre").unwrap().cell(&t, 1).unwrap(), (t.clone(), 2));
        assert!(read("bold").unwrap().cell(s, 9).is_none());
    }
    #[test]
    fn the_size_of_a_picture_is_read_from_its_first_bytes() {
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec(); png.extend([0, 0, 0, 96, 0, 0, 0, 48]);
        assert_eq!(picture(&png), Some(("png", 96, 48)));
        assert_eq!(picture(b"GIF89a\x02\x00\x03\x00"), Some(("gif", 2, 3)));
        assert_eq!(picture(&[0xff, 0xd8, 0xff, 0xe0, 0, 4, 1, 1, 0xff, 0xc0, 0, 17, 8, 0, 5, 0, 9]), Some(("jpeg", 9, 5)));
        assert!(picture(b"<svg/>").is_none() && picture(&[0xff, 0xd8, 0xff]).is_none());
        assert_eq!((sized((96, 48), None, 16.0), sized((9600, 4800), None, 16.0).0, sized((96, 48), Some(4.0), 16.0)), ((914_400, 457_200), 5_760_000, (1_440_000, 720_000)));
    }
}
