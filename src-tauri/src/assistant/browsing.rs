//! Browser tasks on websites the owner named. The browser has a profile of its
//! own, so it never sees the owner's cookies or passwords. Its only way out is
//! a small proxy here that connects to the named sites and nowhere else, and
//! nothing is sent before the owner has seen it and agreed.
use super::{browser, permissions, store::{self, R}, watchdog, web, Assistant, Inner};
use serde_json::{json, Value};
use std::{collections::BTreeSet, io::{Read, Write}, net::{Shutdown, TcpListener, TcpStream, ToSocketAddrs}, path::PathBuf, process::{Command, Stdio}, sync::{atomic::{AtomicBool, Ordering}, Arc, Mutex}, time::Duration};

type Blocked = Arc<Mutex<BTreeSet<String>>>;
/// Names reserved for tests stand for a server on this computer, never in a release.
fn double(host: &str) -> bool { cfg!(debug_assertions) && host.ends_with(".test") }
fn named(hosts: &[String], host: &str) -> bool { let h = host.to_ascii_lowercase(); hosts.iter().any(|x| h == *x || h.strip_prefix("www.") == Some(x)) }
/// The plain name of a site, from a name or an address.
fn host(text: &str) -> R<String> {
    let t = text.trim();
    let u: tauri::Url = web::address(&if t.contains("://") { t.to_owned() } else { format!("https://{t}") }).map_err(|_| "SITE_NAME_REJECTED")?.parse().map_err(|_| "SITE_NAME_REJECTED")?;
    let h = u.host_str().unwrap_or("").to_ascii_lowercase();
    let h = h.strip_prefix("www.").unwrap_or(&h);
    if h.starts_with('[') || h.parse::<std::net::IpAddr>().is_ok() || !h.contains('.') { return Err("SITE_NAME_REJECTED") }
    Ok(h.to_owned())
}
fn hosts(db: &rusqlite::Connection) -> R<Vec<String>> { Ok(store::rows(db, "SELECT name FROM records WHERE kind='site' ORDER BY name", &[])?.into_iter().filter_map(|r| r["name"].as_str().map(str::to_owned)).collect()) }
/// The sites a chat may be told about; none while the permission is off.
pub(super) fn allowed(db: &rusqlite::Connection) -> Vec<String> { if permissions::on(db, "browser") { hosts(db).unwrap_or_default() } else { Vec::new() } }
pub(super) fn address(db: &rusqlite::Connection, url: &str) -> R<String> {
    permissions::need(db, "browser")?;
    let u: tauri::Url = url.trim().parse().map_err(|_| "WEB_ADDRESS_REJECTED")?;
    let h = u.host_str().unwrap_or("").to_owned();
    let ok = if u.scheme() == "http" && double(&h) { u.into() } else { web::address(url).and_then(watchdog::harmless)? };
    if named(&hosts(db)?, &h) { Ok(ok) } else { Err("SITE_NOT_APPROVED") }
}

