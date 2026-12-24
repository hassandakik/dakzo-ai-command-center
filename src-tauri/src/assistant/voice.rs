//! Hands-free commands. Off until the owner allows them, and the microphone is
//! used only between "Start listening" and its end. Windows itself recognises
//! speech, on this computer, and only a fixed list of phrases: nothing is
//! recorded or sent, and what is said besides is never written down. The same
//! phrases work when they are dictated or typed into the message field. There
//! is no phrase that approves anything, and none that ends an emergency stop.
//! Dictation is a permission of its own: between two clicks on the microphone
//! button the words go into the message field, and only the owner sends them.
use super::{files, permissions, store::R, Assistant, Inner};
use serde_json::{json, Value};
use std::{collections::HashMap, io::{BufRead, BufReader}, path::PathBuf, process::{Child, Command, Stdio}, sync::{atomic::{AtomicBool, Ordering}, mpsc, Arc, LazyLock, Mutex}, time::{Duration, Instant}};

/// Without a command for this long, listening ends by itself.
const QUIET: Duration = Duration::from_secs(20 * 60);
/// Dictation ends sooner; nobody should forget an open microphone.
const SILENT: Duration = Duration::from_secs(60);
/// Below this the recogniser was guessing.
const SURE: f64 = 0.7;
/// The owner reads dictated words before sending them, so less is enough.
const LIKELY: f64 = 0.2;
const NAMES: &[&str] = &["dakzo", "dak zo", "dakso", "daxo", "computer", "ordinateur", "داكزو", "حاسوب"];
/// What a phrase does, then the phrases in English, French and Arabic.
const COMMANDS: &[(&str, [&[&str]; 3])] = &[
    ("chat", [&["new chat"], &["nouvelle discussion"], &["محادثة جديدة"]]),
    ("projects", [&["open projects", "projects"], &["ouvrir les projets", "projets"], &["افتح المشاريع", "المشاريع"]]),
    ("tasks", [&["open tasks", "active tasks"], &["ouvrir les tâches", "tâches en cours"], &["افتح المهام", "المهام النشطة"]]),
    ("roadmaps", [&["open roadmaps", "roadmaps"], &["ouvrir les feuilles de route", "feuilles de route"], &["افتح خرائط الطريق", "خرائط الطريق"]]),
    ("history", [&["open history", "history"], &["ouvrir les discussions précédentes", "historique"], &["افتح السجل", "السجل"]]),
    ("files", [&["open files", "files"], &["ouvrir les fichiers", "fichiers"], &["افتح الملفات", "الملفات"]]),
    ("notifications", [&["open notifications", "notifications"], &["ouvrir les notifications"], &["افتح الإشعارات", "الإشعارات"]]),
    ("security", [&["open security", "security"], &["ouvrir la sécurité", "sécurité"], &["افتح الأمان", "الأمان"]]),
    ("dashboard", [&["open dashboard", "dashboard"], &["ouvrir le tableau de bord", "tableau de bord"], &["افتح لوحة المعلومات", "لوحة المعلومات"]]),
    ("settings", [&["open settings", "settings"], &["ouvrir les réglages", "réglages"], &["افتح الإعدادات", "الإعدادات"]]),
    ("write", [&["write a message", "message"], &["écrire un message", "message"], &["اكتب رسالة", "رسالة"]]),
    ("send", [&["send the message", "send"], &["envoyer le message", "envoyer"], &["أرسل الرسالة", "أرسل"]]),
    ("read", [&["read the answer", "read aloud"], &["lire la réponse", "lire à voix haute"], &["اقرأ الجواب", "اقرأ بصوت عال"]]),
    ("quiet", [&["stop reading", "quiet"], &["arrêter la lecture", "silence"], &["أوقف القراءة", "صمت"]]),
    ("cancel", [&["cancel the task"], &["annuler la tâche"], &["ألغ المهمة"]]),
    ("rest", [&["stop listening"], &["arrêter les commandes vocales"], &["أوقف الاستماع"]]),
];
/// Recognised only to answer that a voice never approves.
const NEVER: [&[&str]; 3] = [&["approve", "allow", "accept", "confirm", "yes", "agree"], &["approuver", "autoriser", "accepter", "confirmer", "oui", "valider"], &["وافق", "اسمح", "اقبل", "أكد", "نعم", "موافق"]];

