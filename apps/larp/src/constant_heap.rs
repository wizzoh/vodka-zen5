//! Installs the constant heap's overflow (`larp_game::constant_heap`, from
//! PengVIn) unless `LARP_CONSTANT_HEAP_OVERFLOW=0`: a request the title's
//! heap has no room for is given from a tail added to the title's
//! reservation for its graphics regions, mapped 4 MiB at a time with the
//! calls the title maps its own arenas with.

use std::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard};

use larp_game::constant_heap::{
    ARENA_KIND, ARENA_PROTECTION, CHUNK, GRAPHICS_HEAP, Overflow, PAGE, PAGE_FLAGS, Site, Sites,
    TAIL, TO_NO_RUN, UNIT, free_stub, give_stub, in_reach, reserve_code, tail_start,
};

static BASE: AtomicUsize = AtomicUsize::new(0);
static SITES: Mutex<Option<&'static Sites>> = Mutex::new(None);
static OVERFLOW: Mutex<Overflow> = Mutex::new(Overflow::new());
static TAIL_AT: AtomicUsize = AtomicUsize::new(0);
static STRANGERS: AtomicUsize = AtomicUsize::new(0);

fn overflow() -> MutexGuard<'static, Overflow> {
    OVERFLOW.lock().unwrap_or_else(|e| e.into_inner())
}

fn sites() -> Option<&'static Sites> {
    *SITES.lock().unwrap_or_else(|e| e.into_inner())
}

/// The next chunk of the tail, asked for and mapped the way the title does
/// its own arenas.
fn chunk(base: usize, s: &Sites, taken: usize) -> Option<(usize, usize)> {
    let word = |at: usize| {
        // SAFETY: a global of the title's image, written at its boot.
        unsafe { ((base + at) as *const usize).read_volatile() }
    };
    let card_base = word(s.card_base);
    let Some(start) = tail_start(card_base, word(s.last_arena), s.sizes.map(word)) else {
        tracing::error!(
            "constant heap: the title's regions are not where the overflow's tail was reserved after"
        );
        return None;
    };
    // The title makes its regions once, at boot.
    if let Err(first) = TAIL_AT.compare_exchange(0, start, Ordering::AcqRel, Ordering::Acquire)
        && first != start
    {
        tracing::error!(
            "constant heap: the title made its graphics regions again, elsewhere than the tail"
        );
        return None;
    }
    let at = start + taken;
    if taken + CHUNK > TAIL || !in_reach(card_base, at, CHUNK) {
        tracing::error!(
            taken_mb = taken >> 20,
            "constant heap: the overflow's tail is spent"
        );
        return None;
    }
    type Part = extern "system" fn(*mut c_void, usize, u32, u64, u32) -> *mut c_void;
    type PagesFor = extern "system" fn(u64, *mut usize, *mut usize) -> i32;
    type Map = extern "system" fn(*mut c_void, usize, *const usize) -> *mut c_void;
    // SAFETY: the title's import thunks, checked at install, called with
    // what the title passes them for an arena.
    let (part, pages_for, map) = unsafe {
        (
            std::mem::transmute::<usize, Part>(base + s.virtual_alloc.rva),
            std::mem::transmute::<usize, PagesFor>(base + s.allocate_pages.rva),
            std::mem::transmute::<usize, Map>(base + s.map_pages.rva),
        )
    };
    if part(
        at as *mut c_void,
        CHUNK,
        ARENA_KIND,
        GRAPHICS_HEAP,
        ARENA_PROTECTION,
    ) as usize
        != at
    {
        tracing::error!(
            at = format_args!("{at:#x}"),
            "constant heap: the tail's part of the reservation was refused"
        );
        return None;
    }
    let mut pages = vec![0usize; CHUNK / PAGE];
    let mut given = pages.len();
    if pages_for(PAGE_FLAGS, &mut given, pages.as_mut_ptr()) == 0 || given != pages.len() {
        tracing::error!("constant heap: no memory for the overflow");
        return None;
    }
    if map(at as *mut c_void, pages.len(), pages.as_ptr()).is_null() {
        tracing::error!(
            at = format_args!("{at:#x}"),
            "constant heap: the overflow's memory could not be mapped"
        );
        return None;
    }
    Some((at, CHUNK))
}

