//! Suggests local models that fit this computer and downloads one only after
//! the owner saw its real size, licence and fingerprint and said yes. Ollama
//! does the downloading; afterwards the fingerprint is compared again. A model
//! that is replaced stays under a second name, so there is a way back.
use super::{chat_http, files, ledger, permissions, store::{self, R}, upkeep, Assistant, Inner};
use crate::model_http;
use serde_json::{json, Value};
use std::{sync::{atomic::AtomicBool, Mutex}, time::{Duration, Instant}};

/// Name, download size in bytes, what it is for. Sizes were read from the
/// registry in December 2026 and are read again before anything is loaded.
struct Offer { name: &'static str, size: u64, code: bool, general: bool, search: bool, tools: bool }
const fn o(name: &'static str, size: u64, code: bool, general: bool, search: bool, tools: bool) -> Offer { Offer { name, size, code, general, search, tools } }
const OFFERS: &[Offer] = &[
    o("qwen2.5-coder:1.5b", 986_062_089, true, false, false, true), o("qwen2.5-coder:7b", 4_683_087_561, true, false, false, true), o("qwen2.5-coder:14b", 8_988_124_298, true, false, false, true),
    o("qwen3:0.6b", 522_653_767, false, true, false, true), o("qwen3:1.7b", 1_359_293_444, false, true, false, true), o("qwen3:4b", 2_497_293_931, true, true, false, true), o("qwen3:8b", 5_225_388_164, true, true, false, true), o("qwen3:14b", 9_276_198_565, true, true, false, true),
    o("granite3.3:2b", 1_545_321_637, false, true, false, true), o("gemma3:4b", 3_350_272_403, false, true, false, false), o("nomic-embed-text:latest", 274_302_450, false, false, true, false), o("bge-m3:latest", 1_157_672_605, false, false, true, false),
];
const SPARE: u64 = 5 << 30;
/// Memory a model takes while it works: itself and room for the conversation.
fn takes(size: u64) -> u64 { size + size / 10 + (3 << 28) }
/// "good" leaves room for other programs, "tight" hardly any.
fn fit(size: u64, memory: Option<u64>) -> &'static str { match memory { None => "unknown", Some(m) if takes(size) * 10 <= m * 6 => "good", Some(m) if takes(size) * 10 <= m * 8 => "tight", _ => "big" } }

#[derive(Default)]
struct Loading { name: String, done: u64, total: u64, cancel: bool }
static LOADING: Mutex<Option<Loading>> = Mutex::new(None);
fn loading() -> std::sync::MutexGuard<'static, Option<Loading>> { LOADING.lock().unwrap_or_else(|e| e.into_inner()) }
pub(super) fn busy() -> bool { loading().is_some() }
fn named(name: &str) -> R<(&str, &str)> {
    let (n, t) = name.split_once(':').unwrap_or((name, "latest"));
    let ok = |s: &str| !s.is_empty() && s.len() <= 50 && !s.starts_with(['.', '-']) && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || ".-_".contains(c));
    if ok(n) && ok(t) { Ok((n, t)) } else { Err("MODEL_NAME_REJECTED") }
}
impl Inner {
    /// Fingerprints of the installed models.
    fn digests(&self) -> R<Vec<(String, String)>> {
        let v = model_http::request_at(self.endpoint, model_http::Route::Tags, None, &AtomicBool::new(false), Instant::now() + Duration::from_secs(3), None).map_err(|f| f.code())?;
        Ok(v["models"].as_array().into_iter().flatten().filter_map(|m| Some((m["name"].as_str()?.to_owned(), m["digest"].as_str().unwrap_or("").trim_start_matches("sha256:").to_owned()))).collect())
    }
    /// What the registry says about one model right now.
    fn looked(&self, name: &str) -> R<Value> {
        let (n, t) = named(name)?;
        let read = *self.registry.lock().unwrap_or_else(|e| e.into_inner());
        let bytes = read(&format!("{n}/manifests/{t}"))?;
        let v: Value = serde_json::from_slice(&bytes).map_err(|_| "MODEL_NOT_OFFERED")?;
        let layers = v["layers"].as_array().filter(|l| !l.is_empty()).ok_or("MODEL_NOT_OFFERED")?;
        let size = layers.iter().chain([&v["config"]]).filter_map(|l| l["size"].as_u64()).fold(0, u64::saturating_add);
        let licence = layers.iter().find(|l| l["mediaType"].as_str().is_some_and(|m| m.ends_with(".license"))).and_then(|l| l["digest"].as_str()).filter(|d| d.strip_prefix("sha256:").is_some_and(|h| h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit()))).and_then(|d| read(&format!("{n}/blobs/{d}")).ok().filter(|b| files::sha(b) == d[7..]))
            .map(|b| files::clip(String::from_utf8_lossy(&b).trim(), 20_000));
        Ok(json!({"name":format!("{n}:{t}"),"size":size,"digest":files::sha(&bytes),"licence":licence}))
    }
    fn fetch(&self, name: &str) -> R<()> {
        let (mut before, mut stalls) = (0, 0);
        // Ollama goes on where it was cut off, so a break is no loss.
        for _ in 0..500 {
            let stop = || if loading().as_ref().is_none_or(|l| l.cancel) { Some("CANCELLED") } else if !self.db().is_ok_and(|db| permissions::on(&db, "models")) { Some("PERMISSION_OFF") } else { (self.fence)().err() };
            let mut parts: std::collections::HashMap<String, u64> = Default::default();
            let mut told = Instant::now();
            let end = chat_http::pull(self.endpoint, name, &stop, &mut |v| {
                if let (Some(d), Some(n)) = (v["digest"].as_str(), v["completed"].as_u64()) { parts.insert(d.to_owned(), n); }
                if let Some(l) = loading().as_mut() { l.done = parts.values().sum() }
                if told.elapsed() > Duration::from_secs(2) { told = Instant::now(); (self.emit)(json!({"type":"changed","conversation_id":null})) }
            });
            let now: u64 = parts.values().sum();
            match end { Err("TIMEOUT" | "RESPONSE_INCOMPLETE" | "TRANSPORT_ERROR" | "RESPONSE_LIMIT") if now > before || stalls < 3 => { if now <= before { stalls += 1 } before = now }, end => return end }
        }
        Err("RESPONSE_INCOMPLETE")
    }
}
/// The folder Ollama uses for models, by its own setting or its usual place.
fn place(set: Option<std::ffi::OsString>, home: Option<std::ffi::OsString>) -> Option<std::path::PathBuf> {
    set.filter(|s| !s.is_empty()).map(std::path::PathBuf::from).or_else(|| home.filter(|h| !h.is_empty()).map(|h| std::path::PathBuf::from(h).join(".ollama").join("models"))).filter(|p| p.is_absolute())
}
/// Free space where a model would land. A folder that is not there yet counts as its parent.
fn room(fallback: &std::path::Path) -> Option<u64> {
    let models = place(std::env::var_os("OLLAMA_MODELS"), std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }));
    let there = models.as_deref().and_then(|p| p.ancestors().find(|a| a.is_dir())).unwrap_or(fallback);
    super::keeping::free_space(there)
}
impl Assistant {
    #[cfg(not(test))]
    fn model_room(&self) -> Option<u64> { room(&self.inner.dir) }
    #[cfg(test)]
    fn model_room(&self) -> Option<u64> { Some(*self.inner.pretend_room.lock().unwrap()) }
    pub(super) fn offers(&self) -> R<Value> {
        let (machine, free) = (upkeep::machine(), self.model_room());
        let installed = self.inner.digests();
        let have = installed.clone().unwrap_or_default();
        let sizes = self.inner.models().unwrap_or_default();
        let db = self.inner.db()?;
        // How fast this computer was with a measured model tells how fast it would be with another.
        let speed = store::rows(&db, "SELECT json_extract(data,'$.size') AS size,json_extract(data,'$.rate') AS rate FROM records WHERE kind='benchmark' AND state='done' AND json_extract(data,'$.rate')>0", &[])?.iter().filter_map(|r| Some(r["size"].as_f64()? * r["rate"].as_f64()?)).fold(None, |a: Option<f64>, b| Some(a.map_or(b, |a| a.max(b))));
        let rate = |size: u64| speed.map(|s| (s / size as f64).round() as i64);
        let mut list: Vec<Value> = OFFERS.iter().map(|m| json!({"name":m.name,"size":m.size,"memory":takes(m.size),"fit":fit(m.size, machine.memory_total),"rate":rate(m.size),"code":m.code,"general":m.general,"search":m.search,"tools":m.tools,"installed":have.iter().any(|h| h.0 == m.name),"room":free.is_none_or(|f| f > m.size + SPARE)})).collect();
        // The largest one that fits well and is not too slow, for each kind of work.
        for role in ["code", "general", "search"] {
            let best = list.iter().enumerate().filter(|(_, m)| m[role] == true && m["fit"] == "good" && m["room"] == true && (role == "search" || m["rate"].as_i64().is_none_or(|r| r >= 5))).max_by_key(|(_, m)| if role == "search" { u64::MAX - m["size"].as_u64().unwrap_or(0) } else { m["size"].as_u64().unwrap_or(0) }).map(|x| x.0);
            if let Some(n) = best { if list[n]["installed"] != true { list[n]["suggested"] = role.into() } }
        }
        let now = loading().as_ref().map(|l| json!({"name":l.name,"done":l.done,"total":l.total,"stopping":l.cancel}));
        let last = store::setting(&db, "model_download").and_then(|t| serde_json::from_str::<Value>(&t).ok());
        let back: Vec<&String> = have.iter().filter(|h| h.0.ends_with("-before")).map(|h| &h.0).collect();
        Ok(json!({"on":permissions::on(&db, "models"),"memory":machine.memory_total,"free":free,"measured":speed.is_some(),"offers":list,"installed":sizes.len(),"back":back,"loading":now,"last":last,"error":installed.err()}))
    }
    /// Asks the registry; only the name of the model leaves this computer.
    pub(super) fn look_up_model(&self, name: &str) -> R<Value> {
        (self.inner.fence)()?;
        permissions::used(&*self.inner.db()?, "models")?;
        let mut v = self.inner.looked(name)?;
        let have = self.inner.digests()?.into_iter().find(|h| v["name"] == h.0.as_str());
        let (size, free) = (v["size"].as_u64().unwrap_or(0), self.model_room());
        v["state"] = match have { None => "new", Some((_, d)) if v["digest"] == d.as_str() => "same", _ => "other" }.into();
        v["free"] = json!(free);
        v["room"] = json!(free.is_none_or(|f| f > size.saturating_add(SPARE)));
        v["memory"] = json!(takes(size));
        v["fit"] = fit(size, upkeep::machine().memory_total).into();
        Ok(v)
    }
    /// The yes counts for exactly the version that was shown.
    pub(super) fn download_model(&self, name: &str, digest: &str) -> R<Value> {
        let v = self.look_up_model(name)?;
        let name = v["name"].as_str().unwrap_or("").to_owned();
        if v["digest"] != digest { return Err("MODEL_CHANGED") }
        if v["state"] == "same" { return Err("MODEL_ALREADY_HERE") }
        if v["room"] != true { return Err("MODEL_NO_ROOM") }
        {
            let mut l = loading();
            if l.is_some() { return Err("JOB_RUNNING") }
            *l = Some(Loading { name: name.clone(), total: v["size"].as_u64().unwrap_or(0), ..Default::default() });
        }
        let begin = || -> R<()> {
            ledger::add(&self.inner, &*self.inner.db()?, "model", "Approved a model download", &format!("{name}\n{digest}"))?;
            // The version in use now stays reachable; both share what is equal.
            if v["state"] == "other" { chat_http::copy_model(self.inner.endpoint, &name, &format!("{name}-before"))? }
            let (inner, name, digest) = (self.inner.clone(), name.clone(), digest.to_owned());
            std::thread::Builder::new().name("dakzo-model".into()).spawn(move || {
                let end = inner.fetch(&name).and_then(|_| if inner.digests()?.iter().any(|h| h.0 == name && h.1 == digest) { Ok(()) } else { Err("MODEL_CHANGED") });
                let _ = inner.db().and_then(|db| {
                    store::exec(&db, "INSERT INTO settings VALUES('model_download',?1) ON CONFLICT(key) DO UPDATE SET value=?1", &[&json!({"name":name,"error":end.err(),"ms":store::now_ms()}).to_string()])?;
                    if end.is_ok() { store::notify(&db, "info", "A model was downloaded", &name, None) } else { Ok(()) }
                });
                // Only now may anyone see that it ended: its result is written down.
                *loading() = None;
                (inner.emit)(json!({"type":"changed","conversation_id":null}));
            }).map(|_| ()).map_err(|_| "WORKER_START_FAILED")
        };
        if let Err(code) = begin() { *loading() = None; return Err(code) }
        Ok(Value::Null)
    }
    pub(super) fn stop_download(&self) -> R<Value> { if let Some(l) = loading().as_mut() { l.cancel = true } Ok(Value::Null) }
    /// Gives the earlier version its name again.
    pub(super) fn earlier_model(&self, name: &str) -> R<Value> {
        (self.inner.fence)()?;
        named(name)?;
        let from = format!("{name}-before");
        if loading().is_some() { return Err("JOB_RUNNING") }
        if !self.inner.digests()?.iter().any(|h| h.0 == from) { return Err("NOT_FOUND") }
        chat_http::copy_model(self.inner.endpoint, &from, name)?;
        ledger::add(&self.inner, &*self.inner.db()?, "model", "Went back to the earlier version of a model", name)?;
        Ok(Value::Null)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn free_space_is_read_where_ollama_keeps_its_models() {
        let base = std::env::temp_dir();
        assert_eq!(place(Some(base.clone().into()), Some("/elsewhere".into())), Some(base.clone()));
        assert_eq!(place(Some("".into()), Some(base.clone().into())), Some(base.join(".ollama").join("models")));
        assert_eq!((place(Some("relative".into()), None), place(None, None)), (None, None));
        assert!(room(&base).is_some_and(|b| b > 0));
    }
    #[test]
    fn the_fit_leaves_room_for_other_programs_and_odd_names_are_refused() {
        let gb = |n: u64| Some(n << 30);
        assert_eq!([(4_683_087_561, gb(8)), (4_683_087_561, gb(16)), (2_497_293_931, gb(8)), (2_497_293_931, gb(4)), (3_350_272_403, gb(6)), (1, None)].map(|(s, m)| fit(s, m)), ["tight", "good", "good", "big", "tight", "unknown"]);
        for bad in ["", "a/b", "../x", "Qwen", "a:b:c", "hf.co/x:y", "-x"] { assert!(named(bad).is_err(), "{bad}") }
        assert_eq!(named("bge-m3"), Ok(("bge-m3", "latest")));
        assert!(OFFERS.iter().all(|m| named(m.name).is_ok() && m.name.contains(':')));
    }
}
