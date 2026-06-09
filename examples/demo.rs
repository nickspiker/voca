use num_bigint::BigUint;
use voca::{FULL, VOICE};

fn main() {
    println!("Same values rendered through FULL (3177) vs VOICE (510):\n");
    println!("{:>20}  {:<55}  VOICE", "value", "FULL");
    println!("{}", "-".repeat(140));
    for &n in &[
        0u64,
        1,
        2,
        255,
        1_000_000,
        1_234_567_890,
        u32::MAX as u64,
        u64::MAX,
    ] {
        let f = FULL.encode(n);
        let v = VOICE.encode(n);
        println!("{n:>20}  {f:<55}  {v}");
    }

    println!("\n256-bit hash, both alphabets:\n");
    let big = BigUint::parse_bytes(
        b"6D9F6E73BFA483115863427CC7505DC48FA7016A60A6F40205CA950D9BF05888",
        16,
    )
    .unwrap();

    let f = FULL.encode_spaced(big.clone());
    let v = VOICE.encode_spaced(big.clone());
    println!("FULL  ({:>2} words): {}", f.split_whitespace().count(), f);
    println!();
    println!("VOICE ({:>2} words): {}", v.split_whitespace().count(), v);

    println!("\nVoice rejects words outside its alphabet:");
    println!("  VOICE.decode(\"Odd\") -> {:?}", VOICE.decode("Odd"));
    println!("  FULL.decode(\"Odd\")  -> {:?}", FULL.decode("Odd"));
}
