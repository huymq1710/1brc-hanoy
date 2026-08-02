use std::collections::{BTreeMap, HashMap};
use std::ffi::{c_int, c_void};
use std::fs::File;
use std::os::fd::AsRawFd;
use std::str::from_utf8_unchecked;

fn main() {
    let f = File::open("measurements.txt").unwrap();
    let map = mmap(&f);

    let mut stats = HashMap::<Vec<u8>, (i16, i32, usize, i16)>::new();

    let mut at = 0;
    loop {
        let line = next_line(map, &mut at);
        if line.is_empty() {
            break;
        }

        // rsplitn for faster check SEMI
        let mut fields = line.rsplitn(2, |c| *c == b';');
        let (Some(temperature), Some(station)) = (fields.next(), fields.next()) else {
            panic!("Bad line: {} ", unsafe {from_utf8_unchecked(line) });
        };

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


fn next_line<'a>(map: &'a [u8], at: &mut usize) -> &'a [u8] {
    let rest = &map[*at..];

    // SAFETY: rest is valid for at least rest.len() bytes
    let next_newline =
        unsafe { libc::memchr(rest.as_ptr() as *const c_void, b'\n' as c_int, rest.len()) };

    let line = if next_newline.is_null() {
        rest
    } else {
        // SAFETY: memchr always returns pointers in rest, which are valid
        let len = unsafe { (next_newline as *const u8).offset_from(rest.as_ptr()) } as usize;
        &rest[..len]
    };

    *at += line.len() + 1;
    line
}

fn parse_temperature(temperature: &[u8]) -> i16 {
    let mut temperature_i = 0;
    let mut mul = 1;

    for &c in temperature.iter().rev() {
        match c {
            b'.' => continue,
            b'-' => {
                temperature_i = -temperature_i;
                break;
            }
            _ => {
                temperature_i += i16::from(c - b'0') * mul;
                mul *= 10;
            }
        }
    }
    temperature_i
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
