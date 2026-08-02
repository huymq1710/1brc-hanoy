use std::collections::{BTreeMap, HashMap};
use std::fs::File;
use std::os::fd::AsRawFd;
use std::str::from_utf8_unchecked;

fn main() {
    let f = File::open("measurements.txt").unwrap();
    let map = mmap(&f);

    let mut stats = HashMap::<Vec<u8>, (f64, f64, usize, f64)>::new();

    for line in map.split(|c| *c == b'\n') {
        if line.is_empty() {
            break;
        }

        // rsplitn for faster check SEMI
        let mut fields = line.rsplitn(2, |c| *c == b';');
        let temperature = fields.next().unwrap();
        let station = fields.next().unwrap();

        let temperature: f64 = unsafe { from_utf8_unchecked(temperature) }.parse().unwrap();

        let stats = match stats.get_mut(station) {
            Some(stats) => stats,
            None => stats
                .entry(station.to_vec())
                .or_insert((f64::MAX, 0.0, 0, f64::MIN)),
        };

        stats.0 = stats.0.min(temperature);
        stats.1 += temperature;
        stats.2 += 1;
        stats.3 = stats.3.max(temperature);
    }

    print!("{{");
    let stats = BTreeMap::from_iter(
        stats
            .into_iter()
            .map(|(k, v)| (unsafe { String::from_utf8_unchecked(k) }, v)),
    );

    let mut stats = stats.into_iter().peekable();

    while let Some((station, (min, sum, count, max))) = stats.next() {
        print!("{station}={min}/{:.1}/{max}", sum / (count as f64));
        if stats.peek().is_some() {
            print!(", ");
        }
    }
    println!("}}");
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
