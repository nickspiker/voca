![voca](voca.webp)

# voca

A base-N numeral system using curated, pronunciation-distinct English word lists. Number in → words out, words in → number out. Two alphabets ship: a dense one for storage and a memorable one for voice.

```rust
use voca::{encode, decode, FULL, VOICE};

let n = 1_234_567_890u64;

// Default (FULL alphabet, 3177 words): dense, for storage/JSON/logs
assert_eq!(encode(n), "BiasZippyMoment");
assert_eq!(decode("BiasZippyMoment").unwrap(), n.into());

// VOICE alphabet (510 words): memorable, for read-aloud channels
assert_eq!(VOICE.encode(n), "SecurityPadTerritorialAttendance");
assert_eq!(VOICE.encode_spaced(n), "security pad territorial attendance");
assert_eq!(VOICE.decode("SecurityPadTerritorialAttendance").unwrap(), n.into());
```

## Why two alphabets

Voca's design problem isn't "pick the best 3177 words", it's "different channels want different trade-offs." So voca ships two pre-curated codecs:

| | [`FULL`] | [`VOICE`] |
|---|---|---|
| Words | 3,177 | 510 |
| Bits per word | ~11.6 | ~9.0 |
| Average syllables/word | 2.53 | 2.25 |
| Word vocabulary | Common + uncommon (incl. `paramecium`, `vestibule`) | Only high-frequency words every English speaker knows |
| Best for | Storage, copy-paste, JSON, logs, anything visual | Voice transmission, one-shot dictation, codes typed back from sound |
| Trade-off | Denser → fewer words per payload | Lower transcription error → safer over voice |

For a 256-bit value: `FULL` produces ~22 words, `VOICE` produces ~29 words. `FULL` is faster to say if you nail every word; `VOICE` is harder to get wrong because every word is a household name.

Free functions ([`encode`], [`decode`], etc.) default to [`FULL`]. Use `VOICE.encode(...)` / `VOICE.decode(...)` explicitly when the voice tradeoff is right.

## Why words over hex at all

Hex is artificially constrained to a 16-symbol alphabet and wastes most of the information bandwidth a syllable can carry:

| Encoding             | Bits/syllable | 256-bit value           |
|----------------------|---------------|-------------------------|
| Spoken hex           | ~3.5          | 64 chars / ~72 syllables |
| NATO phonetic        | ~1.5          | 64 words / ~165 syllables |
| **voca FULL**        | **~4.6**      | **~22 words / ~58 syllables** |
| **voca VOICE**       | **~4.0**      | **~29 words / ~65 syllables** |
| Natural English (ceiling) | ~7–10  | n/a                     |

A spoken syllable's information density depends on how big the receiver's alphabet is. Saying "ef" (1 syllable) picks 1 of 16 symbols (4 bits); saying "work" (1 syllable) picks 1 of 3,177 (~11.6 bits). Same airtime, ~3× more information, because the listener's alphabet is bigger. Hex throws away most of what spoken language can actually carry.

## API

