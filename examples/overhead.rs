//! Measure a fixed-size memory copy and a copy plus ring AEAD. No network I/O.
use ring::{
    aead::{Aad, CHACHA20_POLY1305, LessSafeKey, Nonce, UnboundKey},
    rand::{SecureRandom, SystemRandom},
};
use std::{hint::black_box, time::Instant};

fn main() {
    let mut bytes = [0; 32];
    SystemRandom::new().fill(&mut bytes).expect("system RNG");
    let key = LessSafeKey::new(UnboundKey::new(&CHACHA20_POLY1305, &bytes).unwrap());
    let src = vec![0x25; 128 * 1024];
    let mut dst = src.clone();
    for encrypt in [false, true] {
        let start = Instant::now();
        for i in 0..512u64 {
            dst.copy_from_slice(black_box(&src));
            if encrypt {
                let mut nonce = [0; 12];
                nonce[4..].copy_from_slice(&i.to_be_bytes());
                let tag = key
                    .seal_in_place_separate_tag(
                        Nonce::assume_unique_for_key(nonce),
                        Aad::empty(),
                        &mut dst,
                    )
                    .unwrap();
                let _ = black_box(tag);
            }
            black_box(&dst);
        }
        println!("64 MiB encrypt={encrypt} {:?}", start.elapsed());
    }
}
