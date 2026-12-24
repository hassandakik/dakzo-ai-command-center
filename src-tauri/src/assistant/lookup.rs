//! Places that answer a search without an account and without cost: beside
//! Wikipedia programming questions, public code, web documentation, packages
//! and scientific work. The model gets short lines with an address it can ask
//! to read; pages that refuse programs are replaced by the place's own answer.
use super::{files, web};
use serde_json::Value;

pub(super) struct Place { pub key: &'static str, pub name: &'static str }
pub(super) const PLACES: &[Place] = &[
    Place { key: "encyclopedia", name: "Wikipedia" },
    Place { key: "programming", name: "Stack Overflow" },
    Place { key: "code", name: "GitHub" },
    Place { key: "web_docs", name: "MDN" },
    Place { key: "packages", name: "npm" },
    Place { key: "science", name: "Crossref" },
];
/// The address of a search, except for Wikipedia, which has its own.
pub(super) fn address(key: &str, words: &str, language: &str) -> Option<String> {
    let (base, name) = match key {
        "programming" => ("https://api.stackexchange.com/2.3/search/advanced?order=desc&sort=relevance&answers=1&site=stackoverflow&pagesize=6".to_owned(), "q"),
        "code" => ("https://api.github.com/search/repositories?per_page=6".to_owned(), "q"),
        "web_docs" => (format!("https://developer.mozilla.org/api/v1/search?locale={}", if language == "fr" { "fr" } else { "en-US" }), "q"),
        "packages" => ("https://registry.npmjs.org/-/v1/search?size=6".to_owned(), "text"),
        "science" => ("https://api.crossref.org/works?rows=6&select=title,DOI,issued,container-title,is-referenced-by-count".to_owned(), "query"),
        _ => return None,
    };
    let mut u: tauri::Url = base.parse().ok()?;
    u.query_pairs_mut().append_pair(name, words);
    Some(u.into())
}
fn line(v: &Value) -> String { files::clip(&web::plain(v.as_str().unwrap_or("")).split_whitespace().collect::<Vec<_>>().join(" "), 200) }
/// A name that may stand in an address as it is.
fn safe(v: &Value) -> Option<&str> { v.as_str().filter(|t| !t.is_empty() && t.len() < 200 && t.chars().all(|c| c.is_ascii_alphanumeric() || "-_./@()".contains(c)) && !t.contains("..")) }
/// The README of a public GitHub repository; its page refuses programs.
fn readme(repository: &str) -> Option<String> {
    let at = repository.find("github.com/")? + "github.com/".len();
    let mut p = repository[at..].trim_end_matches(".git").split(['/', '#']);
    let (owner, name) = (p.next().filter(|x| !x.is_empty())?, p.next().filter(|x| !x.is_empty())?);
    let full = Value::from(format!("{owner}/{name}"));
    safe(&full).map(|f| format!("https://raw.githubusercontent.com/{f}/HEAD/README.md"))
}
/// What a place answered, as lines with addresses.
pub(super) fn told(key: &str, v: &Value) -> String {
    let list = |k: &str| v[k].as_array().cloned().unwrap_or_default();
    let mut out = String::new();
    match key {
        "programming" => for q in list("items").iter().take(6) {
            let Some(id) = q["question_id"].as_u64() else { continue };
            out.push_str(&format!("{} ({} answers{}): https://api.stackexchange.com/2.3/questions/{id}/answers?order=desc&sort=votes&site=stackoverflow&pagesize=3&filter=withbody\n  for people: https://stackoverflow.com/q/{id}\n", line(&q["title"]), q["answer_count"], if q["accepted_answer_id"].is_u64() { ", one accepted" } else { "" }));
        },
        "code" => for r in list("items").iter().take(6) {
            let Some(name) = safe(&r["full_name"]) else { continue };
            out.push_str(&format!("{name}: https://raw.githubusercontent.com/{name}/HEAD/README.md\n  {} {} stars, {}, licence {}, last change {}{}\n", line(&r["description"]), r["stargazers_count"], r["language"].as_str().unwrap_or("language unknown"), r["license"]["spdx_id"].as_str().filter(|l| *l != "NOASSERTION").unwrap_or("not recognised"), r["pushed_at"].as_str().and_then(|d| d.get(..10)).unwrap_or("unknown"), if r["archived"] == true { ", no longer maintained" } else { "" }));
        },
        "web_docs" => for d in list("documents").iter().take(6) {
            let Some(at) = safe(&d["mdn_url"]).filter(|a| a.starts_with('/')) else { continue };
            out.push_str(&format!("{}: https://developer.mozilla.org{at}\n  {}\n", line(&d["title"]), line(&d["summary"])));
        },
        "packages" => for o in list("objects").iter().take(6) {
            let (p, Some(name)) = (&o["package"], safe(&o["package"]["name"])) else { continue };
            let at = p["links"]["repository"].as_str().and_then(readme).or_else(|| p["links"]["homepage"].as_str().and_then(|h| web::address(h).ok()));
            out.push_str(&format!("{name} {}{}\n  {} Last change {}, licence {}.\n", line(&p["version"]), at.map_or(String::new(), |a| format!(": {a}")), line(&p["description"]), p["date"].as_str().and_then(|d| d.get(..10)).unwrap_or("unknown"), p["license"].as_str().unwrap_or("not named")));
        },
        "science" => for w in v["message"]["items"].as_array().into_iter().flatten().take(6) {
            let (Some(doi), title) = (safe(&w["DOI"]), line(&w["title"][0])) else { continue };
            if title.is_empty() { continue }
            out.push_str(&format!("{title}: https://api.crossref.org/works/{doi}\n  {}{}, cited {} times, https://doi.org/{doi}\n", w["issued"]["date-parts"][0][0].as_i64().map_or("year unknown".into(), |y| y.to_string()), w["container-title"][0].as_str().map_or(String::new(), |c| format!(", {}", files::clip(c, 100))), w["is-referenced-by-count"]));
        },
        _ => {}
    }
    out
}
/// Answers of these places are data for programs; people and models get the
/// words in them.
pub(super) fn readable(address: &str, text: &str) -> Option<String> {
    if address.starts_with("https://api.stackexchange.com/") {
        let v: Value = serde_json::from_str(text).ok()?;
        let all: Vec<String> = v["items"].as_array()?.iter().filter(|a| a["body"].is_string()).map(|a| format!("Answer, {} votes{}:\n{}", a["score"], if a["is_accepted"] == true { ", accepted by the one who asked" } else { "" }, web::plain(a["body"].as_str().unwrap_or("")))).collect();
        return (!all.is_empty()).then(|| all.join("\n\n"));
    }
    if address.starts_with("https://api.crossref.org/works/") {
        let v: Value = serde_json::from_str(text).ok()?;
        let w = &v["message"];
        let who: Vec<&str> = w["author"].as_array().into_iter().flatten().filter_map(|a| a["family"].as_str()).take(6).collect();
        return Some(format!("{}\nBy {}\n{}\n{}", line(&w["title"][0]), if who.is_empty() { "unknown".into() } else { who.join(", ") }, w["issued"]["date-parts"][0][0], w["abstract"].as_str().map_or("There is no summary here, only the title.".into(), web::plain)));
    }
    // A README that is a link to another file holds nothing but its path.
    if let Some(base) = address.strip_suffix("/HEAD/README.md").filter(|a| a.starts_with("https://raw.githubusercontent.com/")) {
        let path = Value::from(text.trim());
        if let Some(p) = safe(&path).filter(|p| p.ends_with(".md") && !p.starts_with('/')) { return Some(format!("This file only points to another one. Read {base}/HEAD/{p} instead.")) }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn each_place_gives_lines_with_addresses_that_can_be_read() {
        for p in &PLACES[1..] { let a = address(p.key, "date & time", "en").unwrap(); assert!(web::address(&a).is_ok() && (a.ends_with("date+%26+time")), "{a}") }
        assert!(address("encyclopedia", "x", "en").is_none() && address("anything", "x", "en").is_none());
        let t = told("programming", &json!({"items":[{"question_id":7,"title":"Why &amp; how?","answer_count":2,"accepted_answer_id":9},{"title":"no number"}]}));
        assert!(t.starts_with("Why & how? (2 answers, one accepted): https://api.stackexchange.com/2.3/questions/7/answers?") && t.lines().count() == 2, "{t}");
        let t = told("code", &json!({"items":[{"full_name":"a/b","description":"Tool","stargazers_count":5,"language":"Rust","license":{"spdx_id":"MIT"},"pushed_at":"2026-01-02T00:00:00Z","archived":true},{"full_name":"a/../../x"},{"full_name":"a/b?x"}]}));
        assert_eq!(t, "a/b: https://raw.githubusercontent.com/a/b/HEAD/README.md\n  Tool 5 stars, Rust, licence MIT, last change 2026-01-02, no longer maintained\n");
        let t = told("packages", &json!({"objects":[{"package":{"name":"@x/y","version":"1.2.3","description":"D","date":"2026-02-03T1","license":"MIT","links":{"repository":"git+https://github.com/x/y.git"}}},{"package":{"name":"z","version":"1.0.0","links":{"homepage":"http://plain.example"}}}]}));
        assert!(t.starts_with("@x/y 1.2.3: https://raw.githubusercontent.com/x/y/HEAD/README.md\n") && t.contains("z 1.0.0\n"), "{t}");
        assert!(told("web_docs", &json!({"documents":[{"title":"Fetch","mdn_url":"/en-US/docs/Web/API/Fetch_API","summary":"S"},{"title":"Evil","mdn_url":"@evil.example/"}]})).starts_with("Fetch: https://developer.mozilla.org/en-US/docs/Web/API/Fetch_API\n  S\n"));
        assert!(!told("web_docs", &json!({"documents":[{"title":"Evil","mdn_url":"@evil.example/"}]})).contains("evil"));
        assert!(told("science", &json!({"message":{"items":[{"title":["Sleep"],"DOI":"10.1/x","issued":{"date-parts":[[2005]]},"is-referenced-by-count":4}]}})).contains("2005, cited 4 times, https://doi.org/10.1/x"));
        for p in PLACES { assert_eq!(told(p.key, &json!({"error":"limit"})), "") }
    }
    #[test]
    fn answers_for_programs_become_text() {
        let a = "https://api.stackexchange.com/2.3/questions/7/answers?site=stackoverflow";
        assert_eq!(readable(a, r#"{"items":[{"score":3,"is_accepted":true,"body":"<p>Use <code>move</code>.</p>"}]}"#).unwrap().replace('\n', " ").split_whitespace().collect::<Vec<_>>().join(" "), "Answer, 3 votes, accepted by the one who asked: Use move.");
        assert!(readable("https://api.crossref.org/works/10.1/x", r#"{"message":{"title":["Sleep"],"author":[{"family":"Walker"}],"issued":{"date-parts":[[2005]]},"abstract":"<jats:p>It helps.</jats:p>"}}"#).unwrap().contains("It helps."));
        let r = "https://raw.githubusercontent.com/a/b/HEAD/README.md";
        assert!(readable(r, "packages/x/README.md\n").unwrap().contains("a/b/HEAD/packages/x/README.md") && readable(r, "# Title\nText").is_none() && readable(r, "../x.md").is_none());
        assert!(readable("https://one.example/", "{}").is_none() && readable(a, "no json").is_none());
    }
    /// On Windows the app itself asks, as it does for the owner. A development computer
    /// behind a proxy, which the app refuses, fetches with curl; the rest is the same.
    #[test]
    #[ignore = "needs the internet and curl"]
    fn real_places_answer_and_their_addresses_can_be_read() {
        let get = |u: &str| { if cfg!(windows) { return match web::read(u) { Ok(web::Page::Text(t, _)) => ("200".to_owned(), t), Ok(web::Page::Moved(to)) => ("moved".into(), to), Err(code) => (code.into(), String::new()) } } let o = std::process::Command::new("curl").args(["-sS", "-m", "25", "-A", "Mozilla/5.0 (compatible; DAKZO)", "-H", "Accept: text/html,text/plain,application/json;q=0.8", "-w", "%{http_code}", u]).output().unwrap(); let t = String::from_utf8_lossy(&o.stdout).into_owned(); let at = t.len() - 3; (t[at..].to_owned(), t[..at].to_owned()) };
        for (key, words) in [("programming", "rust closure borrow checker"), ("code", "sqlite browser"), ("web_docs", "fetch abort"), ("packages", "date picker"), ("science", "sleep memory consolidation")] {
            let (status, body) = get(&address(key, words, "en").unwrap());
            let t = told(key, &serde_json::from_str(&body).unwrap_or_default());
            println!("== {key} {status}\n{t}");
            assert!(status == "200" && t.lines().count() >= 4, "{key} {status}: {}", files::clip(&body, 300));
            let first = t.lines().filter(|l| !l.starts_with(' ')).find_map(|l| l.split_once(": https://")).unwrap().1;
            let at = web::address(&format!("https://{first}")).unwrap();
            let (status, body) = get(&at);
            let text = readable(&at, &body).unwrap_or_else(|| web::plain(&body));
            println!("-> {at} {status}: {}\n", files::clip(&text.split_whitespace().collect::<Vec<_>>().join(" "), 200));
            assert!(status == "200" && text.len() > 40, "{at} {status}");
        }
    }
}
