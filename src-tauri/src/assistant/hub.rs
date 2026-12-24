//! The owner's own GitHub sign-in, for what Git alone cannot do: open the
//! approved pull request and see the checks of a private repository. The token
//! is one the owner made on GitHub for chosen repositories only. Pushing still
//! uses the sign-in Git has saved, and nothing here can merge.
use super::{checks::Fetch, ledger, store::R, web, Assistant};
use serde_json::{json, Value};

const NAME: &str = "github";
const API: &str = "https://api.github.com";

fn shaped(key: &str) -> bool { ["github_pat_", "ghp_"].iter().any(|p| key.strip_prefix(p).is_some_and(|r| (30..250).contains(&r.len()) && r.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))) }
fn login(v: &Value) -> Option<&str> { v["login"].as_str().filter(|l| l.len() < 100 && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')) }
fn far(code: &'static str) -> &'static str { match code { "CLOUD_UNSURE" => "GITHUB_UNSURE", _ => "GITHUB_NOT_REACHABLE" } }

/// Opens the approved pull request, as a draft where GitHub allows drafts.
fn open(place: &str, a: &Value, fetch: Fetch, go: &dyn Fn() -> R<()>) -> R<Value> {
    let (branch, base) = (a["branch"].as_str().unwrap_or(""), a["base"].as_str().unwrap_or(""));
    // GitHub must have exactly the commit that was approved.
    let (code, v) = fetch(&format!("{API}/repos/{place}/git/ref/heads/{branch}"), None).map_err(|_| "GITHUB_NOT_REACHABLE")?;
    match code { 200 if v["object"]["sha"] == a["head"] => {} 200 => return Err("PULL_NOT_PUSHED"), 401 => return Err("GITHUB_KEY_REFUSED"), 403 | 404 => return Err("GITHUB_NO_ACCESS"), _ => return Err("GITHUB_NOT_REACHABLE") }
    for draft in [true, false] {
        go()?;
        let (code, v) = fetch(&format!("{API}/repos/{place}/pulls"), Some(&json!({"title":a["title"],"body":a["text"],"head":branch,"base":base,"draft":draft}))).map_err(far)?;
        let words = v["message"].as_str().into_iter().chain(v["errors"].as_array().into_iter().flatten().filter_map(|e| e["message"].as_str())).collect::<Vec<_>>().join(" ").to_lowercase();
        match code {
            201 => { let n = v["number"].as_i64().ok_or("GITHUB_UNSURE")?; return Ok(json!({"number":n,"url":format!("https://github.com/{place}/pull/{n}"),"draft":v["draft"] == true})) }
            422 if draft && words.contains("draft") => continue,
            422 if words.contains("already exists") => return Err("GITHUB_PULL_EXISTS"),
            401 => return Err("GITHUB_KEY_REFUSED"),
            403 | 404 => return Err("GITHUB_NO_ACCESS"),
            422 => return Err("GITHUB_REFUSED"),
            _ => return Err("GITHUB_UNSURE"),
        }
    }
    Err("GITHUB_REFUSED")
}

impl Assistant {
    pub(super) fn github_token(&self) -> Option<String> { self.keys().secret(NAME, None) }
    /// The same questions, signed in where the owner connected GitHub.
    pub(super) fn signed(&self, url: &str, body: Option<&Value>, fetch: Fetch) -> R<(u16, Value)> {
        match self.github_token().filter(|_| url.starts_with("https://api.github.com/repos/")) { Some(k) => web::keyed(url, &k, body).map_err(|_| "CHECK_SERVICE_UNREACHABLE"), None => fetch(url, body) }
    }
    pub(super) fn github_state(&self) -> R<Value> { Ok(json!({"user":self.keys().all()[NAME]["user"]})) }
    pub(super) fn github_connect(&self, key: &str) -> R<Value> { let key = key.trim(); self.github_connect_by(key, &|url, body| web::keyed(url, key, body)) }
    fn github_connect_by(&self, key: &str, fetch: Fetch) -> R<Value> {
        (self.inner.fence)()?;
        if !shaped(key) { return Err("GITHUB_KEY_SHAPE") }
        let (code, v) = fetch(&format!("{API}/user"), None).map_err(|_| "GITHUB_NOT_REACHABLE")?;
        let user = match code { 200 => login(&v).ok_or("GITHUB_NOT_REACHABLE")?, 401 | 403 => return Err("GITHUB_KEY_REFUSED"), _ => return Err("GITHUB_NOT_REACHABLE") };
        (self.inner.fence)()?;
        self.keys().set_secret(NAME, Some(user), key)?;
        ledger::add(&self.inner, &*self.inner.db()?, "github", "Connected GitHub", "")?;
        self.github_state()
    }
    pub(super) fn github_disconnect(&self) -> R<Value> {
        self.keys().forget(NAME)?;
        ledger::add(&self.inner, &*self.inner.db()?, "github", "Disconnected GitHub", "")?;
        self.github_state()
    }
    pub(super) fn create_pull(&self, project: &str) -> R<Value> { let key = self.github_token().ok_or("GITHUB_KEY_MISSING")?; self.create_pull_by(project, &|url, body| web::keyed(url, &key, body)) }
    pub(super) fn create_pull_by(&self, project: &str, fetch: Fetch) -> R<Value> {
        (self.inner.fence)()?;
        let (place, a) = self.approved_pull(project)?;
        let made = open(&place, &a, fetch, &*self.inner.fence)?;
        ledger::add(&self.inner, &*self.inner.db()?, "github", "Opened a pull request on GitHub", made["url"].as_str().unwrap_or(""))?;
        Ok(made)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::services::Bench;
    use std::sync::Mutex;
    #[test]
    fn a_github_token_is_checked_kept_apart_and_can_be_taken_back() {
        let b = Bench::new();
        let key = format!("github_pat_{}", "a1B2".repeat(12));
        for k in ["", "ghp_short", "gho_0123456789012345678901234567890123456789"] { assert_eq!(b.a.github_connect_by(k, &|_, _| panic!("asked")), Err("GITHUB_KEY_SHAPE")) }
        assert_eq!(b.a.github_connect_by(&key, &|_, _| Ok((401, Value::Null))), Err("GITHUB_KEY_REFUSED"));
        assert_eq!(b.a.github_connect_by(&key, &|u, _| { assert_eq!(u, "https://api.github.com/user"); Ok((200, json!({"login":"octo-cat"}))) }).unwrap(), json!({"user":"octo-cat"}));
        assert_eq!(b.a.github_token().unwrap(), key);
        assert!(!b.call(json!({"op":"work","request":{"do":"github"}})).unwrap().to_string().contains(&key));
        assert_eq!(b.a.github_disconnect().unwrap(), json!({"user":null}));
        assert!(b.a.github_token().is_none());
    }
    #[test]
    fn a_token_goes_only_to_the_service_it_belongs_to() {
        let (hub, groq) = (format!("github_pat_{}", "a1B2".repeat(12)), format!("gsk_{}", "a1B2".repeat(12)));
        for (url, key) in [("https://api.github.com/user", &groq), ("https://api.groq.com/openai/v1/models", &hub), ("https://api.github.com.example.com/user", &hub), ("https://example.com/", &hub), ("http://api.github.com/user", &hub)] { assert_eq!(web::keyed(url, key, None), Err("WEB_ADDRESS_REJECTED"), "{url}") }
    }
    /// A made-up token must be refused, by GitHub itself.
    #[test]
    #[ignore = "needs a direct way to the internet"]
    fn real_doors_answer_for_github() {
        let key = format!("github_pat_{}", "a1B2".repeat(12));
        assert_eq!(Bench::new().a.github_connect(&key), Err("GITHUB_KEY_REFUSED"));
    }
    #[test]
    fn exactly_the_approved_pull_request_is_opened() {
        let a = json!({"branch":"work","base":"main","head":"abc","title":"T","text":"All facts"});
        let asked = Mutex::new(vec![]);
        let run = |head: &'static str, answers: Vec<(u16, Value)>| {
            asked.lock().unwrap().clear();
            let left = Mutex::new(answers);
            open("o/shop", &a, &|url, body| match body {
                None => { assert_eq!(url, "https://api.github.com/repos/o/shop/git/ref/heads/work"); Ok((200, json!({"object":{"sha":head}}))) }
                Some(b) => { assert_eq!(url, "https://api.github.com/repos/o/shop/pulls"); asked.lock().unwrap().push(b.clone()); Ok(left.lock().unwrap().remove(0)) }
            }, &|| Ok(()))
        };
        assert_eq!(run("other", vec![]), Err("PULL_NOT_PUSHED"));
        assert_eq!(run("abc", vec![(201, json!({"number":7,"draft":true}))]).unwrap(), json!({"number":7,"url":"https://github.com/o/shop/pull/7","draft":true}));
        assert_eq!(asked.lock().unwrap().as_slice(), [json!({"title":"T","body":"All facts","head":"work","base":"main","draft":true})]);
        assert_eq!(run("abc", vec![(422, json!({"message":"Draft pull requests are not supported in this repository."})), (201, json!({"number":8,"draft":false}))]).unwrap()["draft"], false);
        assert_eq!(run("abc", vec![(422, json!({"message":"Validation Failed","errors":[{"message":"A pull request already exists for o:work."}]}))]), Err("GITHUB_PULL_EXISTS"));
        assert_eq!(run("abc", vec![(403, Value::Null)]), Err("GITHUB_NO_ACCESS"));
        assert_eq!(asked.lock().unwrap().len(), 1);
    }
}
