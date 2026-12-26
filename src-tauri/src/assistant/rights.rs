//! With which rights DAKZO works. It never needs those of an administrator:
//! what the system says about this process is shown, and the process that
//! opens documents from others gives up more on its own, before it reads the
//! first byte. One single step needs an administrator, setting up WSL for the
//! protected area. It is asked for on its own, by Windows, after the owner
//! agreed here, and gives DAKZO itself nothing.
use super::{ledger, store::R, Assistant};
use serde_json::{json, Value};

/// What the system says about this very process. Nothing is guessed.
pub(super) fn mine() -> Value { json!({"administrator":system::administrator(),"low":system::low()}) }
/// For a helper process at its start. It cannot take this back.
pub(crate) fn give_up() -> bool { system::give_up() }

impl Assistant {
    /// The rights of DAKZO and of its reader, each asked of the process itself.
    pub(super) fn rights(&self) -> Value { json!({"own":mine(),"reader":super::worker::rights().ok(),"wsl":cfg!(windows)}) }
    /// Windows shows its own question and does only this one thing.
    pub(super) fn set_up_wsl(&self) -> R<Value> {
        (self.inner.fence)()?;
        if !cfg!(windows) { return Err("ONLY_ON_WINDOWS") }
        ledger::add(&self.inner, &*self.inner.db()?, "permission", "Asked Windows to set up WSL as administrator", WSL.join(" ").as_str())?;
        system::as_administrator(WSL[0], &WSL[1..].join(" ")).map(|_| Value::Null)
    }
}
/// The only command that ever runs with more rights. It is fixed here.
const WSL: [&str; 3] = ["wsl.exe", "--install", "--no-distribution"];