```rust
pub struct Codec { /* private: alphabet + pronunciations, checked at construction */ }

impl Codec {
    pub const fn try_new(alphabet: &'static [&'static [u8]], pronunciations: &'static [&'static [u8]]) -> Result<Codec, CodecError>;
    pub const fn new(alphabet: &'static [&'static [u8]], pronunciations: &'static [&'static [u8]]) -> Codec; // panics (a compile error in a const) where try_new errs
    pub const fn alphabet(&self) -> &'static [&'static [u8]];
    pub const fn pronunciations(&self) -> &'static [&'static [u8]];
    pub const fn base(&self) -> usize;

    pub fn encode(&self, n: impl Into<BigUint>) -> String;        // PascalCase
    pub fn encode_spaced(&self, n: impl Into<BigUint>) -> String; // lowercase + spaces

    pub fn decode(&self, s: &str) -> Result<BigUint, DecodeError>;          // strict
    pub fn decode_fuzzy(&self, s: &str)
        -> Result<(BigUint, Vec<Substitution>), DecodeError>;               // tolerant

    pub fn nearest(&self, token: &str) -> Match;
}

pub const FULL:  Codec;  // 3177 words
pub const VOICE: Codec;  //  510 words

pub const BASE: usize;       // FULL.base(), 3177
pub const VOICE_LEN: usize;  // 510
pub const WORDLIST: [&[u8]; 3177];        // the words FULL is built over, in digit order
pub const PRONUNCIATIONS: [&[u8]; 3177];  // their CMU pronunciations, same order

#[non_exhaustive]
pub enum CodecError {  // why try_new refused an alphabet
    TooFewWords,
    EmptyWord { index: usize },
    NotLowercaseAscii { index: usize },
    PronunciationsShort { words: usize, pronunciations: usize },
}

#[non_exhaustive]
pub enum DecodeError {
    Empty,
    UnknownToken(String),
}

// Free-function shortcuts: all delegate to FULL
pub fn encode(n: impl Into<BigUint>) -> String;
pub fn encode_spaced(n: impl Into<BigUint>) -> String;
pub fn decode(s: &str) -> Result<BigUint, DecodeError>;
pub fn decode_fuzzy(s: &str) -> Result<(BigUint, Vec<Substitution>), DecodeError>;
pub fn nearest(token: &str) -> Match;

// Scoring functions (alphabet-independent)
pub fn visual_similarity(a: &str, b: &str) -> f64;            // [0.0, 1.0]
pub fn phonetic_similarity(cmu_a: &str, cmu_b: &str) -> f64;  // [0.0, 1.0]
```

`encode` and `decode` accept and return arbitrary-precision integers via [`num_bigint::BigUint`]. No `encode_u64`-style specialization; `encode(42u64)` just works because `u64: Into<BigUint>`.

### `no_std`

The crate is `no_std` + `alloc` without its `std` feature, which is on by default and adds only the `std::error::Error` impls for `DecodeError` and `CodecError`:

```toml
voca = { version = "0.0.1", default-features = false }
```

### Strict vs. fuzzy decode

`decode` is strict: any token not in the alphabet returns `DecodeError::UnknownToken`. Use this whenever the value matters (cryptographic identifiers, signed payloads).

`decode_fuzzy` substitutes the nearest neighbor for every unknown token and returns the list of substitutions it made. Use it only for interactive surfaces where the caller can show the user *"interpreted as…"* and bail if the user disagrees.

```rust
let (n, subs) = voca::decode_fuzzy("Kidd")?;   // typo of "Kid"
assert_eq!(n, 1u32.into());
assert_eq!(subs[0].matched, b"kid");
```

### `nearest` exposes both scores

```rust
pub struct Match {
    pub index: usize,
    pub word: &'static [u8],
    pub pronunciation: &'static [u8],       // CMU phoneme string
    pub visual_similarity: f64,             // [0.0, 1.0]
    pub phonetic_similarity: f64,           // [0.0, 1.0]
    pub exact: bool,
}
```

Apply your own thresholds per channel. Curation rejected pairs at visual ≥ 0.79 or phonetic ≥ 0.82.

## Output format

`encode` emits **PascalCase concatenation** (`"BiasZippyMoment"`). Every word starts with a capital letter, so every uppercase signals a word boundary: uniform from position zero, no special case for the first word. Use this anywhere the value sits next to other text (logs, JSON, error messages, chat) because a double-click selects the whole code as one token, and the all-capitalized form is visually distinct from variable-name identifiers.

`encode_spaced` returns the space-separated lowercase form (`"bias zippy moment"`) for surfaces where the value will be read aloud and a listener needs to segment on whitespace. Both forms decode identically; the decoder is case-insensitive.

## Encoding rules

Standard big-endian base-N (N = `codec.base()`):

