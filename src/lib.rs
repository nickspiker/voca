// The wordlist + pronunciation arrays are intentionally const (not static): they are referenced via FULL/VOICE codecs as &'static slices, and clippy's large_const_arrays warning doesn't apply to that usage pattern. Suppress at the crate root.
#![allow(clippy::large_const_arrays)]
// The Levenshtein init loops index a fresh Vec by an integer range; iter_mut().enumerate() is more idiomatic but less readable here.
#![allow(clippy::needless_range_loop)]
// `no_std` + `alloc` without the `std` feature (ferros's Photon client shows pairing words on a bare-metal phone, 2026-10-26); `std` only adds the `Error` impl.
#![cfg_attr(not(feature = "std"), no_std)]

//! voca — base-N numeral systems using curated, pronunciation-distinct English word lists. Two alphabets ship: the full 3177-word [`FULL`] for dense storage/copy-paste, and the 510-word [`VOICE`] for one-shot voice transmission where listener-side recall accuracy matters more than per-payload airtime.
//!
//! Free functions ([`encode`], [`decode`], etc.) default to [`FULL`]. Use [`VOICE`]`.encode(...)` etc. explicitly for the smaller alphabet.

extern crate alloc;

mod pronunciations;
mod wordlist;

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

pub use pronunciations::PRONUNCIATIONS;
pub use wordlist::WORDLIST;

use num_bigint::BigUint;
use num_traits::Zero;

/// Length of the [`VOICE`] alphabet — the first 510 entries of [`WORDLIST`], ending at `crimson`. Cut at the natural quality boundary in the wordsort/wordscreen curation: everything beyond this index is longer, rarer, and harder to spell from sound alone.
pub const VOICE_LEN: usize = 510;

/// Convenience alias for the full alphabet's size (3177).
pub const BASE: usize = FULL.base();

// ============================================================================
// Codec
// ============================================================================

/// A base-N numeral codec bound to a specific alphabet + pronunciation table.
///
/// `voca` ships two codecs as `pub const`s: [`FULL`] (3177 words, dense) and [`VOICE`] (510 words, memorable). You can construct your own [`Codec`] over any `&'static [&'static [u8]]` slice if you want a different alphabet, but the bundled ones are the curated, frozen choices.
pub struct Codec {
    /// The digit alphabet. Index `i` is the digit value `i` in base `alphabet.len()`. ASCII lowercase bytes only.
    pub alphabet: &'static [&'static [u8]],
    /// Per-word CMU ARPAbet pronunciations, one entry per `alphabet` entry. Used by [`Codec::nearest`] for phonetic-similarity scoring.
    pub pronunciations: &'static [&'static [u8]],
}

impl Codec {
    /// Number of words in this codec's alphabet (the encoding base).
    pub const fn base(&self) -> usize {
        self.alphabet.len()
    }

    /// Encode a number as a PascalCase voca string. Every word starts with a capital letter; the whole code is one double-click-selectable token.
    pub fn encode(&self, n: impl Into<BigUint>) -> String {
        let digits = self.encode_to_indices(n.into());
        let mut buf = Vec::with_capacity(digits.len() * 6);
        for &idx in &digits {
            let w = self.alphabet[idx];
            buf.push(w[0].to_ascii_uppercase());
            buf.extend_from_slice(&w[1..]);
        }
        // SAFETY: alphabet bytes are ASCII a-z, ascii_uppercase keeps them ASCII.
        unsafe { String::from_utf8_unchecked(buf) }
    }

    /// Encode a number as a space-separated lowercase voca string. Use for read-aloud channels.
    pub fn encode_spaced(&self, n: impl Into<BigUint>) -> String {
        let digits = self.encode_to_indices(n.into());
        let mut buf = Vec::with_capacity(digits.len() * 7);
        for (i, &idx) in digits.iter().enumerate() {
            if i > 0 {
                buf.push(b' ');
            }
            buf.extend_from_slice(self.alphabet[idx]);
        }
        // SAFETY: alphabet bytes are ASCII plus space separators.
        unsafe { String::from_utf8_unchecked(buf) }
    }