#[cfg(not(windows))]
mod system {
    use super::R;
    extern "C" { fn geteuid() -> u32; fn prctl(what: i32, a: u64, b: u64, c: u64, d: u64) -> i32; }
    // SAFETY: only reads a number.
    pub fn administrator() -> Option<bool> { Some(unsafe { geteuid() } == 0) }
    /// 39 asks and 38 sets that no program started from here can gain rights.
    // SAFETY: concerns only this process.
    pub fn low() -> Option<bool> { Some(unsafe { prctl(39, 0, 0, 0, 0) } == 1) }
    // SAFETY: as above.
    pub fn give_up() -> bool { unsafe { prctl(38, 1, 0, 0, 0) == 0 } }
    pub fn as_administrator(_: &str, _: &str) -> R<()> { Err("ONLY_ON_WINDOWS") }
}
#[cfg(windows)]
mod system {
    use super::R;
    use std::ffi::c_void;
    type Handle = *mut c_void;
    #[repr(C)]
    struct Label { sid: *mut c_void, attributes: u32 }
    #[link(name = "advapi32")]
    extern "system" {
        fn OpenProcessToken(process: Handle, access: u32, token: *mut Handle) -> i32;
        fn GetTokenInformation(token: Handle, class: i32, out: *mut c_void, size: u32, needed: *mut u32) -> i32;
        fn SetTokenInformation(token: Handle, class: i32, value: *const c_void, size: u32) -> i32;
        fn AdjustTokenPrivileges(token: Handle, all_off: i32, new: *const c_void, size: u32, old: *mut c_void, needed: *mut u32) -> i32;
        fn GetSidSubAuthority(sid: *mut c_void, n: u32) -> *mut u32;
        fn GetSidSubAuthorityCount(sid: *mut c_void) -> *mut u8;
    }
    #[link(name = "kernel32")]
    extern "system" { fn GetCurrentProcess() -> Handle; fn CloseHandle(h: Handle) -> i32; }
    #[link(name = "shell32")]
    extern "system" { fn ShellExecuteW(window: Handle, verb: *const u16, file: *const u16, with: *const u16, at: *const u16, show: i32) -> isize; }
    const ELEVATION: i32 = 20;
    const INTEGRITY: i32 = 25;
    /// The rights of this process, opened for one question or change.
    fn token<T>(access: u32, then: impl FnOnce(Handle) -> T) -> Option<T> {
        let mut h: Handle = std::ptr::null_mut();
        // SAFETY: the handle is written on success only and closed once.
        unsafe { if OpenProcessToken(GetCurrentProcess(), access, &mut h) == 0 { return None } let v = then(h); CloseHandle(h); Some(v) }
    }
    pub fn administrator() -> Option<bool> {
        // SAFETY: the answer is one number of four bytes.
        token(8, |h| unsafe { let (mut v, mut n) = (0u32, 0u32); (GetTokenInformation(h, ELEVATION, (&mut v as *mut u32).cast(), 4, &mut n) != 0).then_some(v != 0) })?
    }
    pub fn low() -> Option<bool> {
        // SAFETY: the buffer is large enough and aligned; the identifier points into it.
        token(8, |h| unsafe {
            let (mut b, mut n) = ([0u64; 16], 0u32);
            if GetTokenInformation(h, INTEGRITY, b.as_mut_ptr().cast(), 128, &mut n) == 0 { return None }
            let sid = (*b.as_ptr().cast::<Label>()).sid;
            let last = u32::from(*GetSidSubAuthorityCount(sid)).checked_sub(1)?;
            Some(*GetSidSubAuthority(sid, last) <= 0x1000)
        })?
    }
    /// Low trust: Windows then refuses this process to change the owner's files
    /// and settings. Every special right is switched off for good as well.
    pub fn give_up() -> bool {
        // S-1-16-4096, the low level.
        let mut sid: [u32; 3] = [u32::from_le_bytes([1, 1, 0, 0]), u32::from_le_bytes([0, 0, 0, 16]), 0x1000];
        let label = Label { sid: sid.as_mut_ptr().cast(), attributes: 0x20 };
        // SAFETY: both values live through the calls, which copy them.
        token(0x80 | 0x20 | 8, |h| unsafe {
            AdjustTokenPrivileges(h, 1, std::ptr::null(), 0, std::ptr::null_mut(), std::ptr::null_mut());
            SetTokenInformation(h, INTEGRITY, (&label as *const Label).cast(), (std::mem::size_of::<Label>() + 12) as u32) != 0
        }).unwrap_or(false)
    }
    pub fn as_administrator(file: &str, with: &str) -> R<()> {
        let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
        let (verb, file, with) = (wide("runas"), wide(file), wide(with));
        // SAFETY: the texts end with zero and live through the call.
        let n = unsafe { ShellExecuteW(std::ptr::null_mut(), verb.as_ptr(), file.as_ptr(), with.as_ptr(), std::ptr::null(), 1) };
        // Windows answers 5 when the owner says no to its question.
        match n { n if n > 32 => Ok(()), 5 => Err("ADMINISTRATOR_REFUSED"), _ => Err("ADMINISTRATOR_FAILED") }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// A process of its own, as giving up lasts until its end.
    #[test]
    fn a_helper_gives_up_rights_for_good_and_says_so_itself() {
        if std::env::args().any(|a| a == "gives_up_here") { return }
        assert!(mine()["administrator"].is_boolean());
        let home = std::env::temp_dir().join(format!("dakzo-rights-{}", super::super::store::id()));
        std::fs::create_dir_all(&home).unwrap();
        let o = std::process::Command::new(std::env::current_exe().unwrap()).current_dir(&home).args(["--exact", "assistant::rights::tests::gives_up_here", "--ignored", "--nocapture"]).output().unwrap();
        let said = String::from_utf8_lossy(&o.stdout);
        assert!(o.status.success() && said.contains("GAVE UP true LOW Some(true)"), "{said}");
        // On Windows a process of low trust cannot write beside the owner's files.
        assert_eq!(home.join("mark").exists(), !cfg!(windows), "{said}");
        std::fs::remove_dir_all(&home).unwrap();
    }
    #[test]
    #[ignore = "run by the test above in a process of its own"]
    fn gives_up_here() {
        let gave = give_up();
        let _ = std::fs::write("mark", "x");
        println!("GAVE UP {gave} LOW {:?}", system::low());
    }
    #[test]
    fn only_one_fixed_command_may_ask_for_more_and_never_after_a_stop() {
        assert_eq!(WSL.join(" "), "wsl.exe --install --no-distribution");
        let b = super::super::services::Bench::new();
        if !cfg!(windows) { assert_eq!(b.a.set_up_wsl(), Err("ONLY_ON_WINDOWS")) }
    }
}
