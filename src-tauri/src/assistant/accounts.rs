//! Several Git accounts and repositories in one project. DAKZO keeps no
//! password and no token: it only tells Git which of the sign-ins that Git
//! already saved it should use. Once the owner names the repositories of a
//! project, every other one is refused, also when an allowed name later points
//! somewhere else. What is chosen belongs to the repository, so a working copy
//! of the project follows the same choice.
use super::{files, ledger, policy, redact::redact, store::{self, R}, work, Assistant, Inner};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::path::Path;

const KIND: &str = "accounts";

fn ask(root: &Path, args: &[&str]) -> Option<String> { files::git(root, args, false, &|| false).ok().filter(|o| o.ok).map(|o| o.text).filter(|t| !t.trim().is_empty()) }
fn mark(url: &str) -> String { format!("{:x}", Sha256::digest(url.as_bytes())) }
/// The site whose sign-in counts, a user name written into the address, and
/// the place without either.
fn parts(url: &str) -> (Option<String>, Option<String>, String) {
    if let Some((scheme, rest)) = url.split_once("://").filter(|(s, _)| ["https", "http"].contains(s)) {
        let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
        let (user, host) = host.rsplit_once('@').map_or((None, host), |(u, h)| (Some(u.split(':').next().unwrap_or("").to_owned()), h));
        return (Some(format!("{scheme}://{host}")), user, format!("{host}/{}", path.trim_end_matches('/').trim_end_matches(".git")));
    }
    let plain = url.strip_prefix("ssh://").map_or_else(|| url.replacen(':', "/", usize::from(url.contains('@'))), str::to_owned);
    (None, None, plain.rsplit_once('@').map_or(plain.as_str(), |(_, p)| p).trim_end_matches(".git").to_owned())
}
fn user_name(u: &str) -> bool { !u.is_empty() && u.len() <= 100 && !u.starts_with('-') && u.chars().all(|c| c.is_ascii_alphanumeric() || "-_.@+".contains(c)) }
fn address(root: &Path, remote: &str) -> R<String> { ask(root, &["remote", "get-url", "--push", "--", remote]).ok_or("REMOTE_UNKNOWN") }
fn sign_in(site: Option<&str>, user: Option<&str>) -> Vec<String> { match (site, user) { (Some(s), Some(u)) => vec!["-c".into(), format!("credential.{s}.username={u}")], _ => vec![] } }
fn shared(root: &Path) -> Option<String> {
    let dir = root.join(ask(root, &["rev-parse", "--git-common-dir"])?.trim());
    Some(super::plain(&dir.canonicalize().ok()?))
}

/// What Git is told for one repository, and what the owner is shown.
pub(super) struct Way { pub args: Vec<String>, pub shown: String }
impl Inner {
    fn choice(&self, root: &Path) -> R<Value> {
        let rows = store::rows(&*self.db()?, "SELECT data FROM project_data WHERE kind=?1", &[&KIND])?;
        if rows.is_empty() { return Ok(Value::Null) }
        // Not knowing which repository this is must not look like "nothing chosen".
        let here = shared(root).ok_or("GIT_UNAVAILABLE")?;
        for mut r in rows { work::unpack(&mut r, "data"); if r["data"]["dir"] == here.as_str() { return Ok(r["data"].take()) } }
        Ok(Value::Null)
    }
    /// Names of the repositories a task may upload to.
    pub(super) fn upload_places(&self, root: &Path) -> Vec<String> {
        match self.choice(root) { Ok(Value::Null) => vec!["origin".into()], Ok(c) => c["list"].as_object().map(|l| l.keys().cloned().collect()).unwrap_or_default(), Err(_) => vec![] }
    }
    /// Refuses a repository the owner did not name. Before the owner names
    /// any, only `origin` can be used, with an approval each time.
    pub(super) fn way_to(&self, root: &Path, remote: &str) -> R<Way> {
        let url = address(root, remote)?;
        let (site, fixed, place) = parts(&url);
        let c = self.choice(root)?;
        let user = if c.is_null() { if remote != "origin" { return Err("REPOSITORY_NOT_ALLOWED") } None } else {
            let one = c["list"].get(remote).ok_or("REPOSITORY_NOT_ALLOWED")?;
            if one["mark"] != mark(&url).as_str() { return Err("REPOSITORY_MOVED") }
            one["user"].as_str().map(str::to_owned)
        };
        let shown = user.as_deref().or(fixed.as_deref()).map_or(redact(&place), |u| format!("{} ({u})", redact(&place)));
        Ok(Way { args: sign_in(site.as_deref(), user.as_deref()), shown })
    }
    /// Name and address under which this project's commits are written.
    pub(super) fn author(&self, root: &Path) -> R<Vec<String>> {
        let c = self.choice(root)?;
        Ok(match (c["author"]["name"].as_str(), c["author"]["email"].as_str()) { (Some(n), Some(e)) => vec!["-c".into(), format!("user.name={n}"), "-c".into(), format!("user.email={e}")], _ => vec![] })
    }
}
/// For cloning with one of the saved sign-ins.
pub(super) fn for_address(url: &str, user: Option<&str>) -> R<Vec<String>> {
    let Some(user) = user.map(str::trim).filter(|u| !u.is_empty()) else { return Ok(vec![]) };
    if !user_name(user) { return Err("ACCOUNT_NAME_REJECTED") }
    Ok(sign_in(parts(url).0.as_deref(), Some(user)))
}

