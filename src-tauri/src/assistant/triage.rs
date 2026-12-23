//! Known vulnerabilities, checked again against the full public record: does
//! it really cover the installed version, how bad is it, which version is
//! safe, and does the code use the package at all. The order follows from that.
use super::{checks::Fetch, files, pypi, store::R, updates};
use serde_json::{json, Value};
use std::{cmp::Ordering, collections::{BTreeMap, BTreeSet}, path::Path};

const ASKED: usize = 100;

/// Whether one public record covers this version, and the first safe one.
/// `None` means its version numbers cannot be compared here.
fn covers(record: &Value, name: &str, version: &str) -> (Option<bool>, Option<String>) {
    let parts: Vec<&Value> = record["affected"].as_array().into_iter().flatten().filter(|a| a["package"]["name"].as_str().is_some_and(|n| n.eq_ignore_ascii_case(name) || a["package"]["ecosystem"] == "PyPI" && pypi::plain(n) == pypi::plain(name))).collect();
    if parts.is_empty() { return (Some(false), None) }
    let listed = parts.iter().any(|a| a["versions"].as_array().into_iter().flatten().any(|v| v == version));
    // Python has its own order of versions.
    let py = parts.iter().any(|a| a["package"]["ecosystem"] == "PyPI");
    let known_order = |v: &str| if py { pypi::key(v).is_some() } else { updates::version(v).is_some() };
    let compare = |a: &str, b: &str| if py { pypi::key(a).cmp(&pypi::key(b)) } else { updates::version(a).zip(updates::version(b)).map_or(Ordering::Equal, |(a, b)| updates::order(&a, &b)) };
    if !known_order(version) { return (listed.then_some(true), None) }
    let (mut hit, mut known, mut safe) = (listed, false, None::<String>);
    for r in parts.iter().flat_map(|a| a["ranges"].as_array().into_iter().flatten()).filter(|r| r["type"] != "GIT") {
        let mut inside = false;
        for e in r["events"].as_array().into_iter().flatten() {
            for (key, enter) in [("introduced", true), ("fixed", false), ("last_affected", false)] {
                let Some(v) = e[key].as_str().map(|v| if v == "0" { "0.0.0" } else { v }) else { continue };
                if !known_order(v) { known = false; continue }
                known = true;
                let side = compare(version, v);
                if enter { if side.is_ge() { inside = true } }
                else if side == Ordering::Greater || key == "fixed" && side.is_ge() { inside = false }
                else if inside && key == "fixed" && safe.as_ref().is_none_or(|old| compare(v, old).is_gt()) { safe = Some(v.into()) }
            }
        }
        hit |= inside;
    }
    (if hit { Some(true) } else if known { Some(false) } else { None }, safe)
}
/// The base score of a CVSS 3 vector, for records that name no word for it.
fn score(vector: &str) -> Option<f64> {
    let part = |k: &str| vector.split('/').find_map(|p| p.strip_prefix(k)?.strip_prefix(':'));
    if !vector.starts_with("CVSS:3") { return None }
    let wide = part("S")? == "C";
    let harm = |k: &str| Some(match part(k)? { "H" => 0.56, "L" => 0.22, "N" => 0.0, _ => return None });
    let reach = match part("AV")? { "N" => 0.85, "A" => 0.62, "L" => 0.55, "P" => 0.2, _ => return None };
    let effort = match part("AC")? { "L" => 0.77, "H" => 0.44, _ => return None };
    let rights = match (part("PR")?, wide) { ("N", _) => 0.85, ("L", true) => 0.68, ("L", false) => 0.62, ("H", true) => 0.5, ("H", false) => 0.27, _ => return None };
    let person = match part("UI")? { "N" => 0.85, "R" => 0.62, _ => return None };
    let loss = 1.0 - (1.0 - harm("C")?) * (1.0 - harm("I")?) * (1.0 - harm("A")?);
    let impact = if wide { 7.52 * (loss - 0.029) - 3.25 * (loss - 0.02_f64).powi(15) } else { 6.42 * loss };
    if impact <= 0.0 { return Some(0.0) }
    let sum = impact + 8.22 * reach * effort * rights * person;
    // Rounded up to one decimal, as the standard says.
    Some((((if wide { 1.08 * sum } else { sum }).min(10.0) * 100_000.0).round() / 10_000.0).ceil() / 10.0)
}
fn severity(record: &Value) -> &'static str {
    let word = named(record);
    if word != "unknown" { return word }
    let best = record["severity"].as_array().into_iter().flatten().filter_map(|s| score(s["score"].as_str()?)).fold(None, |a: Option<f64>, b| Some(a.map_or(b, |a| a.max(b))));
    match best { Some(s) if s >= 9.0 => "critical", Some(s) if s >= 7.0 => "high", Some(s) if s >= 4.0 => "medium", Some(s) if s > 0.0 => "low", _ => "unknown" }
}
fn named(record: &Value) -> &'static str {
    match record["database_specific"]["severity"].as_str().map(str::to_ascii_uppercase).as_deref() { Some("CRITICAL") => "critical", Some("HIGH") => "high", Some("MODERATE" | "MEDIUM") => "medium", Some("LOW") => "low", _ => "unknown" }
}
fn weight(s: &str) -> usize { ["low", "medium", "unknown", "high", "critical"].iter().position(|x| *x == s).unwrap_or(2) }