    /// Decode strictly. Any unknown token is an error.
    pub fn decode(&self, s: &str) -> Result<BigUint, DecodeError> {
        let tokens = tokenize(s);
        if tokens.is_empty() {
            return Err(DecodeError::Empty);
        }
        let base = BigUint::from(self.base() as u32);
        let mut acc = BigUint::zero();
        for tok in &tokens {
            match self.find_exact(tok) {
                Some(i) => {
                    acc *= &base;
                    acc += BigUint::from(i as u32);
                }
                None => {
                    // SAFETY: tokens are ASCII per tokenize().
                    let s = unsafe { String::from_utf8_unchecked(tok.clone()) };
                    return Err(DecodeError::UnknownToken(s));
                }
            }
        }
        Ok(acc)
    }

    /// Decode with fuzzy fallback. Unknown tokens are replaced by the nearest neighbor; the substitution list is returned alongside the value.
    pub fn decode_fuzzy(&self, s: &str) -> Result<(BigUint, Vec<Substitution>), DecodeError> {
        let tokens = tokenize(s);
        if tokens.is_empty() {
            return Err(DecodeError::Empty);
        }
        let base = BigUint::from(self.base() as u32);
        let mut acc = BigUint::zero();
        let mut subs = Vec::new();
        for tok in &tokens {
            let idx = match self.find_exact(tok) {
                Some(i) => i,
                None => {
                    let m = self.nearest_bytes(tok);
                    // SAFETY: ASCII per tokenize().
                    let input_str = unsafe { String::from_utf8_unchecked(tok.clone()) };
                    subs.push(Substitution {
                        input: input_str,
                        matched: m.word,
                        visual_similarity: m.visual_similarity,
                        phonetic_similarity: m.phonetic_similarity,
                    });
                    m.index
                }
            };
            acc *= &base;
            acc += BigUint::from(idx as u32);
        }
        Ok((acc, subs))
    }

    /// Find the alphabet entry most similar to `token` (case-insensitive). Returns both visual and phonetic similarity scores on the [`Match`].
    pub fn nearest(&self, token: &str) -> Match {
        let lower: Vec<u8> = token.bytes().map(|b| b.to_ascii_lowercase()).collect();
        self.nearest_bytes(&lower)
    }

    // -------- internals --------

    fn encode_to_indices(&self, mut n: BigUint) -> Vec<usize> {
        let base = BigUint::from(self.base() as u32);
        if n.is_zero() {
            return vec![0];
        }
        let mut digits = Vec::new();
        while !n.is_zero() {
            let (q, r) = num_integer::Integer::div_rem(&n, &base);
            digits.push(usize::try_from(r).expect("0..base fits in usize"));
            n = q;
        }
        digits.reverse();
        digits
    }

    fn find_exact(&self, token: &[u8]) -> Option<usize> {
        self.alphabet
            .iter()
            .position(|w| w.eq_ignore_ascii_case(token))
    }

    fn nearest_bytes(&self, token: &[u8]) -> Match {
        if let Some(i) = self.find_exact(token) {
            return Match {
                index: i,
                word: self.alphabet[i],
                pronunciation: self.pronunciations[i],
                visual_similarity: 1.0,
                phonetic_similarity: 1.0,
                exact: true,
            };
        }
        let mut best_idx = 0usize;
        let mut best_vis = 0.0f64;
        let mut best_phon = 0.0f64;
        let mut best_combined = -1.0f64;
        for (i, &w) in self.alphabet.iter().enumerate() {
            let vis = visual_similarity_bytes(token, w);
            let phon = vis;
            let combined = vis.max(phon);
            if combined > best_combined {
                best_combined = combined;
                best_idx = i;
                best_vis = vis;
                best_phon = phon;
            }
        }
        Match {
            index: best_idx,
            word: self.alphabet[best_idx],
            pronunciation: self.pronunciations[best_idx],
            visual_similarity: best_vis,
            phonetic_similarity: best_phon,
            exact: false,
        }
    }
}

// ============================================================================
// The two bundled codecs
// ============================================================================

/// Full 3177-word alphabet. Dense (~11.6 bits/word), best for storage, copy-paste, and any channel where the reader has the written form in hand.
pub const FULL: Codec = Codec {
    alphabet: &WORDLIST,
    pronunciations: &PRONUNCIATIONS,
};

/// Voice-curated 510-word alphabet (first 510 entries of [`WORDLIST`], ending at `crimson`). Every word is short, common, and unambiguously spellable from sound. Less dense (~9 bits/word) but lower transcription error rate when spoken aloud.
pub const VOICE: Codec = Codec {
    alphabet: WORDLIST.split_at(VOICE_LEN).0,
    pronunciations: PRONUNCIATIONS.split_at(VOICE_LEN).0,
};

