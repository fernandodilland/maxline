//! How long it takes to read 1 MB of lines through a `BufReader` of 8 KB,
//! against `read_until`, which has no limit.
//!
//! ```sh
//! cargo bench
//! ```
use evenbench::{Comparison, Rng};
use maxline::{Line, Lines};
use std::io::{BufRead, BufReader};
use std::time::Duration;

/// About 1 MB of lines of `size` bytes on average, `\n` or `\r\n`.
fn input(rng: &mut Rng, size: u64) -> Vec<u8> {
    let mut data = Vec::new();
    while data.len() < 1_000_000 {
        let len = usize::try_from(rng.below(2 * size)).unwrap();
        data.extend_from_slice(rng.text(len).as_bytes());
        if rng.below(2) == 0 {
            data.push(b'\r');
        }
        data.push(b'\n');
    }
    data
}

fn main() {
    for size in [20, 80, 1000, 6000] {
        let report = Comparison::new(format!("lines of {size} bytes"), |rng| input(rng, size))
            .arm("read_until", |data| {
                let mut reader = BufReader::new(&data[..]);
                let mut line = Vec::new();
                let mut total = 0;
                while reader.read_until(b'\n', &mut line).unwrap() > 0 {
                    total += line.len();
                    line.clear();
                }
                total
            })
            .arm("maxline", |data| {
                let mut lines = Lines::new(BufReader::new(&data[..]), 64 * 1024);
                let mut total = 0;
                while let Some(line) = lines.next().unwrap() {
                    if let Line::Whole(bytes) = line {
                        total += bytes.len();
                    }
                }
                total
            })
            .time_limit(Duration::from_secs(10))
            .run();
        println!("{report}\n");
    }
}
