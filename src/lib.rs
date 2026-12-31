//! Read lines with a length limit.
//!
//! `read_line`, `lines()` and `read_until` keep reading until the end of the
//! line, however far it is: whoever sends a line with no end uses up the
//! memory of the program. Cutting the line with `take` does not help: the
//! rest of it comes out as more lines, and the sender chooses where one of
//! them starts.
//!
//! [`Lines`] keeps a line up to the limit, skips the rest of a longer one
//! without storing it, says so with [`Line::TooLong`], and goes on with the
//! next line. A line that fits is lent from the buffer of the reader when it
//! is all there, without a copy. [`AsyncLines`], with the feature `tokio`,
//! does the same with `.await`, and can be cancelled without losing a byte.
//!
//! ```
//! use maxline::{Line, Lines};
//!
//! # fn main() -> std::io::Result<()> {
//! let input = format!("one\n{}\ntwo\r\n", "x".repeat(1000));
//! let mut lines = Lines::new(input.as_bytes(), 64);
//! let mut seen = Vec::new();
//! while let Some(line) = lines.next()? {
//!     match line {
//!         Line::Whole(bytes) => seen.push(String::from_utf8_lossy(bytes).into_owned()),
//!         Line::TooLong { len, .. } => seen.push(format!("[skipped {len} bytes]")),
//!         Line::Unended(bytes) => seen.push(format!("[cut: {}]", bytes.len())),
//!     }
//! }
//! assert_eq!(seen, ["one", "[skipped 1000 bytes]", "two"]);
//! # Ok(())
//! # }
//! ```

use std::io::{self, BufRead};

/// A line, without its end.
///
/// The bytes of [`Whole`](Line::Whole) and [`Unended`](Line::Unended) are
/// never more than the limit. Part of a longer line only comes in
/// [`TooLong`](Line::TooLong), so it cannot be taken for a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Line<'a> {
    /// A line that ended with the separator, without it. With
    /// [`Lines::new`], without the `\r` of a `\r\n` either.
    Whole(&'a [u8]),
    /// The last bytes of the input, which did not end with the separator.
    /// The input may have been cut there: a file without a last line
    /// break, or a connection that closed in the middle of a line.
    ///
    /// If the reader gives more after its end, as a file that is still
    /// being written does, the rest comes as another line.
    Unended(&'a [u8]),
    /// A line longer than the limit. It was skipped, and the reader is at
    /// the start of the next line, or at the end of the input.
    TooLong {
        /// The first bytes of the line, as many as the limit, to tell
        /// which line it was. They may end inside a character.
        start: &'a [u8],
        /// The length of the whole line, without its end.
        len: u64,
    },
}

/// The line being read: what is kept of it and how long it is. It reads
/// nothing itself, so that [`Lines`] and [`AsyncLines`] work alike.
#[derive(Debug)]
struct Core {
    max: usize,
    separator: u8,
    /// Whether a `\r` before the separator is part of the end of the line.
    crlf: bool,
    /// The first bytes of the line, up to the limit: a line that fits, or
    /// the start of one that does not. The `\r` of a `\r\n` is not needed,
    /// as it is not part of the line.
    kept: Vec<u8>,
    /// The length of the line so far, without the separator.
    len: u64,
    /// The last byte of the line so far.
    last: u8,
    /// Whether the line was given, and the next call starts another.
    done: bool,
}

impl Core {
    fn new(max: usize, separator: u8, crlf: bool) -> Self {
        Self {
            max,
            separator,
            crlf,
            kept: Vec::new(),
            len: 0,
            last: 0,
            done: false,
        }
    }

    /// Starts a new line, if the last one was given.
    fn begin(&mut self) {
        if self.done {
            self.kept.clear();
            self.len = 0;
            self.done = false;
        }
    }

    /// Takes `buf` up to the separator: how many bytes it used, and whether
    /// the line ended.
    fn feed(&mut self, buf: &[u8]) -> (usize, bool) {
        if let Some(at) = memchr::memchr(self.separator, buf) {
            self.keep(&buf[..at]);
            (at + 1, true)
        } else {
            self.keep(buf);
            (buf.len(), false)
        }
    }

    /// Counts `part`, and keeps what fits of it.
    fn keep(&mut self, part: &[u8]) {
        let Some(&last) = part.last() else {
            return;
        };
        self.last = last;
        self.len = self
            .len
            .saturating_add(u64::try_from(part.len()).unwrap_or(u64::MAX));
        let room = self.max.saturating_sub(self.kept.len());
        let part = &part[..part.len().min(room)];
        if part.is_empty() {
            return;
        }
        // It grows as a vector does, but never past the limit.
        let need = self.kept.len() + part.len();
        if need > self.kept.capacity() {
            let size = need
                .max(self.kept.capacity().saturating_mul(2))
                .min(self.max);
            self.kept.reserve_exact(size - self.kept.len());
        }
        self.kept.extend_from_slice(part);
    }

    /// The line that ended with the separator.
    fn ended(&mut self) -> Line<'_> {
        self.done = true;
        let mut len = self.len;
        if self.crlf && len > 0 && self.last == b'\r' {
            len -= 1;
        }
        judge(&self.kept, len, self.max, Line::Whole)
    }

    /// The last line, at the end of the input, if there is one.
    fn end(&mut self) -> Option<Line<'_>> {
        if self.len == 0 {
            return None;
        }
        self.done = true;
        Some(judge(&self.kept, self.len, self.max, Line::Unended))
    }

    /// A line that is all in `line`, without its separator.
    fn lend<'a>(&self, line: &'a [u8]) -> Line<'a> {
        let line = match line.split_last() {
            Some((b'\r', rest)) if self.crlf => rest,
            _ => line,
        };
        let len = u64::try_from(line.len()).unwrap_or(u64::MAX);
        judge(line, len, self.max, Line::Whole)
    }
}

