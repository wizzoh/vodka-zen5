//! An overflow for the title's constant heap, ported from PengVIn
//! (`crates/pengvin-loader/src/constant_heap.rs`, GPL-3.0-or-later).
//!
//! The title's heap for per-instance shader constants is a lock-free bitmap
//! allocator over 18 MiB of 16-byte units that every shader of a drawable
//! takes its constant buffers from. When no run of free units is left the
//! title's own code does not fail: it marks the whole heap used, returns the
//! 16 bytes before the heap as the block, and no caller checks. A far camera
//! with a narrow field of view empties the heap, and the run ends in freezes
//! of seconds, the title's trap or a device loss.
//!
//! The two places where the allocator finds no room call into the layer
//! first, which gives the block from an overflow of its own; the title's
//! free sends every block outside the heap to the layer too. The card reads
//! a block as a 32-bit offset into one buffer the title makes over its
//! graphics regions, so the overflow lies in a tail added to the title's one
//! reservation for those regions: the buffer follows by itself.
//!
//! Here the tail is [`TAIL`] (32 MiB, PengVIn's is 256 MiB): the layer keeps
//! that whole buffer in the card's memory (`larp_gpu::heapfeed`), so every
//! byte of tail is a byte of video memory.
//!
//! This module holds the parts with no system calls: the sites, the code
//! written there and the overflow's bookkeeping. `apps/larp` installs it.

/// Bytes the title's code is expected to hold at an offset of its image.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Site {
    pub rva: usize,
    pub what: &'static str,
    pub bytes: &'static [u8],
}

/// The sites and globals of one build of the title.
#[derive(Debug, Clone, Copy)]
pub struct Sites {
    /// The allocator after its second pass over the bitmap found no run:
    /// `mov r8d, -1; mov r14d, r15d`. rcx is where the block goes, rdx the
    /// units asked.
    pub no_run: Site,
    /// The allocator finding every word of the bitmap zero: `mov r14d, -1;
    /// jmp +0x14`, which goes on to read outside the bitmap.
    pub all_used: Site,
    /// The allocator's end: `mov [rcx], rax; mov qword [rcx+8], 0`. rax is
    /// the block.
    pub given: Site,
    /// The free's first instruction, `lea rax, [rdx+r8-1]`: rcx is the
    /// block, rdx its bytes.
    pub free: Site,
    /// The title's import thunks of `XMemVirtualAlloc`,
    /// `XMemAllocatePhysicalPages` and `XMemMapPhysicalPages`.
    pub virtual_alloc: Site,
    pub allocate_pages: Site,
    pub map_pages: Site,
    /// From the sum of the five region sizes to the call that reserves one
    /// placeholder for them; rewritten by [`reserve_code`].
    pub reserve: Site,
    /// The heap's first byte (its size in the eight bytes after it), the
    /// bitmap's address, its length in 32-bit words, the units it stands
    /// for, and the byte the title sets once all of it is made.
    pub heap: usize,
    pub bitmap: usize,
    pub words: usize,
    pub units: usize,
    pub made: usize,
    /// The base the card's 32-bit offsets count from (region 3's first
    /// byte), the last arena's first byte, and the sizes of region 3 and of
    /// the two arenas.
    pub card_base: usize,
    pub last_arena: usize,
    pub sizes: [usize; 3],
}

