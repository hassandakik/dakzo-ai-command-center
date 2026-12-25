//! Browser tests the owner keeps: roles with their own way in, cases for each
//! role and made-up data, run again and again against an app on this computer.
//! Every case gets a fresh, empty browser profile.
use super::{browser::{self, Step}, files, redact, store::{self, R}, work, Assistant, Inner};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub(crate) struct Role { name: String, steps: String }
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub(crate) struct Case { name: String, role: String, path: String, steps: String }
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub(crate) struct Suite { name: String, url: String, roles: Vec<Role>, cases: Vec<Case> }

/// One step per line: `fill Email = ann`, `click Send`, `expect Hello`, `absent Delete`.
fn steps(text: &str) -> R<Vec<Step>> {
    let list: Vec<Value> = text.lines().map(str::trim).filter(|l| !l.is_empty()).map(|l| {
        let (word, rest) = l.split_once(char::is_whitespace).ok_or("SUITE_STEP_REJECTED")?;
        match word.to_lowercase().as_str() {
            "fill" => { let (target, value) = rest.split_once('=').ok_or("SUITE_STEP_REJECTED")?; Ok(json!({"action":"fill","target":target.trim(),"value":value.trim()})) }
            w @ ("click" | "expect" | "absent") => Ok(json!({"action":w,"target":rest.trim()})),
            _ => Err("SUITE_STEP_REJECTED"),
        }
    }).collect::<R<_>>()?;
    browser::steps(&list.into()).map_err(|_| "SUITE_STEP_REJECTED")
}
/// Made-up values: the same inside one role and run, different in the next run.
fn made_up(text: &str, seed: u64, role: &str) -> String {
    let h = files::sha(format!("{seed}\n{role}").as_bytes());
    let n = u64::from_str_radix(&h[..12], 16).unwrap_or(0);
    let pick = |all: &[&str], at: u32| all[(n >> at) as usize % all.len()].to_owned();
    let (first, last) = (pick(&["Ada", "Sam", "Lena", "Omar", "Nora", "Ivan", "Mia", "Karim"], 3), pick(&["Stone", "Rivers", "Novak", "Haddad", "Berg", "Moreau", "Silva", "Tanaka"], 9));
    let mut out = text.to_owned();
    for (key, value) in [("name", format!("{first} {last}")), ("email", format!("{}.{}@example.invalid", first.to_lowercase(), &h[..6])), ("phone", format!("+1 555 01{:02}", n % 100)), ("number", (n % 90 + 10).to_string()), ("date", format!("2030-{:02}-{:02}", n % 12 + 1, n % 28 + 1)), ("text", format!("Sample text {}", &h[6..10])), ("password", format!("Test-{}-aA1", &h[10..20])), ("id", h[..8].to_owned())] { out = out.replace(&format!("{{{{{key}}}}}"), &value) }
    out
}
fn check(s: &Suite) -> R<()> {
    let named = |n: &str| !n.trim().is_empty() && n.chars().count() <= 100 && !n.chars().any(char::is_control);
    browser::address(&s.url)?;
    if !named(&s.name) || s.roles.len() > 10 || s.cases.is_empty() || s.cases.len() > 30 || !s.roles.iter().all(|r| named(&r.name)) || !s.cases.iter().all(|c| named(&c.name) && (c.role.is_empty() || s.roles.iter().any(|r| r.name == c.role))) { return Err("SUITE_REJECTED") }
    for r in &s.roles { steps(&r.steps)?; }
    for c in &s.cases { steps(&c.steps)?; address(s, c)?; }
    let all = json!(s).to_string();
    if redact::redact(&all) != all { return Err("SUITE_HAS_SECRET") }
    Ok(())
}
/// The case may name another page, never another server.
fn address(s: &Suite, c: &Case) -> R<String> {
    let base: tauri::Url = browser::address(&s.url)?.parse().map_err(|_| "BROWSER_ADDRESS_REJECTED")?;
    let full = base.join(c.path.trim()).map_err(|_| "BROWSER_ADDRESS_REJECTED")?;
    if full.origin() != base.origin() { return Err("BROWSER_ADDRESS_REJECTED") }
    browser::address(full.as_str())
}
pub(super) fn find(inner: &Inner, project: &str, name: &str) -> R<(String, Suite)> {
    let row = store::rows(&*inner.db()?, "SELECT id,data FROM records WHERE project_id=?1 AND kind='suite' AND (id=?2 OR name=?2) LIMIT 1", &[&project, &name])?.pop().ok_or("NOT_FOUND")?;
    Ok((row["id"].as_str().unwrap_or("").into(), serde_json::from_str(row["data"].as_str().unwrap_or("")).map_err(|_| "ASSISTANT_STORE_DAMAGED")?))
}
/// Turns what a model wrote into a suite. Cases that check nothing, or whose
/// first steps name what the page does not show, are left out.
pub(super) fn drafted(goal: &str, url: &str, cases: &Value, page: &str) -> R<Suite> {
    let line = |k: &str| page.lines().find_map(|l| l.strip_prefix(k)).unwrap_or("").to_lowercase();
    let (fields, buttons) = (line("Fields: "), line("Buttons and links: "));
    let mut out: Vec<Case> = Vec::new();
    for c in cases.as_array().into_iter().flatten().take(8) {
        let (name, text) = (files::clip(c["name"].as_str().unwrap_or("").trim(), 100), c["steps"].as_str().unwrap_or("").lines().map(|l| l.trim().trim_start_matches(|c: char| c.is_ascii_digit() || ".-*) ".contains(c))).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n"));
        let Ok(list) = steps(&text) else { continue };
        let checks = list.iter().any(|s| matches!(s, Step::Expect(_) | Step::Absent(_)));
        let mut known = true;
        for s in &list {
            match s { Step::Fill(n, _) => known &= fields.contains(&n.to_lowercase()), Step::Click(n) => { known &= buttons.contains(&n.to_lowercase()); break } _ => {} }
        }
        if checks && known && !name.is_empty() && !out.iter().any(|o| o.name == name) { out.push(Case { name, role: String::new(), path: String::new(), steps: text }) }
    }
    let suite = Suite { name: files::clip(goal.lines().next().unwrap_or(""), 90), url: url.into(), roles: vec![], cases: out };
    if suite.cases.is_empty() { return Err("SUITE_DRAFT_EMPTY") }
    check(&suite)?;
    Ok(suite)
}
/// What a run will do, for the owner to read before a chat may start it.
pub(super) fn plan(s: &Suite) -> Vec<String> { s.cases.iter().map(|c| format!("{}{} — {}: {}", c.name, if c.role.is_empty() { String::new() } else { format!(" ({})", c.role) }, if c.path.is_empty() { "/" } else { &c.path }, steps(&c.steps).unwrap_or_default().iter().map(ToString::to_string).collect::<Vec<_>>().join(", "))).collect() }
/// A result counts only for the tests exactly as they were run.
fn definition(s: &Suite) -> String { files::sha(json!(s).to_string().as_bytes()) }
/// Runs every case and keeps the results with a picture of each last page.
pub(super) fn run(inner: &Inner, project: &str, id: &str, s: &Suite, stop: &dyn Fn() -> bool) -> R<Value> {
    let (browser, program) = browser::find().ok_or("BROWSER_NOT_FOUND")?;
    let seed = store::now_ms() as u64;
    let mut out = Vec::new();
    for c in &s.cases {
        if stop() { return Err("CANCELLED") }
        let way_in = s.roles.iter().find(|r| r.name == c.role).map_or("", |r| r.steps.as_str());
        let all = steps(&made_up(&format!("{way_in}\n{}", c.steps), seed, &c.role))?;
        // A page that cannot be opened fails this case; the others still run.
        let (passed, text, shot) = match browser::test(&program, &inner.dir.join("browser"), &address(s, c)?, &all, stop) {
            Ok(r) => (r.passed, redact::redact(&r.text), r.screenshot),
            Err("CANCELLED") => return Err("CANCELLED"),
            Err(code) => (false, code.to_owned(), None),
        };
        let shot = match shot { Some(png) => Some(inner.keep(project, &format!("{} - {}.png", s.name, c.name), &png)?), None => None };
        out.push(json!({"name":c.name,"role":c.role,"passed":passed,"text":text,"screenshot":shot}));
    }
    let failed = out.iter().filter(|c| c["passed"] == false).count();
    let (db, now) = (inner.db()?, store::now_ms());
    let result = json!({"browser":browser,"cases":out,"failed":failed,"definition":definition(s)});
    store::exec(&db, "INSERT INTO records VALUES(?1,?2,NULL,'suite_run',?3,?4,?5,?6,?6)", &[&store::id(), &project, &id, &if failed == 0 { "passed" } else { "failed" }, &result.to_string(), &now])?;
    store::exec(&db, "DELETE FROM records WHERE kind='suite_run' AND name=?1 AND id NOT IN(SELECT id FROM records WHERE kind='suite_run' AND name=?1 ORDER BY created_ms DESC,rowid DESC LIMIT 10)", &[&id])?;
    Ok(result)
}

impl Assistant {
    pub(super) fn suites(&self, project: &str) -> R<Value> {
        let db = self.inner.db()?;
        let mut all = store::rows(&db, "SELECT id,data,updated_ms FROM records WHERE project_id=?1 AND kind='suite' ORDER BY name COLLATE NOCASE", &[&project])?;
        for s in &mut all {
            work::unpack(s, "data");
            let mut runs = store::rows(&db, "SELECT data,state,created_ms FROM records WHERE kind='suite_run' AND name=?1 ORDER BY created_ms DESC,rowid DESC LIMIT 10", &[&s["id"].as_str().unwrap_or("")])?;
            if let Some(r) = runs.first_mut() { work::unpack(r, "data") }
            if let Some(r) = runs.first_mut() {
                let now = serde_json::from_value::<Suite>(s["data"].clone()).ok().map(|s| definition(&s));
                r["definition_matches"] = (now.is_some() && r["data"]["definition"].as_str() == now.as_deref()).into();
            }
            s["last"] = runs.first().cloned().unwrap_or_default();
            s["history"] = runs.iter().map(|r| r["state"].clone()).collect::<Vec<_>>().into();
        }
        Ok(json!({"suites":all,"browser":browser::find().map(|b| b.0),"job":super::asking::job(&db, project, "suites")?}))
    }
    pub(super) fn save_suite(&self, project: &str, id: Option<String>, suite: Suite) -> R<Value> {
        check(&suite)?;
        let (db, now) = (self.inner.db()?, store::now_ms());
        if store::rows(&db, "SELECT id FROM records WHERE project_id=?1 AND kind='suite' AND name=?2 AND id<>?3", &[&project, &suite.name.trim(), &id.as_deref().unwrap_or("")])?.pop().is_some() { return Err("SUITE_NAME_TAKEN") }
        match id {
            Some(id) => store::one(&db, "UPDATE records SET name=?3,data=?4,updated_ms=?5 WHERE id=?1 AND project_id=?2 AND kind='suite'", &[&id, &project, &suite.name.trim(), &json!(suite).to_string(), &now])?,
            None => { store::exec(&db, "INSERT INTO records VALUES(?1,?2,NULL,'suite',?3,'',?4,?5,?5)", &[&store::id(), &project, &suite.name.trim(), &json!(suite).to_string(), &now])?; }
        }
        Ok(Value::Null)
    }
    pub(super) fn run_suite(&self, project: &str, id: &str) -> R<Value> {
        (self.inner.fence)()?;
        let (id, suite) = find(&self.inner, project, id)?;
        run(&self.inner, project, &id, &suite, &|| (self.inner.fence)().is_err())
    }
    pub(super) fn delete_suite(&self, project: &str, id: &str) -> R<Value> {
        let db = self.inner.db()?;
        store::one(&db, "DELETE FROM records WHERE id=?1 AND project_id=?2 AND kind='suite'", &[&id, &project])?;
        store::exec(&db, "DELETE FROM records WHERE kind='suite_run' AND name=?1", &[&id])?;
        Ok(Value::Null)
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use super::super::services::Bench;
    use std::io::{Read, Write};
    /// A shop with a sign-in: only staff see the delete button.
    pub(in super::super) fn shop() -> String {
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://127.0.0.1:{}/", server.local_addr().unwrap().port());
        // A browser also opens lines in advance and says nothing on them.
        std::thread::spawn(move || for mut c in server.incoming().flatten() { std::thread::spawn(move || {
            let mut b = [0; 4096];
            let _ = c.read(&mut b);
            let body = r#"<title>Shop</title><main id=m><label>Email <input id=e></label><label>Role <select id=r><option>visitor<option>staff</select></label><button onclick="const e=document.getElementById('e').value,r=document.getElementById('r').value;document.getElementById('m').innerHTML='Hello '+e+(r==='staff'?'<button>Delete order</button>':'')">Sign in</button></main><script>console.error('slow query')</script>"#;
            let _ = c.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).as_bytes());
        }); });
        url
    }
    #[test]
    fn made_up_data_is_stable_in_a_role_and_steps_are_strict() {
        let text = "{{name}} {{email}} {{password}} {{unknown}}";
        assert_eq!(made_up(text, 1, "staff"), made_up(text, 1, "staff"));
        assert_ne!(made_up(text, 1, "staff"), made_up(text, 2, "staff"));
        assert_ne!(made_up(text, 1, "staff"), made_up(text, 1, "visitor"));
        assert!(made_up(text, 1, "staff").ends_with("{{unknown}}") && made_up("{{email}}", 1, "").ends_with("@example.invalid"));
        assert_eq!(steps("fill Email = a=b\n\n click Send\nabsent Delete").unwrap(), [Step::Fill("Email".into(), "a=b".into()), Step::Click("Send".into()), Step::Absent("Delete".into())]);
        for bad in ["run x", "fill Email", "click", "expect"] { assert_eq!(steps(bad), Err("SUITE_STEP_REJECTED"), "{bad}") }
    }
    #[test]
    fn roles_run_with_made_up_data_and_every_case_keeps_its_evidence() {
        if browser::find().is_none() { eprintln!("no browser here"); return }
        let b = Bench::new();
        let ask = |v: Value| b.call(json!({"op":"work","request":v}));
        let suite = |url: &str, path: &str, secret: &str| json!({"name":"Orders","url":url,"roles":[
            {"name":"staff","steps":"fill Email = {{email}}\nfill Role = staff\nclick Sign in"},{"name":"visitor","steps":"fill Email = {{email}}\nclick Sign in"}],
            "cases":[{"name":"Staff can delete","role":"staff","path":"","steps":"expect @example.invalid\nexpect Delete order"},{"name":"Visitors cannot","role":"visitor","path":path,"steps":format!("expect Hello\nabsent Delete order{secret}")},{"name":"Wrong hope","role":"visitor","path":"","steps":"expect Delete order"}]});
        let url = shop();
        let save = |s: Value| ask(json!({"do":"save_suite","project_id":b.project,"id":null,"suite":s}));
        assert_eq!(save(suite("https://example.com", "", "")), Err("BROWSER_ADDRESS_REJECTED"));
        assert_eq!(save(suite(&url, "http://localhost:1/", "")), Err("BROWSER_ADDRESS_REJECTED"));
        assert_eq!(save(suite(&url, "", "\nfill Key = ghp_abcdefghijklmnopqrstuvwxyz0123456789")), Err("SUITE_HAS_SECRET"));
        save(suite(&url, "/orders", "")).unwrap();
        assert_eq!(save(suite(&url, "", "")), Err("SUITE_NAME_TAKEN"));
        let id = ask(json!({"do":"suites","project_id":b.project})).unwrap()["suites"][0]["id"].as_str().unwrap().to_owned();
        let r = ask(json!({"do":"run_suite","project_id":b.project,"id":id})).unwrap();
        assert_eq!((r["failed"].clone(), r["cases"].as_array().unwrap().iter().map(|c| c["passed"].clone()).collect::<Vec<_>>()), (json!(1), vec![json!(true), json!(true), json!(false)]), "{r:#}");
        assert!(r["cases"][0]["text"].as_str().unwrap().contains("error: slow query"));
        let seen = ask(json!({"do":"suites","project_id":b.project})).unwrap()["suites"][0].clone();
        assert_eq!((seen["history"].clone(), seen["last"]["data"]["failed"].clone()), (json!(["failed"]), json!(1)));
        // The result belongs to the tests as they were run, not to a later version of them.
        let matches = || ask(json!({"do":"suites","project_id":b.project})).unwrap()["suites"][0]["last"]["definition_matches"].clone();
        let keep = |path: &str| ask(json!({"do":"save_suite","project_id":b.project,"id":id,"suite":suite(&url, path, "")})).unwrap();
        assert_eq!(matches(), true);
        keep("/other");
        assert_eq!(matches(), false);
        keep("/orders");
        assert_eq!(matches(), true);
        // A run from before this was recorded proves nothing about the tests of today.
        store::exec(&b.a.inner.db().unwrap(), "UPDATE records SET data=json_remove(data,'$.definition') WHERE kind='suite_run'", &[]).unwrap();
        assert_eq!(matches(), false);
        let shot = &r["cases"][0]["screenshot"];
        assert!(b.call(json!({"op":"artifact","id":shot})).unwrap()["data_url"].as_str().unwrap().starts_with("data:image/png"));
        b.stop.store(true, std::sync::atomic::Ordering::SeqCst);
        assert!(ask(json!({"do":"run_suite","project_id":b.project,"id":id})).is_err());
    }
}