/// A line of `len` bytes, of which `bytes` holds at least the first ones up
/// to the limit.
fn judge<'a>(bytes: &'a [u8], len: u64, max: usize, fits: fn(&'a [u8]) -> Line<'a>) -> Line<'a> {
    match usize::try_from(len) {
        Ok(len) if len <= max => fits(&bytes[..len]),
        _ => Line::TooLong {
            start: &bytes[..max],
            len,
        },
    }
}

/// The lines of a [`BufRead`], each one up to a limit of bytes.
///
/// It keeps at most `max` bytes of a line, besides the buffer of the reader.
/// A line that ends in that buffer is lent from it, without a copy.
///
/// An error of the reader is returned, and the line in progress is kept:
/// calling [`next`](Lines::next) again goes on with it, so a read timeout
/// of a socket loses nothing. [`ErrorKind::Interrupted`](io::ErrorKind)
/// is retried.
#[derive(Debug)]
pub struct Lines<R> {
    reader: R,
    core: Core,
    /// The bytes of the line lent from the reader, to consume before reading
    /// again.
    lent: usize,
}

impl<R: BufRead> Lines<R> {
    /// Lines that end with `\n` or `\r\n`, of at most `max` bytes without
    /// their end.
    pub fn new(reader: R, max: usize) -> Self {
        Self::make(reader, Core::new(max, b'\n', true))
    }

    /// Lines that end with `separator` alone, such as `b'\0'`, of at most
    /// `max` bytes without it. Nothing else is taken out: with `b'\n'`, a
    /// `\r` before it stays in the line.
    pub fn with_separator(reader: R, max: usize, separator: u8) -> Self {
        Self::make(reader, Core::new(max, separator, false))
    }

    fn make(reader: R, core: Core) -> Self {
        Self {
            reader,
            core,
            lent: 0,
        }
    }

    /// The limit of a line, in bytes, without its end.
    pub fn max(&self) -> usize {
        self.core.max
    }

    /// The next line, or `None` at the end of the input.
    ///
    /// # Errors
    ///
    /// The errors of the reader, except [`ErrorKind::Interrupted`](io::ErrorKind),
    /// which is retried. The line in progress is kept for the next call.
    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> io::Result<Option<Line<'_>>> {
        self.give_back();
        self.core.begin();
        let at = loop {
            let buf = match self.reader.fill_buf() {
                Ok(buf) => buf,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) => return Err(error),
            };
            if buf.is_empty() {
                return Ok(self.core.end());
            }
            if self.core.len == 0
                && let Some(at) = memchr::memchr(self.core.separator, buf)
            {
                break at;
            }
            let (used, ended) = self.core.feed(buf);
            self.reader.consume(used);
            if ended {
                return Ok(Some(self.core.ended()));
            }
        };
        // The whole line is in the buffer: lend it from there. Asked again,
        // the reader gives the same bytes without reading, as `BufRead`
        // says: its buffer is not empty. (The borrow of the first time
        // cannot leave the loop.)
        let buf = self.reader.fill_buf()?;
        if buf.get(at) != Some(&self.core.separator) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "the reader gave other bytes when asked again",
            ));
        }
        self.lent = at + 1;
        self.core.done = true;
        Ok(Some(self.core.lend(&buf[..at])))
    }

    /// The reader. The last line given may still be in its buffer, when it
    /// was lent from there: it is consumed by the next call of
    /// [`next`](Lines::next), [`get_mut`](Lines::get_mut) or
    /// [`into_inner`](Lines::into_inner).
    pub fn get_ref(&self) -> &R {
        &self.reader
    }

    /// The reader, at the start of the line after the last one given,
    /// unless an error came in the middle of a line: then the start of that
    /// line is kept here, and the reader is past it.
    pub fn get_mut(&mut self) -> &mut R {
        self.give_back();
        &mut self.reader
    }

    /// The reader, at the start of the line after the last one given. What
    /// was kept of a line in progress, after an error, is lost.
    pub fn into_inner(mut self) -> R {
        self.give_back();
        self.reader
    }

    fn give_back(&mut self) {
        let lent = std::mem::take(&mut self.lent);
        if lent > 0 {
            self.reader.consume(lent);
        }
    }
}

#[cfg(feature = "tokio")]
mod asynchronous;
#[cfg(feature = "tokio")]
pub use asynchronous::AsyncLines;

/// The examples of the README, run as tests.
#[cfg(all(doctest, feature = "tokio"))]
#[doc = include_str!("../README.md")]
struct Readme;