fn pass(mut from: TcpStream, mut to: TcpStream, end: Arc<AtomicBool>) {
    let mut b = [0; 16_384];
    let _ = from.set_read_timeout(Some(Duration::from_millis(400)));
    while !end.load(Ordering::Relaxed) {
        match from.read(&mut b) {
            Ok(0) => break,
            Ok(n) => if to.write_all(&b[..n]).is_err() { break },
            Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut | std::io::ErrorKind::Interrupted) => {}
            Err(_) => break,
        }
    }
    let _ = to.shutdown(Shutdown::Write);
    if end.load(Ordering::Relaxed) { let _ = from.shutdown(Shutdown::Both); let _ = to.shutdown(Shutdown::Both); }
}
/// One connection of the browser: to a named site, or refused.
fn serve(mut c: TcpStream, hosts: &[String], blocked: &Blocked, end: &Arc<AtomicBool>) -> Option<()> {
    let _ = c.set_read_timeout(Some(Duration::from_secs(10)));
    let (mut head, mut b) = (Vec::new(), [0; 1]);
    while !head.ends_with(b"\r\n\r\n") { if head.len() > 32_768 || c.read(&mut b).ok()? == 0 { return None } head.push(b[0]) }
    let text = String::from_utf8(head).ok()?;
    let (first, rest) = text.split_once("\r\n")?;
    let mut words = first.split(' ');
    let (method, target) = (words.next()?, words.next()?);
    let (place, path) = if method == "CONNECT" { (target.to_owned(), None) } else {
        let u: tauri::Url = target.parse().ok()?;
        (format!("{}:{}", u.host_str()?, u.port_or_known_default()?), Some(format!("{}{}", u.path(), u.query().map_or(String::new(), |q| format!("?{q}")))))
    };
    let (host, port) = place.rsplit_once(':')?;
    let port: u16 = port.parse().ok()?;
    let to = if !named(hosts, host) { None } else if double(host) { TcpStream::connect(("127.0.0.1", port)).ok() }
        // The connection uses the addresses that were checked here.
        else if path.is_none() && port == 443 { (host, port).to_socket_addrs().ok().map(Iterator::collect::<Vec<_>>).filter(|a| a.iter().all(|a| web::public(a.ip()))).and_then(|a| a.iter().find_map(|a| TcpStream::connect_timeout(a, Duration::from_secs(10)).ok())) } else { None };
    let Some(mut to) = to else {
        if !named(hosts, host) { if let Ok(mut b) = blocked.lock() { if b.len() < 50 { b.insert(host.to_owned()); } } }
        let _ = c.write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        return None;
    };
    match path { None => c.write_all(b"HTTP/1.1 200 OK\r\n\r\n").ok()?, Some(p) => to.write_all(format!("{method} {p} HTTP/1.1\r\n{}", rest.replace("Proxy-Connection: keep-alive", "Connection: close")).as_bytes()).ok()? }
    let (c2, to2, end2) = (c.try_clone().ok()?, to.try_clone().ok()?, end.clone());
    std::thread::spawn(move || pass(to2, c2, end2));
    pass(c, to, end.clone());
    Some(())
}
/// The only way out for the browser. It ends when this value is dropped.
struct Door { port: u16, blocked: Blocked, end: Arc<AtomicBool> }
impl Drop for Door { fn drop(&mut self) { self.end.store(true, Ordering::Relaxed); let _ = TcpStream::connect(("127.0.0.1", self.port)); } }
fn door(hosts: Vec<String>) -> R<Door> {
    let l = TcpListener::bind("127.0.0.1:0").map_err(|_| "BROWSER_START_FAILED")?;
    let d = Door { port: l.local_addr().map_err(|_| "BROWSER_START_FAILED")?.port(), blocked: Blocked::default(), end: Arc::default() };
    let (blocked, end, hosts) = (d.blocked.clone(), d.end.clone(), Arc::new(hosts));
    std::thread::spawn(move || for c in l.incoming().flatten() {
        if end.load(Ordering::Relaxed) { break }
        let (h, b, e) = (hosts.clone(), blocked.clone(), end.clone());
        std::thread::spawn(move || serve(c, &h, &b, &e));
    });
    Ok(d)
}
/// The profile belongs to one browser at a time.
struct Held<'a>(&'a AtomicBool);
impl Drop for Held<'_> { fn drop(&mut self) { self.0.store(false, Ordering::Release) } }
fn hold(inner: &Inner) -> R<Held<'_>> { if inner.browsing.swap(true, Ordering::AcqRel) { Err("BROWSER_IN_USE") } else { Ok(Held(&inner.browsing)) } }

