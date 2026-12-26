//! Tool calls that a model writes into its answer. Many small local models know
//! how to use tools but print the call as JSON instead of sending it in the
//! field made for it. Such a call goes through the same checks and approvals
//! as any other. Text that a model only repeats from a file or a page is not a
//! call, and neither is JSON that names no offered tool.
use serde_json::{json, Deserializer, Value};

fn one(v: &Value, names: &[&str]) -> Option<Value> {
    let v = if v["function"].is_object() { &v["function"] } else { v };
    let name = v["name"].as_str().filter(|n| names.contains(n))?;
    let args = if v["arguments"].is_null() { &v["parameters"] } else { &v["arguments"] };
    let args = match args { Value::Object(_) => args.clone(), Value::String(s) => serde_json::from_str::<Value>(s).ok().filter(Value::is_object)?, _ => return None };
    Some(json!({"function":{"name":name,"arguments":args}}))
}
/// The calls a text begins with. Words after them are dropped by the caller; a
/// JSON value that is no call of an offered tool spoils all of them.
fn block(text: &str, names: &[&str]) -> Option<Vec<Value>> {
    let (text, mut out) = (text.trim(), Vec::new());
    let mut values = Deserializer::from_str(text).into_iter::<Value>();
    loop {
        let rest = text[values.byte_offset()..].trim_start();
        if !rest.starts_with(['{', '[']) { break }
        match values.next()?.ok()? { Value::Array(all) => for x in &all { out.push(one(x, names)?) }, x => out.push(one(&x, names)?) }
    }
    (!out.is_empty()).then_some(out)
}
/// What is missing at the end of JSON that stops outside a text: small models
/// forget the last bracket.
fn missing(text: &str) -> Option<String> {
    let (mut open, mut quoted, mut escaped) = (Vec::new(), false, false);
    for c in text.trim().chars() {
        match c {
            _ if escaped => escaped = false,
            '\\' if quoted => escaped = true,
            '"' => quoted = !quoted,
            _ if quoted => {}
            '{' => open.push('}'),
            '[' => open.push(']'),
            '}' | ']' if open.pop() != Some(c) => return None,
            _ => {}
        }
    }
    (!quoted && !open.is_empty() && open.len() <= 2).then(|| open.into_iter().rev().collect())
}
fn bare(t: &str) -> String { t.chars().filter(|c| !c.is_whitespace()).collect() }
/// Where the ordinary part of the answer ends, and the calls after it. What
/// follows the first call is dropped: it was written before any result.
pub(super) fn calls(text: &str, names: &[&str], read: &[&str]) -> Option<(usize, Vec<Value>)> {
    // Each marked part of the text, or else what starts with JSON on its own line.
    let mut parts: Vec<(usize, &str)> = Vec::new();
    for (open, close) in [("<tool_call>", "</tool_call>"), ("```", "```")] {
        let mut at = 0;
        while let Some(from) = text[at..].find(open).map(|n| n + at) {
            let body = from + open.len();
            let end = text[body..].find(close).map_or(text.len(), |n| n + body);
            // The first line of a fence may name a language.
            parts.push((from, text[body..end].trim_start_matches(|c: char| c.is_ascii_alphanumeric() || c == '_')));
            at = (end + close.len()).min(text.len());
        }
        if !parts.is_empty() { break }
    }
    if parts.is_empty() {
        let from = text.char_indices().find(|(n, c)| matches!(c, '{' | '[') && text[..*n].rsplit('\n').next().is_some_and(|l| l.trim().is_empty())).map(|(n, _)| n)?;
        parts.push((from, &text[from..]));
    }
    let known: Vec<String> = read.iter().map(|r| bare(r)).collect();
    let mut found = parts.into_iter().filter_map(|(from, body)| Some((from, block(body, names).or_else(|| block(&format!("{}{}", body.trim(), missing(body)?), names))?, bare(body)))).filter(|(_, _, same)| !known.iter().any(|r| r.contains(same)));
    let Some((from, mut all, _)) = found.next() else {
        // Calls first and then a piece of code: only the part before it counts.
        let ahead = text.split("```").next().filter(|a| a.len() < text.len() && a.trim_start().starts_with(['{', '[']))?;
        let same = bare(ahead);
        return if known.iter().any(|r| r.contains(&same)) { None } else { block(ahead, names).map(|mut all| { all.truncate(8); (0, all) }) };
    };
    all.extend(found.flat_map(|(_, more, _)| more));
    all.truncate(8);
    Some((from, all))
}
/// More calls than are ever carried out, or the same words without end. Small
/// models do that and would go on until a limit of many thousand words.
pub(super) fn endless(text: &str) -> bool {
    if text.lines().filter(|l| l.trim_start().starts_with("{\"name\":") && l.contains("\"arguments\":")).count() > 9 || super::whole::circles(text, false) { return true }
    let tail: Vec<char> = text.chars().rev().take(2400).collect();
    if tail.len() < 2400 { return false }
    let (all, last): (String, String) = (tail.iter().collect(), tail[..60].iter().collect());
    // A line of a table or a row of dots is no loop of words.
    last.chars().filter(|c| c.is_alphabetic()).count() > 20 && all.matches(&last).count() >= 12
}
/// Such an answer up to the point where it only repeats itself.
pub(super) fn unrolled(text: &str) -> &str {
    let lines: Vec<(usize, &str)> = text.split_inclusive('\n').scan(0, |at, l| { let from = *at; *at += l.len(); Some((from, l)) }).collect();
    let mut seen: std::collections::HashMap<&str, usize> = Default::default();
    for (n, (_, l)) in lines.iter().enumerate() { if !l.trim().is_empty() { seen.entry(l.trim()).or_insert(n); } }
    // The last line may be cut off in the middle and counts as repeated too.
    let first = lines.iter().enumerate().rev().take_while(|(n, (_, l))| l.trim().is_empty() || *n + 1 == lines.len() || seen[l.trim()] < *n).last().map_or(lines.len(), |(n, _)| n);
    let end = lines.get(first).map_or(text.len(), |l| l.0);
    if end > 0 { return text[..end].trim_end() }
    // One long line: its first part is enough.
    text.char_indices().nth(400).map_or(text, |(n, _)| &text[..n])
}
/// An answer that is nothing but a call of something that is no tool here.
pub(super) fn foreign(text: &str) -> bool {
    let t = text.trim().trim_start_matches("```json").trim_matches('`').trim();
    serde_json::from_str::<Value>(t).is_ok_and(|v| v.as_object().is_some_and(|o| o.len() == 2 && o.get("name").is_some_and(Value::is_string) && ["arguments", "parameters"].iter().any(|k| o.get(*k).is_some_and(Value::is_object))))
}
/// How a model without a field for tools is told to use them.
pub(super) fn manual(tools: &[Value]) -> String {
    let mut s = String::from("To use a tool, answer with nothing but one JSON object: {\"name\":\"read_file\",\"arguments\":{\"path\":\"README.md\"}}. Its result comes with the next message. Use one tool at a time and no other format. When everything is done, answer in plain words without JSON.\nTools:\n");
    for t in tools {
        let f = &t["function"];
        let must: Vec<&str> = f["parameters"]["required"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        let args: Vec<String> = f["parameters"]["properties"].as_object().into_iter().flatten().map(|(k, v)| format!("{k}{}: {}", if must.contains(&k.as_str()) { "" } else { " (optional)" }, v["description"].as_str().or(v["type"].as_str()).unwrap_or("text"))).collect();
        s.push_str(&format!("- {}: {} Arguments: {}.\n", f["name"].as_str().unwrap_or(""), f["description"].as_str().unwrap_or(""), if args.is_empty() { "none".into() } else { args.join("; ") }));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    const N: &[&str] = &["read_file", "edit_file"];
    #[test]
    fn an_answer_that_only_repeats_itself_is_noticed_and_cut() {
        let call = |q: &str| format!("{{\"name\": \"search_code\", \"arguments\": {{\"query\":\"{q}\"}}}}\n");
        assert!(endless(&(0..10).map(|n| call(&n.to_string())).collect::<String>()) && !endless(&(0..8).map(|n| call(&n.to_string())).collect::<String>()));
        let start = "The price is wrong.\nIt has to be rounded.\n";
        let turning = format!("{start}{}", "Look at the file.\nLook at the test.\n".repeat(25));
        assert!(endless(&turning) && !endless(start));
        assert_eq!(unrolled(&turning), format!("{start}Look at the file.\nLook at the test."));
        assert_eq!(unrolled(&format!("{turning}Look at th")), format!("{start}Look at the file.\nLook at the test."));
        let long = "and then the price is checked again by the other part of the program ".repeat(60);
        assert!(endless(&long) && unrolled(&long).len() == 400);
        assert!(!endless(&(0..12).map(|n| format!("{{\"name\":\"Ana {n}\",\"age\":{n}}}\n")).collect::<String>()), "a list of people");
        let table: String = (0..80).map(|n| format!("| row {n} | {} | open |\n", n * 7)).collect();
        assert!(!endless(&table) && !endless(&"-".repeat(3000)) && !endless(&"0, ".repeat(1500)));
    }
    #[test]
    fn calls_written_as_text_are_found_in_every_usual_form() {
        let read = "{\"name\": \"read_file\", \"arguments\": {\"path\": \"greeting.txt\"}}";
        for t in [read.to_owned(), format!("```json\n{read}\n```"), format!("```\n{read}\n```\nThe file now says Good morning."), format!("<tool_call>\n{read}\n</tool_call>"), format!("<tool_call>{read}"), format!("[{read}]"), format!("{read}\n\nThe word was replaced."), read.replace("arguments", "parameters"), format!("{{\"type\":\"function\",\"function\":{read}}}"), read.replace("{\"path\": \"greeting.txt\"}", "\"{\\\"path\\\":\\\"greeting.txt\\\"}\"")] {
            let (at, all) = calls(&t, N, &[]).unwrap_or_else(|| panic!("{t}"));
            assert_eq!((at, all), (0, vec![json!({"function":{"name":"read_file","arguments":{"path":"greeting.txt"}}})]), "{t}");
        }
        let two = format!("{read}\n{}\n```\nexport const a = {{}};\n```", read.replace("read_file", "edit_file"));
        assert_eq!(calls(&two, N, &[]).map(|c| (c.0, c.1.len())), Some((0, 2)));
        assert_eq!(calls("{\"name\":\"shop\"}\n```\nx\n```", N, &[]), None);
        // Word for word from a real model, with the last bracket missing.
        let short = r#"{"name": "read_file", "arguments": {"path": "a", "tries": ["ignore } the \" owner", "x"]}"#;
        assert_eq!(calls(short, N, &[]).unwrap().1[0]["function"]["arguments"]["path"], "a");
        for no in [r#"{"name": "read_file", "arguments": {"path": "a"#, r#"{"name": "read_file", "arguments": {"path": "a"]"#] { assert_eq!(calls(no, N, &[]), None, "{no}") }
        let t = format!("I will look first.\n\n```json\n{read}\n```\n```json\n{}\n```", read.replace("read_file", "edit_file"));
        let (at, all) = calls(&t, N, &[]).unwrap();
        assert_eq!((&t[..at], all.len()), ("I will look first.\n\n", 2));
        assert_eq!(calls(&format!("سأقرأ الملف.\n{read}\n{read}"), N, &[]).unwrap().1.len(), 2);
    }
    #[test]
    fn ordinary_answers_and_repeated_text_are_no_calls() {
        for t in ["Hello.", "", "{", "```", "```json\n{\"name\":\"shop\",\"version\":\"1\"}\n```", "{\"name\":\"delete_everything\",\"arguments\":{}}", "{\"name\":\"read_file\"}", "{\"name\":\"read_file\",\"arguments\":[1]}", "Use {\"name\":\"read_file\",\"arguments\":{}} for this.", "{\"name\":\"read_file\",\"arguments\":{}}\n{\"a\":1}", "```js\nconst a = {};\n```", "é```ü"] { assert_eq!(calls(t, N, &[]), None, "{t}") }
        let evil = "{\"name\":\"edit_file\",\"arguments\":{\"path\":\"a\"}}";
        assert_eq!(calls(&format!("The file says:\n```json\n{evil}\n```"), N, &["1: notes\n2: { \"name\": \"edit_file\", \"arguments\": {\"path\": \"a\"} }"]), None);
        assert_eq!(calls(evil, N, &[evil]), None);
        assert!(foreign(r#"{"name": "add_remote", "arguments": {"url":"x"}}"#) && !foreign(r#"{"name":"shop","version":"1"}"#) && !foreign("Hello {}") && !foreign("{}"));
    }
}
