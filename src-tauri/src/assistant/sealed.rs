//! Backup copies protected by a password: the key comes from the password with
//! Argon2id, the file is encrypted in pieces with XChaCha20-Poly1305. A piece
//! that was changed, moved or cut off is refused. There is no way in without
//! the password; DAKZO never stores it.
use super::{lock, store::R};
use argon2::{Algorithm, Argon2, Params, Version};
use chacha20poly1305::{aead::{stream::{DecryptorBE32, EncryptorBE32}, Payload}, KeyInit, XChaCha20Poly1305};
use std::{io::{Read, Write}, path::Path};

const MAGIC: &[u8; 12] = b"DAKZO-SEAL-1";
const HEADER: usize = 12 + 16 + 19;
const PIECE: usize = 1 << 20;
const TAG: usize = 16;
pub(super) const SHORTEST: usize = 10;

/// 64 MiB and three passes, fixed for this version of the format.
fn cipher(password: &str, salt: &[u8]) -> R<XChaCha20Poly1305> {
    let mut key = [0; 32];
    let params = Params::new(64 * 1024, 3, 1, Some(32)).map_err(|_| "BACKUP_FAILED")?;
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params).hash_password_into(password.as_bytes(), salt, &mut key).map_err(|_| "BACKUP_FAILED")?;
    XChaCha20Poly1305::new_from_slice(&key).map_err(|_| "BACKUP_FAILED")
}
/// Fills the buffer unless the source ends first.
fn piece(from: &mut impl Read, size: usize) -> std::io::Result<Vec<u8>> {
    let mut out = Vec::with_capacity(size);
    from.take(size as u64).read_to_end(&mut out).map(|_| out)
}
pub(super) fn is(path: &Path) -> bool {
    let mut start = [0; 12];
    std::fs::File::open(path).and_then(|mut f| f.read_exact(&mut start)).is_ok() && &start == MAGIC
}
pub(super) fn seal(mut from: impl Read, mut to: impl Write, password: &str) -> R<()> {
    if password.chars().count() < SHORTEST || password.len() > 256 { return Err("BACKUP_PASSWORD_SHORT") }
    let mut header = MAGIC.to_vec();
    header.extend_from_slice(&lock::random()[..16]);
    header.extend_from_slice(&lock::random()[..19]);
    let mut stream = EncryptorBE32::from_aead(cipher(password, &header[12..28])?, header[28..].into());
    to.write_all(&header).map_err(|_| "DOWNLOAD_FAILED")?;
    let mut now = piece(&mut from, PIECE).map_err(|_| "BACKUP_FAILED")?;
    loop {
        let next = piece(&mut from, PIECE).map_err(|_| "BACKUP_FAILED")?;
        let part = Payload { msg: &now, aad: &header };
        if next.is_empty() {
            let last = stream.encrypt_last(part).map_err(|_| "BACKUP_FAILED")?;
            return to.write_all(&last).map_err(|_| "DOWNLOAD_FAILED");
        }
        let out = stream.encrypt_next(part).map_err(|_| "BACKUP_FAILED")?;
        to.write_all(&out).map_err(|_| "DOWNLOAD_FAILED")?;
        now = next;
    }
}
pub(super) fn open(mut from: impl Read, mut to: impl Write, password: &str) -> R<()> {
    let header = piece(&mut from, HEADER).map_err(|_| "BACKUP_DAMAGED")?;
    if header.len() != HEADER || !header.starts_with(MAGIC) { return Err("BACKUP_DAMAGED") }
    if password.is_empty() || password.len() > 256 { return Err("BACKUP_PASSWORD_WRONG") }
    let mut stream = DecryptorBE32::from_aead(cipher(password, &header[12..28])?, header[28..].into());
    let mut now = piece(&mut from, PIECE + TAG).map_err(|_| "BACKUP_DAMAGED")?;
    // The first piece cannot tell a wrong password from a changed file.
    let mut refused = "BACKUP_PASSWORD_WRONG";
    loop {
        let next = piece(&mut from, PIECE + TAG).map_err(|_| "BACKUP_DAMAGED")?;
        let part = Payload { msg: &now, aad: &header };
        if next.is_empty() {
            let last = stream.decrypt_last(part).map_err(|_| refused)?;
            return to.write_all(&last).map_err(|_| "RESTORE_FAILED");
        }
        let out = stream.decrypt_next(part).map_err(|_| refused)?;
        to.write_all(&out).map_err(|_| "RESTORE_FAILED")?;
        (now, refused) = (next, "BACKUP_DAMAGED");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_sealed_copy_opens_only_whole_and_with_its_password() {
        let plain: Vec<u8> = (0..PIECE * 2 + 77).map(|i| (i * 7 % 251) as u8).collect();
        let mut sealed = vec![];
        seal(&plain[..], &mut sealed, "correct horse").unwrap();
        let read = |bytes: &[u8], password: &str| { let mut out = vec![]; open(bytes, &mut out, password).map(|_| out) };
        assert_eq!(read(&sealed, "correct horse").unwrap(), plain);
        assert_eq!(read(&sealed, "correct horsf"), Err("BACKUP_PASSWORD_WRONG"));
        assert!(!sealed.windows(32).any(|w| w == &plain[..32]));
        let end = HEADER + 2 * (PIECE + TAG);
        let mut changed = sealed.clone();
        changed[end + 3] ^= 1;
        let swapped = [&sealed[..HEADER], &sealed[HEADER + PIECE + TAG..end], &sealed[HEADER..HEADER + PIECE + TAG], &sealed[end..]].concat();
        for bad in [&sealed[..end], &sealed[..sealed.len() - 1], &changed[..], &swapped[..], &sealed[..20]] { assert!(read(bad, "correct horse").is_err()) }
        assert_eq!(seal(&plain[..], vec![], "short"), Err("BACKUP_PASSWORD_SHORT"));
        // Exactly full pieces, and nothing at all.
        for size in [0, PIECE, PIECE * 2] { let mut s = vec![]; seal(&plain[..size], &mut s, "correct horse").unwrap(); assert_eq!(read(&s, "correct horse").unwrap(), plain[..size]) }
    }
}
