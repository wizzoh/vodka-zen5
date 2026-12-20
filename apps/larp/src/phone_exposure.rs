//! Keeps the scene's exposure easing when the phone comes up or goes away
//! (`larp_game::phone_exposure`, from PengVIn). On unless
//! `LARP_PHONE_EXPOSURE=0`; every checked region must match first.

use std::sync::atomic::Ordering::{Acquire, Relaxed};
use std::sync::atomic::{AtomicI32, AtomicU32, AtomicUsize};

use larp_game::phone_exposure::{
    CLEAR, CLEAR_HEAD, COUNTER, PHONE, REGIONS, SCRIPT_MODIFIER, SET, SET_HEAD, fnv, is_phone,
    keep_counter,
};

static ORIG_SET: AtomicUsize = AtomicUsize::new(0);
static ORIG_CLEAR: AtomicUsize = AtomicUsize::new(0);
static BASE: AtomicUsize = AtomicUsize::new(0);
/// The phone's modifier index, once its set has run.
static PHONE_INDEX: AtomicI32 = AtomicI32::new(-1);

fn counter(base: usize) -> &'static AtomicU32 {
    // SAFETY: the title's aligned u32 in its mapped data, for the process.
    unsafe { AtomicU32::from_ptr((base + COUNTER) as *mut u32) }
}

fn script_modifier(base: usize) -> i32 {
    // SAFETY: the title's i32 in its mapped data.
    unsafe { ((base + SCRIPT_MODIFIER) as *const i32).read_volatile() }
}

extern "system" fn set(hash: u32) -> u64 {
    // SAFETY: set to the checked function before the hook was placed.
    let title = unsafe {
        std::mem::transmute::<usize, extern "system" fn(u32) -> u64>(ORIG_SET.load(Acquire))
    };
    let base = BASE.load(Relaxed);
    let mut made = 0;
    keep_counter(counter(base), hash == PHONE, || made = title(hash));
    if hash == PHONE {
        PHONE_INDEX.store(script_modifier(base), Relaxed);
    }
    made
}

extern "system" fn clear() -> u64 {
    // SAFETY: set to the checked function before the hook was placed.
    let title = unsafe {
        std::mem::transmute::<usize, extern "system" fn() -> u64>(ORIG_CLEAR.load(Acquire))
    };
    let base = BASE.load(Relaxed);
    let phone = is_phone(script_modifier(base), PHONE_INDEX.load(Relaxed));
    let mut made = 0;
    keep_counter(counter(base), phone, || made = title());
    made
}

/// # Safety
/// `base` must map the image identified by `blake3_hex` before the title runs.
pub unsafe fn install(blake3_hex: &str, base: usize) {
    if std::env::var("LARP_PHONE_EXPOSURE").is_ok_and(|v| v.trim() == "0") {
        return;
    }
    if larp_game::hooks::hooks(blake3_hex).is_none() {
        return;
    }
    for (at, len, hash) in REGIONS {
        // SAFETY: inside the mapped image of the supported build.
        let bytes = unsafe { std::slice::from_raw_parts((base + at) as *const u8, len) };
        if fnv(bytes) != hash {
            tracing::info!(
                "phone exposure: title+{at:#x} differs, the phone's exposure reset left as it is"
            );
            return;
        }
    }
    BASE.store(base, Relaxed);
    let hooks: [(usize, &[u8], usize, &AtomicUsize); 2] = [
        (SET, &SET_HEAD, set as *const () as usize, &ORIG_SET),
        (CLEAR, &CLEAR_HEAD, clear as *const () as usize, &ORIG_CLEAR),
    ];
    for (at, head, hook, original) in hooks {
        // SAFETY: whole instructions with no RIP-relative field, checked
        // above, in code that has not run yet.
        if let Err(e) = unsafe { larp_loader::detour(base + at, head, &[], hook, original) } {
            tracing::warn!("phone exposure: title+{at:#x} not hooked: {e}");
            return;
        }
    }
    tracing::info!("phone exposure: the phone's modifier leaves the exposure easing");
}
