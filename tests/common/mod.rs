//! The model that the tests compare with, and readers that make it hard.
#![allow(dead_code)]

use maxline::{Line, Lines};
use std::io::{self, BufRead, Read};

/// A line, owned, to compare.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Got {
    Whole(Vec<u8>),
    Unended(Vec<u8>),
    TooLong { start: Vec<u8>, len: u64 },
}

impl From<Line<'_>> for Got {
    fn from(line: Line<'_>) -> Self {
        match line {
            Line::Whole(bytes) => Self::Whole(bytes.to_vec()),
            Line::Unended(bytes) => Self::Unended(bytes.to_vec()),
            Line::TooLong { start, len } => Self::TooLong {
                start: start.to_vec(),
                len,
            },
        }
    }
}

/// How the lines end.
#[derive(Debug, Clone, Copy)]
pub enum End {
    /// `Lines::new`: `\n` or `\r\n`.
    Newline,
    /// `Lines::with_separator`.
    Only(u8),
}

impl End {
    pub fn separator(self) -> u8 {
        match self {
            Self::Newline => b'\n',
            Self::Only(byte) => byte,
        }
    }

    pub fn lines<R: BufRead>(self, reader: R, max: usize) -> Lines<R> {
        match self {
            Self::Newline => Lines::new(reader, max),
            Self::Only(byte) => Lines::with_separator(reader, max, byte),
        }
    }
}

/// The lines of `data`, from all of it at once: split it, then judge each
/// piece. It does not read in steps, as `Lines` does.
pub fn model(data: &[u8], max: usize, end: End) -> Vec<Got> {
    let separator = end.separator();
    let mut pieces: Vec<&[u8]> = data.split(|&byte| byte == separator).collect();
    // After the last separator: empty if the input ended with one.
    let last = pieces.pop().unwrap();
    let judge = |piece: &[u8], fits: fn(Vec<u8>) -> Got| {
        if piece.len() <= max {
            fits(piece.to_vec())
        } else {
            Got::TooLong {
                start: piece[..max].to_vec(),
                len: piece.len() as u64,
            }
        }
    };
    let mut lines = Vec::new();
    for piece in pieces {
        let piece = match end {
            End::Newline => piece.strip_suffix(b"\r").unwrap_or(piece),
            End::Only(_) => piece,
        };
        lines.push(judge(piece, Got::Whole));
    }
    if !last.is_empty() {
        lines.push(judge(last, Got::Unended));
    }
    lines
}

/// Every line, calling again after each error. At most `errors` of them.
pub fn read_all<R: BufRead>(lines: &mut Lines<R>, errors: usize) -> Vec<Got> {
    let max = lines.max();
    let mut got = Vec::new();
    let mut left = errors;
    loop {
        match lines.next() {
            Ok(Some(line)) => {
                if let Line::Whole(bytes) | Line::Unended(bytes) = line {
                    assert!(bytes.len() <= max, "a line past the limit: {line:?}");
                }
                if let Line::TooLong { start, len } = line {
                    assert_eq!(start.len(), max);
                    assert!(len > max as u64);
                }
                got.push(line.into());
            }
            Ok(None) => return got,
            Err(error) => {
                assert!(left > 0, "too many errors: {error}");
                left -= 1;
            }
        }
    }
}

/// A reader that gives its input in the pieces asked, and an error before
/// each piece marked in `fails`. `Interrupted` and `TimedOut` alternate.
pub struct Flaky<'a> {
    pieces: Vec<&'a [u8]>,
    fails: Vec<bool>,
    at: usize,
    used: usize,
    failed: bool,
    pub errors: usize,
    pub timeouts: usize,
}

impl<'a> Flaky<'a> {
    /// `data` cut at `cuts` (any order, any value), with an error before
    /// piece `i` if `fails[i % fails.len()]`.
    pub fn new(data: &'a [u8], cuts: &[usize], fails: Vec<bool>) -> Self {
        let mut cuts: Vec<usize> = cuts.iter().map(|&cut| cut.min(data.len())).collect();
        cuts.push(0);
        cuts.push(data.len());
        cuts.sort_unstable();
        let pieces = cuts.windows(2).map(|w| &data[w[0]..w[1]]).collect();
        Self {
            pieces,
            fails: if fails.is_empty() { vec![false] } else { fails },
            at: 0,
            used: 0,
            failed: false,
            errors: 0,
            timeouts: 0,
        }
    }
}

impl Read for Flaky<'_> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let buf = self.fill_buf()?;
        let n = buf.len().min(out.len());
        out[..n].copy_from_slice(&buf[..n]);
        self.consume(n);
        Ok(n)
    }
}

impl BufRead for Flaky<'_> {
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        // Skip the empty pieces, and those already read.
        while self.at < self.pieces.len() && self.used == self.pieces[self.at].len() {
            self.at += 1;
            self.used = 0;
            self.failed = false;
        }
        if self.at == self.pieces.len() {
            return Ok(&[]);
        }
        if self.used == 0 && !self.failed && self.fails[self.at % self.fails.len()] {
            self.failed = true;
            self.errors += 1;
            return Err(if self.errors.is_multiple_of(2) {
                io::Error::from(io::ErrorKind::Interrupted)
            } else {
                self.timeouts += 1;
                io::Error::from(io::ErrorKind::TimedOut)
            });
        }
        Ok(&self.pieces[self.at][self.used..])
    }

    fn consume(&mut self, amount: usize) {
        self.used += amount;
    }
}