impl Assistant {
    pub(super) fn accounts(&self, project: &str) -> R<Value> {
        let root = self.project_root(project)?;
        let names = ask(&root, &["remote"]).unwrap_or_default();
        let c = self.inner.choice(&root)?;
        let mut known = serde_json::Map::new();
        let mut all = Vec::new();
        for name in names.lines().map(str::trim).filter(|n| !n.is_empty()).take(20) {
            let Ok(url) = address(&root, name) else { continue };
            let (site, fixed, place) = parts(&url);
            if let Some(s) = site.as_deref().filter(|s| !known.contains_key(*s)) {
                let mut users: Vec<String> = ask(&root, &["config", "--get-all", &format!("credential.{s}.username")]).unwrap_or_default().lines().map(|l| l.trim().to_owned()).collect();
                // Git Credential Manager names its saved GitHub accounts, never their keys.
                if s == "https://github.com" { users.extend(ask(&root, &["credential-manager", "github", "list"]).unwrap_or_default().lines().map(|l| l.trim().to_owned())) }
                users.retain(|u| user_name(u));
                users.sort();
                users.dedup();
                known.insert(s.to_owned(), users.into());
            }
            let one = &c["list"][name];
            all.push(json!({"name":name,"place":redact(&place),"site":site,"fixed":fixed,"allowed":one.is_object() && one["mark"] == mark(&url).as_str(),"moved":one.is_object() && one["mark"] != mark(&url).as_str(),"user":one["user"],"checked":one["checked"]}))
        }
        let git = |k: &str| ask(&root, &["config", "--get", k]).map(|t| t.trim().to_owned());
        Ok(json!({"git":shared(&root).is_some(),"chosen":!c.is_null(),"remotes":all,"known":known,"author":c["author"],"from_git":{"name":git("user.name"),"email":git("user.email")}}))
    }
    /// The folder moved, and the repositories the owner allowed stay the same ones.
    pub(super) fn accounts_moved(&self, before: &str, root: &Path) -> R<()> {
        let db = self.inner.db()?;
        for mut r in store::rows(&db, "SELECT project_id,data FROM project_data WHERE kind=?1", &[&KIND])? {
            work::unpack(&mut r, "data");
            let old = Path::new(r["data"]["dir"].as_str().unwrap_or("")).to_owned();
            // The old place may still be there, as a copy or for other folders.
            if !old.starts_with(before) || old.exists() { continue }
            if let Some(dir) = shared(root) { r["data"]["dir"] = dir.into(); work::put(&db, r["project_id"].as_str().unwrap_or(""), KIND, &r["data"])? }
        }
        Ok(())
    }
    fn change_accounts(&self, project: &str, root: &Path, change: impl FnOnce(&mut Value) -> R<()>) -> R<()> {
        let dir = shared(root).ok_or("NOT_A_GIT_REPOSITORY")?;
        let mut c = self.inner.choice(root)?;
        if c.is_null() { c = json!({"list":{}}) }
        change(&mut c)?;
        c["dir"] = dir.as_str().into();
        let db = self.inner.db()?;
        // A repository has one choice, whichever of its folders it was made in.
        store::exec(&db, "DELETE FROM project_data WHERE kind=?1 AND json_extract(data,'$.dir')=?2", &[&KIND, &dir])?;
        work::put(&db, project, KIND, &c)
    }
    /// Allows one repository with one of Git's sign-ins, or takes it back.
    pub(super) fn allow_repository(&self, project: &str, remote: &str, user: Option<&str>, allow: bool) -> R<Value> {
        let root = self.project_root(project)?;
        let user = user.map(str::trim).filter(|u| !u.is_empty());
        let mut noted = remote.to_owned();
        let entry = if allow {
            (self.inner.fence)()?;
            policy::need(&*self.inner.db()?, "push")?;
            let url = address(&root, remote)?;
            let (site, fixed, place) = parts(&url);
            if user.is_some_and(|u| !user_name(u)) { return Err("ACCOUNT_NAME_REJECTED") }
            if user.is_some() && site.is_none() { return Err("ACCOUNT_BY_ADDRESS") }
            if user.is_some() && fixed.is_some() && fixed.as_deref() != user { return Err("ACCOUNT_IN_ADDRESS") }
            noted = format!("{remote}: {}", redact(&place));
            json!({"mark":mark(&url),"user":user})
        } else { Value::Null };
        self.change_accounts(project, &root, |c| { let l = c["list"].as_object_mut().ok_or("ASSISTANT_STORE_DAMAGED")?; if allow { l.insert(remote.into(), entry); } else { l.remove(remote); } Ok(()) })?;
        ledger::add(&self.inner, &*self.inner.db()?, "permission", if allow { "Allowed a repository" } else { "Took back a repository" }, &noted)?;
        Ok(Value::Null)
    }
    /// Names one more repository in Git's own list. It still has to be allowed.
    pub(super) fn add_remote(&self, project: &str, name: &str, url: &str) -> R<Value> {
        (self.inner.fence)()?;
        let root = self.project_root(project)?;
        let (name, url) = (name.trim(), url.trim());
        if name.is_empty() || name.len() > 40 || name.starts_with('-') || !name.chars().all(|c| c.is_ascii_alphanumeric() || "-_".contains(c)) { return Err("REMOTE_NAME_REJECTED") }
        let ssh = || url.strip_prefix("ssh://").unwrap_or(url).split_once('@').is_some_and(|(u, r)| user_name(u) && r.contains([':', '/']) && !r.starts_with('-'));
        let web = || url.strip_prefix("https://").is_some_and(|r| !r.contains('@') && r.split_once('/').is_some_and(|(h, p)| h.contains('.') && !p.is_empty()));
        if url.len() > 500 || url.contains(|c: char| c.is_whitespace() || c.is_control()) || !(web() || !url.contains("://") && ssh() || url.starts_with("ssh://") && ssh()) { return Err("CLONE_ADDRESS_REJECTED") }
        if address(&root, name).is_ok() { return Err("REMOTE_NAME_TAKEN") }
        if ask(&root, &["rev-parse", "--git-dir"]).is_none() { return Err("NOT_A_GIT_REPOSITORY") }
        if !files::git(&root, &["remote", "add", "--", name, url], false, &|| false)?.ok { return Err("REMOTE_NAME_REJECTED") }
        Ok(Value::Null)
    }
    pub(super) fn save_author(&self, project: &str, name: &str, email: &str) -> R<Value> {
        let root = self.project_root(project)?;
        let (name, email) = (name.trim(), email.trim());
        let author = if name.is_empty() && email.is_empty() { Value::Null } else {
            if name.is_empty() || name.len() > 100 || name.contains(['<', '>', '\n', '\r']) || email.len() > 200 || !email.contains('@') || email.contains(['<', '>', ' ', '\n', '\r']) { return Err("AUTHOR_REJECTED") }
            json!({"name":name,"email":email})
        };
        // The choice of repositories must not start by accident with a name.
        let old = self.inner.choice(&root)?;
        let first = if old.is_null() { address(&root, "origin").ok().map(|u| mark(&u)) } else { None };
        self.change_accounts(project, &root, |c| { if let Some(m) = first { c["list"]["origin"] = json!({"mark":m,"user":null}) } c["author"] = author; Ok(()) })?;
        Ok(Value::Null)
    }
    /// Asks the repository with the chosen sign-in. It only reads.
    pub(super) fn check_repository(&self, project: &str, remote: &str) -> R<Value> {
        (self.inner.fence)()?;
        let root = self.project_root(project)?;
        let way = self.inner.way_to(&root, remote)?;
        let mut args: Vec<&str> = way.args.iter().map(String::as_str).collect();
        args.extend(["ls-remote", "--quiet", "--", remote]);
        let ok = files::git(&root, &args, true, &|| (self.inner.fence)().is_err())?.ok;
        let seen = json!({"ok":ok,"ms":store::now_ms()});
        if !self.inner.choice(&root)?.is_null() { self.change_accounts(project, &root, |c| { if c["list"][remote].is_object() { c["list"][remote]["checked"] = seen.clone() } Ok(()) })? }
        if ok { Ok(seen) } else { Err("REPOSITORY_NOT_REACHED") }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn an_address_shows_its_site_and_place_but_never_a_key() {
        let of = |u: &str| { let (s, f, p) = parts(u); (s.unwrap_or_default(), f.unwrap_or_default(), p) };
        let t = |a: &str, b: &str, c: &str| (a.to_owned(), b.to_owned(), c.to_owned());
        assert_eq!(of("https://github.com/acme/shop.git"), t("https://github.com", "", "github.com/acme/shop"));
        assert_eq!(of("https://anna:key123@github.com/acme/shop"), t("https://github.com", "anna", "github.com/acme/shop"));
        assert_eq!(of("git@github-work:acme/shop.git"), t("", "", "github-work/acme/shop"));
        assert_eq!(of("ssh://git@example.com/acme/shop.git"), t("", "", "example.com/acme/shop"));
        assert!(user_name("anna-work") && user_name("a@b.c") && !user_name("-c") && !user_name("a b") && !user_name(""));
        assert_eq!((for_address("https://github.com/a/b", Some(" ")).unwrap().len(), for_address("https://github.com/a/b", Some("x y")).err()), (0, Some("ACCOUNT_NAME_REJECTED")));
    }
}
