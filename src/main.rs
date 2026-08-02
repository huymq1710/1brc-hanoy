use std::collections::BTreeMap;
use std::fs::File;
use std::io::{BufRead, BufReader};

fn main() {
    let f = File::open("measurements.txt").unwrap();
    let f = BufReader::new(f);

    let mut stats = BTreeMap::<String, (f64, f64, usize, f64)>::new();

    for line in f.lines() {
        let line = line.unwrap();
        let (station, temperature) = line.split_once(';').unwrap();
        let temperature: f64 = temperature.parse().unwrap();

        let stats = stats
            .entry(station.to_string())
            .or_insert((f64::MAX, 0.0, 0, f64::MIN));

        stats.0 = stats.0.min(temperature);
        stats.1 += temperature;
        stats.2 += 1;
        stats.3 = stats.3.max(temperature);
    }

    print!("{{");
    let mut stats = stats.iter().peekable();
    while let Some((station, (min, sum, count, max))) = stats.next() {
        print!("{station}={min}/{:.1}/{max}", sum / (*count as f64));
        if stats.peek().is_some() {
            print!(", ");
        }
    }
    println!("}}");
}
