//! Encodings, line-break handling and detection.
//!
//! Text is always kept as raw bytes in the file's encoding. A [`Codec`] knows how to find line
//! breaks in those bytes, decode/encode characters and snap offsets to character boundaries.
//! Decoding never fails: invalid sequences become U+FFFD with a well-defined byte length.

use std::collections::HashMap;
use std::sync::OnceLock;

pub const REPLACEMENT: char = '\u{FFFD}';

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Encoding {
    Utf8,
    Utf16Le,
    Utf16Be,
    /// Simplified Chinese: GBK, which also covers GB2312 (both decode with the GB18030
    /// decoder; the encoder writes GBK's two-byte forms).
    Gbk,
    /// Simplified Chinese superset of GBK: characters outside GBK are written as four bytes.
    Gb18030,
    /// Traditional Chinese.
    Big5,
    Windows1252,
    Windows1251,
    Latin1,
    /// Japanese. ASCII, half-width katakana and two-byte characters, where a trail byte can be the
    /// backslash or the tilde — which is why a path is never scanned for those bytes naively.
    ShiftJis,
    /// Korean. Read as the Windows-949 superset that every current decoder is, in which an ASCII
    /// letter can be the second byte of a syllable.
    EucKr,
    /// Cyrillic, arranged so that the letters sit in two blocks with the Latin case bit cleared.
    Koi8R,
    /// Turkish.
    Windows1254,
}

impl Encoding {
    pub const ALL: [Encoding; 13] = [
        Encoding::Utf8,
        Encoding::Utf16Le,
        Encoding::Utf16Be,
        Encoding::Gbk,
        Encoding::Gb18030,
        Encoding::Big5,
        Encoding::Windows1252,
        Encoding::Windows1251,
        Encoding::Latin1,
        // Appended on purpose: an index cache stores an encoding by its place in this list, and a
        // version that moves the earlier ones would read old caches wrong rather than refuse them.
        Encoding::ShiftJis,
        Encoding::EucKr,
        Encoding::Koi8R,
        Encoding::Windows1254,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Encoding::Utf8 => "UTF-8",
            Encoding::Utf16Le => "UTF-16 LE",
            Encoding::Utf16Be => "UTF-16 BE",
            Encoding::Gbk => "GBK",
            Encoding::Gb18030 => "GB18030",
            Encoding::Big5 => "Big5",
            Encoding::Windows1252 => "Windows-1252",
            Encoding::Windows1251 => "Windows-1251",
            Encoding::Latin1 => "ISO-8859-1",
            Encoding::ShiftJis => "Shift-JIS",
            Encoding::EucKr => "EUC-KR",
            Encoding::Koi8R => "KOI8-R",
            Encoding::Windows1254 => "Windows-1254",
        }
    }

    pub fn unit(self) -> usize {
        match self {
            Encoding::Utf16Le | Encoding::Utf16Be => 2,
            _ => 1,
        }
    }

    pub fn is_utf16(self) -> bool {
        self.unit() == 2
    }

    pub fn is_single_byte(self) -> bool {
        matches!(
            self,
            Encoding::Windows1252
                | Encoding::Windows1251
                | Encoding::Latin1
                | Encoding::Koi8R
                | Encoding::Windows1254
        )
    }

    /// A legacy East Asian encoding of one, two or four bytes per character (GBK, GB18030, Big5,
    /// Shift-JIS, EUC-KR), as opposed to the Unicode encodings and the single-byte code pages.
    pub fn is_multibyte(self) -> bool {
        matches!(
            self,
            Encoding::Gbk
                | Encoding::Gb18030
                | Encoding::Big5
                | Encoding::ShiftJis
                | Encoding::EucKr
        )
    }

    /// UTF-8 or UTF-16: every character, U+FFFD included, can be written.
    pub fn is_unicode(self) -> bool {
        matches!(self, Encoding::Utf8 | Encoding::Utf16Le | Encoding::Utf16Be)
    }

    /// The encoding_rs table for a legacy multibyte encoding.
    fn multibyte_rs(self) -> Option<&'static encoding_rs::Encoding> {
        match self {
            Encoding::Gbk => Some(encoding_rs::GBK),
            Encoding::Gb18030 => Some(encoding_rs::GB18030),
            Encoding::Big5 => Some(encoding_rs::BIG5),
            Encoding::ShiftJis => Some(encoding_rs::SHIFT_JIS),
            Encoding::EucKr => Some(encoding_rs::EUC_KR),
            _ => None,
        }
    }

    /// A byte that can never be the second, third or fourth byte of a character in this
    /// encoding: the byte after it is always a character boundary. Used to find a place from
    /// which a stream can be decoded forward again.
    pub(crate) fn is_anchor_byte(self, b: u8) -> bool {
        match self {
            Encoding::Gbk | Encoding::Gb18030 => {
                // GB18030's four-byte forms use digits as their second and fourth byte.
                b <= 0x2F || (0x3A..=0x3F).contains(&b) || b == 0x7F || b == 0xFF
            }
            Encoding::Big5 => b <= 0x3F || b == 0x7F || b == 0x80 || b == 0xFF,
            // Both pages trail with bytes the standard does not promise: 0x5C and 0x7E sit inside a
            // Shift-JIS character, and Windows-949 (what this reads as EUC-KR) trails with ASCII
            // letters. The answer is taken from the same table as the character lengths, so a byte
            // is called an anchor only if the decoder never reads it as part of a character.
            Encoding::ShiftJis | Encoding::EucKr => !pair_table(self).is_second(b),
            _ => false,
        }
    }

    pub fn bom(self) -> &'static [u8] {
        match self {
            Encoding::Utf8 => &[0xEF, 0xBB, 0xBF],
            Encoding::Utf16Le => &[0xFF, 0xFE],
            Encoding::Utf16Be => &[0xFE, 0xFF],
            _ => &[],
        }
    }
}

/// Which character splits lines. CRLF files use `Lf` (the CR is hidden in the view).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NlByte {
    Lf,
    Cr,
}

/// Detected line-ending style (for display and conversion).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LineEnding {
    Lf,
    CrLf,
    Cr,
    Mixed,
    Unknown,
}

impl LineEnding {
    pub fn name(self) -> &'static str {
        match self {
            LineEnding::Lf => "LF",
            LineEnding::CrLf => "CRLF",
            LineEnding::Cr => "CR",
            LineEnding::Mixed => "Mixed",
            LineEnding::Unknown => "—",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Codec {
    pub enc: Encoding,
    pub nl: NlByte,
    pub bom_len: usize,
}

/// The reading a result carries when nothing was sniffed: a tool that never opened a file still
/// names an encoding for the text it prints.
impl Default for Codec {
    fn default() -> Codec {
        Codec::utf8()
    }
}

fn single_byte_table(enc: Encoding) -> &'static [char; 256] {
    static T1252: OnceLock<[char; 256]> = OnceLock::new();
    static T1251: OnceLock<[char; 256]> = OnceLock::new();
    static TKOI8R: OnceLock<[char; 256]> = OnceLock::new();
    static T1254: OnceLock<[char; 256]> = OnceLock::new();
    static TLATIN1: OnceLock<[char; 256]> = OnceLock::new();
    let build = |e: &'static encoding_rs::Encoding| {
        let mut t = [REPLACEMENT; 256];
        for (b, slot) in t.iter_mut().enumerate() {
            if b < 0x80 {
                *slot = b as u8 as char;
            } else {
                let byte = [b as u8];
                let (s, _) = e.decode_without_bom_handling(&byte);
                *slot = s.chars().next().unwrap_or(REPLACEMENT);
            }
        }
        t
    };
    match enc {
        Encoding::Windows1252 => T1252.get_or_init(|| build(encoding_rs::WINDOWS_1252)),
        Encoding::Windows1251 => T1251.get_or_init(|| build(encoding_rs::WINDOWS_1251)),
        Encoding::Koi8R => TKOI8R.get_or_init(|| build(encoding_rs::KOI8_R)),
        Encoding::Windows1254 => T1254.get_or_init(|| build(encoding_rs::WINDOWS_1254)),
        _ => TLATIN1.get_or_init(|| {
            let mut t = [REPLACEMENT; 256];
            for (b, slot) in t.iter_mut().enumerate() {
                *slot = char::from(b as u8);
            }
            t
        }),
    }
}

fn single_byte_reverse(enc: Encoding) -> &'static HashMap<char, u8> {
    static R1252: OnceLock<HashMap<char, u8>> = OnceLock::new();
    static R1251: OnceLock<HashMap<char, u8>> = OnceLock::new();
    static RKOI8R: OnceLock<HashMap<char, u8>> = OnceLock::new();
    static R1254: OnceLock<HashMap<char, u8>> = OnceLock::new();
    static RLATIN1: OnceLock<HashMap<char, u8>> = OnceLock::new();
    let build = || {
        let t = single_byte_table(enc);
        let mut m = HashMap::new();
        for (b, &c) in t.iter().enumerate() {
            if c != REPLACEMENT {
                m.entry(c).or_insert(b as u8);
            }
        }
        m
    };
    match enc {
        Encoding::Windows1252 => R1252.get_or_init(build),
        Encoding::Windows1251 => R1251.get_or_init(build),
        Encoding::Koi8R => RKOI8R.get_or_init(build),
        Encoding::Windows1254 => R1254.get_or_init(build),
        _ => RLATIN1.get_or_init(build),
    }
}

/// Source bytes of the first character of `b` in GBK / GB18030 (the same decoder).
///
/// The length follows encoding_rs's GB18030 decoder exactly, malformed sequences included:
/// a lead byte followed by a non-trail byte becomes U+FFFD of one byte (the other byte is
/// decoded on its own), while an invalid pair whose second byte is 0xFF, or a four-byte form
/// that cannot be completed, is one U+FFFD covering the bytes the decoder consumes.
fn gb_char_len(b: &[u8]) -> usize {
    let b0 = b[0];
    if b0 <= 0x80 || b0 == 0xFF {
        return 1;
    }
    // 0x81..=0xFE is a lead byte.
    if b.len() < 2 {
        return 1;
    }
    let b1 = b[1];
    if (0x30..=0x39).contains(&b1) {
        // Four-byte form: lead, digit, lead, digit.
        if b.len() < 3 {
            return 2;
        }
        if !(0x81..=0xFE).contains(&b[2]) {
            return 1;
        }
        if b.len() < 4 {
            return 3;
        }
        if !(0x30..=0x39).contains(&b[3]) {
            return 1;
        }
        return 4;
    }
    if b1 == 0xFF {
        return 2;
    }
    if b1 == 0x7F || b1 < 0x40 {
        return 1;
    }
    2
}

/// Source bytes of the first character of `b` in Big5. A valid pair that stands for two
/// Unicode characters (a Latin letter with a tone mark) is one sequence of two bytes.
fn big5_char_len(b: &[u8]) -> usize {
    let b0 = b[0];
    if b0 < 0x80 || !(0x81..=0xFE).contains(&b0) {
        return 1;
    }
    if b.len() < 2 {
        return 1;
    }
    let b1 = b[1];
    let trail = match b1 {
        0x40..=0x7E => Some(b1 - 0x40),
        0xA1..=0xFE => Some(b1 - 0x62),
        _ => None,
    };
    match trail {
        Some(trail) => {
            let pointer = (b0 - 0x81) as usize * 157 + trail as usize;
            if big5_pair_valid(pointer) {
                return 2;
            }
            // An unmapped pair with an ASCII trail byte only takes the lead byte; with a
            // high trail byte both are one replacement character.
            if b1 < 0x80 {
                1
            } else {
                2
            }
        }
        None => {
            if b1 < 0x80 {
                1
            } else {
                2
            }
        }
    }
}

/// Whether the Big5 pointer (lead and trail offsets) maps to a character, from a table built
/// once with encoding_rs's decoder. Checking the table is much cheaper than decoding the pair.
fn big5_pair_valid(pointer: usize) -> bool {
    static VALID: OnceLock<Vec<bool>> = OnceLock::new();
    let table = VALID.get_or_init(|| {
        let mut v = vec![false; 126 * 157];
        for lead in 0..126usize {
            for trail in 0..157usize {
                let b1 = if trail < 0x3F {
                    trail as u8 + 0x40
                } else {
                    trail as u8 + 0x62
                };
                let pair = [lead as u8 + 0x81, b1];
                let (_, bad) = encoding_rs::BIG5.decode_without_bom_handling(&pair);
                v[lead * 157 + trail] = !bad;
            }
        }
        v
    });
    table.get(pointer).copied().unwrap_or(false)
}