/// Game version 1.0.2.1 (`game_scarlett_master.exe`), as PengVIn read it.
pub const SITES_1_0_2_1: Sites = Sites {
    no_run: Site {
        rva: 0xFA018,
        what: "the constant heap's allocator finding no run",
        bytes: &[0x41, 0xB8, 0xFF, 0xFF, 0xFF, 0xFF, 0x45, 0x89, 0xFE],
    },
    all_used: Site {
        rva: 0xF9FE9,
        what: "the constant heap's allocator finding no free unit",
        bytes: &[0x41, 0xBE, 0xFF, 0xFF, 0xFF, 0xFF, 0xEB, 0x14],
    },
    given: Site {
        rva: 0xFA09A,
        what: "the constant heap's allocator handing a block out",
        bytes: &[
            0x48, 0x89, 0x01, 0x48, 0xC7, 0x41, 0x08, 0x00, 0x00, 0x00, 0x00,
        ],
    },
    free: Site {
        rva: 0x4FB_0330,
        what: "the constant heap's free",
        bytes: &[0x4A, 0x8D, 0x44, 0x02, 0xFF],
    },
    virtual_alloc: Site {
        rva: 0x5F3_FCC0,
        what: "the title's call of XMemVirtualAlloc",
        bytes: &[0xFF, 0x25, 0x92, 0x3D, 0x85, 0x00],
    },
    allocate_pages: Site {
        rva: 0x5F3_FCD0,
        what: "the title's call of XMemAllocatePhysicalPages",
        bytes: &[0xFF, 0x25, 0x3A, 0x3D, 0x85, 0x00],
    },
    map_pages: Site {
        rva: 0x5F3_FCE0,
        what: "the title's call of XMemMapPhysicalPages",
        bytes: &[0xFF, 0x25, 0x5A, 0x3D, 0x85, 0x00],
    },
    reserve: Site {
        rva: 0x1E8_645F,
        what: "the size of the title's reservation for its graphics regions",
        bytes: &[
            0x4B, 0x8D, 0x34, 0x08, 0x4D, 0x89, 0xCD, 0x4D, 0x89, 0xC4, 0x49, 0x89, 0xCE, 0x48,
            0x89, 0x55, 0x10, 0x48, 0x01, 0xFE, 0x48, 0x03, 0xB5, 0x80, 0x00, 0x00, 0x00, 0x48,
            0x83, 0xEC, 0x30, 0x41, 0xB9, 0x07, 0x00, 0x00, 0x00, 0x31, 0xC9, 0x48, 0x89, 0xF2,
            0x41, 0xB8, 0x00, 0x20, 0x04, 0x00, 0xC7, 0x44, 0x24, 0x20, 0x01, 0x00, 0x00, 0x00,
            0x45, 0x31, 0xFF,
        ],
    },
    heap: 0x760_E158,
    bitmap: 0x760_E170,
    words: 0x760_E178,
    units: 0x760_E17C,
    made: 0x760_E1E0,
    card_base: 0x75D_F140,
    last_arena: 0x75D_F150,
    sizes: [0x75D_F168, 0x75D_F170, 0x75D_F178],
};

/// `jmp +0x2d` written over [`Sites::all_used`]: on to [`Sites::no_run`].
pub const TO_NO_RUN: [u8; 2] = [0xEB, 0x2D];

/// What the reservation gains after its last arena: 32 MiB of addresses,
/// almost twice the title's heap, and as much video memory (module docs).
pub const TAIL: usize = 32 << 20;
pub const UNIT: usize = 16;
/// What the overflow asks for at a time.
pub const CHUNK: usize = 4 << 20;
/// The title's memory pages, which it asks for and maps by the number.
pub const PAGE: usize = 64 << 10;
/// More words than a heap under 2 GiB has: a count above it is not the
/// allocator's.
pub const MOST_WORDS: u32 = 1 << 22;

/// What the title asks of `XMemVirtualAlloc` for an arena, a part of the
/// placeholder: 64 KiB pages in place of the placeholder, as the graphics
/// heap, read and written by the title (write-combined) and the card.
pub const ARENA_KIND: u32 = 0x2040_6000;
pub const GRAPHICS_HEAP: u64 = 0x27;
pub const ARENA_PROTECTION: u32 = 0x2404;
/// The flags the title asks its regions' physical pages with.
pub const PAGE_FLAGS: u64 = 0x280;

/// The reservation's code in as many bytes, with `tail` added to the sum:
/// `lea rsi, [r8+r9+tail]` for the `lea` without it, paid for by a pushed
/// fifth argument and `lea r9d, [rcx+7]`.
pub fn reserve_code(reserve: &Site, tail: u32) -> Vec<u8> {
    let old = reserve.bytes;
    let mut code = vec![0x4B, 0x8D, 0xB4, 0x08];
    code.extend(tail.to_le_bytes());
    code.extend(&old[4..27]);
    code.extend([
        0x48, 0x83, 0xEC, 0x08, 0x6A, 0x01, 0x48, 0x83, 0xEC, 0x20, 0x31, 0xC9, 0x44, 0x8D, 0x49,
        0x07,
    ]);
    code.extend(&old[39..48]);
    code.extend(&old[56..]);
    code
}

/// `jmp [rip+0]` to `to`.
fn absolute_jump(to: usize) -> [u8; 14] {
    let mut jump = [0u8; 14];
    jump[..2].copy_from_slice(&[0xFF, 0x25]);
    jump[6..].copy_from_slice(&(to as u64).to_le_bytes());
    jump
}

