use larp_formats::bcpack;
use fast_bcpack::{encode, format::Mode};
fn main() {
    let ft = fast_bcpack::Tables::parse(include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../crates/larp-formats/src/bcpack/bcpack-tables.bin"))).unwrap();
    let t = bcpack::Tables::builtin().unwrap();
    let bc: u8 = std::env::args().nth(1).unwrap().parse().unwrap();
    let mode = match bc { 1 => Mode::Bc1, 3 => Mode::Bc3, _ => Mode::Bc7 };
    let blocks = 128 * 128;
    let (src, _) = encode::synthetic(mode, 42, blocks, 4096, &ft);
    let mut dst = vec![0u8; blocks * if bc == 1 { 8 } else { 16 }];
    for _ in 0..3 { bcpack::decode(bc, &src, &mut dst, &t).unwrap(); }
}
