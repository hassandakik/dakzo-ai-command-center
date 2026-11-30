#![forbid(unsafe_code)]

pub fn bounded_total(a: u32, b: u32) -> Option<u32> {
    a.checked_add(b)
}