/// From [`Sites::no_run`]: the units (rdx) go to `give`, the block to the
/// allocator's end. The allocator's seven pushes left the stack aligned, so
/// the saved rcx and 0x28 keep it so.
pub fn give_stub(give: usize, given: usize) -> Vec<u8> {
    let mut code = vec![0x51, 0x48, 0x83, 0xEC, 0x28, 0x48, 0x89, 0xD1, 0x48, 0xB8];
    code.extend((give as u64).to_le_bytes());
    code.extend([0xFF, 0xD0, 0x48, 0x83, 0xC4, 0x28, 0x59]);
    code.extend(absolute_jump(given));
    code
}

/// From [`Sites::free`]: a block inside the heap (`block - base < size`,
/// unsigned) goes on in the title's free; any other goes to `take_back`,
/// and the free returns.
pub fn free_stub(free: &Site, heap: usize, take_back: usize, free_on: usize) -> Vec<u8> {
    let mut code = vec![0x49, 0xBA];
    code.extend((heap as u64).to_le_bytes());
    code.extend([0x48, 0x89, 0xC8, 0x49, 0x2B, 0x02, 0x49, 0x3B, 0x42, 0x08]);
    let inside: Vec<u8> = free
        .bytes
        .iter()
        .copied()
        .chain(absolute_jump(free_on))
        .collect();
    code.extend([0x73, inside.len() as u8]);
    code.extend(inside);
    code.extend([0x48, 0x83, 0xEC, 0x28, 0x48, 0xB8]);
    code.extend((take_back as u64).to_le_bytes());
    code.extend([0xFF, 0xD0, 0x48, 0x83, 0xC4, 0x28, 0xC3]);
    code
}

/// Whether the title can hand the card `len` bytes at `at` as a 32-bit
/// offset from `card_base`.
pub fn in_reach(card_base: usize, at: usize, len: usize) -> bool {
    at >= card_base && at - card_base + len <= 1 << 32
}

/// Where the tail starts, from the title's own record of its regions: the
/// last arena's end, which is also the end of the three sizes counted from
/// the buffer's start. `None` while they do not say the same.
pub fn tail_start(card_base: usize, last_arena: usize, sizes: [usize; 3]) -> Option<usize> {
    let end = last_arena.checked_add(sizes[2])?;
    (card_base != 0
        && card_base.checked_add(sizes.iter().sum())? == end
        && end.is_multiple_of(PAGE))
    .then_some(end)
}

/// One piece of the overflow's memory: a bit for each unit of 16 bytes, set
/// while the unit is free, as in the title's own bitmap, since the title
/// may free a block in parts or several as one.
#[derive(Debug)]
struct Chunk {
    at: usize,
    units: usize,
    free: Vec<u64>,
    /// Where the last search ended: the next one starts here.
    next: usize,
}

impl Chunk {
    fn new(at: usize, bytes: usize) -> Self {
        let units = bytes / UNIT;
        let mut free = vec![u64::MAX; units.div_ceil(64)];
        if let (Some(last), rest @ 1..) = (free.last_mut(), units % 64) {
            *last = (1 << rest) - 1;
        }
        Self {
            at,
            units,
            free,
            next: 0,
        }
    }

    fn is_free(&self, unit: usize) -> bool {
        self.free[unit / 64] >> (unit % 64) & 1 != 0
    }

    /// The first run of `need` free units at or after `from` and before `to`.
    fn run(&self, need: usize, from: usize, to: usize) -> Option<usize> {
        let (mut start, mut unit) = (from, from);
        while unit < to {
            if unit % 64 == 0 && unit == start && self.free[unit / 64] == 0 {
                unit += 64;
                start = unit;
            } else if self.is_free(unit) {
                unit += 1;
                if unit - start == need {
                    return Some(start);
                }
            } else {
                unit += 1;
                start = unit;
            }
        }
        None
    }

    fn give(&mut self, need: usize) -> Option<usize> {
        let first = self
            .run(need, self.next, self.units)
            .or_else(|| self.run(need, 0, self.units.min(self.next + need)))?;
        for unit in first..first + need {
            self.free[unit / 64] &= !(1 << (unit % 64));
        }
        self.next = first + need;
        Some(self.at + first * UNIT)
    }

    fn holds(&self, at: usize) -> bool {
        (self.at..self.at + self.units * UNIT).contains(&at)
    }

