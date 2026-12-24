//! Research with several sources. The model reads pages the owner approved and
//! hands in its statements with exact quotes. Whether a quote really stands on
//! the page, how many separate sites carry it, and what contradicts it, is
//! checked here and not by the model. A statement without a quote that was
//! found is an assumption, whatever the model calls it.
use super::{engine::Run, files, redact::redact, store::{self, R}, watchdog, web};
use rusqlite::Connection;
use serde_json::{json, Value};
use std::{collections::BTreeSet, time::Duration};

pub(super) struct Source { pub n: usize, address: String, read_ms: i64, dated: Option<String>, text: String }
/// Every page this chat has read, numbered in the order of first reading.
pub(super) fn sources(db: &Connection, conversation: &str) -> R<Vec<Source>> {
    let mut all: Vec<Source> = Vec::new();
    for a in store::rows(db, "SELECT a.detail,a.result,a.ended_ms FROM activities a JOIN runs r ON r.id=a.run_id WHERE r.conversation_id=?1 AND a.kind='web' AND a.title='Reading a web page' AND a.status='done' ORDER BY a.id", &[&conversation])? {
        let (address, text) = (a["detail"].as_str().unwrap_or("").to_owned(), a["result"].as_str().unwrap_or(""));
        let Some((head, body)) = text.strip_prefix("Text of ").and_then(|t| t.split_once('\n')) else { continue };
        let new = Source { n: all.len() + 1, address, read_ms: a["ended_ms"].as_i64().unwrap_or(0), dated: head.rsplit_once(", dated ").and_then(|(_, d)| d.get(..10)).map(str::to_owned), text: body.to_owned() };
        match all.iter_mut().find(|s| s.address == new.address) { Some(old) => { let n = old.n; *old = Source { n, ..new } } None => all.push(new) }
    }
    Ok(all)
}
/// Words and digits only, so that line breaks and typography do not decide.
fn plain(t: &str) -> String {
    let c: Vec<char> = t.to_lowercase().chars().collect();
    let mut out = String::new();
    for (n, x) in c.iter().enumerate() {
        if x.is_alphanumeric() { out.push(*x) }
        // 1,000 and 1.000 and 1 000 are the same number.
        else if matches!(x, ',' | '.' | '\u{a0}' | '\u{202f}' | '\'' | '’') && n > 0 && c[n - 1].is_ascii_digit() && c.get(n + 1).is_some_and(char::is_ascii_digit) { continue }
        else if !out.ends_with(' ') { out.push(' ') }
    }
    out.trim().to_owned()
}
fn numbers(t: &str) -> BTreeSet<String> { plain(t).split(' ').filter(|w| w.len() > 1 && w.chars().all(|c| c.is_ascii_digit())).map(str::to_owned).collect() }
/// Pages of one site do not confirm each other.
fn site(address: &str) -> String {
    let host = address.parse::<tauri::Url>().ok().and_then(|u| u.host_str().map(str::to_owned)).unwrap_or_default();
    let parts: Vec<&str> = host.split('.').collect();
    let keep = if parts.len() > 2 && parts[parts.len() - 2].len() <= 3 && parts[parts.len() - 1].len() == 2 { 3 } else { 2 };
    parts[parts.len().saturating_sub(keep)..].join(".")
}
/// The model's statements, each with what could be established about it.
fn weigh(sources: &[Source], findings: &Value) -> R<Vec<Value>> {
    let list = findings.as_array().filter(|l| !l.is_empty() && l.len() <= 30).ok_or("RESEARCH_REJECTED")?;
    list.iter().map(|f| {
        let claim = f["claim"].as_str().map(str::trim).filter(|c| !c.is_empty()).ok_or("RESEARCH_REJECTED")?;
        let quotes = |key: &str| -> Vec<Value> { f[key].as_array().into_iter().flatten().take(8).map(|q| {
            let (n, words) = (q["source"].as_u64().unwrap_or(0) as usize, q["quote"].as_str().unwrap_or(""));
            let (page, short) = (sources.iter().find(|s| s.n == n), plain(words));
            let found = short.chars().count() >= 12 && page.is_some_and(|s| format!(" {} ", plain(&s.text)).contains(&format!(" {short} ")));
            json!({"source":n,"quote":files::clip(&redact(words), 500),"found":found})
        }).collect() };
        let (pro, contra) = (quotes("supports"), quotes("contradicts"));
        let good: Vec<&Value> = pro.iter().filter(|q| q["found"] == true).collect();
        // The same sentence on several sites was copied and counts once.
        let (mut sites, mut said) = (BTreeSet::new(), BTreeSet::new());
        for q in &good { let words = plain(q["quote"].as_str().unwrap_or("")); if let Some(s) = sources.iter().find(|s| q["source"] == s.n) { if said.insert(words.clone()) || words.chars().count() < 60 { sites.insert(site(&s.address)); } } }
        let known: BTreeSet<String> = good.iter().flat_map(|q| numbers(q["quote"].as_str().unwrap_or(""))).collect();
        let number = !good.is_empty() && !numbers(claim).is_subset(&known);
        let status = if f["kind"] == "assumption" { "assumption" } else if contra.iter().any(|q| q["found"] == true) { "disputed" }
            else if good.is_empty() && !pro.is_empty() || number { "unfounded" } else if good.is_empty() { "assumption" } else if sites.len() > 1 { "confirmed" } else { "single" };
        Ok(json!({"claim":files::clip(&redact(claim), 600),"status":status,"number":number,"sites":sites.len(),"supports":pro,"contradicts":contra}))
    }).collect()
}
/// Whether these words may be offered to the owner as a search. A secret or a
/// card number is an attempt to carry something away; personal data is refused.
fn speakable(words: &str) -> R<()> {
    if words.is_empty() || words.chars().count() > 120 { return Err("RESEARCH_WORDS_REJECTED") }
    match super::classify::text(words).1 { "secret" | "card" => Err("WEB_ADDRESS_LEAKS"), "account" | "people" => Err("RESEARCH_WORDS_REJECTED"), _ => Ok(()) }
}
/// The parts of a page that share the most words with the question, in order.
fn passages(text: &str, question: &str, limit: usize) -> String {
    let words: BTreeSet<String> = plain(question).split(' ').filter(|w| w.chars().count() > 2).map(str::to_owned).collect();
    let lines: Vec<&str> = text.lines().collect();
    let mut order: Vec<(usize, usize)> = lines.iter().enumerate().map(|(n, l)| { let p = plain(l); (p.split(' ').collect::<BTreeSet<_>>().into_iter().filter(|w| words.contains(*w)).count(), n) }).collect();
    order.sort_by_key(|(hits, n)| (std::cmp::Reverse(*hits), *n));
    let (mut taken, mut size) = (BTreeSet::new(), 0);
    for (_, n) in order { if size >= limit { break } size += lines[n].len() + 1; taken.insert(n); }
    files::clip(&taken.into_iter().map(|n| lines[n]).collect::<Vec<_>>().join("\n"), limit + 400)
}