/// True when the two-byte Big5 pair `b` is one of the four that decode to a letter plus a
/// combining tone mark (two Unicode characters from one sequence).
fn big5_emits_two(b: &[u8]) -> bool {
    if b.len() < 2 {
        return false;
    }
    let (b0, b1) = (b[0], b[1]);
    if !(0x81..=0xFE).contains(&b0) {
        return false;
    }
    let trail = match b1 {
        0x40..=0x7E => b1 - 0x40,
        0xA1..=0xFE => b1 - 0x62,
        _ => return false,
    };
    let pointer = (b0 - 0x81) as usize * 157 + trail as usize;
    matches!(pointer, 1133 | 1135 | 1164 | 1166)
}

/// Length of the character that ends at the end of `before` in GBK / GB18030, for text
/// ending on a character boundary.
fn gb_prev_len(before: &[u8]) -> usize {
    let n = before.len();
    if n == 0 {
        return 0;
    }
    let last = before[n - 1];
    if last < 0x80 {
        // The fourth byte of a four-byte form is an ASCII digit.
        if (0x30..=0x39).contains(&last) && n >= 4 {
            let (b1, b2, b3) = (before[n - 4], before[n - 3], before[n - 2]);
            if (0x81..=0xFE).contains(&b1)
                && (0x30..=0x39).contains(&b2)
                && (0x81..=0xFE).contains(&b3)
            {
                return 4;
            }
        }
        // A trail byte may be printable ASCII (0x40..=0x7E), e.g. 0x81 0x41.
        if n >= 2 && (0x40..=0x7E).contains(&last) && (0x81..=0xFE).contains(&before[n - 2]) {
            return 2;
        }
        return 1;
    }
    if n >= 2 && (0x81..=0xFE).contains(&before[n - 2]) {
        2
    } else {
        1
    }
}

/// Length of the character that ends at the end of `before` in Big5.
fn big5_prev_len(before: &[u8]) -> usize {
    let n = before.len();
    if n == 0 {
        return 0;
    }
    let last = before[n - 1];
    if n < 2 {
        return 1;
    }
    let prev = before[n - 2];
    if !(0x81..=0xFE).contains(&prev) {
        return 1;
    }
    match last {
        // A high trail byte, valid or not, is one character with the lead: an unmapped or
        // out-of-range high byte is consumed with it as one replacement character.
        0x80..=0xFF => 2,
        0x40..=0x7E => {
            let pointer = (prev - 0x81) as usize * 157 + (last - 0x40) as usize;
            if big5_pair_valid(pointer) {
                2
            } else {
                1
            }
        }
        _ => 1,
    }
}

/// What the decoder reads as one character: for each byte the bytes it swallows after itself, and
/// the set of bytes that are ever read as a second byte.
pub(crate) struct Pairs {
    with: [[u64; 4]; 256],
    second: [u64; 4],
}

impl Pairs {
    /// Whether `b1` is read together with `b0` as one character, mapped or not.
    #[inline]
    fn has(&self, b0: u8, b1: u8) -> bool {
        let (i, j) = (usize::from(b1) / 64, u16::from(b1) % 64);
        self.with[usize::from(b0)][i] >> j & 1 != 0
    }

    /// Whether `b` can be the second byte of a character. The byte after one that cannot is where
    /// decoding can start again without reading the file from its beginning.
    #[inline]
    fn is_second(&self, b: u8) -> bool {
        self.second[usize::from(b) / 64] >> (u16::from(b) % 64) & 1 != 0
    }
}

/// The pairs of `enc`, asked of the very decoder that renders the file.
///
/// The ranges in the standard do not answer this question, and guessing them is how a character gets
/// cut in the middle. An unassigned pair gives its second byte back to be read on its own, a byte
/// outside the trail range is swallowed by the error, and these pages hold more than their nominal
/// standard: EUC-KR here is the Windows-949 superset, in which an ASCII letter is a trail byte, and
/// a Shift-JIS lead followed by 0xFD is one replacement character for both bytes.
fn pair_table(enc: Encoding) -> &'static Pairs {
    static SJIS: OnceLock<Pairs> = OnceLock::new();
    static EUCKR: OnceLock<Pairs> = OnceLock::new();
    let build = || {
        let rs = enc.multibyte_rs().expect("legacy multibyte encoding");
        let mut t = Pairs {
            with: [[0; 4]; 256],
            second: [0; 4],
        };
        for b0 in 0..=255u8 {
            for b1 in 0..=255u8 {
                // One character out of the two bytes, mapped or not, is what the walk must see as
                // one step. Without a BOM, so a UTF-8 mark is not read as one character either.
                let pair = [b0, b1];
                let (s, _) = rs.decode_without_bom_handling(&pair);
                if s.chars().count() == 1 {
                    t.with[usize::from(b0)][usize::from(b1) / 64] |= 1 << (u16::from(b1) % 64);
                    t.second[usize::from(b1) / 64] |= 1 << (u16::from(b1) % 64);
                }
            }
        }
        t
    };
    match enc {
        Encoding::ShiftJis => SJIS.get_or_init(build),
        Encoding::EucKr => EUCKR.get_or_init(build),
        _ => unreachable!("a pair table is asked for only by the encodings that have one"),
    }
}

/// Source bytes of the first character of `b` in Shift-JIS.
fn sjis_char_len(b: &[u8]) -> usize {
    if b.len() >= 2 && pair_table(Encoding::ShiftJis).has(b[0], b[1]) {
        2
    } else {
        1
    }
}

/// The same question seen from the end of `before`, where only a trail byte tells the two cases apart.
fn sjis_prev_len(before: &[u8]) -> usize {
    let n = before.len();
    if n >= 2 && pair_table(Encoding::ShiftJis).has(before[n - 2], before[n - 1]) {
        2
    } else {
        1
    }
}

/// Source bytes of the first character of `b` in EUC-KR.
fn euckr_char_len(b: &[u8]) -> usize {
    if b.len() >= 2 && pair_table(Encoding::EucKr).has(b[0], b[1]) {
        2
    } else {
        1
    }
}

fn euckr_prev_len(before: &[u8]) -> usize {
    let n = before.len();
    if n >= 2 && pair_table(Encoding::EucKr).has(before[n - 2], before[n - 1]) {
        2
    } else {
        1
    }
}

/// Encodes `s` into one of the legacy multibyte encodings, writing '?' for characters the
/// encoding cannot hold (the same placeholder the single-byte code pages use).
fn encode_multibyte(enc: &'static encoding_rs::Encoding, s: &str) -> Vec<u8> {
    if s.is_ascii() {
        return s.as_bytes().to_vec();
    }
    let mut encoder = enc.new_encoder();
    let mut out = Vec::with_capacity(s.len());
    let mut buf = [0u8; 4096];
    let mut rest = s;
    loop {
        let (result, read, written) =
            encoder.encode_from_utf8_without_replacement(rest, &mut buf, true);
        out.extend_from_slice(&buf[..written]);
        rest = &rest[read..];
        match result {
            encoding_rs::EncoderResult::InputEmpty => break,
            encoding_rs::EncoderResult::OutputFull => {}
            encoding_rs::EncoderResult::Unmappable(_) => {
                out.push(b'?');
                if read == 0 {
                    // Defensive: always make progress on a character the encoder rejects.
                    match rest.chars().next() {
                        Some(c) => rest = &rest[c.len_utf8()..],
                        None => break,
                    }
                }
            }
        }
    }
    out
}

/// Counts occurrences of `needle` in `hay`.
///
/// The hot loop of indexing and of every whole-file line count. LLVM does not vectorise the
/// portable form well (about 2.3 GB/s), so x86_64 (SSE2, always present) and aarch64 (NEON)
/// use explicit SIMD: compare 16 bytes, subtract the 0xFF mask from byte counters, and sum the
/// counters every 255 rounds before they can overflow (about 12 GB/s).
pub fn count_byte(hay: &[u8], needle: u8) -> u64 {
    #[cfg(target_arch = "x86_64")]
    {
        simd::count_byte_sse2(hay, needle)
    }
    #[cfg(target_arch = "aarch64")]
    {
        simd::count_byte_neon(hay, needle)
    }
    #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
    {
        count_byte_portable(hay, needle)
    }
}

/// Counts the 2-byte units equal to `unit` (as laid out in memory) in `hay`, taken in pairs
/// from its start; a trailing odd byte is ignored. Used for UTF-16 newlines.
pub fn count_u16(hay: &[u8], unit: [u8; 2]) -> u64 {
    #[cfg(target_arch = "x86_64")]
    {
        simd::count_u16_sse2(hay, unit)
    }
    #[cfg(target_arch = "aarch64")]
    {
        simd::count_u16_neon(hay, unit)
    }
    #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
    {
        count_u16_portable(hay, unit)
    }
}

#[cfg_attr(any(target_arch = "x86_64", target_arch = "aarch64"), allow(dead_code))]
fn count_byte_portable(hay: &[u8], needle: u8) -> u64 {
    const LANES: usize = 32;
    let mut total = 0u64;
    let mut blocks = hay.chunks_exact(LANES * 255);
    for block in &mut blocks {
        let mut acc = [0u8; LANES];
        for c in block.chunks_exact(LANES) {
            for i in 0..LANES {
                acc[i] += (c[i] == needle) as u8;
            }
        }
        total += acc.iter().map(|&x| x as u64).sum::<u64>();
    }
    total + blocks.remainder().iter().filter(|&&b| b == needle).count() as u64
}

#[cfg_attr(any(target_arch = "x86_64", target_arch = "aarch64"), allow(dead_code))]
fn count_u16_portable(hay: &[u8], unit: [u8; 2]) -> u64 {
    hay.chunks_exact(2)
        .filter(|p| p[0] == unit[0] && p[1] == unit[1])
        .count() as u64
}

#[cfg(target_arch = "x86_64")]
mod simd {
    use std::arch::x86_64::*;

    pub fn count_byte_sse2(hay: &[u8], needle: u8) -> u64 {
        const BLOCK: usize = 16 * 255;
        let mut blocks = hay.chunks_exact(BLOCK);
        let mut total = 0u64;
        // SAFETY: SSE2 is part of the x86_64 baseline; every load reads 16 bytes inside `block`.
        unsafe {
            let nv = _mm_set1_epi8(needle as i8);
            let zero = _mm_setzero_si128();
            let mut sums = _mm_setzero_si128();
            for block in &mut blocks {
                let p = block.as_ptr();
                let mut acc = _mm_setzero_si128();
                for i in 0..255 {
                    let x = _mm_loadu_si128(p.add(i * 16) as *const __m128i);
                    acc = _mm_sub_epi8(acc, _mm_cmpeq_epi8(x, nv));
                }
                sums = _mm_add_epi64(sums, _mm_sad_epu8(acc, zero));
            }
            let mut tail = blocks.remainder();
            let mut acc = _mm_setzero_si128();
            while tail.len() >= 16 {
                let x = _mm_loadu_si128(tail.as_ptr() as *const __m128i);
                acc = _mm_sub_epi8(acc, _mm_cmpeq_epi8(x, nv));
                tail = &tail[16..];
            }
            sums = _mm_add_epi64(sums, _mm_sad_epu8(acc, zero));
            let mut out = [0u64; 2];
            _mm_storeu_si128(out.as_mut_ptr() as *mut __m128i, sums);
            total += out[0] + out[1];
            total + tail.iter().filter(|&&b| b == needle).count() as u64
        }
    }

    pub fn count_u16_sse2(hay: &[u8], unit: [u8; 2]) -> u64 {
        // 16-bit counters, summed every 4096 rounds (well below i16::MAX for `madd`).
        const ROUNDS: usize = 4096;
        let mut blocks = hay.chunks_exact(16 * ROUNDS);
        let mut total = 0u64;
        // SAFETY: SSE2 is part of the x86_64 baseline; every load reads 16 bytes inside the slice.
        unsafe {
            let nv = _mm_set1_epi16(i16::from_le_bytes(unit));
            let ones = _mm_set1_epi16(1);
            let hsum = |acc: __m128i| -> u64 {
                let s = _mm_madd_epi16(acc, ones);
                let mut out = [0i32; 4];
                _mm_storeu_si128(out.as_mut_ptr() as *mut __m128i, s);
                out.iter().map(|&x| x as u64).sum()
            };
            for block in &mut blocks {
                let p = block.as_ptr();
                let mut acc = _mm_setzero_si128();
                for i in 0..ROUNDS {
                    let x = _mm_loadu_si128(p.add(i * 16) as *const __m128i);
                    acc = _mm_sub_epi16(acc, _mm_cmpeq_epi16(x, nv));
                }
                total += hsum(acc);
            }
            let mut tail = blocks.remainder();
            let mut acc = _mm_setzero_si128();
            while tail.len() >= 16 {
                let x = _mm_loadu_si128(tail.as_ptr() as *const __m128i);
                acc = _mm_sub_epi16(acc, _mm_cmpeq_epi16(x, nv));
                tail = &tail[16..];
            }
            total += hsum(acc);
            total + super::count_u16_portable(tail, unit)
        }
    }
}

