//! Protects the computer from overheating where a temperature can be read
//! without administrator rights: thermal zones of the system and NVIDIA cards.
//! A computer without such a sensor is reported as unavailable, never as cool.
use serde_json::{json, Value};
use std::{path::PathBuf, process::Stdio, time::{Duration, Instant}};

/// Degrees the reading must fall below the limit before work continues.
const COOLED: i32 = 10;

#[derive(Default)]
pub(crate) struct Heat { now: Option<(i32, &'static str)>, high: u8, pub hot: bool }
impl Heat {
    /// Two readings in a row at the limit count as hot; one can be a glitch.
    /// Without a reading or a limit nothing is held back.
    pub(super) fn add(&mut self, reading: Option<(i32, &'static str)>, limit: i32) {
        self.now = reading;
        match reading {
            Some((c, _)) if limit > 0 && c >= limit => { self.high = (self.high + 1).min(2); self.hot |= self.high == 2 }
            Some((c, _)) if limit > 0 && c > limit - COOLED => self.high = 0,
            _ => (self.high, self.hot) = (0, false),
        }
    }
    pub(super) fn json(&self) -> Value { self.now.map_or(Value::Null, |(c, from)| json!({"celsius":c,"source":from,"hot":self.hot})) }
}
/// Values outside this range come from missing or broken sensors.
fn plausible(c: f64) -> Option<i32> { (5.0..=125.0).contains(&c).then_some(c.round() as i32) }

/// The hottest sensor. Asking a graphics card can wake it and use battery, so
/// that happens only while DAKZO is working.
pub(super) fn read(working: bool) -> Option<(i32, &'static str)> {
    let system = zones().into_iter().filter_map(plausible).max().map(|c| (c, "system"));
    let card = if working { graphics() } else { None }.map(|c| (c, "graphics"));
    system.into_iter().chain(card).max()
}
fn graphics() -> Option<i32> {
    #[cfg(windows)] let program = PathBuf::from(std::env::var_os("SystemRoot")?).join("System32\\nvidia-smi.exe");
    #[cfg(not(windows))] let program = PathBuf::from("/usr/bin/nvidia-smi");
    if !program.is_file() { return None }
    let mut command = std::process::Command::new(program);
    command.args(["--query-gpu=temperature.gpu", "--format=csv,noheader,nounits"]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    #[cfg(windows)] { use std::os::windows::process::CommandExt; command.creation_flags(0x0800_0000); }
    let mut child = command.spawn().ok()?;
    let began = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(None) if began.elapsed() < Duration::from_secs(4) => std::thread::sleep(Duration::from_millis(50)),
            // A hanging driver must not hold up the scheduler.
            _ => { let _ = child.kill(); let _ = child.wait(); return None }
        }
    }
    let mut text = String::new();
    std::io::Read::read_to_string(child.stdout.as_mut()?, &mut text).ok()?;
    hottest(&text)
}
fn hottest(text: &str) -> Option<i32> { text.lines().filter_map(|l| plausible(l.trim().parse().ok()?)).max() }

#[cfg(windows)]
fn zones() -> Vec<f64> {
    #[repr(C)] #[derive(Clone, Copy)] struct Item { name: *const u16, status: u32, value: f64 }
    #[link(name = "pdh")]
    extern "system" {
        fn PdhOpenQueryW(source: *const u16, user: usize, query: *mut isize) -> u32;
        fn PdhAddEnglishCounterW(query: isize, path: *const u16, user: usize, counter: *mut isize) -> u32;
        fn PdhCollectQueryData(query: isize) -> u32;
        fn PdhGetFormattedCounterArrayW(counter: isize, format: u32, size: *mut u32, count: *mut u32, items: *mut Item) -> u32;
        fn PdhCloseQuery(query: isize) -> u32;
    }
    const DOUBLE: u32 = 0x200;
    const MORE_DATA: u32 = 0x8000_07D2;
    let path: Vec<u16> = "\\Thermal Zone Information(*)\\Temperature\0".encode_utf16().collect();
    let (mut query, mut counter, mut out) = (0isize, 0isize, Vec::new());
    // SAFETY: handles come from the calls before them. The first array call only
    // asks for the size in bytes; the buffer is at least that large, aligned for
    // `Item`, and only the reported number of leading items is read.
    unsafe {
        if PdhOpenQueryW(std::ptr::null(), 0, &mut query) != 0 { return out }
        if PdhAddEnglishCounterW(query, path.as_ptr(), 0, &mut counter) == 0 && PdhCollectQueryData(query) == 0 {
            let (mut size, mut count) = (0u32, 0u32);
            if PdhGetFormattedCounterArrayW(counter, DOUBLE, &mut size, &mut count, std::ptr::null_mut()) == MORE_DATA && size < 1 << 20 {
                let mut items = vec![Item { name: std::ptr::null(), status: 1, value: 0.0 }; size as usize / std::mem::size_of::<Item>() + 1];
                if PdhGetFormattedCounterArrayW(counter, DOUBLE, &mut size, &mut count, items.as_mut_ptr()) == 0 {
                    // Reported in kelvin; status 0 and 1 mark valid data.
                    out.extend(items.iter().take(count as usize).filter(|i| i.status <= 1).map(|i| i.value - 273.15));
                }
            }
        }
        PdhCloseQuery(query);
    }
    out
}
#[cfg(not(windows))]
fn zones() -> Vec<f64> {
    std::fs::read_dir("/sys/class/thermal").into_iter().flatten().flatten().filter(|e| e.file_name().to_string_lossy().starts_with("thermal_zone"))
        .filter_map(|e| Some(std::fs::read_to_string(e.path().join("temp")).ok()?.trim().parse::<f64>().ok()? / 1000.0)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn heat_holds_work_until_it_is_clearly_cooler_and_unknown_is_not_cool() {
        let mut h = Heat::default();
        let mut at = |c: Option<i32>, limit: i32| { h.add(c.map(|c| (c, "system")), limit); (h.hot, h.json()["celsius"].clone()) };
        assert_eq!(at(Some(95), 90), (false, json!(95)));
        assert_eq!(at(Some(70), 90).0, false);
        assert_eq!(at(Some(90), 90).0, false);
        assert_eq!(at(Some(91), 90).0, true);
        assert_eq!(at(Some(81), 90).0, true);
        assert_eq!(at(Some(80), 90).0, false);
        assert_eq!((at(Some(99), 0).0, at(Some(99), 0).0), (false, false));
        assert_eq!((at(Some(99), 90).0, at(Some(99), 90).0, at(None, 90)), (false, true, (false, Value::Null)));
    }
    #[test]
    fn broken_sensor_values_are_ignored() {
        assert_eq!(hottest("61\n 74 \n[N/A]\n"), Some(74));
        assert_eq!((hottest("0\n255\n"), hottest(""), plausible(-273.15)), (None, None, None));
    }
}