// ============================================================================
// Free-function defaults — delegate to FULL
// ============================================================================

/// Encode using the [`FULL`] alphabet. Shorthand for `FULL.encode(n)`.
pub fn encode(n: impl Into<BigUint>) -> String {
    FULL.encode(n)
}

/// Encode (spaced) using the [`FULL`] alphabet. Shorthand for `FULL.encode_spaced(n)`.
pub fn encode_spaced(n: impl Into<BigUint>) -> String {
    FULL.encode_spaced(n)
}

/// Decode using the [`FULL`] alphabet. Shorthand for `FULL.decode(s)`.
pub fn decode(s: &str) -> Result<BigUint, DecodeError> {
    FULL.decode(s)
}

/// Decode (fuzzy) using the [`FULL`] alphabet. Shorthand for `FULL.decode_fuzzy(s)`.
pub fn decode_fuzzy(s: &str) -> Result<(BigUint, Vec<Substitution>), DecodeError> {
    FULL.decode_fuzzy(s)
}

/// Find nearest neighbor in the [`FULL`] alphabet. Shorthand for `FULL.nearest(t)`.
pub fn nearest(token: &str) -> Match {
    FULL.nearest(token)
}

// ============================================================================
// Public types
// ============================================================================

#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecodeError {
    Empty,
    UnknownToken(String),
}

impl core::fmt::Display for DecodeError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            DecodeError::Empty => write!(f, "no tokens in input"),
            DecodeError::UnknownToken(t) => write!(f, "unknown token: {t:?}"),
        }
    }
}

#[cfg(feature = "std")]
impl std::error::Error for DecodeError {}

