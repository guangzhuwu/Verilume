//! Generates the test corpus used for benchmarks and manual testing.
//!
//! ```text
//! gen-testfiles [--out DIR] [--only a,b,...] [--skip-big] [--force]
//! ```
//! Files: random-lines-1g.txt, random-lines-10g.txt, jsonl-1g.jsonl, jsonl-10g.jsonl,
//! single-line-2g.txt, utf16le.txt, cp1251.txt, binary.bin, mixed-eol.txt, short-lines-100m.txt
//! and a handful of small edge cases; random-lines-50g.txt and jsonl-50g.jsonl come only with
//! `--only random-lines-50g` and `--only jsonl-50g`. Every file comes from a fixed seed, so the
//! same command makes the same bytes on any machine.

use std::fs::File;
use std::io::{self, BufWriter, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::Instant;

const GIB: u64 = 1024 * 1024 * 1024;
const MIB: u64 = 1024 * 1024;

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        // wyrand
        self.0 = self.0.wrapping_add(0xa076_1d64_78bd_642f);
        let t = (self.0 as u128).wrapping_mul((self.0 ^ 0xe703_7ed1_a0b4_28db) as u128);
        ((t >> 64) ^ t) as u64
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

const WORDS: &[&str] = &[
    "alpha",
    "bravo",
    "charlie",
    "delta",
    "echo",
    "foxtrot",
    "golf",
    "hotel",
    "india",
    "juliet",
    "kilo",
    "lima",
    "mike",
    "november",
    "oscar",
    "papa",
    "quebec",
    "romeo",
    "sierra",
    "tango",
    "uniform",
    "victor",
    "whiskey",
    "xray",
    "yankee",
    "zulu",
    "request",
    "response",
    "error",
    "timeout",
    "connection",
    "database",
    "session",
    "user",
    "payload",
    "checksum",
    "retry",
    "latency",
    "cache",
    "miss",
    "hit",
    "worker",
    "thread",
    "queue",
    "socket",
    "buffer",
    "index",
];
const LEVELS: &[&str] = &["INFO", "DEBUG", "WARN", "ERROR", "TRACE"];
const RU_WORDS: &[&str] = &[
    "привет",
    "мир",
    "строка",
    "файл",
    "данные",
    "ошибка",
    "пользователь",
    "сервер",
    "запрос",
    "ответ",
    "время",
    "журнал",
    "проверка",
    "система",
    "память",
    "поиск",
    "замена",
    "текст",
];

// The JSONL corpus: one fixed seed for every size, so jsonl-1g.jsonl is the head of jsonl-10g.
const JSONL_SEED: u64 = 0x20_26_11_03;
const SVCS: &[&str] = &["gateway", "auth", "billing", "search", "cart", "mailer"];
// MSGS[0] carries both words the default bench patterns look for.
const MSGS: &[&str] = &[
    "upstream timeout while waiting for connection",
    "connection reset by peer during response write",
    "cache miss, reading from the primary shard",
    "retry scheduled after the backoff window",
    "request served from the edge cache",
    "checksum mismatch while streaming payload",
    "worker queue depth above the soft limit",
];
// About one line in 4096 (0.02%) keeps a multi-byte message for the codec path.
const MSGS_UTF8: &[&str] = &[
    "超时：等待上游连接时被对端重置",
    "соединение сброшено до конца ответа",
];

fn write_until(path: &Path, target: u64, mut fill: impl FnMut(&mut Vec<u8>)) -> io::Result<u64> {
    let mut w = BufWriter::with_capacity(8 * MIB as usize, File::create(path)?);
    let mut buf = Vec::with_capacity(9 * MIB as usize);
    let mut written = 0u64;
    while written < target {
        buf.clear();
        while (buf.len() as u64) < 8 * MIB && written + (buf.len() as u64) < target {
            fill(&mut buf);
        }
        w.write_all(&buf)?;
        written += buf.len() as u64;
    }
    w.flush()?;
    Ok(written)
}

fn log_line(rng: &mut Rng, line_no: &mut u64, buf: &mut Vec<u8>, eol: &[u8]) {
    *line_no += 1;
    let secs = *line_no % 86_400;
    let _ = write!(
        buf,
        "2026-10-{:02} {:02}:{:02}:{:02}.{:03} [{}] id={} ",
        1 + (*line_no / 86_400) % 28,
        secs / 3600,
        (secs / 60) % 60,
        secs % 60,
        rng.below(1000),
        LEVELS[rng.below(LEVELS.len() as u64) as usize],
        rng.below(1_000_000)
    );
    let n = rng.below(24);
    for i in 0..n {
        if i > 0 {
            buf.push(b' ');
        }
        buf.extend_from_slice(WORDS[rng.below(WORDS.len() as u64) as usize].as_bytes());
    }
    buf.extend_from_slice(eol);
}

fn gen_random_lines(path: &Path, size: u64) -> io::Result<u64> {
    let mut rng = Rng(size);
    let mut line_no = 0;
    write_until(path, size, |b| log_line(&mut rng, &mut line_no, b, b"\n"))
}

/// The wall clock of a JSONL record, started at 2026-11-03T00:00:00.000Z and moved forward a
/// fraction of a second per line. Calendar fields are carried, not derived, so a line costs no
/// walk over the months even in the 50 GB file.
struct Clock {
    year: u32,
    month: u32,
    day: u32,
    day_ms: u64,
}

impl Clock {
    fn new() -> Self {
        Clock {
            year: 2026,
            month: 11,
            day: 3,
            day_ms: 0,
        }
    }

    fn tick(&mut self, add_ms: u64) {
        self.day_ms += add_ms;
        while self.day_ms >= 86_400_000 {
            self.day_ms -= 86_400_000;
            self.day += 1;
            if self.day > days_in(self.month, self.year) {
                self.day = 1;
                self.month += 1;
                if self.month > 12 {
                    self.month = 1;
                    self.year += 1;
                }
            }
        }
    }
}

fn days_in(month: u32, year: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ => {
            if year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400)) {
                29
            } else {
                28
            }
        }
    }
}