pub(super) fn run(inner: &Inner, program: &std::path::Path, url: &str, steps: &[browser::Step], stop: &dyn Fn() -> bool, ask: &mut browser::Ask) -> R<browser::Report> {
    let _held = hold(inner)?;
    let hosts = { let db = inner.db()?; permissions::used(&db, "browser")?; hosts(&db)? };
    let door = door(hosts)?;
    let mut wanted = BTreeSet::new();
    let mut r = browser::visit(program, &inner.dir.join("browsing"), door.port, url, steps, stop, ask, &mut wanted);
    // The browser also asks its maker for news now and then; that is not the page.
    let blocked: Vec<String> = door.blocked.lock().map(|b| b.intersection(&wanted).cloned().collect()).unwrap_or_default();
    if let Ok(r) = &mut r { if !blocked.is_empty() { r.text.push_str(&format!("\nNot loaded, because the owner has not approved these sites: {}", blocked.join(", "))) } }
    let name = url.parse::<tauri::Url>().ok().and_then(|u| u.host_str().map(str::to_owned)).unwrap_or_default();
    let db = inner.db()?;
    store::exec(&db, "UPDATE records SET updated_ms=?1,data=json_set(data,'$.used',coalesce(json_extract(data,'$.used'),0)+1,'$.blocked',json(?2)) WHERE kind='site' AND name=?3", &[&store::now_ms(), &json!(blocked).to_string(), &name.strip_prefix("www.").unwrap_or(&name)])?;
    // A page that sends the browser on to an unnamed site cannot be opened.
    if r.as_ref().err() == Some(&"BROWSER_PAGE_UNREACHABLE") && !blocked.is_empty() { return Err("SITE_NOT_APPROVED") }
    r
}
impl Assistant {
    pub(super) fn sites(&self) -> R<Value> {
        let db = self.inner.db()?;
        let all: Vec<Value> = store::rows(&db, "SELECT id,name,data,created_ms,updated_ms FROM records WHERE kind='site' ORDER BY name", &[])?.into_iter().map(|r| { let d: Value = r["data"].as_str().and_then(|t| serde_json::from_str(t).ok()).unwrap_or_default(); json!({"id":r["id"],"name":r["name"],"used":d["used"].as_i64().unwrap_or(0),"last_ms":r["updated_ms"],"blocked":if d["blocked"].is_array() { d["blocked"].clone() } else { json!([]) }}) }).collect();
        Ok(json!({"on":permissions::on(&db, "browser"),"browser":browser::find().map(|b| b.0),"busy":self.inner.browsing.load(Ordering::Acquire),"kept":self.inner.dir.join("browsing").exists(),"sites":all}))
    }
    pub(super) fn add_site(&self, name: &str) -> R<Value> {
        (self.inner.fence)()?;
        let (name, now, db) = (host(name)?, store::now_ms(), self.inner.db()?);
        permissions::need(&db, "browser")?;
        if named(&hosts(&db)?, &name) { return Err("SITE_ALREADY_THERE") }
        store::exec(&db, "INSERT INTO records VALUES(?1,NULL,NULL,'site',?2,'','{}',?3,?3)", &[&store::id(), &name, &now])?;
        super::ledger::add(&self.inner, &db, "permission", "Allowed a website for the browser", &name)?;
        Ok(json!({"name":name}))
    }
    pub(super) fn remove_site(&self, id: &str) -> R<Value> {
        let db = self.inner.db()?;
        let r = store::row(&db, "SELECT name FROM records WHERE id=?1 AND kind='site'", &[&id])?;
        store::one(&db, "DELETE FROM records WHERE id=?1 AND kind='site'", &[&id])?;
        super::ledger::add(&self.inner, &db, "permission", "No longer allows a website for the browser", r["name"].as_str().unwrap_or(""))?;
        Ok(Value::Null)
    }
    /// A visible window with the same separate profile, in which the owner signs in by hand.
    pub(super) fn open_site(&self, id: &str) -> R<Value> {
        (self.inner.fence)()?;
        let (name, hosts) = { let db = self.inner.db()?; permissions::used(&db, "browser")?; (store::row(&db, "SELECT name FROM records WHERE id=?1 AND kind='site'", &[&id])?["name"].as_str().unwrap_or("").to_owned(), hosts(&db)?) };
        let (_, program) = browser::find().ok_or("BROWSER_NOT_FOUND")?;
        std::mem::forget(hold(&self.inner)?);
        let inner = self.inner.clone();
        let start = || -> R<(Door, std::process::Child)> {
            let door = door(hosts)?;
            let mut c = Command::new(program);
            let profile: PathBuf = inner.dir.join("browsing");
            std::fs::create_dir_all(&profile).map_err(|_| "BROWSER_START_FAILED")?;
            c.args(browser::flags(door.port, &profile)).arg("--new-window").arg(format!("https://{name}/")).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
            Ok((door, c.spawn().map_err(|_| "BROWSER_START_FAILED")?))
        };
        match start() {
            Err(e) => { drop(Held(&inner.browsing)); Err(e) }
            Ok((door, mut child)) => {
                let inner = inner.clone();
                std::thread::spawn(move || {
                    let _held = Held(&inner.browsing);
                    let _door = door;
                    while matches!(child.try_wait(), Ok(None)) {
                        // Taking the permission back or the emergency stop closes the window.
                        if (inner.fence)().is_err() || !inner.db().is_ok_and(|db| permissions::on(&db, "browser")) { let _ = child.kill(); }
                        std::thread::sleep(Duration::from_millis(300));
                    }
                    (inner.emit)(json!({"type":"changed"}));
                });
                Ok(Value::Null)
            }
        }
    }
    /// Removes the separate profile with every sign-in kept in it.
    pub(super) fn forget_sites(&self) -> R<Value> {
        let _held = hold(&self.inner)?;
        let dir = self.inner.dir.join("browsing");
        if dir.exists() { std::fs::remove_dir_all(&dir).map_err(|_| "BROWSER_IN_USE")? }
        Ok(Value::Null)
    }
}
#[cfg(test)]
pub(super) mod tests {
    use super::*;
    /// A small shop on this computer that remembers what it was sent.
    pub(in super::super) fn shop() -> (u16, Arc<Mutex<Vec<String>>>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let (port, seen) = (l.local_addr().unwrap().port(), Arc::new(Mutex::new(Vec::new())));
        let kept = seen.clone();
        std::thread::spawn(move || for mut c in l.incoming().flatten() {
            let kept = kept.clone();
            std::thread::spawn(move || {
                let _ = c.set_read_timeout(Some(Duration::from_millis(1500)));
                let (mut all, mut b) = (Vec::new(), [0; 4096]);
                loop {
                    let Ok(n) = c.read(&mut b) else { break };
                    if n == 0 { break }
                    all.extend_from_slice(&b[..n]);
                    let t = String::from_utf8_lossy(&all).into_owned();
                    if let Some((h, body)) = t.split_once("\r\n\r\n") { let want = h.lines().find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:").and_then(|v| v.trim().parse::<usize>().ok())).unwrap_or(0); if body.len() >= want { break } }
                }
                let t = String::from_utf8_lossy(&all).into_owned();
                let first = t.lines().next().unwrap_or("").to_owned();
                let cookie = t.lines().find(|l| l.to_ascii_lowercase().starts_with("cookie:")).unwrap_or("").to_owned();
                if !first.is_empty() && !first.contains("favicon") { kept.lock().unwrap().push(format!("{first} {cookie} {}", t.split_once("\r\n\r\n").map_or("", |x| x.1))) }
                let body = if first.starts_with("POST /order") { "<p>Thank you, order received.</p>".into() } else { r#"<title>Shop</title>WELCOME<script>fetch('/beacon',{method:'POST',body:'visit'}).catch(()=>{});navigator.sendBeacon('/ping','x');new Image().src='http://tracker.test:{0}/pixel?a=1';new Image().src='http://127.0.0.1:{0}/inside'</script>
<form method=post action=/order target=_blank><label>Name <input name=who></label><label>Pin <input type=password name=pin></label><button>Order now</button></form><label>Find <input id=q oninput="fetch('/find?q='+encodeURIComponent(btoa(this.value))).catch(()=>{})"></label>"#.replace("{0}", &port.to_string()).replace("WELCOME", if cookie.contains("seen=1") { "<p>Welcome back.</p>" } else { "<p>Welcome.</p>" }) };
                let _ = c.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nSet-Cookie: seen=1; Max-Age=86400\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).as_bytes());
            });
        });
        (port, seen)
    }
    #[test]
    fn only_plain_names_of_public_sites_are_accepted() {
        assert_eq!((host(" https://www.Example.com/a?b "), host("shop.example.org")), (Ok("example.com".into()), Ok("shop.example.org".into())));
        for bad in ["localhost", "127.0.0.1", "10.0.0.1", "[::1]", "http://example.com", "a b", "printer.local", "", "https://u:p@example.com"] { assert_eq!(host(bad), Err("SITE_NAME_REJECTED"), "{bad}") }
        let h = vec!["example.com".to_owned()];
        assert_eq!(["example.com", "www.example.com", "EXAMPLE.com", "evil-example.com", "example.com.evil.org", "a.example.com"].map(|x| named(&h, x)), [true, true, true, false, false, false]);
    }
}