    /// Frees `units` from `at`; how many of them were in use.
    fn take_back(&mut self, at: usize, units: usize) -> usize {
        let first = (at - self.at) / UNIT;
        let mut were_used = 0;
        for unit in first..(first + units).min(self.units) {
            were_used += usize::from(!self.is_free(unit));
            self.free[unit / 64] |= 1 << (unit % 64);
        }
        were_used
    }
}

/// Blocks given where the title's heap had no room.
#[derive(Debug, Default)]
pub struct Overflow {
    chunks: Vec<Chunk>,
    pub used: usize,
}

impl Overflow {
    pub const fn new() -> Self {
        Self {
            chunks: Vec::new(),
            used: 0,
        }
    }

    /// A block of `units`, from `more` (a chunk's address and bytes) when
    /// what is held has no run for it.
    pub fn give(
        &mut self,
        units: usize,
        more: impl FnOnce() -> Option<(usize, usize)>,
    ) -> Option<usize> {
        if units == 0 {
            return None;
        }
        let at = match self
            .chunks
            .iter_mut()
            .rev()
            .find_map(|chunk| chunk.give(units))
        {
            Some(at) => at,
            None => {
                let (at, bytes) = more()?;
                let mut chunk = Chunk::new(at, bytes);
                let at = chunk.give(units)?;
                self.chunks.push(chunk);
                at
            }
        };
        self.used += units * UNIT;
        Some(at)
    }

    /// Takes `units` from `at` back; false for an address no chunk holds.
    pub fn take_back(&mut self, at: usize, units: usize) -> bool {
        let Some(chunk) = self.chunks.iter_mut().find(|chunk| chunk.holds(at)) else {
            return false;
        };
        self.used -= chunk.take_back(at, units) * UNIT;
        true
    }

    /// Bytes of every chunk held.
    pub fn held(&self) -> usize {
        self.chunks.iter().map(|chunk| chunk.units * UNIT).sum()
    }

