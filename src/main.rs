#![feature(portable_simd)]
use std::collections::{BTreeMap, HashMap};
use std::fs::File;
use std::hash::{BuildHasher, Hasher};
use std::os::fd::AsRawFd;
use std::simd::cmp::SimdPartialEq;
use std::simd::u8x16;

const HASH_MULTIPLIER: u64 = 0x517CC1B727220A95;
const HASH_SEED: u64 = 0xCBF29CE484222326;

const STATION_CAPACITY: usize = 10_000;

struct CustomHasher(u64);
struct CustomHasherBuilder;

impl BuildHasher for CustomHasherBuilder {
    type Hasher = CustomHasher;
    fn build_hasher(&self) -> Self::Hasher {
        CustomHasher(0)
    }
}

impl Hasher for CustomHasher {
    fn finish(&self) -> u64 {
        self.0.rotate_left(32)
    }

    fn write(&mut self, bytes: &[u8]) {
        let len = bytes.len();
        let mut acc = HASH_SEED;

        match len {
            0..4 => {
                let lo = bytes[0];
                let mid = bytes[len / 2];
                let hi = bytes[len - 1];
                acc ^= (lo as u64) | ((mid as u64) << 8) | ((hi as u64) << 16);
            }
            4.. => {
                let first = u32::from_le_bytes(bytes[..4].try_into().unwrap()) as u64;
                let last = u32::from_le_bytes(bytes[len - 4..].try_into().unwrap()) as u64;
                acc ^= first | (last << 32);
            }
        }

        self.0 = self.0.wrapping_add(acc).wrapping_mul(HASH_MULTIPLIER);
    }
}

fn main() {
    let f = File::open("measurements.txt").unwrap();
    let map = mmap(&f);

    let mut stats = HashMap::<Vec<u8>, (i16, i32, usize, i16), _>::with_capacity_and_hasher(
        STATION_CAPACITY,
        CustomHasherBuilder,
    );

    let mut at = 0;
    while at < map.len() {
        let newline_at = at + next_line(map, at);
        let line = &map[at..newline_at];
        at = newline_at + 1;

        let (station, temperature) = split_semi(line);
        let temperature_i: i16 = parse_temperature(temperature);

        let stats = match stats.get_mut(station) {
            Some(stats) => stats,
            None => stats
                .entry(station.to_vec())
                .or_insert((i16::MAX, 0, 0, i16::MIN)),
        };

        stats.0 = stats.0.min(temperature_i);
        stats.1 += i32::from(temperature_i);
        stats.2 += 1;
        stats.3 = stats.3.max(temperature_i);
    }

    print!("{{");
    let stats = BTreeMap::from_iter(
        stats
            .into_iter()
            .map(|(k, v)| (unsafe { String::from_utf8_unchecked(k) }, v)),
    );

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

    // 1st chunk
    if let Some(&chunk) = chunks.first()
        && let Some(first_match) = u8x16::from_array(chunk).simd_eq(SPLAT).first_set()
    {
        return first_match;
    }

    // 2nd chunk
    if let Some(&chunk) = chunks.get(1)
        && let Some(first_match) = u8x16::from_array(chunk).simd_eq(SPLAT).first_set()
    {
        return LANES + first_match;
    }

    for (i, &chunk) in chunks[2.min(chunks.len())..].iter().enumerate() {
        if let Some(first_match) = u8x16::from_array(chunk).simd_eq(SPLAT).first_set() {
            return (i +2) * LANES + first_match;
        }
    }

    chunks.len() * LANES + remainder.iter().position(|&c| c == b'\n').unwrap()
}

#[inline]
fn split_semi(line: &[u8]) -> (&[u8], &[u8]) {
    // 3 <= len(temperature) <= 5
    let len = line.len();

    let last_3 = usize::from(line[len - 4] != b';');
    let last_4 = usize::from(line[len - 5] != b';');
    let semi = len - 4 - last_3 - last_4;

    (&line[..semi], &line[semi + 1..])
}

fn parse_temperature(temperature: &[u8]) -> i16 {
    // 3 <= len(temperature) <= 5
    let len = temperature.len();

    // If '-': skip = 1
    // If not '-': skip = 0
    let skip = (temperature[0] == b'\n') as usize;

    // If '-': sign = -1
    // If not '-': sign = 1
    let sign = 1 - (skip as i16) * 2;

    // xy.z : 100
    // y.z: 10
    let is_long = 90 * ((len - skip == 4) as i16);
    let mul = 10 + is_long;

    // x
    let t1 = i16::from(temperature[skip] - b'0') * mul;
    // y
    let t2 = i16::from(temperature[len - 3] - b'0') * (is_long / 9);
    // z
    let t3 = i16::from(temperature[len - 1] - b'0');

    sign * (t1 + t2 + t3)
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