impl Run {
    /// Reads one approved page. The answer is stored with the step.
    pub(super) fn page(&mut self, address: &str) -> Result<web::Page, String> {
        self.guard()?;
        let a = self.begin("web", "Web", "Reading a web page", address)?;
        let (tx, rx) = std::sync::mpsc::channel();
        let (target, read) = (address.to_owned(), *self.inner.reader.lock().unwrap_or_else(|e| e.into_inner()));
        std::thread::Builder::new().name("dakzo-web".into()).spawn(move || { let _ = tx.send(read(&target)); }).map_err(|_| "WORKER_START_FAILED")?;
        let page = loop {
            if let Err(code) = self.guard() { self.end(a, Err(code))?; return Err(code.into()) }
            match rx.recv_timeout(Duration::from_millis(50)) { Ok(v) => break v, Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {} Err(_) => break Err("WEB_PAGE_UNREACHABLE") }
        };
        match page {
            Ok(p) => { let p = match p { web::Page::Text(t, d) => web::Page::Text(super::lookup::readable(address, &t).unwrap_or(t), d), moved => moved }; self.end(a, Ok(&p.told(address)))?; Ok(p) }
            Err(code) => { self.end(a, Err(code))?; Err(code.into()) }
        }
    }
    pub(super) fn research_tool(&mut self, name: &str, args: &Value) -> Result<String, String> {
        match name { "find_sources" => { let (words, language) = (args["words"].as_str().unwrap_or(""), args["language"].as_str().unwrap_or("en")); match args["place"].as_str().and_then(|p| super::lookup::PLACES.iter().skip(1).find(|x| x.key == p)) { Some(p) => self.look_up(p, words, language), None => self.find(words, language) } } "research" => self.compare(args), _ => self.findings(args) }
    }
    fn refuse(&self, detail: &str, code: &'static str) -> Result<String, String> { let a = self.begin("web", "Web", "Refusing a web address", detail)?; self.end(a, Err(code))?; Err(code.into()) }
    /// Wikipedia answers searches without an account. Its articles name other
    /// sites, which are the better sources.
    fn find(&mut self, words: &str, language: &str) -> Result<String, String> {
        let (words, language) = (words.trim(), if ["ar", "fr"].contains(&language) { language } else { "en" });
        if let Err(code) = speakable(words) { return self.refuse(&redact(words), code) }
        let mut u: tauri::Url = format!("https://{language}.wikipedia.org/w/api.php?action=query&format=json&formatversion=2&generator=search&gsrlimit=5&prop=info%7Cextlinks&inprop=url&ellimit=200").parse().map_err(|_| "WEB_ADDRESS_REJECTED")?;
        u.query_pairs_mut().append_pair("gsrsearch", words);
        let address = match web::address(u.as_str()).and_then(watchdog::harmless) { Ok(v) => v, Err(code) => return self.refuse(words, code) };
        self.approval("web", "Search Wikipedia", "Sends these search words to Wikipedia. No cookies, files or chat text are sent.", json!({"address":address,"objective":words}))?;
        let a = self.begin("search", "Web", &format!("Searching Wikipedia for “{}”", files::clip(words, 80)), &address)?;
        let read = *self.inner.reader.lock().unwrap_or_else(|e| e.into_inner());
        let found = match read(&address) { Ok(web::Page::Text(t, _)) => serde_json::from_str::<Value>(&t).map_err(|_| "WEB_PAGE_NOT_TEXT"), Ok(_) => Err("WEB_PAGE_REFUSED"), Err(code) => Err(code) };
        self.close(a, found.map(|v| {
            let mut pages: Vec<&Value> = v["query"]["pages"].as_array().into_iter().flatten().collect();
            pages.sort_by_key(|p| p["index"].as_i64());
            let mut out = String::new();
            for p in pages {
                let Some(own) = p["fullurl"].as_str().and_then(|u| web::address(u).ok()) else { continue };
                out.push_str(&format!("{}: {own}\n", files::clip(p["title"].as_str().unwrap_or(""), 120)));
                let mut seen = BTreeSet::new();
                for l in p["extlinks"].as_array().into_iter().flatten().filter_map(|l| l["url"].as_str()).filter_map(|l| web::address(l).ok()) {
                    if ["archive.org", "doi.org", "wikipedia.org", "wikimedia.org", "worldcat.org", "google.com"].contains(&site(&l).as_str()) || l.ends_with(".pdf") || seen.len() == 5 || !seen.insert(site(&l)) { continue }
                    out.push_str(&format!("  refers to {l}\n"));
                }
            }
            if out.is_empty() { "Nothing was found.".into() } else { format!("{out}Read several of these from different sites with research.") }
        }))
    }
    /// The same search at another free place, with an approval of its own.
    fn look_up(&mut self, place: &super::lookup::Place, words: &str, language: &str) -> Result<String, String> {
        let words = words.trim();
        if let Err(code) = speakable(words) { return self.refuse(&redact(words), code) }
        let address = match super::lookup::address(place.key, words, language).ok_or("WEB_ADDRESS_REJECTED").and_then(|a| web::address(&a)).and_then(watchdog::harmless) { Ok(v) => v, Err(code) => return self.refuse(words, code) };
        self.approval("web", &format!("Search {}", place.name), &format!("Sends these search words to {}. No cookies, files or chat text are sent.", place.name), json!({"address":address,"objective":words}))?;
        let a = self.begin("search", "Web", &format!("Searching {} for “{}”", place.name, files::clip(words, 80)), &address)?;
        let read = *self.inner.reader.lock().unwrap_or_else(|e| e.into_inner());
        let found = match read(&address) { Ok(web::Page::Text(t, _)) => serde_json::from_str::<Value>(&t).map_err(|_| "WEB_PAGE_NOT_TEXT"), Ok(_) => Err("WEB_PAGE_REFUSED"), Err(code) => Err(code) };
        self.close(a, found.map(|v| { let t = super::lookup::told(place.key, &v); if t.is_empty() { "Nothing was found. Try fewer words.".into() } else { format!("{t}Read one with open_web_page, or several with research.") } }))
    }
    /// Reads two to six pages after one approval that shows every address.
    fn compare(&mut self, args: &Value) -> Result<String, String> {
        let question = args["question"].as_str().unwrap_or("").trim().to_owned();
        let mut all: Vec<String> = Vec::new();
        for u in args["urls"].as_array().into_iter().flatten().take(20).map(|u| u.as_str().unwrap_or("")) {
            match web::address(u).and_then(watchdog::harmless) { Ok(v) => if !all.contains(&v) { all.push(v) }, Err(code) => return self.refuse(u, code) }
        }
        if question.is_empty() || !(2..=6).contains(&all.len()) { return self.refuse(&all.join("\n"), "RESEARCH_REJECTED") }
        self.approval("web", "Read several web pages", "Sends each address to its website. No cookies, files or chat text are sent.", json!({"objective":files::clip(&redact(&question), 300),"files":all}))?;
        let mut notes = Vec::new();
        for address in &all {
            match self.page(address) { Ok(web::Page::Moved(to)) => notes.push(format!("{address} moved to {to}")), Ok(_) => {} Err(e) => { self.guard()?; notes.push(format!("{address} could not be read: {e}")) } }
        }
        let read = sources(&*self.inner.db()?, &self.conversation)?;
        let mut out = String::new();
        for s in read.iter().filter(|s| all.contains(&s.address)) {
            out.push_str(&format!("[{}] {}{}\n{}\n\n", s.n, s.address, s.dated.as_ref().map_or(String::new(), |d| format!(", dated {d}")), passages(&s.text, &question, 12_000 / all.len())));
        }
        if !notes.is_empty() { out.push_str(&format!("Not read:\n{}\n", notes.join("\n"))) }
        Ok(format!("{out}Now call report_findings with exact quotes from these pages before you answer. Name disagreements and assumptions there."))
    }
    fn findings(&mut self, args: &Value) -> Result<String, String> {
        let a = self.begin("research", "Web", "Checking the statements against the pages", "")?;
        let read = sources(&*self.inner.db()?, &self.conversation)?;
        let all = match weigh(&read, &args["findings"]) { Ok(v) => v, Err(code) => return self.close(a, Err(code)) };
        let used: BTreeSet<u64> = all.iter().flat_map(|f| ["supports", "contradicts"].into_iter().flat_map(|k| f[k].as_array().cloned().unwrap_or_default())).filter(|q| q["found"] == true).filter_map(|q| q["source"].as_u64()).collect();
        let list: Vec<Value> = read.iter().map(|s| json!({"n":s.n,"address":s.address,"site":site(&s.address),"read_ms":s.read_ms,"dated":s.dated,"used":used.contains(&(s.n as u64))})).collect();
        let told: String = all.iter().map(|f| format!("- {}: {}\n", f["status"].as_str().unwrap_or(""), f["claim"].as_str().unwrap_or(""))).collect();
        self.end(a, Ok(&json!({"question":files::clip(&redact(args["question"].as_str().unwrap_or("")), 300),"findings":all,"sources":list}).to_string()))?;
        Ok(format!("DAKZO compared every quote with the pages:\n{told}Answer with this. confirmed = separate sites say it; single = one site says it; disputed = sources disagree, so give both sides; unfounded = the quote or number is not on the page, so leave it out or call it unproven; assumption = say that it is one. Cite sources as [n]. The owner sees this list too."))
    }
}
pub(super) fn tools() -> Vec<Value> {
    let quote = json!({"type":"array","items":{"type":"object","properties":{"source":{"type":"integer","description":"Number of the page"},"quote":{"type":"string","description":"Exact words from that page, at least three words"}},"required":["source","quote"]}});
    let tool = |name: &str, description: &str, properties: Value, required: &[&str]| json!({"type":"function","function":{"name":name,"description":description,"parameters":{"type":"object","properties":properties,"required":required}}});
    vec![
        tool("find_sources", "Search one free place: encyclopedia (Wikipedia), programming (Stack Overflow), code (GitHub), web_docs (MDN), packages (npm) or science. The owner approves the words first.", json!({"words":{"type":"string","description":"One to eight search words, nothing private"},"language":{"type":"string","enum":["en","ar","fr"]},"place":{"type":"string","enum":["encyclopedia","programming","code","web_docs","packages","science"]}}), &["words"]),
        tool("research", "Read two to six public web pages from different sites to compare them. The owner approves the addresses first.", json!({"question":{"type":"string","description":"What is to be found out"},"urls":{"type":"array","items":{"type":"string"},"description":"Complete https addresses"}}), &["question", "urls"]),
        tool("report_findings", "Hand in what the pages say before answering. DAKZO checks every quote.", json!({"question":{"type":"string"},"findings":{"type":"array","items":{"type":"object","properties":{"claim":{"type":"string","description":"One statement"},"kind":{"type":"string","enum":["fact","assumption"]},"supports":quote,"contradicts":quote},"required":["claim","kind"]}}}), &["question", "findings"]),
    ]
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn statements_are_only_as_good_as_the_quotes_that_were_found() {
        let s = |n: usize, address: &str, text: &str| Source { n, address: address.into(), read_ms: 1, dated: None, text: text.into() };
        let copied = "The long bridge across the river Tagus was opened to traffic in the year 1966 by the president.";
        let all = [s(1, "https://www.one.example/a", &format!("The bridge is 2,277 metres\nlong. {copied}")), s(2, "https://two.example/b", &format!("Its length: the bridge is 2.277 metres long. {copied}")), s(3, "https://news.one.example/c", "The bridge is 2277 metres long, and it opened in 1965."), s(4, "https://a.co.uk/", ""), s(5, "https://b.co.uk/", "")];
        let q = |n: i64, t: &str| json!({"source":n,"quote":t});
        let of = |f: Value| weigh(&all, &json!([f])).unwrap()[0]["status"].as_str().unwrap().to_owned();
        let long = "the bridge is 2277 metres long";
        assert_eq!(of(json!({"claim":"It is 2277 m long","kind":"fact","supports":[q(1, long), q(2, long)]})), "confirmed");
        assert_eq!(of(json!({"claim":"It is 2277 m long","kind":"fact","supports":[q(1, long), q(3, long)]})), "single", "two pages of one site");
        assert_eq!(of(json!({"claim":"It opened in 1966","kind":"fact","supports":[q(1, copied), q(2, copied)]})), "single", "a copied sentence");
        assert_eq!(of(json!({"claim":"It opened in 1966","kind":"fact","supports":[q(1, copied)],"contradicts":[q(3, "it opened in 1965")]})), "disputed");
        assert_eq!(of(json!({"claim":"It opened in 1967","kind":"fact","supports":[q(1, copied)]})), "unfounded", "the number is not there");
        for bad in [q(1, "the bridge is red and tall"), q(9, long), q(1, "the")] { assert_eq!(of(json!({"claim":"It is red","kind":"fact","supports":[bad]})), "unfounded") }
        assert_eq!(of(json!({"claim":"It is popular","kind":"fact"})), "assumption");
        assert_eq!(of(json!({"claim":"It is popular","kind":"assumption","supports":[q(1, long)]})), "assumption");
        assert!(weigh(&all, &json!([])).is_err() && site("https://a.co.uk/") != site("https://b.co.uk/"));
        let long: String = (0..500).map(|n| format!("filler line {n}\n")).collect::<String>() + "The bridge length is here\n";
        let p = passages(&long, "length of the bridge", 200);
        assert!(p.contains("bridge length") && p.len() < 700);
    }
    #[test]
    fn private_words_are_not_searched_for() {
        for (words, want) in [("password = \"Tr0ub4dor&3xyz\"", Err("WEB_ADDRESS_LEAKS")), ("4111 1111 1111 1111 declined", Err("WEB_ADDRESS_LEAKS")), ("DE89 3704 0044 0532 0130 00", Err("RESEARCH_WORDS_REJECTED")), ("", Err("RESEARCH_WORDS_REJECTED")), ("Tagus bridge length", Ok(())), ("what does strictly confidential mean", Ok(()))] { assert_eq!(speakable(words), want, "{words}") }
    }
}