/// One record, ~150-200 bytes, with the keys in the order the tooling reads them.
fn jsonl_line(rng: &mut Rng, clock: &mut Clock, buf: &mut Vec<u8>) {
    clock.tick(120 + rng.below(900));
    let svc = SVCS[rng.below(SVCS.len() as u64) as usize];
    let level = match rng.below(100) {
        0..=77 => "INFO",
        78..=85 => "WARN",
        86..=92 => "ERROR",
        93..=97 => "DEBUG",
        _ => "TRACE",
    };
    let msg = if rng.below(4096) == 0 {
        MSGS_UTF8[rng.below(MSGS_UTF8.len() as u64) as usize]
    } else {
        MSGS[rng.below(MSGS.len() as u64) as usize]
    };
    let req = rng.below(1 << 32);
    let pod = rng.below(1 << 12);
    let latency = if rng.below(20) == 0 {
        1_000 + rng.below(4_000)
    } else {
        1 + rng.below(900)
    };
    let bytes = 200 + rng.below(65_000);
    let (year, month, day) = (clock.year, clock.month, clock.day);
    let hh = clock.day_ms / 3_600_000;
    let mi = (clock.day_ms / 60_000) % 60;
    let se = (clock.day_ms / 1_000) % 60;
    let ml = clock.day_ms % 1_000;
    let _ = writeln!(
        buf,
        "{{\"ts\":\"{year}-{month:02}-{day:02}T{hh:02}:{mi:02}:{se:02}.{ml:03}Z\",\
         \"level\":\"{level}\",\"svc\":\"{svc}\",\"pod\":\"{svc}-{pod:03x}\",\
         \"req_id\":\"{req:08x}\",\"latency_ms\":{latency},\"bytes\":{bytes},\
         \"msg\":\"{msg}\"}}"
    );
}

fn gen_jsonl(path: &Path, size: u64) -> io::Result<u64> {
    let mut rng = Rng(JSONL_SEED);
    let mut clock = Clock::new();
    write_until(path, size, |b| jsonl_line(&mut rng, &mut clock, b))
}

fn gen_single_line(path: &Path, size: u64) -> io::Result<u64> {
    const B64: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut rng = Rng(7);
    let mut chunk = vec![0u8; 4 * MIB as usize];
    for c in chunk.iter_mut() {
        *c = B64[rng.below(64) as usize];
    }
    // Put a findable marker roughly in the middle.
    let marker = b"NEEDLE_IN_THE_HAYSTACK";
    let mut w = BufWriter::with_capacity(8 * MIB as usize, File::create(path)?);
    let mut written = 0u64;
    while written < size {
        let n = (size - written).min(chunk.len() as u64) as usize;
        if written <= size / 2 && size / 2 < written + n as u64 {
            let at = (size / 2 - written) as usize;
            let mut c = chunk[..n].to_vec();
            let end = (at + marker.len()).min(n);
            c[at..end].copy_from_slice(&marker[..end - at]);
            w.write_all(&c)?;
        } else {
            w.write_all(&chunk[..n])?;
        }
        written += n as u64;
    }
    w.flush()?;
    Ok(written)
}

