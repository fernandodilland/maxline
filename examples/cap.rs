//! Copies the lines of the standard input to the standard output, and skips
//! those longer than the limit, saying so on the standard error.
//!
//! ```sh
//! cargo run --example cap -- 80 < some.log
//! ```

use maxline::{Line, Lines};
use std::io::{self, Write};
use std::process::ExitCode;

fn main() -> ExitCode {
    let max = match std::env::args().nth(1).map(|arg| arg.parse()) {
        None => 1024,
        Some(Ok(max)) => max,
        Some(Err(_)) => {
            eprintln!("usage: cap [MAX]");
            return ExitCode::FAILURE;
        }
    };
    match copy(max) {
        Ok(skipped) => {
            if skipped > 0 {
                eprintln!("skipped lines: {skipped}");
            }
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("cap: {error}");
            ExitCode::FAILURE
        }
    }
}

fn copy(max: usize) -> io::Result<u64> {
    let mut lines = Lines::new(io::stdin().lock(), max);
    let mut out = io::BufWriter::new(io::stdout().lock());
    let mut number = 0u64;
    let mut skipped = 0;
    while let Some(line) = lines.next()? {
        number += 1;
        match line {
            Line::Whole(bytes) => {
                out.write_all(bytes)?;
                out.write_all(b"\n")?;
            }
            Line::Unended(bytes) => {
                out.write_all(bytes)?;
                eprintln!("line {number}: the input ended in the middle of it");
            }
            Line::TooLong { start, len } => {
                skipped += 1;
                let start = String::from_utf8_lossy(&start[..start.len().min(20)]);
                eprintln!("line {number}: skipped, {len} bytes, starting with {start:?}");
            }
        }
    }
    out.flush()?;
    Ok(skipped)
}