#[cfg(target_arch = "aarch64")]
mod simd {
    use std::arch::aarch64::*;

    pub fn count_byte_neon(hay: &[u8], needle: u8) -> u64 {
        const BLOCK: usize = 16 * 255;
        let mut blocks = hay.chunks_exact(BLOCK);
        let mut total = 0u64;
        // SAFETY: NEON is part of the aarch64 baseline; every load reads 16 bytes inside the slice.
        unsafe {
            let nv = vdupq_n_u8(needle);
            for block in &mut blocks {
                let p = block.as_ptr();
                let mut acc = vdupq_n_u8(0);
                for i in 0..255 {
                    acc = vsubq_u8(acc, vceqq_u8(vld1q_u8(p.add(i * 16)), nv));
                }
                total += vaddlvq_u8(acc) as u64;
            }
            let mut tail = blocks.remainder();
            let mut acc = vdupq_n_u8(0);
            while tail.len() >= 16 {
                acc = vsubq_u8(acc, vceqq_u8(vld1q_u8(tail.as_ptr()), nv));
                tail = &tail[16..];
            }
            total += vaddlvq_u8(acc) as u64;
            total + tail.iter().filter(|&&b| b == needle).count() as u64
        }
    }

    pub fn count_u16_neon(hay: &[u8], unit: [u8; 2]) -> u64 {
        const ROUNDS: usize = 4096;
        let mut blocks = hay.chunks_exact(16 * ROUNDS);
        let mut total = 0u64;
        // SAFETY: NEON is part of the aarch64 baseline; every load reads 16 bytes inside the slice.
        unsafe {
            let nv = vdupq_n_u16(u16::from_le_bytes(unit));
            for block in &mut blocks {
                let p = block.as_ptr();
                let mut acc = vdupq_n_u16(0);
                for i in 0..ROUNDS {
                    let x = vreinterpretq_u16_u8(vld1q_u8(p.add(i * 16)));
                    acc = vsubq_u16(acc, vceqq_u16(x, nv));
                }
                total += vaddlvq_u16(acc) as u64;
            }
            let mut tail = blocks.remainder();
            let mut acc = vdupq_n_u16(0);
            while tail.len() >= 16 {
                let x = vreinterpretq_u16_u8(vld1q_u8(tail.as_ptr()));
                acc = vsubq_u16(acc, vceqq_u16(x, nv));
                tail = &tail[16..];
            }
            total += vaddlvq_u16(acc) as u64;
            total + super::count_u16_portable(tail, unit)
        }
    }
}

/// Decodes one UTF-8 character; invalid bytes decode as U+FFFD of length 1.
#[inline]
pub fn utf8_char(b: &[u8]) -> (char, usize) {
    let b0 = b[0];
    if b0 < 0x80 {
        return (b0 as char, 1);
    }
    let need = match b0 {
        0xC2..=0xDF => 2,
        0xE0..=0xEF => 3,
        0xF0..=0xF4 => 4,
        _ => return (REPLACEMENT, 1),
    };
    if b.len() < need {
        return (REPLACEMENT, 1);
    }
    match std::str::from_utf8(&b[..need]) {
        Ok(s) => (s.chars().next().unwrap_or(REPLACEMENT), need),
        Err(_) => (REPLACEMENT, 1),
    }
}

impl Codec {
    pub fn new(enc: Encoding, nl: NlByte, bom_len: usize) -> Codec {
        Codec { enc, nl, bom_len }
    }

    pub fn utf8() -> Codec {
        Codec {
            enc: Encoding::Utf8,
            nl: NlByte::Lf,
            bom_len: 0,
        }
    }

    #[inline]
    pub fn unit(&self) -> usize {
        self.enc.unit()
    }

    /// Bytes of one newline unit.
    pub fn nl_unit(&self) -> &'static [u8] {
        match (self.enc, self.nl) {
            (Encoding::Utf16Le, NlByte::Lf) => b"\n\0",
            (Encoding::Utf16Le, NlByte::Cr) => b"\r\0",
            (Encoding::Utf16Be, NlByte::Lf) => b"\0\n",
            (Encoding::Utf16Be, NlByte::Cr) => b"\0\r",
            (_, NlByte::Lf) => b"\n",
            (_, NlByte::Cr) => b"\r",
        }
    }

    /// The bytes of a CR unit (used to hide the CR of CRLF in LF mode).
    pub fn cr_unit(&self) -> &'static [u8] {
        match self.enc {
            Encoding::Utf16Le => b"\r\0",
            Encoding::Utf16Be => b"\0\r",
            _ => b"\r",
        }
    }

    #[inline]
    fn nl_char_byte(&self) -> u8 {
        match self.nl {
            NlByte::Lf => b'\n',
            NlByte::Cr => b'\r',
        }
    }

    /// Index of the first newline unit in `hay`, whose first byte is at absolute offset `base`.
    pub fn find_nl(&self, hay: &[u8], base: u64) -> Option<usize> {
        let c = self.nl_char_byte();
        match self.enc {
            Encoding::Utf16Le => {
                let mut from = 0;
                while let Some(i) = memchr::memchr(c, &hay[from..]) {
                    let p = from + i;
                    if (base + p as u64).is_multiple_of(2) && p + 1 < hay.len() && hay[p + 1] == 0 {
                        return Some(p);
                    }
                    from = p + 1;
                }
                None
            }
            Encoding::Utf16Be => {
                let mut from = 0;
                while let Some(i) = memchr::memchr(c, &hay[from..]) {
                    let p = from + i;
                    if p >= 1 && (base + p as u64) % 2 == 1 && hay[p - 1] == 0 {
                        return Some(p - 1);
                    }
                    from = p + 1;
                }
                None
            }
            _ => memchr::memchr(c, hay),
        }
    }

    /// Index of the last newline unit fully contained in `hay`.
    pub fn rfind_nl(&self, hay: &[u8], base: u64) -> Option<usize> {
        let c = self.nl_char_byte();
        match self.enc {
            Encoding::Utf16Le => {
                let mut to = hay.len();
                while let Some(p) = memchr::memrchr(c, &hay[..to]) {
                    if (base + p as u64).is_multiple_of(2) && p + 1 < hay.len() && hay[p + 1] == 0 {
                        return Some(p);
                    }
                    to = p;
                }
                None
            }
            Encoding::Utf16Be => {
                let mut to = hay.len();
                while let Some(p) = memchr::memrchr(c, &hay[..to]) {
                    if p >= 1 && (base + p as u64) % 2 == 1 && hay[p - 1] == 0 {
                        return Some(p - 1);
                    }
                    to = p;
                }
                None
            }
            _ => memchr::memrchr(c, hay),
        }
    }

    /// Number of newline units in `hay`.
    pub fn count_nl(&self, hay: &[u8], base: u64) -> u64 {
        if self.enc.is_utf16() {
            let start = (base % 2) as usize;
            if start >= hay.len() {
                return 0;
            }
            let u = self.nl_unit();
            count_u16(&hay[start..], [u[0], u[1]])
        } else {
            count_byte(hay, self.nl_char_byte())
        }
    }

    /// Position (index into `hay`) of the `n`-th (1-based) newline unit.
    pub fn nth_nl(&self, hay: &[u8], base: u64, n: u64) -> Option<usize> {
        let mut seen = 0;
        let mut from = 0;
        while from < hay.len() {
            let i = self.find_nl(&hay[from..], base + from as u64)?;
            seen += 1;
            if seen == n {
                return Some(from + i);
            }
            from += i + self.unit();
        }
        None
    }

    /// Position (index into `hay`) of the `n`-th (1-based) newline unit from the end — the same
    /// newline `nth_nl(hay, base, count_nl(hay, base) - n + 1)` names, reached from the side where
    /// fewer newlines lie. Only the bytes after the target are read, which is what a line near the
    /// end of a large piece costs instead of the piece.
    pub fn nth_nl_rev(&self, hay: &[u8], base: u64, n: u64) -> Option<usize> {
        let mut found = None;
        let mut to = hay.len();
        for _ in 0..n {
            let i = self.rfind_nl(&hay[..to], base)?;
            found = Some(i);
            to = i;
        }
        found
    }

    /// True if `b` starts with a newline unit.
    #[inline]
    pub fn is_nl_at(&self, b: &[u8]) -> bool {
        b.starts_with(self.nl_unit())
    }

    /// Decodes one character at the start of `b` (non-empty). Returns (char, byte length).
    #[inline]
    pub fn decode_char(&self, b: &[u8]) -> (char, usize) {
        match self.enc {
            Encoding::Utf8 => utf8_char(b),
            Encoding::Utf16Le | Encoding::Utf16Be => {
                if b.len() < 2 {
                    return (REPLACEMENT, b.len().max(1));
                }
                let rd = |i: usize| -> u16 {
                    if self.enc == Encoding::Utf16Le {
                        u16::from_le_bytes([b[i], b[i + 1]])
                    } else {
                        u16::from_be_bytes([b[i], b[i + 1]])
                    }
                };
                let u = rd(0);
                match u {
                    0xD800..=0xDBFF => {
                        if b.len() >= 4 {
                            let l = rd(2);
                            if (0xDC00..=0xDFFF).contains(&l) {
                                let c =
                                    0x10000 + (((u as u32) - 0xD800) << 10) + ((l as u32) - 0xDC00);
                                return (char::from_u32(c).unwrap_or(REPLACEMENT), 4);
                            }
                        }
                        (REPLACEMENT, 2)
                    }
                    0xDC00..=0xDFFF => (REPLACEMENT, 2),
                    _ => (char::from_u32(u as u32).unwrap_or(REPLACEMENT), 2),
                }
            }
            Encoding::Gbk
            | Encoding::Gb18030
            | Encoding::Big5
            | Encoding::ShiftJis
            | Encoding::EucKr => {
                let n = self.char_len(b).min(b.len()).max(1);
                let enc = self.enc.multibyte_rs().expect("multibyte encoding");
                let (s, _) = enc.decode_without_bom_handling(&b[..n]);
                (s.chars().next().unwrap_or(REPLACEMENT), n)
            }
            _ => (single_byte_table(self.enc)[b[0] as usize], 1),
        }
    }

    /// Source bytes taken by the first character of `b` (non-empty), valid or not. For a
    /// multibyte character this is its whole byte sequence, as [`Codec::decode_char`] reads it.
    #[inline]
    pub fn char_len(&self, b: &[u8]) -> usize {
        if b.is_empty() {
            return 0;
        }
        match self.enc {
            Encoding::Gbk | Encoding::Gb18030 => gb_char_len(b),
            Encoding::Big5 => big5_char_len(b),
            Encoding::ShiftJis => sjis_char_len(b),
            Encoding::EucKr => euckr_char_len(b),
            _ => self.decode_char(b).1,
        }
    }

    /// True when the character `b` (starting at a boundary, as `char_len` reads it) decodes to
    /// more than one Unicode character, so width maps need an entry for each of them.
    pub fn emits_two_chars(&self, b: &[u8]) -> bool {
        self.enc == Encoding::Big5 && big5_emits_two(b)
    }

    /// Length of the character that ends exactly at the end of `before` (≥1 if non-empty).
    pub fn prev_char_len(&self, before: &[u8]) -> usize {
        let n = before.len();
        if n == 0 {
            return 0;
        }
        match self.enc {
            Encoding::Utf8 => {
                for k in 1..=n.min(4) {
                    let s = n - k;
                    if before[s] & 0xC0 != 0x80 {
                        let (_, l) = utf8_char(&before[s..]);
                        return if l == k { k } else { 1 };
                    }
                }
                1
            }
            Encoding::Utf16Le | Encoding::Utf16Be => {
                if n < 2 {
                    return n;
                }
                let rd = |i: usize| -> u16 {
                    if self.enc == Encoding::Utf16Le {
                        u16::from_le_bytes([before[i], before[i + 1]])
                    } else {
                        u16::from_be_bytes([before[i], before[i + 1]])
                    }
                };
                let last = rd(n - 2);
                if (0xDC00..=0xDFFF).contains(&last)
                    && n >= 4
                    && (0xD800..=0xDBFF).contains(&rd(n - 4))
                {
                    4
                } else {
                    2
                }
            }
            Encoding::Gbk | Encoding::Gb18030 => gb_prev_len(before),
            Encoding::Big5 => big5_prev_len(before),
            Encoding::ShiftJis => sjis_prev_len(before),
            Encoding::EucKr => euckr_prev_len(before),
            _ => 1,
        }
    }
    /// Number of bytes to skip at the start of `b` to land on a character boundary.
    ///
    /// For the legacy multibyte encodings a slice has no context before it, so this cannot
    /// tell a trail byte from a lead byte; those use [`crate::text::TextBuf::snap_char`],
    /// which has the document around the offset. Callers here already start on a boundary.
    pub fn snap_forward(&self, b: &[u8]) -> usize {
        match self.enc {
            Encoding::Utf8 => b.iter().take(3).take_while(|&&x| x & 0xC0 == 0x80).count(),
            Encoding::Utf16Le | Encoding::Utf16Be => {
                if b.len() >= 2 {
                    let u = if self.enc == Encoding::Utf16Le {
                        u16::from_le_bytes([b[0], b[1]])
                    } else {
                        u16::from_be_bytes([b[0], b[1]])
                    };
                    if (0xDC00..=0xDFFF).contains(&u) {
                        return 2;
                    }
                }
                0
            }
            _ => 0,
        }
    }

    /// Encodes text into this encoding (unmappable characters become '?').
    pub fn encode(&self, s: &str) -> Vec<u8> {
        match self.enc {
            Encoding::Utf8 => s.as_bytes().to_vec(),
            Encoding::Utf16Le => s.encode_utf16().flat_map(|u| u.to_le_bytes()).collect(),
            Encoding::Utf16Be => s.encode_utf16().flat_map(|u| u.to_be_bytes()).collect(),
            e if e.is_multibyte() => {
                encode_multibyte(e.multibyte_rs().expect("multibyte encoding"), s)
            }
            _ => {
                let rev = single_byte_reverse(self.enc);
                s.chars()
                    .map(|c| {
                        if (c as u32) < 0x80 {
                            c as u8
                        } else {
                            *rev.get(&c).unwrap_or(&b'?')
                        }
                    })
                    .collect()
            }
        }
    }

    /// True if every character of `s` can be represented in this encoding.
    pub fn can_encode(&self, s: &str) -> bool {
        match self.enc {
            Encoding::Utf8 | Encoding::Utf16Le | Encoding::Utf16Be => true,
            e if e.is_multibyte() => {
                let enc = e.multibyte_rs().expect("multibyte encoding");
                let mut buf = [0u8; 4];
                s.chars()
                    .all(|c| (c as u32) < 0x80 || !enc.encode(c.encode_utf8(&mut buf)).2)
            }
            _ => {
                let rev = single_byte_reverse(self.enc);
                s.chars().all(|c| (c as u32) < 0x80 || rev.contains_key(&c))
            }
        }
    }

    /// Lossy decode to a String.
    pub fn decode_lossy(&self, b: &[u8]) -> String {
        if self.enc == Encoding::Utf8 {
            return String::from_utf8_lossy(b).into_owned();
        }
        let mut out = String::with_capacity(b.len());
        self.decode_into(b, &mut out);
        out
    }

    /// How many runs of bytes in `b` this encoding makes no character of, which is what a reader
    /// sees as rows of replacement marks. A sniffed encoding that is wrong for the file says so
    /// here before the person notices it in the text, which is what the status bar counts beside
    /// the name of the encoding it chose.
    ///
    /// UTF-8 is counted exactly, and without decoding: the standard library's check reports where
    /// each bad sequence starts and how long it is. The other encodings are counted by decoding, so
    /// a file that holds a real U+FFFD counts that too.
    pub fn undecoded(&self, b: &[u8]) -> u64 {
        if self.enc == Encoding::Utf8 {
            let (mut bad, mut i) = (0u64, 0usize);
            while i < b.len() {
                let Err(e) = std::str::from_utf8(&b[i..]) else {
                    break;
                };
                // No length means the sequence ran to the end of `b`, which the head of a longer
                // file always does at its last byte: an unfinished character is not an undecodable
                // one.
                let Some(n) = e.error_len() else { break };
                bad += 1;
                i += e.valid_up_to() + n;
            }
            return bad;
        }
        self.decode_lossy(b).matches('\u{fffd}').count() as u64
    }

    /// Appends the decoded characters of `b` to `out`.
    pub fn decode_into(&self, b: &[u8], out: &mut String) {
        match self.enc {
            Encoding::Utf8 => out.push_str(&String::from_utf8_lossy(b)),
            e if e.is_single_byte() => {
                let t = single_byte_table(e);
                out.extend(b.iter().map(|&x| t[x as usize]));
            }
            e if e.is_multibyte() => {
                let enc = e.multibyte_rs().expect("multibyte encoding");
                let (s, _) = enc.decode_without_bom_handling(b);
                out.push_str(&s);
            }
            _ => {
                let mut i = 0;
                while i < b.len() {
                    let (c, l) = self.decode_char(&b[i..]);
                    out.push(c);
                    i += l;
                }
            }
        }
    }

    /// Source byte width of a decoded character (exact inverse of `decode_char` for non-UTF-8).
    ///
    /// Not defined for the legacy multibyte encodings: one Unicode character can come from
    /// different byte lengths there (and one Big5 pair gives two characters), so search maps
    /// decoded offsets with the widths recorded while decoding.
    #[inline]
    pub fn src_width(&self, c: char) -> usize {
        match self.enc {
            Encoding::Utf8 => c.len_utf8(),
            Encoding::Utf16Le | Encoding::Utf16Be => c.len_utf16() * 2,
            e if e.is_multibyte() => 0,
            _ => 1,
        }
    }

    /// Bytes to insert for a line break in the given style.
    pub fn line_break(&self, style: LineEnding) -> Vec<u8> {
        let s = match (style, self.nl) {
            (_, NlByte::Cr) | (LineEnding::Cr, _) => "\r",
            (LineEnding::CrLf, _) => "\r\n",
            (LineEnding::Lf, _) | (LineEnding::Mixed, _) => "\n",
            (LineEnding::Unknown, _) => {
                if cfg!(windows) {
                    "\r\n"
                } else {
                    "\n"
                }
            }
        };
        self.encode(s)
    }
}