    pub fn chunks(&self) -> usize {
        self.chunks.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHUNK_AT: usize = 0x1000_0000;
    const S: Sites = SITES_1_0_2_1;

    #[test]
    fn the_overflow_gives_blocks_apart_and_takes_them_back_unit_by_unit() {
        let mut overflow = Overflow::default();
        let mut asked = 0;
        let mut more = || {
            asked += 1;
            Some((CHUNK_AT * asked, 4 * UNIT))
        };
        let a = overflow.give(2, &mut more).unwrap();
        let b = overflow.give(2, &mut more).unwrap();
        assert_eq!((a, b), (CHUNK_AT, CHUNK_AT + 2 * UNIT));
        assert_eq!(overflow.give(3, &mut more), Some(2 * CHUNK_AT));
        assert_eq!((overflow.held(), overflow.used), (8 * UNIT, 7 * UNIT));
        assert!(overflow.take_back(a + UNIT, 1));
        assert_eq!(overflow.used, 6 * UNIT);
        assert_eq!(overflow.give(1, &mut more), Some(2 * CHUNK_AT + 3 * UNIT));
        assert_eq!(overflow.give(1, &mut more), Some(a + UNIT));
        assert!(overflow.take_back(a, 4));
        assert_eq!(overflow.give(4, &mut more), Some(a));
        assert!(overflow.take_back(2 * CHUNK_AT, 3));
        assert!(overflow.take_back(2 * CHUNK_AT, 3));
        assert_eq!(overflow.used, 5 * UNIT);
        drop(more);
        assert_eq!(asked, 2, "no chunk asked while one has room");
    }

    #[test]
    fn a_run_is_found_across_words_and_after_the_search_wraps() {
        let mut chunk = Chunk::new(CHUNK_AT, 200 * UNIT);
        assert_eq!(chunk.give(60), Some(CHUNK_AT));
        assert_eq!(chunk.give(10), Some(CHUNK_AT + 60 * UNIT));
        assert_eq!(chunk.give(130), Some(CHUNK_AT + 70 * UNIT));
        assert_eq!(chunk.give(1), None, "full");
        chunk.take_back(CHUNK_AT + 5 * UNIT, 20);
        assert_eq!(chunk.give(21), None, "no run that long");
        assert_eq!(chunk.give(20), Some(CHUNK_AT + 5 * UNIT));
    }

    #[test]
    fn the_overflow_refuses_what_it_cannot_give_or_does_not_hold() {
        let mut overflow = Overflow::default();
        assert_eq!(overflow.give(4, || None), None);
        assert_eq!(overflow.give(0, || Some((CHUNK_AT, 4 * UNIT))), None);
        assert_eq!(overflow.give(8, || Some((CHUNK_AT, 4 * UNIT))), None);
        assert_eq!((overflow.used, overflow.held()), (0, 0));
        let at = overflow.give(4, || Some((CHUNK_AT, 4 * UNIT))).unwrap();
        for stranger in [CHUNK_AT - UNIT, CHUNK_AT + 4 * UNIT, 0] {
            assert!(!overflow.take_back(stranger, 1), "{stranger:#x}");
        }
        assert!(overflow.take_back(at + 2 * UNIT, 100));
        assert_eq!(overflow.used, 2 * UNIT);
    }

    #[test]
    fn a_block_is_in_reach_of_a_32_bit_offset_from_the_card_base() {
        const CARD: usize = 0x5B0_0000;
        assert!(in_reach(CARD, CARD, 16));
        assert!(!in_reach(CARD, CARD - 16, 16));
        assert!(in_reach(CARD, CARD + (1usize << 32) - CHUNK, CHUNK));
        assert!(!in_reach(CARD, CARD + (1usize << 32) - CHUNK + 1, CHUNK));
    }

    #[test]
    fn the_reservation_keeps_the_titles_code_with_the_tail_added() {
        let code = reserve_code(&S.reserve, TAIL as u32);
        assert_eq!(code.len(), S.reserve.bytes.len());
        assert_eq!(
            code[..8],
            [0x4B, 0x8D, 0xB4, 0x08, 0x00, 0x00, 0x00, 0x02],
            "lea rsi, [r8+r9+32 MiB]"
        );
        assert_eq!(code[8..31], S.reserve.bytes[4..27]);
        assert_eq!(
            code[31..41],
            [0x48, 0x83, 0xEC, 0x08, 0x6A, 0x01, 0x48, 0x83, 0xEC, 0x20]
        );
        assert_eq!(
            code[41..47],
            [0x31, 0xC9, 0x44, 0x8D, 0x49, 0x07],
            "rcx 0, r9d 7"
        );
        assert_eq!(
            code[47..],
            [
                0x48, 0x89, 0xF2, 0x41, 0xB8, 0x00, 0x20, 0x04, 0x00, 0x45, 0x31, 0xFF
            ]
        );
    }

    #[test]
    fn the_tail_starts_at_the_last_arenas_end_only_when_the_titles_sizes_agree() {
        const CARD: usize = 0x5B0_0000;
        let sizes = [0x1B0_0000, 0x2F0_0000, 0x640_0000];
        assert_eq!(tail_start(CARD, 0xA50_0000, sizes), Some(0x1090_0000));
        assert_eq!(tail_start(CARD, 0xA51_0000, sizes), None);
        assert_eq!(
            tail_start(CARD, 0xA50_0000, [0x1B0_0000, 0x2F1_0000, 0x640_0000]),
            None
        );
        assert_eq!(tail_start(0, 0, [0; 3]), None);
        assert_eq!(tail_start(CARD + 0x1000, 0xA50_1000, sizes), None);
    }

    #[test]
    fn the_jumps_written_land_where_they_are_meant_to() {
        assert_eq!(
            S.all_used.rva + TO_NO_RUN.len() + TO_NO_RUN[1] as usize,
            S.no_run.rva
        );
        let stub = free_stub(&S.free, 0x1111, 0x2222, 0x3333);
        let branch = stub.iter().position(|&b| b == 0x73).unwrap();
        let inside = branch + 2;
        let outside = inside + stub[branch + 1] as usize;
        assert_eq!(stub[inside..inside + S.free.bytes.len()], *S.free.bytes);
        assert_eq!(stub[outside - 8..outside], 0x3333u64.to_le_bytes());
        assert_eq!(
            stub[outside..outside + 6],
            [0x48, 0x83, 0xEC, 0x28, 0x48, 0xB8]
        );
        assert_eq!(stub[outside + 6..outside + 14], 0x2222u64.to_le_bytes());
        assert_eq!(stub.last(), Some(&0xC3));
        let stub = give_stub(0x4444, 0x5555);
        assert_eq!(stub[10..18], 0x4444u64.to_le_bytes());
        assert_eq!(stub[stub.len() - 8..], 0x5555u64.to_le_bytes());
    }

    #[test]
    fn the_tail_fits_whole_chunks_and_a_32_bit_lea() {
        assert!(TAIL.is_multiple_of(CHUNK) && CHUNK.is_multiple_of(PAGE));
        assert!(u32::try_from(TAIL).is_ok_and(|t| t < i32::MAX as u32));
    }
}