/// Names of packages that the project's own code mentions as a whole word in quotes or an import.
fn used(root: &Path, names: &BTreeSet<String>, stop: &dyn Fn() -> bool) -> R<BTreeSet<String>> {
    let mut out = BTreeSet::new();
    files::each_text(root, stop, &mut |path, text| {
        let end = path.rsplit_once('.').map_or("", |(_, e)| e);
        if !["js", "jsx", "ts", "tsx", "mjs", "cjs", "vue", "svelte", "py", "rs", "go", "java", "kt", "rb", "php", "cs"].contains(&end) { return }
        for n in names {
            if out.contains(n) { continue }
            let word = n.replace('-', "_");
            let quoted = ["'", "\"", "`"].iter().any(|q| text.contains(&format!("{q}{n}{q}")) || text.contains(&format!("{q}{n}/")));
            if quoted || end == "rs" && text.contains(&format!("{word}::")) || matches!(end, "py" | "rs") && text.lines().any(|l| { let l = l.trim_start(); ["import ", "from ", "use "].iter().any(|k| l.strip_prefix(k).is_some_and(|r| r.starts_with(&word) && !r[word.len()..].starts_with(|c: char| c.is_alphanumeric() || c == '_'))) }) { out.insert(n.clone()); }
        }
    })?;
    Ok(out)
}

