//! The phone taken out or put away leaves the scene's exposure easing as it
//! does elsewhere (from PengVIn's `phone_exposure.rs`, GPL-3.0-or-later).
//!
//! The phone's script sets a script timecycle modifier when the phone comes
//! up (`_SET_TIMECYCLE_MODIFIER_BY_HASH` with 0x89fc4a95, the blur behind the
//! phone) and clears it when the phone goes away. Both write 3 in a counter
//! the auto exposure reads: while it is above 0 the exposure drops its
//! averaged history and jumps to its target, about half a stop away with the
//! phone in view, so the scene steps brighter or darker for a frame. Around
//! the phone's set, and around the clear while the phone's modifier is the
//! one set, the counter goes back to what it held before. The modifier, its
//! blur and every other reset (camera cuts) stay the title's.

use std::sync::atomic::AtomicU32;
use std::sync::atomic::Ordering::Relaxed;

/// The set by hash and its first instructions (`sub rsp, 28h; mov edx, ecx`).
pub const SET: usize = 0x3c2_3680;
pub const SET_HEAD: [u8; 6] = [0x48, 0x83, 0xec, 0x28, 0x89, 0xca];
/// The clear and its first instruction (`mov rax, 3F800000_FFFFFFFFh`).
pub const CLEAR: usize = 0x3c3_5f40;
pub const CLEAR_HEAD: [u8; 10] = [0x48, 0xb8, 0xff, 0xff, 0xff, 0xff, 0x00, 0x00, 0x80, 0x3f];
/// The reset counter, and the script's modifier index (-1 for none).
pub const COUNTER: usize = 0x765_9800;
pub const SCRIPT_MODIFIER: usize = 0xab4_bb04;
/// What the set and the clear write in the counter.
pub const REQUEST: u32 = 3;
/// The phone's modifier.
pub const PHONE: u32 = 0x89fc_4a95;

/// The code checked before anything is written, as (offset, length, FNV-1a
/// 64): the set and the clear whole, the request, and the counter's reader.
pub const REGIONS: [(usize, usize, u64); 4] = [
    (SET, 0x30, 0x2ed4_31b6_379c_cea2),
    (CLEAR, 0x2c, 0xac2b_57c5_5cde_c7c1),
    (0x5b7_d8f0, 7, 0x6479_7bed_5051_5227),
    (0x555_30a0, 0x1a5, 0x9e59_3af1_0098_09ac),
];

/// FNV-1a, 64 bits.
pub fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
    })
}

/// Runs `call`; where `phone`, puts back in `counter` what it held before,
/// if what it holds after is the call's own request (a frame that counted it
/// down in between keeps its count).
pub fn keep_counter(counter: &AtomicU32, phone: bool, call: impl FnOnce()) {
    let before = counter.load(Relaxed);
    call();
    if phone {
        let _ = counter.compare_exchange(REQUEST, before, Relaxed, Relaxed);
    }
}

/// Whether the modifier `current` is the phone's: `phone` is its index, once known.
pub fn is_phone(current: i32, phone: i32) -> bool {
    current >= 0 && current == phone
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fnv_is_fnv_1a_64() {
        assert_eq!(fnv(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(fnv(b"a"), 0xaf63_dc4c_8601_ec8c);
        assert_eq!(fnv(b"foobar"), 0x8594_4171_f739_67e8);
    }

    #[test]
    fn the_heads_are_the_start_of_their_checked_regions() {
        assert_eq!(REGIONS[0].0, SET);
        assert_eq!(REGIONS[1].0, CLEAR);
        assert!(SET_HEAD.len() <= REGIONS[0].1 && CLEAR_HEAD.len() <= REGIONS[1].1);
    }

    #[test]
    fn the_phone_s_request_gives_the_counter_back_what_it_held() {
        let cases = [
            ("nothing pending", true, 0, REQUEST, 0),
            ("a cut's reset pending", true, 2, REQUEST, 2),
            ("another modifier", false, 0, REQUEST, REQUEST),
            ("a frame counted it down", true, 0, 2, 2),
        ];
        for (name, phone, before, after, want) in cases {
            let counter = AtomicU32::new(before);
            keep_counter(&counter, phone, || counter.store(after, Relaxed));
            assert_eq!(counter.load(Relaxed), want, "{name}");
        }
    }

    #[test]
    fn only_the_phone_s_modifier_set_is_the_phone_s() {
        assert!(is_phone(3553, 3553));
        assert!(!is_phone(63, 3553), "another modifier");
        assert!(!is_phone(-1, -1), "none set and the phone's never set");
    }
}