fn gen_utf16le(path: &Path, size: u64) -> io::Result<u64> {
    let mut rng = Rng(16);
    let mut first = true;
    let mut n = 0u64;
    write_until(path, size, |b| {
        if first {
            b.extend_from_slice(&[0xFF, 0xFE]);
            first = false;
        }
        n += 1;
        let mut s = format!("{n:08} ");
        for _ in 0..rng.below(12) {
            if rng.below(2) == 0 {
                s.push_str(RU_WORDS[rng.below(RU_WORDS.len() as u64) as usize]);
            } else {
                s.push_str(WORDS[rng.below(WORDS.len() as u64) as usize]);
            }
            s.push(' ');
        }
        if n.is_multiple_of(1000) {
            s.push_str("😀 ");
        }
        s.push_str("\r\n");
        b.extend(s.encode_utf16().flat_map(|u| u.to_le_bytes()));
    })
}

fn gen_cp1251(path: &Path, size: u64) -> io::Result<u64> {
    let mut rng = Rng(1251);
    let mut n = 0u64;
    write_until(path, size, |b| {
        n += 1;
        let mut s = format!("{n} ");
        for _ in 0..1 + rng.below(14) {
            s.push_str(RU_WORDS[rng.below(RU_WORDS.len() as u64) as usize]);
            s.push(' ');
        }
        s.push_str("\r\n");
        let (enc, _, _) = encoding_rs::WINDOWS_1251.encode(&s);
        b.extend_from_slice(&enc);
    })
}

fn gen_binary(path: &Path, size: u64) -> io::Result<u64> {
    let mut rng = Rng(0xB1);
    write_until(path, size, |b| {
        for _ in 0..4096 {
            let v = rng.next();
            // ~25% NUL bytes
            let bytes = v.to_le_bytes().map(|x| if x < 64 { 0 } else { x });
            b.extend_from_slice(&bytes);
        }
    })
}

fn gen_mixed_eol(path: &Path, size: u64) -> io::Result<u64> {
    let mut rng = Rng(0xE0);
    let mut line_no = 0;
    write_until(path, size, |b| {
        let eol: &[u8] = if rng.below(2) == 0 { b"\r\n" } else { b"\n" };
        log_line(&mut rng, &mut line_no, b, eol)
    })
}

fn gen_short_lines(path: &Path, lines: u64) -> io::Result<u64> {
    let mut w = BufWriter::with_capacity(8 * MIB as usize, File::create(path)?);
    let mut buf = Vec::with_capacity(9 * MIB as usize);
    let mut written = 0u64;
    let mut i = 0u64;
    while i < lines {
        buf.clear();
        while buf.len() < 8 * MIB as usize && i < lines {
            // 1..=4 digit numbers: very short lines, ~4 bytes average
            let _ = writeln!(buf, "{}", i % 9973);
            i += 1;
        }
        w.write_all(&buf)?;
        written += buf.len() as u64;
    }
    w.flush()?;
    Ok(written)
}

fn gen_small(dir: &Path) -> io::Result<()> {
    std::fs::write(dir.join("empty.txt"), b"")?;
    std::fs::write(
        dir.join("no-trailing-newline.txt"),
        b"first line\nsecond line without newline",
    )?;
    std::fs::write(dir.join("cr-only.txt"), b"old\rmac\rline\rendings\r")?;
    std::fs::write(
        dir.join("bom-in-middle.txt"),
        "start\n\u{FEFF}after bom\nend\n".as_bytes(),
    )?;
    let mut nul = b"text with NUL ".to_vec();
    nul.extend_from_slice(&[0, 0, 0]);
    nul.extend_from_slice(b" bytes\n\xFF\xFE invalid utf8 \xC3\x28 here\n");
    std::fs::write(dir.join("nul-and-invalid.txt"), nul)?;
    let long_path_dir = dir.join("unicode-путь-日本");
    std::fs::create_dir_all(&long_path_dir)?;
    std::fs::write(
        long_path_dir.join("файл.txt"),
        "Unicode path test\n".as_bytes(),
    )?;
    Ok(())
}

