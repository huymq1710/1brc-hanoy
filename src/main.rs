#![feature(portable_simd)]
use std::collections::{BTreeMap, HashMap};
use std::fs::File;
use std::hash::{BuildHasher, Hasher};
use std::os::fd::AsRawFd;
use std::simd::cmp::SimdPartialEq;
use std::simd::u8x16;
use std::thread;

const HASH_MULTIPLIER: u64 = 0x517CC1B727220A95;
const HASH_SEED: u64 = 0xCBF29CE484222326;

const STATION_CAPACITY: usize = 512;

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
        self.0.rotate_left(24)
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

    let worker_count = thread::available_parallelism()
        .map_or(1, usize::from);

    let ranges = line_ranges(map, worker_count);

    // std::thread::scope allows threads to borrow the local `map` variable
    let worker_stats = thread::scope(|s| {
        let mut handles = Vec::with_capacity(worker_count);

        for (start, end) in ranges {
            handles.push(s.spawn(move || {
                let mut stats = HashMap::<Vec<u8>, (i16, i32, usize, i16), _>::with_capacity_and_hasher(
                    STATION_CAPACITY,
                    CustomHasherBuilder,
                );

                let chunk = &map[start..end];
                let mut at = 0;

                while at < chunk.len() {
                    let newline_offset = next_line(chunk, at);
                    let newline_at = at + newline_offset;

                    // Safety check to ensure we don't go out of bounds if there's no trailing newline
                    let line = &chunk[at..newline_at.min(chunk.len())];
                    at = newline_at + 1; // Advance past the newline for the next iteration

                    // Skip processing if it's an empty line (e.g., at EOF)
                    if line.is_empty() {
                        continue;
                    }

                    let (station, temperature_i) = parse_line(line);

                    let s = match stats.get_mut(station) {
                        Some(s) => s,
                        None => stats
                            .entry(station.to_vec())
                            .or_insert((i16::MAX, 0, 0, i16::MIN)),
                    };

                    s.0 = s.0.min(temperature_i);
                    s.1 += i32::from(temperature_i);
                    s.2 += 1;
                    s.3 = s.3.max(temperature_i);
                }
                stats
            }));
        }

        handles
            .into_iter()
            .map(|h| h.join().unwrap())
            .collect::<Vec<_>>()
    });

    let mut global_stats = BTreeMap::new();
    for local_stats in worker_stats {
        for (station, (min, sum, count, max)) in local_stats {
            // We can safely convert station names to strings for the BTreeMap here
            let station_str = unsafe { String::from_utf8_unchecked(station) };
            let s = global_stats
                .entry(station_str)
                .or_insert((i16::MAX, 0, 0, i16::MIN));

            s.0 = s.0.min(min);
            s.1 += sum;
            s.2 += count;
            s.3 = s.3.max(max);
        }
    }

    print!("{{");
    let mut stats = global_stats.into_iter().peekable();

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

fn line_ranges(map: &[u8], worker_count: usize) -> Vec<(usize, usize)> {
    let mut ranges = Vec::with_capacity(worker_count);
    let chunk_size = map.len() / worker_count;
    let mut start = 0;

    for i in 0..worker_count {
        // The last worker takes whatever is left
        if i == worker_count - 1 {
            ranges.push((start, map.len()));
            break;
        }

        let mut end = start + chunk_size;

        // Fast-forward until we hit a newline so we don't break a line in half
        while end < map.len() && map[end] != b'\n' {
            end += 1;
        }

        if end < map.len() {
            end += 1; // Include the newline in the current range
        }

        ranges.push((start, end));
        start = end;
    }

    ranges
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

    chunks.len() * LANES + remainder.iter().position(|&c| c == b'\n').unwrap_or(remainder.len())
}

fn parse_line(line: &[u8]) -> (&[u8], i16) {
    let len = line.len();

    let last_3 = usize::from(line[len - 4] != b';');
    let last_4 = usize::from(line[len - 5] != b';');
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
