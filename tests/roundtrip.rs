use num_bigint::BigUint;
use voca::{BASE, DecodeError, FULL, VOICE, VOICE_LEN, decode, decode_fuzzy, encode, encode_spaced, nearest};

fn b(n: u64) -> BigUint {
    BigUint::from(n)
}

#[test]
fn zero_is_first_word() {
    assert_eq!(encode(0u64), "Work");
    assert_eq!(decode("Work").unwrap(), b(0));
    // Decoder accepts any casing
    assert_eq!(decode("work").unwrap(), b(0));
}

#[test]
fn first_few_indices() {
    // work=0, kid=1, long=2 — order in wordlist.rs
    assert_eq!(encode(1u64), "Kid");
    assert_eq!(encode(2u64), "Long");
    assert_eq!(decode("Kid").unwrap(), b(1));
    assert_eq!(decode("Long").unwrap(), b(2));
}

#[test]
fn base_boundary() {
    // BASE itself is the first 2-digit number: 1 * 3177 + 0 = "Kid" + "Work"
    assert_eq!(encode(BASE as u64), "KidWork");
    assert_eq!(decode("KidWork").unwrap(), b(BASE as u64));
    assert_eq!(decode("kid work").unwrap(), b(BASE as u64));
}

#[test]
fn roundtrip_random_u64() {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    let h = RandomState::new();
    for _ in 0..1000 {
        let n: u64 = h.build_hasher().finish();
        let enc = encode(n);
        let dec = decode(&enc).unwrap();
        assert_eq!(dec, b(n), "roundtrip failed for {n}");
    }
}

#[test]
fn roundtrip_large_bignum() {
    // 256-bit value
    let big = BigUint::parse_bytes(
        b"deadbeefcafebabe0123456789abcdef0123456789abcdef0123456789abcdef",
        16,
    )
    .unwrap();
    let enc = encode(big.clone());
    assert!(enc.chars().filter(|c| c.is_ascii_uppercase()).count() >= 1);
    let dec = decode(&enc).unwrap();
    assert_eq!(dec, big);
}

#[test]
fn spaced_and_camel_decode_equivalently() {
    let n = 1234567890u64;
    let camel = encode(n);
    let spaced = encode_spaced(n);
    assert_eq!(decode(&camel).unwrap(), b(n));
    assert_eq!(decode(&spaced).unwrap(), b(n));
}

#[test]
fn empty_input_errors() {
    assert_eq!(decode(""), Err(DecodeError::Empty));
    assert_eq!(decode("   "), Err(DecodeError::Empty));
}

#[test]
fn unknown_token_errors_strict() {
    let err = decode("notarealword").unwrap_err();
    match err {
        DecodeError::UnknownToken(t) => assert_eq!(t, "notarealword"),
        _ => panic!("expected UnknownToken"),
    }
}

#[test]
fn nearest_exact_returns_one() {
    let m = nearest("work");
    assert!(m.exact);
    assert_eq!(m.index, 0);
    assert_eq!(m.word, b"work");
    assert_eq!(m.visual_similarity, 1.0);
    assert_eq!(m.phonetic_similarity, 1.0);
}

#[test]
fn nearest_finds_typo() {
    let m = nearest("wrk"); // dropped vowel
    assert!(!m.exact);
    assert_eq!(m.word, b"work");
}

#[test]
fn fuzzy_decode_records_substitutions() {
    // "kidd" should fuzzy-match "kid"
    let (n, subs) = decode_fuzzy("kidd").unwrap();
    assert_eq!(n, b(1));
    assert_eq!(subs.len(), 1);
    assert_eq!(subs[0].matched, b"kid");
}

#[test]
fn fuzzy_decode_passes_exact_with_no_subs() {
    let (n, subs) = decode_fuzzy("KidWork").unwrap();
    assert_eq!(n, b(BASE as u64));
    assert!(subs.is_empty());
}

#[test]
fn leading_zero_collapses_on_reencode() {
    // WorkKid (= 0*3177 + 1 = 1) round-trips to "Kid"
    let n = decode("WorkKid").unwrap();
    assert_eq!(n, b(1));
    assert_eq!(encode(n), "Kid");
}

// ---- VOICE alphabet ----

#[test]
fn voice_has_expected_size() {
    assert_eq!(VOICE.base(), VOICE_LEN);
    assert_eq!(VOICE_LEN, 510);
}

#[test]
fn voice_alphabet_ends_at_crimson() {
    // The voice list is the curated short alphabet ending at "crimson".
    assert_eq!(VOICE.alphabet()[VOICE_LEN - 1], b"crimson");
    // And the word after it (first in the tail) is "odd".
    assert_eq!(FULL.alphabet()[VOICE_LEN], b"odd");
}

#[test]
fn voice_shares_first_510_with_full() {
    for i in 0..VOICE_LEN {
        assert_eq!(VOICE.alphabet()[i], FULL.alphabet()[i]);
        assert_eq!(VOICE.pronunciations()[i], FULL.pronunciations()[i]);
    }
}

#[test]
fn voice_roundtrip_random_values() {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    let h = RandomState::new();
    for _ in 0..200 {
        // Cap at u32 so values stay reasonable for voice use
        let n: u32 = h.build_hasher().finish() as u32;
        let enc = VOICE.encode(n as u64);
        let dec = VOICE.decode(&enc).unwrap();
        assert_eq!(dec, BigUint::from(n));
    }
}

#[test]
fn voice_zero_is_work() {
    assert_eq!(VOICE.encode(0u64), "Work");
    assert_eq!(VOICE.decode("Work").unwrap(), b(0));
}

#[test]
fn voice_rejects_tail_words() {
    // "odd" is the first word outside the voice alphabet.
    let err = VOICE.decode("Odd").unwrap_err();
    assert!(matches!(err, DecodeError::UnknownToken(_)));
    // But FULL accepts it.
    let n = FULL.decode("Odd").unwrap();
    assert_eq!(n, BigUint::from(VOICE_LEN as u64));
}

#[test]
fn voice_encodes_smaller_values_with_more_words() {
    // Same value: FULL uses fewer words than VOICE because of the larger base.
    let n: u64 = 1_000_000;
    let full_words = FULL.encode_spaced(n).split_whitespace().count();
    let voice_words = VOICE.encode_spaced(n).split_whitespace().count();
    assert!(voice_words > full_words,
        "voice ({voice_words}) should need more words than full ({full_words}) for {n}");
}