/// The evidence that decides how the first block of a file is classified.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinaryEvidence {
    /// An executable or archive header recognised by its magic bytes.
    Magic(&'static str),
    /// NUL bytes without the long, regular runs of deliberate record padding.
    ScatteredNuls,
    /// Long NUL runs whose shape or surrounding bytes do not support padding.
    NulRunsNotPadding,
    /// Non-NUL control characters above the text threshold.
    ControlBytes,
    /// A UTF-16 file whose double-NUL units dominate the first block.
    Utf16Nuls,
}

impl BinaryEvidence {
    /// The evidence in words, for a banner or a properties row.
    pub fn describes(self) -> &'static str {
        match self {
            BinaryEvidence::Magic(label) => label,
            BinaryEvidence::ScatteredNuls => "NUL bytes scattered through the file",
            BinaryEvidence::NulRunsNotPadding => {
                "long NUL runs without the regularity of record padding"
            }
            BinaryEvidence::ControlBytes => "control characters above the text threshold",
            BinaryEvidence::Utf16Nuls => "double-NUL units in a UTF-16 file",
        }
    }
}

/// Classification of a file's opening bytes, with the evidence that decided it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileClass {
    /// Ordinary single-byte or UTF-8 text with no binary evidence.
    Text,
    /// Text whose records are padded with long NUL runs at a regular stride.
    PaddedText { run_bytes: usize, stride: usize },
    /// UTF-16 text, where ASCII characters are half NUL by design.
    Utf16Text,
    /// Binary bytes, with the evidence that decided it.
    Binary(BinaryEvidence),
}

impl FileClass {
    pub fn is_binary(self) -> bool {
        matches!(self, FileClass::Binary(_))
    }

    /// A one-line explanation of the classification, for the interface.
    pub fn describes(self) -> String {
        match self {
            FileClass::Text => "Text: no binary evidence in the first 64 KiB".to_string(),
            FileClass::PaddedText { run_bytes, stride } => {
                format!("Padded text: NUL runs of {run_bytes} bytes repeat every {stride} bytes")
            }
            FileClass::Utf16Text => {
                "UTF-16 text: ASCII characters are half NUL in this encoding".to_string()
            }
            FileClass::Binary(e) => e.describes().to_string(),
        }
    }
}

/// Result of sniffing the beginning of a file.
#[derive(Clone, Copy, Debug)]
pub struct Detected {
    pub codec: Codec,
    pub line_ending: LineEnding,
    pub looks_binary: bool,
    pub class: FileClass,
}

/// Detects encoding, line endings and binary-ness from a sample (normally the first 1 MB).
pub fn detect(sample: &[u8], whole_file: bool) -> Detected {
    let (enc, bom_len) = detect_encoding(sample, whole_file);
    detect_with(sample, whole_file, enc, bom_len)
}

/// Like [`detect`] but with a forced encoding.
pub fn detect_with(sample: &[u8], whole_file: bool, enc: Encoding, bom_len: usize) -> Detected {
    let mut bom_len = if sample.starts_with(enc.bom()) && !enc.bom().is_empty() {
        enc.bom().len()
    } else {
        bom_len.min(sample.len())
    };
    // A UTF-32 mark is a UTF-16 mark with two more zero bytes: take all four, so the reader is not
    // handed a NUL where the first character should be.
    if bom_len == 2 && sample.starts_with(&[0xFF, 0xFE, 0x00, 0x00]) {
        bom_len = 4;
    }
    let content = &sample[bom_len.min(sample.len())..];
    let (nl, line_ending) = detect_line_endings(content, enc, whole_file);
    let class = classify(content, enc);
    Detected {
        codec: Codec::new(enc, nl, bom_len),
        line_ending,
        looks_binary: class.is_binary(),
        class,
    }
}

pub fn detect_encoding(s: &[u8], whole_file: bool) -> (Encoding, usize) {
    if s.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return (Encoding::Utf8, 3);
    }
    // UTF-32 with a mark: Verilume reads no UTF-32, and the four-byte mark is not a two-byte
    // one followed by text. Dropping all of it leaves half NULs, which the caller reports as
    // binary instead of drawing boxes for every character.
    if s.starts_with(&[0xFF, 0xFE, 0x00, 0x00]) {
        return (Encoding::Utf16Le, 4);
    }
    if s.starts_with(&[0x00, 0x00, 0xFE, 0xFF]) {
        return (Encoding::Utf16Be, 4);
    }
    if s.starts_with(&[0xFF, 0xFE]) {
        return (Encoding::Utf16Le, 2);
    }
    if s.starts_with(&[0xFE, 0xFF]) {
        return (Encoding::Utf16Be, 2);
    }
    let head = &s[..s.len().min(64 * 1024)];
    if head.len() >= 4 {
        let pairs = head.len() / 2;
        let (mut ze, mut zo) = (0usize, 0usize);
        for p in head.chunks_exact(2) {
            ze += (p[0] == 0) as usize;
            zo += (p[1] == 0) as usize;
        }
        if zo * 10 > pairs * 3 && ze * 20 < pairs {
            return (Encoding::Utf16Le, 0);
        }
        if ze * 10 > pairs * 3 && zo * 20 < pairs {
            return (Encoding::Utf16Be, 0);
        }
    }
    match std::str::from_utf8(s) {
        Ok(_) => return (Encoding::Utf8, 0),
        Err(e) if e.error_len().is_none() && !whole_file => return (Encoding::Utf8, 0),
        Err(_) => {}
    }
    // Mostly-UTF-8 with a few bad bytes still counts as UTF-8.
    let (mut multibyte, mut bad) = (0usize, 0usize);
    let mut i = 0;
    while i < s.len() {
        if s[i] < 0x80 {
            i += 1;
            continue;
        }
        let (c, l) = utf8_char(&s[i..]);
        if c == REPLACEMENT && l == 1 {
            bad += 1;
        } else {
            multibyte += 1;
        }
        i += l;
    }
    if multibyte > 0 && bad * 20 < multibyte {
        return (Encoding::Utf8, 0);
    }
    if let Some(enc) = detect_multibyte(s) {
        return (enc, 0);
    }
    (single_byte_guess(s), 0)
}

