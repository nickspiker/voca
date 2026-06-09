use num_bigint::BigUint;
use std::time::Instant;
use voca::{decode, encode};

fn rand_bytes(n: usize, seed: u64) -> Vec<u8> {
    let mut s = seed;
    (0..n).map(|_| { s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (s >> 32) as u8 }).collect()
}

fn bench(bits: usize) {
    let bytes = bits / 8;
    let n = BigUint::from_bytes_be(&rand_bytes(bytes, bytes as u64));

    let t = Instant::now();
    let enc = encode(n.clone());
    let enc_dur = t.elapsed();

    let words = if enc.is_empty() { 0 } else { enc.chars().filter(|c| c.is_uppercase()).count() };

    let t = Instant::now();
    let dec = decode(&enc).unwrap();
    let dec_dur = t.elapsed();

    assert_eq!(dec, n);
    println!("  {bytes:>10} B  ({bits:>9} bits) -> {words:>8} words   encode {enc_dur:>10.3?}  decode {dec_dur:>10.3?}");
}

fn main() {
    println!("Size        (bits)      -> words       encode time      decode time");
    println!("{}", "-".repeat(100));
    for &bits in &[64, 256, 1024, 8 * 1024, 64 * 1024, 256 * 1024, 1024 * 1024, 4 * 1024 * 1024] {
        bench(bits);
    }
}