fn later(f: &Value, a: &str, b: &str) -> bool { if f["ecosystem"] == "PyPI" { pypi::newer(a, b) } else { updates::version(b).zip(updates::version(a)).is_none_or(|(b, a)| updates::order(&a, &b).is_gt()) } }
/// Completes the findings of the quick question. A record that does not cover
/// the version, or was withdrawn, takes its finding away; one that could not
/// be read leaves it as suspected.
pub(super) fn verify(root: &Path, found: Vec<Value>, fetch: Fetch, stop: &dyn Fn() -> bool) -> R<Vec<Value>> {
    let mut records: BTreeMap<String, Option<Value>> = BTreeMap::new();
    let names = found.iter().filter_map(|f| f["path"].as_str()?.rsplit_once(' ').map(|(n, _)| n.to_owned())).collect();
    let imported = used(root, &names, stop)?;
    let direct: BTreeMap<String, bool> = std::fs::read_to_string(root.join("package.json")).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).map(|m| [("devDependencies", true), ("dependencies", false)].iter().flat_map(|(k, dev)| m[*k].as_object().into_iter().flatten().map(|(n, _)| (n.clone(), *dev))).collect()).unwrap_or_default();
    let others = super::systems::direct(root);
    let mut out = Vec::new();
    for mut f in found {
        let Some((name, version)) = f["path"].as_str().and_then(|p| p.rsplit_once(' ')).map(|(a, b)| (a.to_owned(), b.to_owned())) else { continue };
        let ids: Vec<String> = f["note"].as_str().unwrap_or("").split(", ").map(str::to_owned).collect();
        let (mut sure, mut open, mut worst, mut safe) = (false, false, "low", None::<String>);
        let mut rated: Vec<(String, Vec<String>, &str)> = Vec::new();
        for id in &ids {
            if stop() { return Err("CANCELLED") }
            if !records.contains_key(id) {
                let got = if records.len() >= ASKED { None } else { fetch(&format!("https://api.osv.dev/v1/vulns/{id}"), None).ok().filter(|(s, v)| *s == 200 && v["id"] == id.as_str()).map(|(_, v)| v) };
                records.insert(id.clone(), got);
            }
            let Some(r) = &records[id] else { open = true; continue };
            if r["withdrawn"].is_string() { continue }
            let (hit, fixed) = covers(r, &name, &version);
            match hit { Some(true) => sure = true, None => open = true, Some(false) => continue }
            rated.push((id.clone(), r["aliases"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect(), severity(r)));
            if let Some(v) = fixed { if safe.as_deref().is_none_or(|old| later(&f, &v, old)) { safe = Some(v) } }
        }
        // The same weakness stands in several lists; one without a rating adds nothing to its twin with one.
        for (id, also, s) in &rated {
            let twin = *s == "unknown" && rated.iter().any(|(i, a, x)| i != id && *x != "unknown" && (also.contains(i) || a.contains(id) || a.iter().any(|n| also.contains(n))));
            if !twin && weight(s) > weight(worst) { worst = s }
        }
        // The version that mends these may have a weakness of its own, found later.
        for _ in 0..4 {
            let Some(at) = safe.clone().filter(|_| sure) else { break };
            let ask = json!({"queries":[{"package":{"name":name,"ecosystem":f["ecosystem"].as_str().unwrap_or("npm")},"version":at}]});
            let Ok((200, answer)) = fetch("https://api.osv.dev/v1/querybatch", Some(&ask)) else { break };
            let mut next = None::<String>;
            for id in answer["results"][0]["vulns"].as_array().into_iter().flatten().filter_map(|v| v["id"].as_str()) {
                if stop() { return Err("CANCELLED") }
                if !records.contains_key(id) && records.len() < ASKED { records.insert(id.to_owned(), fetch(&format!("https://api.osv.dev/v1/vulns/{id}"), None).ok().filter(|(s, v)| *s == 200 && v["id"] == id).map(|(_, v)| v)); }
                let Some(Some(r)) = records.get(id) else { continue };
                if r["withdrawn"].is_string() { continue }
                if let (Some(true), Some(v)) = covers(r, &name, &at) { if next.as_deref().unwrap_or(&at) != v && later(&f, &v, next.as_deref().unwrap_or(&at)) { next = Some(v) } }
            }
            if next.is_none() { break }
            safe = next;
        }
        if !sure && !open { continue }
        if !sure && worst == "low" { worst = "unknown" }
        let (uses, dev) = (imported.contains(&name), match f["ecosystem"].as_str().unwrap_or("npm") { "npm" => direct.get(&name).copied(), eco => others.get(&(eco.to_owned(), pypi::plain(&name))).copied() });
        f["certainty"] = if sure { "confirmed" } else { "suspected" }.into();
        f["severity"] = worst.into();
        f["level"] = match worst { "critical" | "high" | "unknown" => "high", "medium" => "medium", _ => "low" }.into();
        f["fixed"] = json!(safe);
        f["used"] = uses.into();
        f["dev"] = (dev == Some(true)).into();
        f["direct"] = dev.is_some().into();
        f["order"] = (weight(worst) * 4 + usize::from(sure) + usize::from(uses) + usize::from(dev != Some(true))).into();
        out.push(f);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    pub(super) fn record(id: &str, severity: &str, from: &str, fixed: &str) -> Value { json!({"id":id,"database_specific":{"severity":severity},"affected":[{"package":{"name":"list","ecosystem":"npm"},"ranges":[{"type":"SEMVER","events":[{"introduced":from},{"fixed":fixed}]}]}]}) }
    #[test]
    fn a_record_is_compared_with_the_installed_version() {
        let r = record("A", "HIGH", "0", "1.4.0");
        assert_eq!(covers(&r, "list", "1.0.0"), (Some(true), Some("1.4.0".into())));
        assert_eq!(covers(&r, "list", "1.4.0").0, Some(false));
        assert_eq!(covers(&r, "other", "1.0.0").0, Some(false));
        assert_eq!(covers(&record("A", "HIGH", "2.0.0", "2.1.0"), "list", "1.0.0").0, Some(false));
        let two = json!({"affected":[{"package":{"name":"list"},"ranges":[{"type":"ECOSYSTEM","events":[{"introduced":"0"},{"fixed":"1.0.5"},{"introduced":"2.0.0"},{"fixed":"2.0.3"}]}]}]});
        assert_eq!(covers(&two, "list", "2.0.1"), (Some(true), Some("2.0.3".into())));
        assert_eq!(covers(&two, "list", "1.5.0").0, Some(false));
        assert_eq!(covers(&json!({"affected":[{"package":{"name":"list"},"versions":["1.0.0"]}]}), "list", "1.0.0").0, Some(true));
        assert_eq!(covers(&json!({"affected":[{"package":{"name":"list"},"ranges":[{"type":"SEMVER","events":[{"introduced":"1.0.0"},{"last_affected":"1.2.0"}]}]}]}), "list", "1.2.0").0, Some(true));
        assert_eq!(covers(&json!({"affected":[{"package":{"name":"list"}}]}), "list", "1.0.0").0, None);
    }
    #[test]
    fn the_safe_version_is_safe_itself_and_a_twin_without_a_rating_changes_nothing() {
        let root = std::env::temp_dir().join(format!("dakzo-triage-{}", super::super::store::id()));
        std::fs::create_dir_all(&root).unwrap();
        let f = json!({"key":"k","kind":"vulnerable","level":"high","path":"list 1.0.0","note":"A, P"});
        let fetch = |u: &str, b: Option<&Value>| {
            if let Some(b) = b { return Ok((200, json!({"results":[match b["queries"][0]["version"].as_str().unwrap() { "1.4.0" => json!({"vulns":[{"id":"N"}]}), "1.4.2" => json!({"vulns":[{"id":"L"}]}), _ => json!({}) }]}))) }
            let mut twin = record("P", "", "0", "1.4.0"); twin["aliases"] = json!(["CVE-1", "A"]);
            Ok((200, match u.rsplit('/').next().unwrap() { "A" => record("A", "LOW", "0", "1.4.0"), "P" => twin, "N" => record("N", "HIGH", "1.3.0", "1.4.2"), _ => record("L", "HIGH", "1.4.1", "1.5.0") }))
        };
        let out = verify(&root, vec![f], &fetch, &|| false).unwrap();
        assert_eq!((out[0]["severity"].clone(), out[0]["fixed"].clone(), out[0]["note"].clone()), (json!("low"), json!("1.5.0"), json!("A, P")));
        for (vector, want) in [("CVSS:3.1/AV:N/AC:L/PR:N/UI:N/S:U/C:H/I:H/A:H", 9.8), ("CVSS:3.1/AV:N/AC:L/PR:N/UI:R/S:C/C:L/I:L/A:N", 6.1), ("CVSS:3.0/AV:N/AC:L/PR:N/UI:N/S:U/C:N/I:N/A:L", 5.3), ("CVSS:3.1/AV:L/AC:H/PR:H/UI:R/S:U/C:N/I:N/A:N", 0.0)] { assert_eq!(score(vector), Some(want), "{vector}") }
        assert_eq!((score("CVSS:4.0/AV:N"), score("CVSS:3.1/AV:N")), (None, None));
        assert_eq!(severity(&json!({"severity":[{"type":"CVSS_V3","score":"CVSS:3.1/AV:N/AC:L/PR:N/UI:N/S:U/C:N/I:N/A:L"}]})), "medium");
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn findings_are_verified_and_the_worst_used_one_comes_first() {
        let root = std::env::temp_dir().join(format!("dakzo-triage-{}", super::super::store::id()));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("a.js"), "import list from 'list';\n").unwrap();
        std::fs::write(root.join("package.json"), r#"{"dependencies":{"list":"1"},"devDependencies":{"tool":"1"}}"#).unwrap();
        let f = |p: &str, ids: &str| json!({"key":"k","kind":"vulnerable","level":"high","path":p,"note":ids});
        let fetch = |u: &str, _: Option<&Value>| Ok(match u.rsplit('/').next().unwrap() { "A" => (200, record("A", "CRITICAL", "0", "1.4.0")), "B" => (200, record("B", "HIGH", "3.0.0", "3.1.0")), "W" => { let mut r = record("W", "HIGH", "0", "9.0.0"); r["withdrawn"] = "2026".into(); (200, r) } _ => (500, Value::Null) });
        let out = verify(&root, vec![f("list 1.0.0", "A, B, W"), f("list 1.1.0", "B"), f("list 1.2.0", "W"), f("tool 1.0.0", "X")], &fetch, &|| false).unwrap();
        assert_eq!(out.len(), 2, "not covered and withdrawn ones are gone");
        assert_eq!((out[0]["certainty"].clone(), out[0]["severity"].clone(), out[0]["fixed"].clone(), out[0]["used"].clone(), out[0]["dev"].clone()), (json!("confirmed"), json!("critical"), json!("1.4.0"), json!(true), json!(false)));
        assert_eq!((out[1]["certainty"].clone(), out[1]["severity"].clone(), out[1]["dev"].clone()), (json!("suspected"), json!("unknown"), json!(true)));
        assert!(out[0]["order"].as_u64() > out[1]["order"].as_u64());
        std::fs::remove_dir_all(root).unwrap();
    }
}