/// Recognises the legacy East Asian encodings in bytes that are not valid UTF-8. chardetng's
/// statistical model tells GBK/GB18030 from Big5, from Japanese and Korean and from the Western
/// and Cyrillic code pages; only a CJK guess is taken, the rest stays with [`single_byte_guess`].
///
/// The Western answer is ignored on purpose. chardetng has no evidence that the file is not
/// French, so a wrong answer there would replace one readable rendering with another, while its
/// Japanese and Korean machines only score a candidate whose two-byte pairs spell out the
/// language's own characters.
fn detect_multibyte(s: &[u8]) -> Option<Encoding> {
    let mut detector = chardetng::EncodingDetector::new(chardetng::Iso2022JpDetection::Deny);
    detector.feed(s, true);
    let guess = detector.guess(None, chardetng::Utf8Detection::Deny);
    if guess == encoding_rs::GBK || guess == encoding_rs::GB18030 {
        // Both decode the same bytes; four-byte sequences only exist in GB18030.
        return Some(if uses_gb18030_four_byte(s) {
            Encoding::Gb18030
        } else {
            Encoding::Gbk
        });
    }
    if guess == encoding_rs::BIG5 {
        return Some(Encoding::Big5);
    }
    if guess == encoding_rs::SHIFT_JIS {
        return Some(Encoding::ShiftJis);
    }
    if guess == encoding_rs::EUC_KR {
        return Some(Encoding::EucKr);
    }
    None
}

/// True if `s` contains a GB18030 four-byte sequence (lead, digit, lead, digit).
fn uses_gb18030_four_byte(s: &[u8]) -> bool {
    let mut i = 0;
    while i < s.len() {
        let n = gb_char_len(&s[i..]);
        if n == 4 {
            return true;
        }
        i += n;
    }
    false
}

fn single_byte_guess(s: &[u8]) -> Encoding {
    let (mut hi, mut mid, mut letters, mut undefined_1252) = (0usize, 0usize, 0usize, 0usize);
    for &b in s {
        match b {
            0xC0..=0xFF => hi += 1,
            0x81 | 0x8D | 0x8F | 0x90 | 0x9D => {
                undefined_1252 += 1;
                mid += 1
            }
            0x80..=0xBF => mid += 1,
            b if b.is_ascii_alphabetic() => letters += 1,
            _ => {}
        }
    }
    // Cyrillic text in 1251 is dominated by bytes 0xC0..0xFF; Western text has few of them.
    if hi > mid && hi * 10 > (hi + letters) * 3 {
        Encoding::Windows1251
    } else if undefined_1252 > 0 {
        Encoding::Latin1
    } else {
        Encoding::Windows1252
    }
}

const BINARY_WINDOW: usize = 64 * 1024;
const PADDING_MIN_RUN: usize = 16;
const PADDING_DOMINANCE_PCT: usize = 90;
const PADDING_PRINTABLE_PCT: usize = 90;
const PADDING_STRIDE_AGREEMENT_PCT: usize = 75;

fn magic_label(head: &[u8]) -> Option<&'static str> {
    if head.starts_with(b"\x7FELF") {
        return Some("ELF executable header");
    }
    if head.len() >= 0x40
        && &head[..2] == b"MZ"
        && u32::from_le_bytes([head[0x3C], head[0x3D], head[0x3E], head[0x3F]]) as usize + 4
            <= head.len()
    {
        let off = u32::from_le_bytes([head[0x3C], head[0x3D], head[0x3E], head[0x3F]]) as usize;
        if &head[off..off + 4] == b"PE\0\0" {
            return Some("PE executable header");
        }
    }
    if head.starts_with(b"PK\x03\x04")
        || head.starts_with(b"PK\x05\x06")
        || head.starts_with(b"PK\x07\x08")
    {
        return Some("ZIP archive header");
    }
    if head.starts_with(&[0x1F, 0x8B]) {
        return Some("gzip archive header");
    }
    if head.starts_with(b"BZh") {
        return Some("bzip2 archive header");
    }
    if head.starts_with(&[0xFD, 0x37, 0x7A, 0x58, 0x5A, 0x00]) {
        return Some("xz archive header");
    }
    if head.starts_with(&[0x37, 0x7A, 0xBC, 0xAF, 0x27, 0x1C]) {
        return Some("7z archive header");
    }
    if head.starts_with(b"Rar!\x1A\x07") {
        return Some("RAR archive header");
    }
    if head.starts_with(&[0xFE, 0xED, 0xFA, 0xCE])
        || head.starts_with(&[0xFE, 0xED, 0xFA, 0xCF])
        || head.starts_with(&[0xCE, 0xFA, 0xED, 0xFE])
        || head.starts_with(&[0xCF, 0xFA, 0xED, 0xFE])
    {
        return Some("Mach-O executable header");
    }
    None
}

fn padding_shape(head: &[u8]) -> Option<(usize, usize)> {
    let mut runs: Vec<(usize, usize)> = Vec::new();
    let mut total_nul = 0usize;
    let mut i = 0usize;
    while i < head.len() {
        if head[i] == 0 {
            let start = i;
            while i < head.len() && head[i] == 0 {
                i += 1;
            }
            let len = i - start;
            total_nul += len;
            if len >= PADDING_MIN_RUN {
                runs.push((start, len));
            }
        } else {
            i += 1;
        }
    }
    if total_nul == 0 || runs.len() < 2 {
        return None;
    }
    let nul_in_long: usize = runs.iter().map(|r| r.1).sum();
    if nul_in_long * 100 < total_nul * PADDING_DOMINANCE_PCT {
        return None;
    }
    let gaps: Vec<usize> = runs.windows(2).map(|w| w[1].0 - w[0].0).collect();
    let mut sorted = gaps.clone();
    sorted.sort_unstable();
    let stride = sorted[sorted.len() / 2];
    if stride == 0 {
        return None;
    }
    let tolerance = (stride / 10).max(2);
    let agree = gaps
        .iter()
        .filter(|&&g| g.abs_diff(stride) <= tolerance)
        .count();
    if agree * 100 < gaps.len() * PADDING_STRIDE_AGREEMENT_PCT {
        return None;
    }
    let mut outside = 0usize;
    let mut text_like = 0usize;
    let mut line_breaks = 0usize;
    let mut count_outside = |slice: &[u8]| {
        outside += slice.len();
        for &b in slice {
            if b == b'\n' || b == b'\r' {
                line_breaks += 1;
                text_like += 1;
            } else if b >= 0x20 && b != 0x7F || matches!(b, b'\t' | 0x0C | 0x1B) {
                text_like += 1;
            }
        }
    };
    let mut pos = 0usize;
    for &(start, len) in &runs {
        count_outside(&head[pos..start]);
        pos = start + len;
    }
    count_outside(&head[pos..]);
    if outside == 0 || line_breaks == 0 || text_like * 100 < outside * PADDING_PRINTABLE_PCT {
        return None;
    }
    let mut counts: HashMap<usize, usize> = HashMap::new();
    for &(_, len) in &runs {
        *counts.entry(len).or_insert(0) += 1;
    }
    let run_bytes = counts
        .into_iter()
        .max_by_key(|&(len, count)| (count, len))
        .map(|(len, _)| len)
        .unwrap_or(PADDING_MIN_RUN);
    Some((run_bytes, stride))
}

fn classify(content: &[u8], enc: Encoding) -> FileClass {
    let head = &content[..content.len().min(BINARY_WINDOW)];
    if head.is_empty() {
        return FileClass::Text;
    }
    if enc.is_utf16() {
        let units = head.len() / 2;
        let nul_units = head
            .chunks_exact(2)
            .filter(|p| p[0] == 0 && p[1] == 0)
            .count();
        return if units > 0 && nul_units * 100 > units {
            FileClass::Binary(BinaryEvidence::Utf16Nuls)
        } else {
            FileClass::Utf16Text
        };
    }
    if let Some(label) = magic_label(head) {
        return FileClass::Binary(BinaryEvidence::Magic(label));
    }
    let nul = count_byte(head, 0) as usize;
    if nul > 0 {
        if let Some((run_bytes, stride)) = padding_shape(head) {
            return FileClass::PaddedText { run_bytes, stride };
        }
        let mut has_long = false;
        let mut i = 0usize;
        while i < head.len() {
            if head[i] == 0 {
                let start = i;
                while i < head.len() && head[i] == 0 {
                    i += 1;
                }
                if i - start >= PADDING_MIN_RUN {
                    has_long = true;
                }
            } else {
                i += 1;
            }
        }
        return FileClass::Binary(if has_long {
            BinaryEvidence::NulRunsNotPadding
        } else {
            BinaryEvidence::ScatteredNuls
        });
    }
    let ctrl = head
        .iter()
        .filter(|&&b| b < 0x20 && !matches!(b, b'\t' | b'\n' | b'\r' | 0x0C | 0x1B))
        .count();
    if ctrl * 10 > head.len() {
        return FileClass::Binary(BinaryEvidence::ControlBytes);
    }
    FileClass::Text
}

