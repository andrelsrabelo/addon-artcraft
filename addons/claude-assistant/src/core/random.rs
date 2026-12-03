//! A 128-bit hex token without adding a dependency: std's `RandomState` keys its SipHash from the
//! operating system's random source, and a fresh `RandomState` per draw gives fresh keys.

use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};

pub fn token() -> String {
    let mut out = String::with_capacity(32);
    for i in 0..2u64 {
        let mut h = RandomState::new().build_hasher();
        h.write_u64(i);
        h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0));
        out.push_str(&format!("{:016x}", h.finish()));
    }
    out
}

/// Constant-time comparison for tokens of equal length.
pub fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}