- `Work` is the digit at index 0; `Kid` is 1; `Long` is 2.
- For `FULL`: `KidWork` = 1 × 3177 + 0 = **3177**.
- For `VOICE`: `KidWork` = 1 × 510 + 0 = **510**. *(Same words, different value: alphabets aren't interchangeable.)*
- `encode(0)` returns `"Work"`; leading-zero words collapse on round-trip exactly like leading zeros in decimal (`WorkKid` decodes to 1, re-encodes to `"Kid"`).

If you need fixed-width output (e.g. *"always 22 words for a 256-bit key"*), pre-pad your integer or pad the output yourself: `voca` is the codec, not the framing.

**A value encoded with `FULL` cannot be decoded with `VOICE` (or vice versa).** They're different alphabets and the bases differ. Pick one per use case and stick with it; mix at your peril.

## Checksums and integrity

**Voca does not check or insert any integrity bits.** It is a pure base converter; checksums and ECC are application policy. Different callers want different integrity budgets:

```rust
// Caller's checksum scheme (example, not voca's)
let payload: BigUint = ...;
let checksum = blake3_truncated(&payload, 16);  // 16 bits
let combined = (payload << 16) | BigUint::from(checksum);
let code = voca::encode(combined);
// ... transmit ...
let recv = voca::decode(&code)?;
let (payload, checksum) = (recv >> 16, &recv & BigUint::from(0xFFFFu32));
verify(checksum, &payload)?;
```

If your application uses `decode_fuzzy`, a checksum is essential: fuzzy decode silently substitutes typo'd tokens, and only an integrity layer above voca can catch a wrong substitution.

## Wordlist provenance

Both alphabets come from the same curation pipeline ([wordsort](https://github.com/nickspiker/wordsort), [wordscreen](https://github.com/nickspiker/wordscreen)) seeded from the English Lexicon Project. Words are greedily added in rank order, accepted only if they pass:

- **Visual similarity** < 0.79 against every word already accepted (custom edit distance with confusion costs for l/i, n/h, q/g, v/u, i/j)
- **Phonetic similarity** < 0.82 against every word already accepted (custom edit distance over CMU ARPAbet phonemes with layered acoustic-proximity costs: P/B = 0.25, F/V = 0.25, stress-only differences = 0.125)

`FULL` is the entire output (3,177 words). `VOICE` is the first 510 entries, the cut where word frequency starts falling off sharply and longer, rarer words begin entering the alphabet. The boundary ends at `crimson`; the next word in `FULL` is `odd`.

`voca`'s `nearest()` uses the **same scoring functions** as curation, so any pair the curator considered distinct will score below the curation thresholds at decode time. The crate bundles each word's CMU pronunciation so the phonetic scorer is available to downstream callers.

**Zero homophone pairs** in either alphabet. Words may share an approximate phonetic class (e.g. `kid` and `kitty` both reduce to the Double Metaphone code `KT`) but their actual CMU phoneme sequences and visual spellings differ enough to fall below the curation thresholds.

## Limitations

- **English-only.** No internationalization. A future alternate alphabet (with a major version bump) could swap the words; the current alphabets are frozen forever to preserve issued codes.
- **Information density vs. word familiarity is a Pareto trade.** That's why there are two alphabets, not one.
- **Not a checksum, not a cipher.** `voca` is `to_str_radix(N)` with words as digit symbols. It carries no cryptographic guarantees. Pair with hashing, signing, or ECC as your application requires.
- **Custom alphabets are allowed**: `Codec::try_new` (or `Codec::new` in a `const`) builds one over your own `&'static [&'static [u8]]` slices, refusing anything that is not at least two non-empty ASCII `a-z` words with a pronunciation each. But the bundled `FULL` and `VOICE` are the curated, frozen choices. Custom alphabets have whatever properties you give them.

## Used by

- [ihi](https://crates.io/crates/ihi): device identifiers and authorization tokens.

## Terminology

*voca* (from Latin *vocābulum*, a word) turns numbers into pronounceable words and back. It is the stack's human-channel encoding: custodes reads *voca* phrases to custodians by voice, and identity values surface as *voca* wherever a human must speak or compare them. The wider identity vocabulary (*ihi*, *ira*, *wairua*, *whakaira*) lives in the cross-stack glossary: `docs/GLOSSARY.md` in the ferros repo.

---

## License

MIT