fn detect_line_endings(content: &[u8], enc: Encoding, whole_file: bool) -> (NlByte, LineEnding) {
    let unit = enc.unit();
    let unit_at = |i: usize| -> u16 {
        match enc {
            Encoding::Utf16Le => u16::from_le_bytes([content[i], content[i + 1]]),
            Encoding::Utf16Be => u16::from_be_bytes([content[i], content[i + 1]]),
            _ => content[i] as u16,
        }
    };
    let n = content.len() / unit * unit;
    let (mut crlf, mut lf, mut cr) = (0u64, 0u64, 0u64);
    let mut i = 0;
    while i < n {
        let u = unit_at(i);
        if u == 0x0A {
            lf += 1;
        } else if u == 0x0D {
            if i + unit < n {
                if unit_at(i + unit) == 0x0A {
                    crlf += 1;
                    i += unit;
                } else {
                    cr += 1;
                }
            } else if whole_file {
                cr += 1;
            }
        }
        i += unit;
    }
    if lf + crlf > 0 {
        let style = if cr > 0 || (crlf > 0 && lf > 0) {
            LineEnding::Mixed
        } else if crlf > 0 {
            LineEnding::CrLf
        } else {
            LineEnding::Lf
        };
        (NlByte::Lf, style)
    } else if cr > 0 {
        (NlByte::Cr, LineEnding::Cr)
    } else {
        (NlByte::Lf, LineEnding::Unknown)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn count_byte_matches_naive() {
        let data: Vec<u8> = (0..100_003u32)
            .map(|i| {
                if i % 7 == 0 {
                    b'\n'
                } else {
                    (i % 200) as u8 + 20
                }
            })
            .collect();
        let naive = data.iter().filter(|&&b| b == b'\n').count() as u64;
        assert_eq!(count_byte(&data, b'\n'), naive);
        assert_eq!(
            count_byte(&data[..13], b'\n'),
            data[..13].iter().filter(|&&b| b == b'\n').count() as u64
        );
    }

    fn rand_bytes(n: usize, seed: u64, alphabet: &[u8]) -> Vec<u8> {
        let mut r = seed | 1;
        (0..n)
            .map(|_| {
                r ^= r << 13;
                r ^= r >> 7;
                r ^= r << 17;
                alphabet[(r % alphabet.len() as u64) as usize]
            })
            .collect()
    }

    #[test]
    fn count_byte_every_length_and_offset() {
        let data = rand_bytes(600, 7, b"ab\n\r\0\xff");
        for start in 0..17 {
            for end in start..data.len() {
                let s = &data[start..end];
                for needle in [b'\n', b'\r', 0, 0xff, b'z'] {
                    let naive = s.iter().filter(|&&b| b == needle).count() as u64;
                    assert_eq!(count_byte(s, needle), naive, "{start}..{end} {needle}");
                }
            }
        }
    }

    #[test]
    fn count_byte_large_and_saturated() {
        // Every byte a match: the per-lane counters reach their limit in every block.
        for n in [
            16 * 255 - 1,
            16 * 255,
            16 * 255 + 1,
            3 * 16 * 255 + 17,
            1 << 20,
        ] {
            let all = vec![b'\n'; n];
            assert_eq!(count_byte(&all, b'\n'), n as u64);
            assert_eq!(count_byte(&all, b'x'), 0);
        }
        let data = rand_bytes(5_000_003, 99, b"abcdefgh\n");
        let naive = data.iter().filter(|&&b| b == b'\n').count() as u64;
        assert_eq!(count_byte(&data, b'\n'), naive);
        assert_eq!(
            count_byte(&data[3..], b'\n'),
            count_byte_portable(&data[3..], b'\n')
        );
    }

    #[test]
    fn count_u16_matches_naive() {
        for seed in 1..4 {
            let data = rand_bytes(200_001, seed, b"\n\0\r ");
            for start in 0..5 {
                let ends = [
                    start,
                    start + 1,
                    start + 31,
                    16 * 4096 + 3,
                    16 * 4096 * 2 + 9,
                    data.len(),
                ];
                for end in ends {
                    let s = &data[start..end];
                    for unit in [*b"\n\0", *b"\0\n", *b"\r\0", *b"\0\0"] {
                        assert_eq!(
                            count_u16(s, unit),
                            count_u16_portable(s, unit),
                            "{seed} {start}..{end} {unit:?}"
                        );
                    }
                }
            }
        }
        let n = 16 * 4096 * 3 + 5;
        let all = b"\n\0".repeat(n);
        assert_eq!(count_u16(&all, *b"\n\0"), n as u64);
        assert_eq!(count_u16(&all, *b"\0\n"), 0);
        assert_eq!(count_u16(&all[1..], *b"\0\n"), n as u64 - 1);
    }

    #[test]
    fn newlines_from_either_end_agree() {
        let text = "one\ntwo\n\nthree\nfour\nfive\r\nsix\n".to_string();
        for enc in [Encoding::Utf8, Encoding::Utf16Le, Encoding::Utf16Be] {
            let codec = Codec::new(enc, NlByte::Lf, 0);
            let b = codec.encode(text.as_str());
            let total = codec.count_nl(&b, 0);
            assert_eq!(total, 7, "{enc:?}");
            for n in 1..=total {
                assert_eq!(
                    codec.nth_nl_rev(&b, 0, n),
                    codec.nth_nl(&b, 0, total - n + 1),
                    "{enc:?} newline {n} from the end"
                );
            }
            // One byte in, where a unit's halves straddle the slice, the same must hold.
            if enc.is_utf16() {
                let odd = &b[1..];
                let seen = codec.count_nl(odd, 1);
                for n in 1..=seen {
                    assert_eq!(
                        codec.nth_nl_rev(odd, 1, n),
                        codec.nth_nl(odd, 1, seen - n + 1),
                        "{enc:?} at an odd offset, newline {n} from the end"
                    );
                }
            }
        }
    }

    #[test]
    fn count_nl_utf16_respects_alignment() {
        let text: String = (0..5000).map(|i| format!("рядок {i}\n")).collect();
        let le: Vec<u8> = text.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
        let be: Vec<u8> = text.encode_utf16().flat_map(|u| u.to_be_bytes()).collect();
        for (enc, data) in [(Encoding::Utf16Le, &le), (Encoding::Utf16Be, &be)] {
            let codec = Codec::new(enc, NlByte::Lf, 0);
            assert_eq!(codec.count_nl(data, 0), 5000);
            // At an odd absolute offset the first byte is the second half of a unit.
            assert_eq!(codec.count_nl(&data[1..], 1), 5000);
            for mid in [12_344, 12_346] {
                assert_eq!(
                    codec.count_nl(&data[..mid], 0) + codec.count_nl(&data[mid..], mid as u64),
                    5000,
                    "{mid}"
                );
            }
        }
    }

    #[test]
    fn detects_boms() {
        assert_eq!(
            detect_encoding(b"\xEF\xBB\xBFhi", true),
            (Encoding::Utf8, 3)
        );
        assert_eq!(
            detect_encoding(b"\xFF\xFEh\0i\0", true),
            (Encoding::Utf16Le, 2)
        );
        assert_eq!(
            detect_encoding(b"\xFE\xFF\0h\0i", true),
            (Encoding::Utf16Be, 2)
        );
    }

    #[test]
    fn detects_utf16_without_bom() {
        let le: Vec<u8> = "hello world\nsecond line\n"
            .encode_utf16()
            .flat_map(|u| u.to_le_bytes())
            .collect();
        assert_eq!(detect_encoding(&le, true).0, Encoding::Utf16Le);
        let be: Vec<u8> = "hello world\nsecond line\n"
            .encode_utf16()
            .flat_map(|u| u.to_be_bytes())
            .collect();
        assert_eq!(detect_encoding(&be, true).0, Encoding::Utf16Be);
    }

    #[test]
    fn detects_utf8_and_single_byte() {
        assert_eq!(
            detect_encoding("привет мир\n".as_bytes(), true).0,
            Encoding::Utf8
        );
        let (cp1251, _, _) =
            encoding_rs::WINDOWS_1251.encode("Съешь же ещё этих мягких французских булок\n");
        assert_eq!(detect_encoding(&cp1251, true).0, Encoding::Windows1251);
        let (cp1252, _, _) =
            encoding_rs::WINDOWS_1252.encode("Le café est très bon à Paris, déjà vu.\n");
        assert_eq!(detect_encoding(&cp1252, true).0, Encoding::Windows1252);
        // Truncated multibyte char at the end of a partial sample is still UTF-8.
        let s = "абв".as_bytes();
        assert_eq!(detect_encoding(&s[..s.len() - 1], false).0, Encoding::Utf8);
    }

    #[test]
    fn detects_line_endings() {
        assert_eq!(detect(b"a\r\nb\r\n", true).line_ending, LineEnding::CrLf);
        assert_eq!(detect(b"a\nb\n", true).line_ending, LineEnding::Lf);
        assert_eq!(detect(b"a\r\nb\n", true).line_ending, LineEnding::Mixed);
        let d = detect(b"a\rb\rc", true);
        assert_eq!((d.line_ending, d.codec.nl), (LineEnding::Cr, NlByte::Cr));
        assert_eq!(detect(b"abc", true).line_ending, LineEnding::Unknown);
    }

    #[test]
    fn detects_binary() {
        let mut v = vec![0u8; 1000];
        v.extend_from_slice(b"some text");
        assert!(detect(&v, true).looks_binary);
        assert!(!detect(b"plain text\n", true).looks_binary);
    }

    fn input_rule_fixture(name: &str) -> Vec<u8> {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join("testdata/input-rules")
            .join(name);
        std::fs::read(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
    }

    #[test]
    fn input_rule_fixtures_classify_with_their_deciding_reason() {
        let padded = input_rule_fixture("padded-export.txt");
        let head = &padded[..padded.len().min(64 * 1024)];
        let nul = head.iter().filter(|&&b| b == 0).count();
        assert!(
            nul * 100 > head.len(),
            "the padded export must exceed the old 1% NUL threshold"
        );
        let d = detect(&padded, true);
        assert_eq!(
            d.class,
            FileClass::PaddedText {
                run_bytes: 31,
                stride: 80
            }
        );
        assert!(!d.looks_binary);

        let tail = input_rule_fixture("truncated-tail.txt");
        let d = detect(&tail, true);
        assert_eq!(
            d.class,
            FileClass::PaddedText {
                run_bytes: 31,
                stride: 80
            }
        );
        assert!(!d.looks_binary);

        let scattered = input_rule_fixture("scattered-nuls.txt");
        let d = detect(&scattered, true);
        assert_eq!(d.class, FileClass::Binary(BinaryEvidence::ScatteredNuls));
        assert!(d.looks_binary);

        for name in ["utf16le-bom.txt", "utf16le-no-bom.txt"] {
            let bytes = input_rule_fixture(name);
            let d = detect(&bytes, true);
            assert_eq!(d.codec.enc, Encoding::Utf16Le, "{name}");
            assert_eq!(d.class, FileClass::Utf16Text, "{name}");
            assert!(!d.looks_binary, "{name}");
        }

        let elf = input_rule_fixture("elf-header.bin");
        let d = detect(&elf, true);
        assert_eq!(
            d.class,
            FileClass::Binary(BinaryEvidence::Magic("ELF executable header"))
        );

        let pe = input_rule_fixture("pe-header.bin");
        let d = detect(&pe, true);
        assert_eq!(
            d.class,
            FileClass::Binary(BinaryEvidence::Magic("PE executable header"))
        );

        let sparse = input_rule_fixture("sparse-hole.dat");
        let d = detect(&sparse, true);
        assert_eq!(
            d.class,
            FileClass::Binary(BinaryEvidence::NulRunsNotPadding)
        );

        for name in ["invalid-start.txt", "invalid-middle.txt", "invalid-end.txt"] {
            let bytes = input_rule_fixture(name);
            let d = detect(&bytes, true);
            assert_eq!(d.codec.enc, Encoding::Utf8, "{name}");
            assert_eq!(d.class, FileClass::Text, "{name}");
            assert!(!d.looks_binary, "{name}");
        }
    }

    #[test]
    fn adversarial_shapes_stay_binary() {
        let zero = input_rule_fixture("zero-region.bin");
        let d = detect(&zero, true);
        assert_eq!(
            d.class,
            FileClass::Binary(BinaryEvidence::NulRunsNotPadding)
        );
        assert!(d.looks_binary);

        let archive = input_rule_fixture("archive-nuls.zip");
        let d = detect(&archive, true);
        assert_eq!(
            d.class,
            FileClass::Binary(BinaryEvidence::Magic("ZIP archive header"))
        );
        assert!(d.looks_binary);

        let cjk = input_rule_fixture("utf16-cjk-no-bom.txt");
        let enc = detect_encoding(&cjk, true).0;
        assert!(
            enc.is_single_byte(),
            "the fixture is meant to show UTF-16 misdetected as single-byte, got {enc:?}"
        );
        let d = detect(&cjk, true);
        assert_eq!(d.class, FileClass::Binary(BinaryEvidence::ScatteredNuls));
        assert!(d.looks_binary);
    }

    #[test]
    fn classification_reads_only_the_first_64_kib_window() {
        let padded = input_rule_fixture("padded-export.txt");
        let mut bytes = padded[..70 * 1024].to_vec();
        bytes.extend(std::iter::repeat_n(0x01, 8192));
        let d = detect(&bytes, true);
        assert_eq!(
            d.class,
            FileClass::PaddedText {
                run_bytes: 31,
                stride: 80
            }
        );
        assert!(!d.looks_binary);
    }

    #[cfg(unix)]
    #[test]
    fn a_non_utf8_path_fixture_is_plain_text_when_the_filesystem_allows_it() {
        use std::ffi::OsString;
        use std::os::unix::ffi::OsStringExt;
        let dir = tempfile::tempdir().unwrap();
        let name = OsString::from_vec(b"non-utf8-\xFF.txt".to_vec());
        let path = dir.path().join(name);
        let contents = b"plain text behind a non-UTF-8 name\n";
        match std::fs::write(&path, contents) {
            Ok(()) => {
                let bytes = std::fs::read(&path).unwrap();
                assert_eq!(bytes, contents);
                let d = detect(&bytes, true);
                assert_eq!(d.class, FileClass::Text);
                assert!(!d.looks_binary);
            }
            Err(e) if e.raw_os_error() == Some(92) => {
                // macOS APFS refuses names that are not valid UTF-8; Linux filesystems keep them.
            }
            Err(e) => panic!("write {}: {e}", path.display()),
        }
    }

    #[test]
    fn utf16_newline_alignment() {
        let c = Codec::new(Encoding::Utf16Le, NlByte::Lf, 0);
        // U+0A0A ("\n\n" bytes) is not a newline; a real newline follows.
        let bytes = [0x0A, 0x0A, 0x41, 0x00, 0x0A, 0x00];
        assert_eq!(c.find_nl(&bytes, 0), Some(4));
        assert_eq!(c.count_nl(&bytes, 0), 1);
        assert_eq!(c.rfind_nl(&bytes, 0), Some(4));
        let be = Codec::new(Encoding::Utf16Be, NlByte::Lf, 0);
        let bytes = [0x0A, 0x0A, 0x00, 0x41, 0x00, 0x0A];
        assert_eq!(be.find_nl(&bytes, 0), Some(4));
        assert_eq!(be.count_nl(&bytes, 0), 1);
    }

    #[test]
    fn decode_invalid_never_panics() {
        let c = Codec::utf8();
        let bytes = [0xFF, 0xC3, b'a', 0xE2, 0x82];
        let mut i = 0;
        let mut out = Vec::new();
        while i < bytes.len() {
            let (ch, l) = c.decode_char(&bytes[i..]);
            out.push(ch);
            i += l;
        }
        assert_eq!(
            out,
            vec![REPLACEMENT, REPLACEMENT, 'a', REPLACEMENT, REPLACEMENT]
        );
        let u16c = Codec::new(Encoding::Utf16Le, NlByte::Lf, 0);
        assert_eq!(
            u16c.decode_char(&[0x00, 0xD8, 0x41, 0x00]),
            (REPLACEMENT, 2)
        );
        assert_eq!(u16c.decode_char(&[0x3D, 0xD8, 0x00, 0xDE]), ('😀', 4));
        assert_eq!(u16c.decode_char(&[0x41]), (REPLACEMENT, 1));
    }

    #[test]
    fn prev_char_and_snap() {
        let c = Codec::utf8();
        let s = "aé😀".as_bytes();
        assert_eq!(c.prev_char_len(s), 4);
        assert_eq!(c.prev_char_len(&s[..3]), 2);
        assert_eq!(c.snap_forward(&s[4..]), 3);
        assert_eq!(c.snap_forward(&s[3..]), 0);
    }

    #[test]
    fn single_byte_roundtrip() {
        let c = Codec::new(Encoding::Windows1251, NlByte::Lf, 0);
        let bytes = c.encode("Привет, мир!");
        assert_eq!(c.decode_lossy(&bytes), "Привет, мир!");
        assert!(!c.can_encode("日本"));
    }

    fn mb(enc: Encoding) -> Codec {
        Codec::new(enc, NlByte::Lf, 0)
    }

    #[test]
    fn gbk_roundtrip_and_unmappable() {
        let c = mb(Encoding::Gbk);
        let text = "2024-05-01 10:00:00 INFO 用户登录成功：张三\n错误码：无法连接数据库\n";
        let bytes = c.encode(text);
        assert_eq!(c.decode_lossy(&bytes), text);
        assert!(c.can_encode(text));
        assert_eq!(bytes, encoding_rs::GBK.encode(text).0.as_ref());
        // GB2312's hanzi are the same bytes in GBK.
        assert_eq!(c.encode("中文"), vec![0xD6, 0xD0, 0xCE, 0xC4]);
        assert_eq!(c.decode_lossy(&[0xD6, 0xD0, 0xCE, 0xC4]), "中文");
        // The euro sign is the single byte 0x80 in GBK.
        assert_eq!(c.encode("€"), vec![0x80]);
        assert_eq!(c.decode_lossy(&[0x80]), "€");
        assert!(!c.can_encode("😀"));
        assert_eq!(c.encode("A😀B"), b"A?B");
    }

    #[test]
    fn gb18030_roundtrip_includes_four_byte_characters() {
        let c = mb(Encoding::Gb18030);
        let text = "中文日志：用户登录成功 😀\n";
        let bytes = c.encode(text);
        assert!(bytes.len() > text.chars().filter(|c| !c.is_ascii()).count());
        assert_eq!(c.decode_lossy(&bytes), text);
        assert!(c.can_encode(text));
        assert_eq!(c.encode("中文"), vec![0xD6, 0xD0, 0xCE, 0xC4]);
        // U+1F600 is four bytes in GB18030.
        let emoji = c.encode("😀");
        assert_eq!(emoji.len(), 4);
        assert_eq!(c.decode_char(&emoji), ('😀', 4));
    }

    #[test]
    fn big5_roundtrip_and_unmappable() {
        let c = mb(Encoding::Big5);
        let text = "繁體中文測試：使用者登入成功\n";
        let bytes = c.encode(text);
        assert_eq!(c.decode_lossy(&bytes), text);
        assert!(c.can_encode(text));
        assert_eq!(c.encode("中"), vec![0xA4, 0xA4]);
        assert!(!c.can_encode("😀"));
        assert_eq!(c.encode("A😀B"), b"A?B");
        // One Big5 pair that stands for a letter with a combining tone mark.
        let pair = [0x88, 0x62];
        assert_eq!(c.decode_lossy(&pair), "Ê\u{0304}");
        assert_eq!(c.decode_char(&pair), ('Ê', 2));
        assert_eq!(c.char_len(&pair), 2);
        assert!(c.emits_two_chars(&pair));
        assert_eq!(c.prev_char_len(&[b'A', 0x88, 0x62]), 2);
    }

    /// Shift-JIS and EUC-KR write what their code pages hold and a question mark for the rest, like
    /// the Chinese pages do. The byte checks are the pairs a byte-wise scan gets wrong: both pages
    /// trail with printable ASCII, so a separator, a letter or a quote can sit inside a character.
    #[test]
    fn shift_jis_and_euc_kr_roundtrip_and_unmappable() {
        let sjis = mb(Encoding::ShiftJis);
        let text = "2024-05-01 10:00:00 INFO ユーザーがログインしました。\nエラー: 接続がタイムアウトしました。\n";
        let bytes = sjis.encode(text);
        assert_eq!(sjis.decode_lossy(&bytes), text);
        assert!(sjis.can_encode(text));
        assert_eq!(sjis.encode("あ"), vec![0x82, 0xA0]);
        // A backslash is the second byte of a character in some rows and its own character in
        // others, because an unassigned pair gives its second byte back.
        assert_eq!(sjis.char_len(&[0x81, 0x5C]), 2);
        assert_eq!(sjis.char_len(&[0x82, 0x5C]), 1);
        assert_eq!(sjis.decode_char(&[0x82, 0x5C]), (REPLACEMENT, 1));
        assert_eq!(sjis.decode_char(&[b'A', 0x5C]), ('A', 1));
        // An anchor is a byte the decoder never reads as a second byte, which is more than the
        // standard's trail range: 0x7F is an anchor, 0xFD and 0xFF are not.
        assert!(!Encoding::ShiftJis.is_anchor_byte(0x5C));
        assert!(Encoding::ShiftJis.is_anchor_byte(0x2F));
        assert!(Encoding::ShiftJis.is_anchor_byte(0x7F));
        assert!(!Encoding::ShiftJis.is_anchor_byte(0xFD));
        assert!(!Encoding::ShiftJis.is_anchor_byte(0xFF));
        assert!(!sjis.can_encode("😀"));
        assert_eq!(sjis.encode("A😀B"), b"A?B");
        // A lead byte with no room for its trail is one character, not a swallowed neighbour.
        assert_eq!(sjis.char_len(&[0x82]), 1);
        assert_eq!(sjis.char_len(&[0x82, b' ']), 1);

        let euc = mb(Encoding::EucKr);
        let ko = "2024-05-01 10:00:00 INFO 사용자가 로그인했습니다.\n오류: 연결 시간이 초과되었습니다.\n";
        let bytes = euc.encode(ko);
        assert_eq!(euc.decode_lossy(&bytes), ko);
        assert!(euc.can_encode(ko));
        // 가 is B0 A1, the first syllable of KS X 1001 row 16.
        assert_eq!(euc.encode("가"), vec![0xB0, 0xA1]);
        // The page is the Windows-949 superset, whose trail bytes include ASCII letters: B0 41 is one
        // syllable, not a broken character followed by an A. Treating 0x41 as a boundary here cuts
        // Korean text in half, which is why the lengths come from the decoder and not from the table
        // in the standard.
        assert_eq!(euc.char_len(&[0xB0, 0x41]), 2);
        assert_eq!(euc.decode_char(&[0xB0, 0x41]), ('캚', 2));
        assert_eq!(euc.decode_char(&[0xB0, 0x21]), (REPLACEMENT, 1));
        assert_eq!(euc.prev_char_len(&[b'A', 0xB0, 0xA1]), 2);
        assert_eq!(euc.prev_char_len(&[b'A', 0xB0, 0x41]), 2);
        assert_eq!(euc.prev_char_len(&[b'A', 0xB0, 0x21]), 1);
        assert!(!Encoding::EucKr.is_anchor_byte(0x41));
        assert!(Encoding::EucKr.is_anchor_byte(0x40));
        assert!(Encoding::EucKr.is_anchor_byte(0x5B));
        assert!(!Encoding::EucKr.is_anchor_byte(0xFF));
        assert_eq!(euc.encode("A😀B"), b"A?B");
    }

    /// The tables come from encoding_rs except for Latin-1, which is the byte value. Comparing each
    /// page with the reference decoder is what keeps the hand-written one honest, in both
    /// directions, because a page that cannot be written back loses text silently on save.
    #[test]
    fn single_byte_pages_match_their_reference_tables() {
        for (enc, rs) in [
            (Encoding::Windows1252, encoding_rs::WINDOWS_1252),
            (Encoding::Windows1251, encoding_rs::WINDOWS_1251),
            (Encoding::Koi8R, encoding_rs::KOI8_R),
            (Encoding::Windows1254, encoding_rs::WINDOWS_1254),
        ] {
            let c = Codec::new(enc, NlByte::Lf, 0);
            assert!(enc.is_single_byte(), "{enc:?}");
            assert!(!enc.is_multibyte(), "{enc:?}");
            for b in 0u16..=255 {
                let byte = [b as u8];
                let (want, _) = rs.decode_without_bom_handling(&byte);
                let (got, l) = c.decode_char(&byte);
                assert_eq!(l, 1, "{enc:?} {byte:02X?}");
                assert_eq!(
                    got,
                    want.chars().next().unwrap_or(REPLACEMENT),
                    "{enc:?} {byte:02X?}"
                );
                if got != REPLACEMENT {
                    assert_eq!(c.encode(&got.to_string()), byte.to_vec(), "{enc:?} {got:?}");
                }
            }
        }
        // encoding_rs has no ISO-8859-1 to compare against — the WHATWG spec folds that name into
        // windows-1252 — so the page is checked against what defines it: the byte is the code point.
        let c = Codec::new(Encoding::Latin1, NlByte::Lf, 0);
        for b in 0u16..=255 {
            let byte = [b as u8];
            let (got, l) = c.decode_char(&byte);
            assert_eq!((got, l), (char::from(b as u8), 1), "{byte:02X?}");
            assert_eq!(c.encode(&got.to_string()), byte.to_vec(), "{got:?}");
        }
        // Which is exactly where the two differ, and why both are offered: a file that says
        // ISO-8859-1 holding 0x80 means a control character, not the euro sign.
        assert_eq!(c.decode_char(&[0x80]), ('\u{80}', 1));
        assert_eq!(
            Codec::new(Encoding::Windows1252, NlByte::Lf, 0).decode_char(&[0x80]),
            ('€', 1)
        );
    }

    #[test]
    fn multibyte_lengths_walk_like_the_decoder() {
        let samples = [
            (Encoding::Gbk, "abc 中文，标点。\r\n第二行：123"),
            (Encoding::Gb18030, "中文 😀 混合 ascii\n结束"),
            (Encoding::Big5, "abc 繁體中文，標點。\r\n第二行：123"),
            (Encoding::ShiftJis, "abc 日本語のテキスト\r\n2 行目 123"),
            (Encoding::EucKr, "abc 한국어 텍스트\r\n두 줄 123"),
        ];
        for (enc, text) in samples {
            let c = mb(enc);
            let bytes = c.encode(text);
            assert_eq!(c.decode_lossy(&bytes), text, "{enc:?}");
            let mut i = 0;
            let mut walked = String::new();
            let mut lens = Vec::new();
            let mut boundaries = vec![0usize];
            while i < bytes.len() {
                let (ch, l) = c.decode_char(&bytes[i..]);
                assert!(l >= 1 && i + l <= bytes.len(), "{enc:?} at {i}");
                walked.push(ch);
                lens.push(l);
                i += l;
                boundaries.push(i);
            }
            assert_eq!(i, bytes.len());
            assert_eq!(walked, text, "{enc:?}");
            for (k, &off) in boundaries.iter().enumerate().skip(1) {
                let from = off.saturating_sub(4);
                assert_eq!(
                    c.prev_char_len(&bytes[from..off]),
                    lens[k - 1],
                    "{enc:?} at {off}"
                );
            }
        }
    }

    #[test]
    fn multibyte_malformed_sequences_match_encoding_rs() {
        // Every two-byte input, valid or not: walking with decode_char must give what
        // encoding_rs decodes, and the lengths must cover the input exactly.
        for enc in [
            Encoding::Gbk,
            Encoding::Gb18030,
            Encoding::Big5,
            Encoding::ShiftJis,
            Encoding::EucKr,
        ] {
            let c = mb(enc);
            let rs = enc.multibyte_rs().unwrap();
            for b0 in 0u16..=255 {
                for b1 in 0u16..=255 {
                    let data = [b0 as u8, b1 as u8];
                    let (want, _) = rs.decode_without_bom_handling(&data);
                    let mut i = 0;
                    let mut got = String::new();
                    let mut steps = 0;
                    while i < data.len() {
                        let (ch, l) = c.decode_char(&data[i..]);
                        assert!(l >= 1 && i + l <= data.len(), "{enc:?} {data:02X?} at {i}");
                        got.push(ch);
                        i += l;
                        steps += 1;
                        assert!(steps <= 2);
                    }
                    if enc == Encoding::Big5 && c.emits_two_chars(&data) {
                        // The pair is one sequence that decodes to two characters; the walk
                        // yields the first (the second is a zero-width combining mark).
                        assert_eq!(
                            got.chars().next(),
                            want.chars().next(),
                            "{enc:?} {data:02X?}"
                        );
                    } else {
                        assert_eq!(got, want, "{enc:?} {data:02X?}");
                    }
                }
            }
        }
        // Malformed GB18030 four-byte forms.
        let c = mb(Encoding::Gb18030);
        assert_eq!(c.decode_char(&[0x81, 0x30, 0x41]), (REPLACEMENT, 1));
        assert_eq!(c.decode_lossy(&[0x81, 0x30, 0x41]), "\u{FFFD}0A");
        assert_eq!(c.decode_char(&[0x81, 0x30, 0x81, 0x41]), (REPLACEMENT, 1));
        let odd = [0x81, 0x30, 0x81, 0x41];
        assert_eq!(
            c.decode_lossy(&odd),
            encoding_rs::GB18030.decode_without_bom_handling(&odd).0
        );
        assert_eq!(c.decode_char(&[0x81, 0x30, 0x81, 0x30]), ('\u{0080}', 4));
        assert_eq!(c.decode_char(&[0xFE, 0x39, 0xFE, 0x39]), (REPLACEMENT, 4));
        assert_eq!(c.decode_char(&[0xD6, 0xFF]), (REPLACEMENT, 2));
        assert_eq!(c.decode_char(&[0xD6, 0x7F]), (REPLACEMENT, 1));
        // A truncated sequence at the end of the file is one replacement character.
        assert_eq!(c.decode_char(&[0xD6]), (REPLACEMENT, 1));
        assert_eq!(c.decode_char(&[0xD6, 0x30]), (REPLACEMENT, 2));
        assert_eq!(c.decode_char(&[0xD6, 0x30, 0x81]), (REPLACEMENT, 3));
    }

    #[test]
    fn prev_char_handles_ascii_trails_and_bad_high_trails() {
        let gbk = mb(Encoding::Gbk);
        // 0x81 0x41 is one GBK character whose trail byte is the ASCII letter A.
        let data = [b'A', 0x81, 0x41, b'B'];
        assert_eq!(gbk.char_len(&data[1..]), 2);
        assert_eq!(gbk.prev_char_len(&data[..3]), 2);
        assert_eq!(gbk.prev_char_len(&data[..4]), 1);
        let big5 = mb(Encoding::Big5);
        // 一 is A4 40 in Big5: the trail byte '@' is printable ASCII.
        let pair = [0xA4, 0x40];
        assert_eq!(big5.decode_lossy(&pair), "一");
        assert_eq!(big5.prev_char_len(&[b'A', 0xA4, 0x40]), 2);
        // A lead byte followed by an invalid high trail byte is one replacement character.
        for bad in [0x80, 0xA0, 0xFF] {
            assert_eq!(big5.char_len(&[0x81, bad]), 2);
            assert_eq!(big5.prev_char_len(&[b'A', 0x81, bad]), 2);
        }
        // A lead byte followed by an invalid ASCII byte takes only the lead; the ASCII byte
        // after it is a character of its own.
        assert_eq!(big5.prev_char_len(&[b'A', 0x81, b' ']), 1);
        assert_eq!(gbk.prev_char_len(&[b'A', 0x81, b' ']), 1);
    }

    #[test]
    fn detects_chinese_encodings() {
        let gbk_text = "2024-05-01 10:00:00 INFO 用户登录成功，正在处理订单。\n2024-05-01 10:00:01 WARN 数据库连接超时，请稍后重试。\n";
        let gbk = encoding_rs::GBK.encode(gbk_text).0.into_owned();
        assert_eq!(detect_encoding(&gbk, true).0, Encoding::Gbk);
        let big5_text = "2024-05-01 10:00:00 INFO 使用者登入成功，系統正在處理訂單。\n2024-05-01 10:00:01 WARN 資料庫連線逾時，請稍後重試。\n";
        let big5 = encoding_rs::BIG5.encode(big5_text).0.into_owned();
        assert_eq!(detect_encoding(&big5, true).0, Encoding::Big5);
        let gb_text = "中文日志：用户登录成功 😀\n";
        let gb = encoding_rs::GB18030.encode(gb_text).0.into_owned();
        assert_eq!(detect_encoding(&gb, true).0, Encoding::Gb18030);
    }

    #[test]
    fn detects_short_chinese_logs() {
        // Logs much shorter than the 1 MB sample still get their encoding right.
        for s in [
            "中文\n",
            "用户登录成功\n",
            "错误：连接超时\n",
            "2024-05-01 10:00:00 INFO 用户登录成功\n",
            "2024-05-01 10:00:00 ERROR 数据库连接失败，请检查网络设置。\n",
            "系统启动完成\n正在加载配置文件...\n加载成功\n",
        ] {
            let bytes = encoding_rs::GBK.encode(s).0.into_owned();
            assert_eq!(detect_encoding(&bytes, true).0, Encoding::Gbk, "{s:?}");
        }
        for s in ["使用者登入成功\n", "繁體中文\n", "錯誤：連線逾時\n"] {
            let bytes = encoding_rs::BIG5.encode(s).0.into_owned();
            assert_eq!(detect_encoding(&bytes, true).0, Encoding::Big5, "{s:?}");
        }
    }

    #[test]
    fn detects_japanese_and_korean_logs() {
        let long = "2024-05-01 10:00:00 INFO ユーザーがログインしました。\n2024-05-01 10:00:01 WARN データベースへの接続がタイムアウトしました。もう一度お試しください。\n";
        let bytes = encoding_rs::SHIFT_JIS.encode(long).0.into_owned();
        assert_eq!(detect_encoding(&bytes, true).0, Encoding::ShiftJis);
        let short = [
            "ユーザーがログインしました\n",
            "エラー: 接続がタイムアウト\n",
        ];
        for s in short {
            let bytes = encoding_rs::SHIFT_JIS.encode(s).0.into_owned();
            assert_eq!(detect_encoding(&bytes, true).0, Encoding::ShiftJis, "{s:?}");
        }
        // A sample too short to show the shape of a language keeps the code-page fallback, which is
        // the trade the detector makes deliberately rather than guess Japanese from three bytes.
        let title = encoding_rs::SHIFT_JIS.encode("日本語\n").0.into_owned();
        assert!(
            detect_encoding(&title, true).0.is_single_byte(),
            "a title-length sample is not evidence of Japanese"
        );
        let long = "2024-05-01 10:00:00 INFO 사용자가 로그인했습니다.\n2024-05-01 10:00:01 WARN 데이터베이스 연결 시간이 초과되었습니다. 잠시 후 다시 시도하십시오.\n";
        let bytes = encoding_rs::EUC_KR.encode(long).0.into_owned();
        assert_eq!(detect_encoding(&bytes, true).0, Encoding::EucKr);
        for s in [
            "한국어\n",
            "사용자가 로그인했습니다\n",
            "오류: 연결 시간 초과\n",
        ] {
            let bytes = encoding_rs::EUC_KR.encode(s).0.into_owned();
            assert_eq!(detect_encoding(&bytes, true).0, Encoding::EucKr, "{s:?}");
        }
    }

    /// A Japanese or Korean guess is only worth taking when it beats the code-page fallback, so the
    /// fallback keeps its own territory: French and German text is not Japanese, and the two new
    /// single-byte pages are never guessed at all. chardetng has no KOI8-R or Windows-1254 candidate
    /// to offer, so a file in one of them arrives as one of the pages that can be chosen from the
    /// reopen menu, which says the same thing about its own bytes.
    #[test]
    fn western_and_unguessed_text_stays_out_of_japanese() {
        let fr = "2024-05-01 10:00:00 INFO L'utilisateur s'est connecté avec succès.\n2024-05-01 10:00:01 ERREUR Délai de connexion à la base de données dépassé, réessayez plus tard.\n";
        let de = "2024-05-01 10:00:00 INFO Der Benutzer hat sich erfolgreich angemeldet.\n2024-05-01 10:00:01 FEHLER Zeitüberschreitung bei der Datenbankverbindung, versuchen Sie es später erneut.\n";
        for s in [fr, de] {
            let bytes = encoding_rs::WINDOWS_1252.encode(s).0.into_owned();
            let got = detect_encoding(&bytes, true).0;
            assert_ne!(got, Encoding::ShiftJis, "{s:?} read as Japanese");
            assert_ne!(got, Encoding::EucKr, "{s:?} read as Korean");
            assert!(got.is_single_byte(), "{s:?} → {got:?}");
        }
        let ru = "2024-05-01 10:00:00 INFO Пользователь успешно вошёл в систему.\n2024-05-01 10:00:01 ПРЕДУПРЕЖДЕНИЕ Тайм-аут подключения к базе данных, повторите позже.\n";
        let bytes = encoding_rs::KOI8_R.encode(ru).0.into_owned();
        let got = detect_encoding(&bytes, true).0;
        assert!(
            !matches!(got, Encoding::Koi8R | Encoding::ShiftJis | Encoding::EucKr),
            "KOI8-R is chosen by hand, and this said {got:?}"
        );
        assert!(got.is_single_byte());
    }

    #[test]
    fn a_utf32_mark_is_not_read_as_utf16_text() {
        // UTF-32LE with its mark: the last two zero bytes belong to the mark, not to a character.
        let mut bytes = vec![0xFF, 0xFE, 0x00, 0x00];
        for c in "hello world\n".chars() {
            bytes.extend((c as u32).to_le_bytes());
        }
        let d = detect(&bytes, true);
        assert_eq!(d.codec.bom_len, 4);
        assert_eq!(d.codec.enc, Encoding::Utf16Le);
        assert!(d.looks_binary, "shown as text it would be half empty boxes");
        let mut be = vec![0x00, 0x00, 0xFE, 0xFF];
        be.extend(b"h\0\0\0");
        let d = detect(&be, true);
        assert_eq!((d.codec.enc, d.codec.bom_len), (Encoding::Utf16Be, 4));
        assert!(d.looks_binary);
        // A real UTF-16LE file, whose mark is two bytes, is still text.
        let mut utf16 = vec![0xFF, 0xFE];
        for c in "hello world\n".encode_utf16() {
            utf16.extend(c.to_le_bytes());
        }
        let d = detect(&utf16, true);
        assert_eq!((d.codec.enc, d.codec.bom_len), (Encoding::Utf16Le, 2));
        assert!(!d.looks_binary);
    }

    /// A file in a legacy code page read as UTF-8 is the mojibake a reader blames on their own data,
    /// because every character above ASCII comes out a mark. The count is that same fact in one
    /// number, which is what lets the status bar say it beside the name of the encoding.
    #[test]
    fn the_count_of_undecodable_sequences_names_a_wrong_encoding() {
        // "中文" in GBK, with a line ending after it so no sequence is cut by the sample.
        let gbk = [0xD6u8, 0xD0, 0xCE, 0xC4, b'\n'];
        let (utf8, as_gbk) = (Codec::utf8(), Codec::new(Encoding::Gbk, NlByte::Lf, 0));
        assert_eq!(
            as_gbk.undecoded(&gbk),
            0,
            "the right encoding has nothing to report"
        );
        assert_eq!(
            utf8.undecoded(&gbk),
            4,
            "the wrong one marks every byte of both characters"
        );
        assert_eq!(
            utf8.decode_lossy(&gbk).matches('\u{fffd}').count(),
            4,
            "the count is of the marks the text actually shows"
        );
        // Text that really is UTF-8 is never reported, however much of it there is.
        let cjk = "2026-12-24 INFO 中文与日本語\n".repeat(64).into_bytes();
        assert_eq!(utf8.undecoded(&cjk), 0, "valid UTF-8 is valid however long");
        // A character the sample happens to end inside is unfinished rather than broken, which is
        // what lets a large file be judged from its head alone.
        assert_eq!(
            utf8.undecoded(&[0xE4u8, 0xB8]),
            0,
            "a tail is not a damaged byte"
        );
        // And one bad sequence counts once, not once per way of misreading it.
        assert_eq!(
            utf8.undecoded(&[0xF0u8, 0x9F, 0x98, 0x00, b'a']),
            1,
            "one bad sequence, one mark"
        );
    }
}
