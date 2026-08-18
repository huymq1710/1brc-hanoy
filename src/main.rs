#![feature(portable_simd)]
use std::collections::BTreeMap;
use std::fs::File;
use std::os::fd::AsRawFd;
use std::simd::cmp::SimdPartialEq;
use std::simd::u8x16;

const TABLE_CAPACITY: usize = 32_768;
type StatsEntry = (u64, Vec<u8>, i16, i32, usize, i16);

fn main() {
    let f = File::open("measurements.txt").unwrap();
    let map = mmap(&f);

    let mut stats: Vec<Option<StatsEntry>> = std::iter::repeat_with(|| None)
        .take(TABLE_CAPACITY)
        .collect();

    let mut at = 0;
    while at < map.len() {
        let newline_at = at + next_line(map, at);
        let line = &map[at..newline_at];
        at = newline_at + 1;

        let (station, temperature_i) = parse_line(line);
        let hash = station_hash(station);
        let mut slot = hash as usize & (TABLE_CAPACITY - 1);

        loop {
            match &mut stats[slot] {
                Some((stored_hash, stored_station, min, sum, count, max))
                    if *stored_hash == hash && stored_station.as_slice() == station =>
                {
                    *min = (*min).min(temperature_i);
                    *sum += i32::from(temperature_i);
                    *count += 1;
                    *max = (*max).max(temperature_i);
                    break;
                }
                Some(_) => slot = (slot + 1) & (TABLE_CAPACITY - 1),
                entry @ None => {
                    *entry = Some((
                        hash,
                        station.to_vec(),
                        temperature_i,
                        i32::from(temperature_i),
                        1,
                        temperature_i,
                    ));
                    break;
                }
            }
        }
    }

    print!("{{");
    let stats = BTreeMap::from_iter(stats.into_iter().flatten().map(
        |(_, station, min, sum, count, max)| {
            (
                unsafe { String::from_utf8_unchecked(station) },
                (min, sum, count, max),
            )
        },
    ));
    let mut stats = stats.into_iter().peekable();

    while let Some((station, (min, sum, count, max))) = stats.next() {
        print!(
            "{station}={:.1}/{:.1}/{:.1}",
            (min as f64) / 10.0,
            (sum as f64) / 10.0 / (count as f64),
            (max as f64) / 10.0,
        );

        if stats.peek().is_some() {
            print!(", ");
        }
    }
    println!("}}");
}

fn next_line(map: &[u8], at: usize) -> usize {
    // Apple M2 Pro - ARM64 - 128 bits NEON vector ~ 16 bytes
    const LANES: usize = 16;

    // EC2 - Ubuntu: lscpu | grep -i avx - AVX512 = 64 bytes
    // const LANES: usize = 64;

    const SPLAT: u8x16 = u8x16::splat(b'\n');

    let rest = &map[at..];
    let (chunks, remainder) = rest.as_chunks::<LANES>();

    // 1st chunk - Rewritten into nested `if let` blocks to compile without `#![feature(let_chains)]`
    if let Some(&chunk) = chunks.first() {
        if let Some(first_match) = u8x16::from_array(chunk).simd_eq(SPLAT).first_set() {
            return first_match;
        }
    }

    // 2nd chunk
    if let Some(&chunk) = chunks.get(1) {
        if let Some(first_match) = u8x16::from_array(chunk).simd_eq(SPLAT).first_set() {
            return LANES + first_match;
        }
    }

    for (i, &chunk) in chunks[2.min(chunks.len())..].iter().enumerate() {
        if let Some(first_match) = u8x16::from_array(chunk).simd_eq(SPLAT).first_set() {
            return (i + 2) * LANES + first_match;
        }
    }

    chunks.len() * LANES
        + remainder
            .iter()
            .position(|&c| c == b'\n')
            .unwrap_or(remainder.len())
}

fn parse_line(line: &[u8]) -> (&[u8], i16) {
    let len = line.len();

    let last_3 = usize::from(line[len - 4] != b';');
    let last_4 = last_3 & usize::from(line[len - 5] != b';');
    let semi = len - 4 - last_3 - last_4;

    let skip = (line[semi + 1] == b'-') as usize;
    let sign = 1 - (skip as i16) * 2;

    let temperature_len = len - semi - 1;
    let is_long = 90 * ((temperature_len - skip == 4) as i16);
    let mul = 10 + is_long;

    let t1 = i16::from(line[semi + 1 + skip] - b'0') * mul;
    let t2 = i16::from(line[len - 3] - b'0') * (is_long / 9);
    let t3 = i16::from(line[len - 1] - b'0');

    (&line[..semi], sign * (t1 + t2 + t3))
}

#[inline]
fn station_hash(bytes: &[u8]) -> u64 {
    let len = bytes.len();

    let packed = match len {
        0..4 => {
            let lo = bytes[0];
            let mid = bytes[len / 2];
            let hi = bytes[len - 1];
            (lo as u64) | ((mid as u64) << 8) | ((hi as u64) << 16)
        }
        4.. => {
            let first = u32::from_le_bytes(bytes[..4].try_into().unwrap()) as u64;
            let last = u32::from_le_bytes(bytes[len - 4..].try_into().unwrap()) as u64;
            first | (last << 32)
        }
    };

    packed ^ (packed >> 12) ^ (packed >> 45)
}

fn mmap(f: &File) -> &[u8] {
    let len = f.metadata().unwrap().len();

    unsafe {
        let ptr = libc::mmap(
            std::ptr::null_mut(),
            len as libc::size_t,
            libc::PROT_READ,
            libc::MAP_SHARED,
            f.as_raw_fd(),
            0,
        );

        if ptr == libc::MAP_FAILED {
            panic!("mmap failed");
        }

        if libc::madvise(ptr, len as libc::size_t, libc::MADV_SEQUENTIAL) != 0 {
            panic!("madvise failed");
        }

        std::slice::from_raw_parts(ptr as *const u8, len as usize)
    }
}
