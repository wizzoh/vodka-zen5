use larp_formats::{bcpack, texture::*};
use fast_bcpack::{encode, format::Mode};
use std::time::Instant;

fn best<F: FnMut()>(mut f: F) -> f64 {
    let mut b = f64::MAX;
    for _ in 0..15 { let t = Instant::now(); f(); b = b.min(t.elapsed().as_secs_f64()); }
    b
}

fn main() {
    let ft = fast_bcpack::Tables::parse(include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../crates/larp-formats/src/bcpack/bcpack-tables.bin"))).unwrap();
    let t = bcpack::Tables::builtin().unwrap();
    for (mode, bc, bytes) in [(Mode::Bc1, 1u8, 8usize), (Mode::Bc3, 3, 16), (Mode::Bc5, 5, 16), (Mode::Bc7, 7, 16)] {
        let blocks = 256 * 256; // a 1024x1024 texture
        let (src, _) = encode::synthetic(mode, 42, blocks, 4096, &ft);
        let mut dst = vec![0u8; blocks * bytes];
        let s = best(|| bcpack::decode(bc, &src, &mut dst, &t).unwrap());
        println!("bcpack BC{bc}: {:7.1} MB/s out", dst.len() as f64 / s / 1e6);
    }
    for (eb, sw) in [(4u32, Swizzle::SW_64KB_S), (4, Swizzle::SW_64KB_R_X), (16, Swizzle::SW_64KB_S), (8, Swizzle::SW_4KB_S), (4, Swizzle::SW_64KB_D_X), (16, Swizzle::SW_64KB_R_X)] {
        let desc = Desc { dimension: Dimension::Tex2d, width: 2048, height: 2048, depth: 1, mips: 1,
            element_bytes: eb, block: 1, samples: 1, swizzle: sw };
        let Ok(l) = Layout::new(&desc) else { println!("skip {sw:?}"); continue };
        let tiled: Vec<u8> = (0..l.bytes_from(0) as usize).map(|i| i as u8).collect();
        let pitch = 2048 * eb as usize;
        let mut lin = vec![0u8; pitch * 2048];
        if l.detile(&tiled, 0, 0, &mut lin, pitch, pitch * 2048).is_err() { println!("unsupported {eb} {sw:?}"); continue; }
        let s = best(|| l.detile(&tiled, 0, 0, &mut lin, pitch, pitch * 2048).unwrap());
        println!("detile {eb}B {:?}: {:7.1} MB/s", sw, lin.len() as f64 / s / 1e6);
    }
}
