//! Robustness suite (D-04): no input panics [`super::parse`].
//!
//! Tests run in the default (debug) profile, where integer overflow
//! panics, so they also catch unwidened arithmetic. A panic found here is
//! fixed in the parser file it comes from, never by catching it. Random
//! inputs come from a seeded xorshift64 so every run is the same run.

use super::{parse, test_vectors, EdidError, HEADER};

/// Marsaglia's xorshift64; never seeded with 0.
struct XorShift64(u64);

impl XorShift64 {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn byte(&mut self) -> u8 {
        self.next().to_le_bytes()[0]
    }

    fn fill(&mut self, buf: &mut [u8]) {
        for b in buf {
            *b = self.byte();
        }
    }
}

/// Parse and, for an `Ok`, exercise everything a caller reads: the top
/// mode and every mode's refresh, which must be finite.
fn check(bytes: &[u8], what: &str) {
    if let Ok(info) = parse(bytes) {
        let _ = info.top_mode();
        for m in info.modes.iter().chain(info.preferred.iter()) {
            assert!(m.refresh_hz().is_finite(), "{what}: {m:?}");
        }
    }
}

/// A valid header followed by `len - 8` bytes from `rng`, with each
/// extension block's tag forced to a parsed kind most of the time.
fn random_edid(rng: &mut XorShift64, len: usize) -> Vec<u8> {
    let mut b = vec![0u8; len];
    rng.fill(&mut b);
    let n = len.min(8);
    b[..n].copy_from_slice(&HEADER[..n]);
    for start in (128..len).step_by(128) {
        b[start] = match rng.below(5) {
            0 => 0x02,
            1 => 0x70,
            2 => 0xF0,
            3 => 0x10,
            _ => b[start],
        };
    }
    b
}

#[test]
fn every_prefix_of_every_vector() {
    for (name, v) in test_vectors::all() {
        for len in 0..=v.len() {
            let r = parse(&v[..len]);
            if len < 128 {
                assert_eq!(r, Err(EdidError::TooShort), "{name} len {len}");
            }
            check(&v[..len], name);
        }
    }
}

#[test]
fn seeded_xorshift_random_buffers() {
    for seed in [0x9E37_79B9_7F4A_7C15_u64, 0xD1B5_4A32_D192_ED03] {
        let mut rng = XorShift64(seed);
        for i in 0..2048 {
            let len = rng.below(1025);
            let bytes = if i % 2 == 0 {
                random_edid(&mut rng, len)
            } else {
                let mut b = vec![0u8; len];
                rng.fill(&mut b);
                b
            };
            check(&bytes, &format!("seed {seed:#x} buffer {i}"));
        }
    }
}

/// Every vector with a few bytes changed, so the random bytes land inside
/// structures the parsers actually walk.
#[test]
fn seeded_mutations_of_every_vector() {
    let mut rng = XorShift64(0x2545_F491_4F6C_DD1D);
    for (name, v) in test_vectors::all() {
        if v.is_empty() {
            continue;
        }
        for i in 0..400 {
            let mut b = v.clone();
            for _ in 0..1 + rng.below(8) {
                let at = rng.below(b.len());
                b[at] = rng.byte();
            }
            check(&b, &format!("{name} mutation {i}"));
        }
    }
}

#[test]
fn all_ff_buffers() {
    for len in [128, 256, 384] {
        let mut b = vec![0xFFu8; len];
        assert_eq!(parse(&b), Err(EdidError::BadHeader));
        b[..8].copy_from_slice(&HEADER);
        check(&b, &format!("0xFF x {len} with a header"));
    }
}

#[test]
fn extension_count_255_with_one_block_present() {
    for (name, v) in test_vectors::all() {
        if v.len() < 256 || v[..8] != HEADER {
            continue;
        }
        let mut b = v[..256].to_vec();
        b[126] = 255;
        let info = parse(&b).expect(name);
        assert_eq!(info.declared_extension_count, 255);
        assert_eq!(info.blocks.len(), 1);
        check(&b, name);
    }
}

#[test]
fn displayid_section_length_250() {
    let mut b = test_vectors::hex(test_vectors::G34W_BASE);
    let mut ext = test_vectors::hex(test_vectors::DISPLAYID_V1_BLOCK);
    ext[2] = 250;
    b.extend(&ext);
    check(&b, "DisplayID length 250");
    // Same with every byte after the header non-zero, so no end marker
    // stops the walk early.
    ext[5..127].fill(0x03);
    b.truncate(128);
    b.extend(&ext);
    check(&b, "DisplayID length 250, no end marker");
}

#[test]
fn cta_offsets_0_3_128_255() {
    for d in [0u8, 3, 128, 255] {
        let mut b = test_vectors::SAMSUNG.to_vec();
        b[128 + 2] = d;
        check(&b, &format!("CTA d {d}"));
        let mut filled = b.clone();
        filled[132..255].fill(0xFF);
        check(&filled, &format!("CTA d {d}, 0xFF body"));
    }
}
