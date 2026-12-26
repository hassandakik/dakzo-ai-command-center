//! A picture for a cloud AI. The window draws it again in a smaller size, which
//! leaves behind where and with what it was taken. Here it is checked that it
//! really is such a picture: right kind, right size, nothing hidden in it.
//! What it shows cannot be searched for private things; the owner looks at it.
use super::{files, online::Picture, store::R};
use base64::Engine;

/// The longest side the services take without making it smaller themselves.
pub(super) const SIDE: usize = 1568;
pub(super) const MOST: usize = 3;
const BYTES: usize = 3 << 20;

/// Width and height of a plain JPEG without notes about the camera, the place or the author.
fn plain(b: &[u8]) -> R<(usize, usize)> {
    const NO: &str = "PICTURE_REJECTED";
    if !b.starts_with(&[0xff, 0xd8]) || !b.ends_with(&[0xff, 0xd9]) { return Err(NO) }
    let (mut at, mut size) = (2, None);
    loop {
        if *b.get(at).ok_or(NO)? != 0xff { return Err(NO) }
        let kind = *b.get(at + 1).ok_or(NO)?;
        if kind == 0xff { at += 1; continue }
        let long = usize::from(*b.get(at + 2).ok_or(NO)?) << 8 | usize::from(*b.get(at + 3).ok_or(NO)?);
        let part = b.get(at + 4..at + 2 + long).ok_or(NO)?;
        match kind {
            // The usual head, the colours and Adobe's mark for them.
            0xe0 | 0xe2 | 0xee => {}
            // Notes: camera, place, time, author, comments, a second picture.
            0xe1..=0xef | 0xfe => return Err("PICTURE_HAS_NOTES"),
            0xc0..=0xcf if ![0xc4, 0xc8, 0xcc].contains(&kind) => size = part.get(1..5).map(|p| (usize::from(p[2]) << 8 | usize::from(p[3]), usize::from(p[0]) << 8 | usize::from(p[1]))),
            0xda => return size.filter(|(w, h)| (1..=SIDE).contains(w) && (1..=SIDE).contains(h)).ok_or(NO),
            _ => {}
        }
        at += 2 + long;
    }
}
/// The pictures as the window gives them, base64 without anything around it.
pub(super) fn checked(all: &[String]) -> R<Vec<Picture>> {
    if all.len() > MOST { return Err("PICTURES_TOO_MANY") }
    all.iter().map(|data| {
        if data.len() > BYTES / 3 * 4 + 4 { return Err("PICTURE_REJECTED") }
        let bytes = base64::engine::general_purpose::STANDARD.decode(data).map_err(|_| "PICTURE_REJECTED")?;
        plain(&bytes)?;
        Ok(Picture { data: data.clone(), sha: files::sha(&bytes) })
    }).collect()
}
#[cfg(test)]
pub(super) fn example(side: u16, notes: bool) -> String {
    let mut b = vec![0xff, 0xd8, 0xff, 0xe0, 0, 4, 1, 1];
    if notes { b.extend([0xff, 0xe1, 0, 8, b'E', b'x', b'i', b'f', 0, 0]) }
    b.extend([0xff, 0xc0, 0, 9, 8]); b.extend(side.to_be_bytes()); b.extend(side.to_be_bytes()); b.extend([1, 1]);
    b.extend([0xff, 0xda, 0, 2, 1, 2, 3, 0xff, 0xd9]);
    base64::engine::general_purpose::STANDARD.encode(b)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_small_plain_picture_without_notes_about_the_camera_may_go() {
        assert_eq!(checked(&[example(1568, false)]).unwrap().len(), 1);
        for (p, why) in [(example(1569, false), "PICTURE_REJECTED"), (example(0, false), "PICTURE_REJECTED"), (example(100, true), "PICTURE_HAS_NOTES"), ("not a picture".into(), "PICTURE_REJECTED"), (base64::engine::general_purpose::STANDARD.encode(b"\x89PNG\r\n"), "PICTURE_REJECTED"), (String::new(), "PICTURE_REJECTED")] {
            assert_eq!(checked(&[p.clone()]).err(), Some(why), "{p}");
        }
        // Something added behind the end is not carried along unseen.
        let mut b = base64::engine::general_purpose::STANDARD.decode(example(100, false)).unwrap();
        b.extend(b"hidden");
        assert_eq!(checked(&[base64::engine::general_purpose::STANDARD.encode(b)]).err(), Some("PICTURE_REJECTED"));
        assert_eq!(checked(&vec![example(9, false); 4]).err(), Some("PICTURES_TOO_MANY"));
    }
}