#[derive(Debug, Clone, PartialEq)]
pub struct Match {
    pub index: usize,
    pub word: &'static [u8],
    pub pronunciation: &'static [u8],
    pub visual_similarity: f64,
    pub phonetic_similarity: f64,
    pub exact: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Substitution {
    pub input: String,
    pub matched: &'static [u8],
    pub visual_similarity: f64,
    pub phonetic_similarity: f64,
}

// ============================================================================
// Tokenizer + similarity scoring (alphabet-independent)
// ============================================================================

fn tokenize(s: &str) -> Vec<Vec<u8>> {
    let bytes = s.as_bytes();
    let start = bytes.iter().position(|b| !b.is_ascii_whitespace());
    let end = bytes.iter().rposition(|b| !b.is_ascii_whitespace());
    let bytes = match (start, end) {
        (Some(s), Some(e)) => &bytes[s..=e],
        _ => return Vec::new(),
    };

    if bytes.iter().any(|b| b.is_ascii_whitespace()) {
        return bytes
            .split(|b| b.is_ascii_whitespace())
            .filter(|t| !t.is_empty())
            .map(|t| t.iter().map(|b| b.to_ascii_lowercase()).collect())
            .collect();
    }

    let mut tokens = Vec::new();
    let mut current: Vec<u8> = Vec::new();
    for &b in bytes {
        if b.is_ascii_uppercase() && !current.is_empty() {
            tokens.push(core::mem::take(&mut current));
        }
        current.push(b.to_ascii_lowercase());
    }
    if !current.is_empty() {
        tokens.push(current);
    }
    tokens
}

/// Visual similarity in `[0.0, 1.0]` using confusion-weighted edit distance.
pub fn visual_similarity(a: &str, b: &str) -> f64 {
    visual_similarity_bytes(a.as_bytes(), b.as_bytes())
}

fn visual_similarity_bytes(a: &[u8], b: &[u8]) -> f64 {
    let dist = levenshtein_bytes(a, b, visual_sub_cost);
    let max = max_distance(a.len(), b.len(), 1.0);
    (max - dist + 1.0) / (max + 1.0)
}

/// Phonetic similarity in `[0.0, 1.0]` between two CMU-format phoneme strings.
pub fn phonetic_similarity(a: &str, b: &str) -> f64 {
    let ap: Vec<&[u8]> = a
        .as_bytes()
        .split(|b| *b == b' ')
        .filter(|t| !t.is_empty())
        .collect();
    let bp: Vec<&[u8]> = b
        .as_bytes()
        .split(|b| *b == b' ')
        .filter(|t| !t.is_empty())
        .collect();
    let dist = levenshtein_slice(&ap, &bp, phonetic_sub_cost);
    let max = max_distance(ap.len(), bp.len(), 1.0);
    (max - dist + 1.0) / (max + 1.0)
}

fn visual_sub_cost(c1: u8, c2: u8) -> f64 {
    if c1 == c2 {
        return 0.0;
    }
    const SIMILAR: &[(u8, u8)] = &[
        (b'l', b'i'),
        (b'n', b'h'),
        (b'q', b'g'),
        (b'v', b'u'),
        (b'i', b'j'),
    ];
    for &(a, b) in SIMILAR {
        if (c1 == a && c2 == b) || (c1 == b && c2 == a) {
            return 0.5;
        }
    }
    1.0
}

fn phonetic_sub_cost(p1: &[u8], p2: &[u8]) -> f64 {
    if p1 == p2 {
        return 0.0;
    }
    if p1.len() > 1
        && p2.len() > 1
        && p1[..p1.len() - 1] == p2[..p2.len() - 1]
        && p1.last().is_some_and(|b| b.is_ascii_digit())
        && p2.last().is_some_and(|b| b.is_ascii_digit())
    {
        return 0.125;
    }
    const LAYER1: &[&[&[u8]]] = &[
        &[b"M", b"N", b"NG"],
        &[b"P", b"B"],
        &[b"T", b"D"],
        &[b"K", b"G"],
        &[b"F", b"V"],
        &[b"TH", b"DH"],
        &[b"S", b"Z"],
        &[b"SH", b"ZH"],
        &[b"IH", b"IY"],
        &[b"UH", b"UW"],
        &[b"EH", b"EY"],
        &[b"AO", b"OW"],
        &[b"AE", b"AA"],
    ];
    const LAYER2: &[&[&[u8]]] = &[
        &[b"P", b"F", b"V"],
        &[b"T", b"TH", b"DH"],
        &[b"K", b"HH"],
        &[b"S", b"SH", b"TH"],
        &[b"Z", b"ZH", b"DH"],
        &[b"M", b"B"],
        &[b"N", b"D"],
        &[b"NG", b"G"],
        &[b"L", b"R"],
        &[b"IH", b"EH", b"IY"],
        &[b"UH", b"OW", b"UW"],
        &[b"AE", b"AA", b"AH"],
    ];
    let p1b: &[u8] = if p1.last().is_some_and(|b| b.is_ascii_digit()) {
        &p1[..p1.len() - 1]
    } else {
        p1
    };
    let p2b: &[u8] = if p2.last().is_some_and(|b| b.is_ascii_digit()) {
        &p2[..p2.len() - 1]
    } else {
        p2
    };
    for g in LAYER1 {
        if g.contains(&p1b) && g.contains(&p2b) {
            return 0.25;
        }
    }
    for g in LAYER2 {
        if g.contains(&p1b) && g.contains(&p2b) {
            return 0.5;
        }
    }
    1.0
}

fn levenshtein_bytes<F: Fn(u8, u8) -> f64>(a: &[u8], b: &[u8], cost: F) -> f64 {
    let (la, lb) = (a.len(), b.len());
    let mut row = vec![0.0f64; lb + 1];
    for j in 0..=lb {
        row[j] = j as f64;
    }
    for i in 1..=la {
        let mut prev = row[0];
        row[0] = i as f64;
        for j in 1..=lb {
            let temp = row[j];
            let sub = prev + cost(a[i - 1], b[j - 1]);
            let del = row[j] + 1.0;
            let ins = row[j - 1] + 1.0;
            row[j] = sub.min(del).min(ins);
            prev = temp;
        }
    }
    row[lb]
}

fn levenshtein_slice<F: Fn(&[u8], &[u8]) -> f64>(
    a: &[&[u8]],
    b: &[&[u8]],
    cost: F,
) -> f64 {
    let (la, lb) = (a.len(), b.len());
    let mut row = vec![0.0f64; lb + 1];
    for j in 0..=lb {
        row[j] = j as f64;
    }
    for i in 1..=la {
        let mut prev = row[0];
        row[0] = i as f64;
        for j in 1..=lb {
            let temp = row[j];
            let sub = prev + cost(a[i - 1], b[j - 1]);
            let del = row[j] + 1.0;
            let ins = row[j - 1] + 1.0;
            row[j] = sub.min(del).min(ins);
            prev = temp;
        }
    }
    row[lb]
}

fn max_distance(l1: usize, l2: usize, max_sub: f64) -> f64 {
    let (mx, mn) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
    (mx - mn) as f64 + mn as f64 * max_sub
}