/// Called by the title's allocator where it found no room: the block.
extern "system" fn give(units: u64) -> u64 {
    let base = BASE.load(Ordering::Acquire);
    let Some(s) = sites() else {
        std::process::abort()
    };
    let mut overflow = overflow();
    let chunks = overflow.chunks();
    let taken = overflow.held();
    let Some(at) = overflow.give(units as usize, || chunk(base, s, taken)) else {
        // Every caller writes through what it gets: no block is worse than no run.
        tracing::error!(
            units,
            held_mb = overflow.held() >> 20,
            "constant heap: full, and the overflow has no room"
        );
        larp_core::logging::flush();
        std::process::abort();
    };
    if overflow.chunks() != chunks {
        tracing::info!(
            units,
            held_mb = overflow.held() >> 20,
            used_kb = overflow.used >> 10,
            "constant heap: the title's heap had no room, the overflow grows"
        );
    }
    at as u64
}

/// Called by the title's free for a block outside its heap.
extern "system" fn take_back(at: u64, bytes: u64) {
    let mut overflow = overflow();
    if !overflow.take_back(at as usize, (bytes as usize).div_ceil(UNIT))
        && STRANGERS.fetch_add(1, Ordering::Relaxed) == 0
    {
        tracing::error!(
            at = format_args!("{at:#x}"),
            bytes,
            "constant heap: the title frees a block that is neither its heap's nor the overflow's; left alone"
        );
    }
}

fn holds(base: usize, site: &Site) -> bool {
    // SAFETY: the mapped image of the build the sites are for.
    unsafe {
        std::slice::from_raw_parts((base + site.rva) as *const u8, site.bytes.len()) == site.bytes
    }
}

/// # Safety
/// `base` maps the image identified by `blake3_hex`, before the title runs.
pub unsafe fn install(blake3_hex: &str, base: usize) {
    if !!std::env::var("LARP_CONSTANT_HEAP_OVERFLOW").is_ok_and(|v| v.trim() == "0") {
        return;
    }
    let Some(s) = larp_game::hooks::hooks(blake3_hex).and_then(|h| h.constant_heap) else {
        tracing::warn!("constant heap: no overflow, no sites for this build");
        return;
    };
    let sites = [
        &s.reserve,
        &s.no_run,
        &s.all_used,
        &s.given,
        &s.free,
        &s.virtual_alloc,
        &s.allocate_pages,
        &s.map_pages,
    ];
    if let Some(site) = sites.iter().find(|site| !holds(base, site)) {
        tracing::warn!(
            "constant heap: no overflow, {} at title+{:#x} holds other bytes",
            site.what,
            site.rva
        );
        return;
    }
    BASE.store(base, Ordering::Release);
    *SITES.lock().unwrap_or_else(|e| e.into_inner()) = Some(s);
    let free_on = base + s.free.rva + s.free.bytes.len();
    let take = take_back as *const () as usize;
    // SAFETY: a stub for this checked site, written below before the title runs.
    let to_free = unsafe {
        larp_loader::jump_stub(base + s.free.rva, |_| {
            free_stub(&s.free, base + s.heap, take, free_on)
        })
    };
    let given = base + s.given.rva;
    // SAFETY: as above.
    let to_give = unsafe {
        larp_loader::jump_stub(base + s.no_run.rva, |_| {
            give_stub(give as *const () as usize, given)
        })
    };
    let (to_free, to_give) = match (to_free, to_give) {
        (Ok(to_free), Ok(to_give)) => (to_free, to_give),
        (Err(e), _) | (_, Err(e)) => {
            tracing::warn!("constant heap: no overflow, no room for its code: {e}");
            return;
        }
    };
    let mut no_run = to_give.to_vec();
    no_run.resize(s.no_run.bytes.len(), 0x90);
    let reserve = reserve_code(&s.reserve, TAIL as u32);
    // The reservation and the free first: no block of the overflow exists
    // before the allocator can give one.
    for (site, code) in [
        (&s.reserve, &reserve[..]),
        (&s.free, &to_free[..]),
        (&s.no_run, &no_run[..]),
        (&s.all_used, &TO_NO_RUN[..]),
    ] {
        let mut new = site.bytes.to_vec();
        new[..code.len()].copy_from_slice(code);
        // SAFETY: checked above; whole instructions, before the title runs.
        if let Err(e) = unsafe { larp_loader::patch(base + site.rva, site.bytes, &new) } {
            // A part written without the rest leaves the title as it was in
            // what it can reach: the reservation alone only adds addresses.
            tracing::error!(
                "constant heap: {} at title+{:#x} not written: {e}",
                site.what,
                site.rva
            );
            return;
        }
    }
    tracing::info!(
        tail_mb = TAIL >> 20,
        "constant heap: a request the title's heap has no room for is given from an overflow (LARP_CONSTANT_HEAP_OVERFLOW=0 turns it off)"
    );
}
