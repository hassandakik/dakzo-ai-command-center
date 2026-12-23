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
fn severity(record: &Value) -> &'static str {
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
            if weight(severity(r)) > weight(worst) { worst = severity(r) }
            if let Some(v) = fixed { if safe.as_deref().is_none_or(|old| if f["ecosystem"] == "PyPI" { pypi::newer(&v, old) } else { updates::version(old).zip(updates::version(&v)).is_none_or(|(a, b)| updates::order(&b, &a).is_gt()) }) { safe = Some(v) } }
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