/// Input-classification fixtures under `testdata/input-rules/`: shapes a binary check must tell
/// apart by their bytes rather than by a flat NUL ratio.
fn gen_input_rules(dir: &Path) -> io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let mut w = BufWriter::new(File::create(dir.join("padded-export.txt"))?);
    for i in 0..1200u32 {
        let col = format!("RECORD {i:05} {:<35}", "fixed-width export column");
        debug_assert_eq!(col.len(), 48);
        w.write_all(col.as_bytes())?;
        w.write_all(&[0u8; 31])?;
        w.write_all(b"\n")?;
    }
    w.flush()?;

    let mut w = BufWriter::new(File::create(dir.join("truncated-tail.txt"))?);
    for i in 0..256u32 {
        let col = format!("RECORD {i:05} {:<35}", "fixed-width export column");
        w.write_all(col.as_bytes())?;
        w.write_all(&[0u8; 31])?;
        w.write_all(b"\n")?;
    }
    w.write_all(b"RECORD 00256 truncated last block")?;
    w.write_all(&[0u8; 40])?;
    w.flush()?;

    let mut w = BufWriter::new(File::create(dir.join("scattered-nuls.txt"))?);
    for i in 0..600u32 {
        writeln!(w, "line {i:04} value before\u{0}and after the single NUL")?;
    }
    w.flush()?;

    let utf16_text = "hello world\nsecond line for utf16 detection\nthird line\n";
    let mut with_bom = vec![0xFF, 0xFE];
    for u in utf16_text.encode_utf16() {
        with_bom.extend_from_slice(&u.to_le_bytes());
    }
    std::fs::write(dir.join("utf16le-bom.txt"), with_bom)?;
    let mut no_bom = Vec::new();
    for u in utf16_text.encode_utf16() {
        no_bom.extend_from_slice(&u.to_le_bytes());
    }
    std::fs::write(dir.join("utf16le-no-bom.txt"), no_bom)?;

    let mut elf = vec![0u8; 512];
    elf[..16].copy_from_slice(&[0x7F, b'E', b'L', b'F', 2, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    elf[16..20].copy_from_slice(&2u32.to_le_bytes());
    elf[20..22].copy_from_slice(&0x3Eu16.to_le_bytes());
    std::fs::write(dir.join("elf-header.bin"), &elf)?;

    let mut pe = vec![0u8; 512];
    pe[..2].copy_from_slice(b"MZ");
    pe[0x3C..0x40].copy_from_slice(&0x80u32.to_le_bytes());
    pe[0x80..0x84].copy_from_slice(b"PE\0\0");
    pe[0x84..0x86].copy_from_slice(&0x8664u16.to_le_bytes());
    std::fs::write(dir.join("pe-header.bin"), &pe)?;

    let sparse_path = dir.join("sparse-hole.dat");
    let mut f = File::create(&sparse_path)?;
    for i in 0..4u32 {
        writeln!(f, "sparse head line {i}")?;
    }
    f.seek(SeekFrom::Start(32 * 1024 - 128))?;
    for i in 0..4u32 {
        writeln!(f, "sparse tail line {i}")?;
    }
    f.flush()?;

    let valid_line = "记录 中文 café ✓ line with valid multibyte text\n";
    let mut start = Vec::new();
    start.extend_from_slice(&[0xC3, 0x28, 0xE2, 0x28, 0xA1, 0xFF, b'\n']);
    for i in 0..80u32 {
        start.extend_from_slice(format!("{i:03} ").as_bytes());
        start.extend_from_slice(valid_line.as_bytes());
    }
    std::fs::write(dir.join("invalid-start.txt"), start)?;

    let mut middle = Vec::new();
    for i in 0..60u32 {
        middle.extend_from_slice(format!("{i:03} ").as_bytes());
        middle.extend_from_slice(valid_line.as_bytes());
    }
    middle.extend_from_slice(b"```bad run \x80\x81\xFE\xFF end of line\n");
    for i in 60..120u32 {
        middle.extend_from_slice(format!("{i:03} ").as_bytes());
        middle.extend_from_slice(valid_line.as_bytes());
    }
    std::fs::write(dir.join("invalid-middle.txt"), middle)?;

    let mut end = Vec::new();
    for i in 0..100u32 {
        end.extend_from_slice(format!("{i:03} ").as_bytes());
        end.extend_from_slice(valid_line.as_bytes());
    }
    end.extend_from_slice(b"tail bad \x80\x81\xFE\xFF");
    std::fs::write(dir.join("invalid-end.txt"), end)?;

    let mut zero = Vec::new();
    for i in 0..64u32 {
        zero.extend_from_slice(&[1, 2, 3, 4, 5, 6, 7, 8]);
        zero.extend_from_slice(format!("binary block {i:04}\n").as_bytes());
        zero.extend_from_slice(&[0u8; 32]);
    }
    std::fs::write(dir.join("zero-region.bin"), &zero)?;

    let cjk_line = "中文测试数据日志记录服务请求响应错误超时连接数据库会话用户负载校验重试延迟缓存在线命中工作线程队列套接字缓冲区索引\n";
    let cjk = cjk_line.repeat(12);
    let mut cjk_utf16 = Vec::new();
    for u in cjk.encode_utf16() {
        cjk_utf16.extend_from_slice(&u.to_le_bytes());
    }
    std::fs::write(dir.join("utf16-cjk-no-bom.txt"), cjk_utf16)?;

    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStringExt;
        let name = std::ffi::OsString::from_vec(b"non-utf8-\xFF.txt".to_vec());
        // macOS APFS refuses to create a name that is not valid UTF-8; Linux filesystems keep it.
        if let Err(e) = std::fs::write(dir.join(name), b"plain text behind a non-UTF-8 name\n") {
            if e.raw_os_error() != Some(92) {
                return Err(e);
            }
        }
    }
    Ok(())
}