fn plain(t: &str) -> String { t.to_lowercase().chars().map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ") }
/// The command in a sentence that calls DAKZO by name; `None` without a name.
pub(super) fn understood(text: &str) -> Option<&'static str> {
    let t = plain(text);
    let rest = NAMES.iter().find_map(|n| t.strip_prefix(n)).filter(|r| r.is_empty() || r.starts_with(' '))?.trim();
    if let Some((id, _)) = COMMANDS.iter().find(|(_, all)| all.iter().any(|l| l.iter().any(|p| plain(p) == rest))) { return Some(id) }
    if NEVER.iter().any(|l| l.iter().any(|w| rest.split(' ').any(|r| r == *w))) { return Some("approval") }
    Some("unknown")
}

/// One listening, from the owner's click to its end.
static LISTENING: LazyLock<Mutex<HashMap<PathBuf, Arc<AtomicBool>>>> = LazyLock::new(Mutex::default);
fn listening() -> std::sync::MutexGuard<'static, HashMap<PathBuf, Arc<AtomicBool>>> { LISTENING.lock().unwrap_or_else(|e| e.into_inner()) }

/// Windows' own recogniser with a closed list of phrases. It writes one line
/// for each phrase and one every few seconds, so that it ends with DAKZO.
/// For dictation it recognises any words instead of the list.
fn script(lang: usize, free: bool) -> String {
    let quoted = |all: Vec<&str>| all.iter().map(|p| format!("'{}'", p.replace('\'', "''"))).collect::<Vec<_>>().join(",");
    let words = quoted(COMMANDS.iter().flat_map(|c| c.1[lang].iter().copied()).chain(NEVER[lang].iter().copied()).collect());
    let names = quoted([&["Dakzo", "Computer"][..], &["Dakzo", "Ordinateur"], &["داكزو", "حاسوب"]][lang].to_vec());
    let grammar = if free { "$e.LoadGrammar((New-Object ($n+'DictationGrammar'))); ".to_owned() } else { format!("$a=New-Object ($n+'Choices'); {names} | ForEach-Object {{ $a.Add([string]$_) }}; $w=New-Object ($n+'Choices'); {words} | Select-Object -Unique | ForEach-Object {{ $w.Add([string]$_) }}; $b=New-Object ($n+'GrammarBuilder'); $b.Culture=$i.Culture; $b.Append($a); $b.Append($w); $e.LoadGrammar((New-Object ($n+'Grammar') $b)); ") };
    format!("$ErrorActionPreference='Stop'; [Console]::OutputEncoding=[Text.Encoding]::UTF8; Add-Type -AssemblyName System.Speech; $n='System.Speech.Recognition.'; $i=[System.Speech.Recognition.SpeechRecognitionEngine]::InstalledRecognizers() | Where-Object {{ $_.Culture.TwoLetterISOLanguageName -eq '{}' }} | Select-Object -First 1; if (!$i) {{ '{{\"error\":\"VOICE_LANGUAGE_MISSING\"}}'; exit }}; $e=New-Object ($n+'SpeechRecognitionEngine') $i; {grammar}try {{ $e.SetInputToDefaultAudioDevice() }} catch {{ '{{\"error\":\"VOICE_NO_MICROPHONE\"}}'; exit }}; [Console]::Out.WriteLine('{{\"ready\":true}}'); while ($true) {{ $r=$e.Recognize([TimeSpan]::FromSeconds(4)); if ($r) {{ [Console]::Out.WriteLine((@{{text=$r.Text;sure=$r.Confidence}} | ConvertTo-Json -Compress)) }} else {{ [Console]::Out.WriteLine('{{}}') }} }}", ["en", "fr", "ar"][lang])
}
fn recogniser(lang: usize, free: bool) -> R<Child> {
    if !cfg!(windows) { return Err("VOICE_ONLY_WINDOWS") }
    let root = std::env::var_os("SystemRoot").ok_or("VOICE_NOT_STARTED")?;
    let program = PathBuf::from(root).join("System32").join("WindowsPowerShell").join("v1.0").join("powershell.exe");
    let mut c: Command = crate::background_command(program);
    c.args(["-NoLogo", "-NoProfile", "-NonInteractive", "-Command", &script(lang, free)]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    c.spawn().map_err(|_| "VOICE_NOT_STARTED")
}

impl Inner {
    fn tell(&self, command: &str, error: Option<&str>) { (self.emit)(json!({"type":"voice","command":command,"error":error})) }
    fn dictated(&self, mut v: Value) { v["type"] = "dictation".into(); (self.emit)(v) }
    /// Why listening has to end now, whoever or whatever caused it.
    fn must_rest(&self, stop: &AtomicBool, key: &str) -> bool { stop.load(Ordering::Acquire) || self.locked.load(Ordering::Acquire) || (self.fence)().is_err() || !self.db().is_ok_and(|db| permissions::on(&db, key)) }
    /// Passes known phrases on until something ends it. Nothing else is kept.
    fn hear(&self, from: impl BufRead + Send + 'static, stop: &AtomicBool, quiet: Duration, free: bool) -> Option<&'static str> {
        let (tx, rx) = mpsc::sync_channel::<String>(8);
        std::thread::spawn(move || for line in from.lines().map_while(Result::ok) { if line.len() > 2000 || tx.send(line).is_err() { break } });
        let (mut last, key, sure) = (Instant::now(), if free { "dictation" } else { "voice" }, if free { LIKELY } else { SURE });
        let tell = |what: &str| if free { self.dictated(json!({"state":what})) } else { self.tell(what, None) };
        loop {
            if self.must_rest(stop, key) || last.elapsed() > quiet { return None }
            let line = match rx.recv_timeout(Duration::from_millis(200)) { Ok(l) => l, Err(mpsc::RecvTimeoutError::Timeout) => continue, Err(_) => return Some("VOICE_NOT_STARTED") };
            let Ok(v) = serde_json::from_str::<Value>(&line) else { continue };
            if let Some(code) = v["error"].as_str() { return Some(["VOICE_LANGUAGE_MISSING", "VOICE_NO_MICROPHONE"].into_iter().find(|c| *c == code).unwrap_or("VOICE_NOT_STARTED")) }
            if v["ready"] == true { tell("ready"); continue }
            if v["sure"].as_f64().is_none_or(|s| s < sure) { continue }
            if free {
                let Some(words) = v["text"].as_str().map(str::trim).filter(|t| !t.is_empty()) else { continue };
                if self.must_rest(stop, key) { return None }
                last = Instant::now();
                self.dictated(json!({"state":"words","text":words}));
                continue;
            }
            let Some(command) = v["text"].as_str().and_then(understood).filter(|c| *c != "unknown") else { continue };
            // The moment between hearing and doing: a stop given meanwhile counts.
            if self.must_rest(stop, key) { return None }
            last = Instant::now();
            if let Ok(db) = self.db() { let _ = permissions::used(&db, "voice"); }
            if command == "rest" { return None }
            self.tell(command, None);
        }
    }
}
impl Assistant {
    pub(super) fn voice(&self) -> R<Value> {
        let phrases: Vec<Value> = COMMANDS.iter().map(|(id, all)| json!({"id":id,"en":all[0][0],"fr":all[1][0],"ar":all[2][0]})).collect();
        Ok(json!({"allowed":permissions::on(&*self.inner.db()?, "voice"),"listening":listening().contains_key(&self.inner.dir),"here":cfg!(windows),"phrases":phrases}))
    }
    /// For a sentence that was dictated or typed into the message field.
    pub(super) fn understand(&self, text: &str) -> R<Value> {
        let db = self.inner.db()?;
        permissions::need(&db, "voice")?;
        let command = understood(&files::clip(text, 200));
        if command.is_some_and(|c| c != "unknown") { permissions::used(&db, "voice")? }
        Ok(json!({"command":command}))
    }
    pub(super) fn listen(&self, lang: &str, free: bool) -> R<Value> {
        (self.inner.fence)()?;
        { let (db, key) = (self.inner.db()?, if free { "dictation" } else { "voice" }); permissions::need(&db, key)?; if free { permissions::used(&db, key)? } }
        let lang = ["en", "fr", "ar"].iter().position(|l| *l == lang).ok_or("VOICE_LANGUAGE_MISSING")?;
        let stop = Arc::new(AtomicBool::new(false));
        { let mut all = listening(); if all.contains_key(&self.inner.dir) { return if free { Err("VOICE_IN_USE") } else { Ok(Value::Null) } } all.insert(self.inner.dir.clone(), stop.clone()); }
        let started = recogniser(lang, free).and_then(|mut child| { let out = child.stdout.take().ok_or("VOICE_NOT_STARTED")?; Ok((child, out)) });
        let (mut child, out) = match started { Ok(v) => v, Err(code) => { listening().remove(&self.inner.dir); return Err(code) } };
        let inner = self.inner.clone();
        std::thread::spawn(move || {
            let end = inner.hear(BufReader::new(out), &stop, if free { SILENT } else { QUIET }, free);
            // Ending the program is what frees the microphone.
            let _ = child.kill();
            let _ = child.wait();
            listening().remove(&inner.dir);
            if free { inner.dictated(json!({"state":"ended","error":end})) } else { inner.tell("ended", end) }
        });
        Ok(Value::Null)
    }
    pub(super) fn stop_listening(&self) -> R<Value> { if let Some(s) = listening().get(&self.inner.dir) { s.store(true, Ordering::Release) } Ok(Value::Null) }
}

#[cfg(test)]
mod tests {
    use super::{super::services::Bench, *};
    #[test]
    fn a_phrase_counts_only_with_the_name_and_none_of_them_approves() {
        for (text, want) in [("DAKZO, open projects.", Some("projects")), ("Computer: new chat", Some("chat")), ("Dakzo ouvrir les réglages", Some("settings")), ("داكزو، افتح المشاريع", Some("projects")), ("open projects", None), ("dakzology projects", None), ("Dakzo buy a boat", Some("unknown")), ("Dakzo approve", Some("approval")), ("Dakzo yes allow it", Some("approval")), ("Dakzo oui", Some("approval")), ("داكزو وافق", Some("approval"))] { assert_eq!(understood(text), want, "{text}") }
        assert!(COMMANDS.iter().all(|c| !["approve", "approval", "allow", "resume", "recover"].contains(&c.0)));
        for (n, never) in NEVER.iter().enumerate() { for c in COMMANDS { assert!(c.1[n].iter().all(|p| !plain(p).split(' ').any(|w| never.contains(&w))), "{}", c.0) } }
        for lang in 0..3 { let s = script(lang, false); assert!(!script(lang, true).contains("Choices") && script(lang, true).contains("DictationGrammar") && !s.contains("DictationGrammar")); assert!(!s.contains("Emulate") && !s.contains("SetInputToWave") && s.contains("SetInputToDefaultAudioDevice")) }
    }
    #[test]
    fn the_microphone_stays_off_without_consent_and_listening_ends_with_it() {
        let b = Bench::new();
        let (a, inner) = (&b.a, &b.a.inner);
        assert_eq!((a.listen("en", false).err(), a.understand("Dakzo projects").err()), (Some("PERMISSION_OFF"), Some("PERMISSION_OFF")));
        assert!(!listening().contains_key(&inner.dir));
        let said = |text: &str, sure: f64| format!("{}\n", json!({"text":text,"sure":sure}));
        let run = |lines: String, stop: bool, quiet: Duration| inner.hear(std::io::Cursor::new(lines), &AtomicBool::new(stop), quiet, false);
        let count = || { let db = inner.db().unwrap(); super::super::store::setting(&db, "used_voice").and_then(|v| v.split_once(' ')?.1.parse::<i64>().ok()).unwrap_or(0) };
        // Not allowed: even a phrase that is already there is not acted on.
        assert_eq!((run(said("Dakzo projects", 0.95), false, QUIET), count()), (None, 0));
        a.set_permission("voice", None, true).unwrap();
        #[cfg(not(windows))] { assert_eq!(a.listen("en", false).err(), Some("VOICE_ONLY_WINDOWS")); assert!(!listening().contains_key(&inner.dir)); }
        let heard = said("Dakzo projects", 0.95) + &said("Dakzo tasks", 0.3) + &said("Dakzo sing", 0.9) + "{}\nnoise\n" + &said("Dakzo stop listening", 0.9) + &said("Dakzo projects", 0.95);
        assert_eq!((run(heard, false, QUIET), count()), (None, 2), "a guess, an unknown phrase and all after the end do not count");
        assert_eq!(run("{\"error\":\"VOICE_NO_MICROPHONE\"}\n".into(), false, QUIET), Some("VOICE_NO_MICROPHONE"));
        assert_eq!((run(said("Dakzo projects", 0.95), true, QUIET), run(said("Dakzo projects", 0.95), false, Duration::ZERO), count()), (None, None, 2));
        inner.locked.store(true, Ordering::Release);
        assert_eq!((run(said("Dakzo projects", 0.95), false, QUIET), count()), (None, 2), "a locked DAKZO does not listen");
        inner.locked.store(false, Ordering::Release);
        assert_eq!(a.understand("Dakzo, approve").unwrap()["command"], "approval");
        assert_eq!(a.understand("Please write about Dakzo").unwrap()["command"], Value::Null);
        a.set_permission("voice", None, false).unwrap();
        assert!(a.understand("Dakzo projects").is_err());
    }    #[test]
    fn dictated_words_only_reach_the_message_field_and_only_with_their_own_permission() {
        let b = Bench::new();
        let (a, inner) = (&b.a, &b.a.inner);
        a.set_permission("voice", None, true).unwrap();
        assert_eq!(a.listen("en", true).err(), Some("PERMISSION_OFF"), "commands do not allow dictation");
        let lines = || std::io::Cursor::new(format!("{}\n{}\n{}\n", json!({"ready":true}), json!({"text":"Dakzo cancel the task","sure":0.5}), json!({"text":"noise","sure":0.05})));
        let words = || b.events.lock().unwrap().iter().filter(|e| e["type"] == "dictation" && e["state"] == "words").map(|e| e["text"].as_str().unwrap().to_owned()).collect::<Vec<_>>();
        assert_eq!((inner.hear(lines(), &AtomicBool::new(false), SILENT, true), words().len()), (None, 0));
        a.set_permission("dictation", None, true).unwrap();
        inner.hear(lines(), &AtomicBool::new(false), SILENT, true);
        assert_eq!(words(), ["Dakzo cancel the task"]);
        assert!(b.events.lock().unwrap().iter().all(|e| e["type"] != "voice"), "dictated words are no commands here");
        inner.locked.store(true, Ordering::Release);
        inner.hear(lines(), &AtomicBool::new(false), SILENT, true);
        assert_eq!(words().len(), 1);
        #[cfg(not(windows))] { inner.locked.store(false, Ordering::Release); assert_eq!(a.listen("en", true).err(), Some("VOICE_ONLY_WINDOWS")); }
    }
}