fn main() -> io::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut out = PathBuf::from("testdata");
    let mut only: Option<Vec<String>> = None;
    let mut skip_big = false;
    let mut force = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--out" => {
                i += 1;
                out = PathBuf::from(&args[i]);
            }
            "--only" => {
                i += 1;
                only = Some(args[i].split(',').map(|s| s.trim().to_string()).collect());
            }
            "--skip-big" => skip_big = true,
            "--force" => force = true,
            "-h" | "--help" => {
                println!(
                    "usage: gen-testfiles [--out DIR] [--only name,...] [--skip-big] [--force]"
                );
                return Ok(());
            }
            other => eprintln!("ignoring unknown argument {other}"),
        }
        i += 1;
    }
    std::fs::create_dir_all(&out)?;
    gen_small(&out)?;
    gen_input_rules(&out.join("input-rules"))?;

    type Gen = fn(&Path, u64) -> io::Result<u64>;
    let mut jobs: Vec<(&str, u64, Gen, bool)> = vec![
        ("random-lines-1g.txt", GIB, gen_random_lines, false),
        ("jsonl-1g.jsonl", GIB, gen_jsonl, false),
        ("single-line-2g.txt", 2 * GIB, gen_single_line, true),
        ("utf16le.txt", 64 * MIB, gen_utf16le, false),
        ("cp1251.txt", 64 * MIB, gen_cp1251, false),
        ("binary.bin", 64 * MIB, gen_binary, false),
        ("mixed-eol.txt", 64 * MIB, gen_mixed_eol, false),
        ("short-lines-100m.txt", 100_000_000, gen_short_lines, false),
        ("random-lines-10g.txt", 10 * GIB, gen_random_lines, true),
        ("jsonl-10g.jsonl", 10 * GIB, gen_jsonl, true),
    ];
    // The 50 GB files of BENCHMARKS.md are made only when asked for by name
    // (`--only random-lines-50g`, `--only jsonl-50g`), so a plain run does not fill the disk.
    const HUGE: &str = "random-lines-50g.txt";
    const HUGE_JSONL: &str = "jsonl-50g.jsonl";
    if only
        .iter()
        .flatten()
        .any(|o| o.starts_with("random-lines-50g"))
    {
        jobs.push((HUGE, 50 * GIB, gen_random_lines, true));
    }
    if only.iter().flatten().any(|o| o.starts_with("jsonl-50g")) {
        jobs.push((HUGE_JSONL, 50 * GIB, gen_jsonl, true));
    }
    for (name, size, f, big) in jobs {
        if let Some(only) = &only {
            if !only
                .iter()
                .any(|o| o == name || name.starts_with(o.as_str()))
            {
                continue;
            }
        } else if big && skip_big {
            continue;
        }
        let path = out.join(name);
        if !force && path.exists() {
            println!("{name}: exists, skipping (use --force to regenerate)");
            continue;
        }
        let t = Instant::now();
        let n = f(&path, size)?;
        let secs = t.elapsed().as_secs_f64();
        println!(
            "{name}: {:.2} MB in {secs:.1}s ({:.0} MB/s)",
            n as f64 / MIB as f64,
            n as f64 / MIB as f64 / secs
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEYS: &[&str] = &[
        "ts",
        "level",
        "svc",
        "pod",
        "req_id",
        "latency_ms",
        "bytes",
        "msg",
    ];

    /// A scratch dir under `data/tmp`, gone when the test that made it returns.
    fn scratch() -> tempfile::TempDir {
        std::fs::create_dir_all("data/tmp").expect("data/tmp");
        tempfile::TempDir::new_in("data/tmp").expect("temp dir under data/tmp")
    }

    /// The same entry point the job table uses, on a size of a few hundred KB at most.
    fn make(dir: &Path, name: &str, want: u64) -> (PathBuf, u64) {
        let path = dir.join(name);
        let got = gen_jsonl(&path, want).expect("generate the fixture");
        (path, got)
    }

    #[test]
    fn jsonl_stops_within_one_line_of_the_size() {
        let dir = scratch();
        let want = 200 * 1024;
        let (path, got) = make(dir.path(), "size.jsonl", want);
        let text = std::fs::read_to_string(&path).expect("read the fixture back");
        assert_eq!(text.len() as u64, got, "the return is the file size");
        assert!(text.ends_with('\n'), "the last line is a line");
        let last = text.lines().last().expect("at least one line").len() + 1;
        assert!(
            got >= want && got - want <= last as u64,
            "wrote {got} bytes for a target of {want}, the last line is {last}"
        );
    }

    #[test]
    fn jsonl_lines_are_objects_with_the_keys_in_order() {
        let dir = scratch();
        let (path, _) = make(dir.path(), "shape.jsonl", 160 * 1024);
        let text = std::fs::read_to_string(&path).expect("the fixture is utf-8");
        let mut n = 0u64;
        for line in text.lines() {
            n += 1;
            let value: serde_json::Value =
                serde_json::from_str(line).unwrap_or_else(|e| panic!("line {n}: {e}"));
            let obj = value.as_object().expect("every line is an object");
            assert_eq!(obj.len(), KEYS.len(), "line {n} carries extra keys");
            for key in KEYS {
                assert!(obj.contains_key(*key), "line {n} has no {key}");
                assert!(!obj[*key].is_null(), "line {n} has a null {key}");
            }
            assert!(obj["ts"].is_string(), "ts of line {n} is not text");
            assert!(obj["msg"].is_string(), "msg of line {n} is not text");
            assert!(obj["latency_ms"].is_number(), "latency_ms of line {n}");
            assert!(obj["bytes"].is_number(), "bytes of line {n}");
            assert!(
                line.starts_with("{\"ts\":\""),
                "line {n} does not open with ts"
            );
            assert!(line.ends_with("\"}"), "line {n} does not close with msg");
            // The order the generator promised: a map would sort the names, so scan the bytes.
            let mut from = 0usize;
            for key in KEYS {
                let pat = format!("\"{key}\":");
                let at = line[from..]
                    .find(&pat)
                    .unwrap_or_else(|| panic!("line {n} has {key} out of order"))
                    + from;
                from = at + pat.len();
            }
            assert!(
                (120..=260).contains(&line.len()),
                "line {n} is {} bytes",
                line.len()
            );
        }
        assert!(n > 200, "only {n} lines were generated");
    }

    #[test]
    fn jsonl_same_size_writes_the_same_bytes() {
        let dir = scratch();
        let want = 96 * 1024;
        let (a, an) = make(dir.path(), "a.jsonl", want);
        let (b, bn) = make(dir.path(), "b.jsonl", want);
        assert_eq!(an, bn, "the two runs reported different sizes");
        assert_eq!(
            std::fs::read(&a).expect("read a"),
            std::fs::read(&b).expect("read b"),
            "one seed must make one file"
        );
    }

    #[test]
    fn jsonl_lines_hold_the_bench_words() {
        let dir = scratch();
        let (path, _) = make(dir.path(), "words.jsonl", 96 * 1024);
        let text = std::fs::read_to_string(&path).expect("the fixture is utf-8");
        let hit = text
            .lines()
            .find(|l| l.contains("timeout") && l.contains("connection"));
        assert!(
            hit.is_some(),
            "the default bench pattern finds no line with timeout and connection"
        );
    }
}
