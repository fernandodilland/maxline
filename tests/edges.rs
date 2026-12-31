//! The cases of the measurement, and the edges.

mod common;

use common::{End, Got, read_all};
use maxline::{Line, Lines};
use std::io::{self, BufRead, BufReader, Read};

fn all(data: &[u8], max: usize, end: End) -> Vec<Got> {
    read_all(&mut end.lines(data, max), 0)
}

fn whole(text: &str) -> Got {
    Got::Whole(text.as_bytes().to_vec())
}

/// The sender chooses where a cut line would start: with `take`, the end of
/// a long line comes out as a line of its own. Here it does not.
#[test]
fn the_end_of_a_long_line_is_not_a_line() {
    for separator in [b'\n', 0] {
        let s = char::from(separator);
        let data = format!("one{s}{}DROP TABLE{s}two{s}", "x".repeat(130));
        let got = all(data.as_bytes(), 64, End::Only(separator));
        assert_eq!(
            got,
            [
                whole("one"),
                Got::TooLong {
                    start: vec![b'x'; 64],
                    len: 140
                },
                whole("two"),
            ]
        );
    }
}

/// What `take` does with the same input, for the README: a limit of 64
/// bytes and the end, and an error for a piece that does not end.
#[test]
fn with_take_the_end_of_a_long_line_is_a_line() {
    let data = format!("one\n{}DROP TABLE\ntwo\n", "x".repeat(130));
    let mut reader = data.as_bytes();
    let mut seen = Vec::new();
    loop {
        let mut line = Vec::new();
        let n = (&mut reader).take(65).read_until(b'\n', &mut line).unwrap();
        if n == 0 {
            break;
        }
        seen.push(match line.strip_suffix(b"\n") {
            Some(line) => String::from_utf8(line.to_vec()).unwrap(),
            None => "[too long]".to_owned(),
        });
    }
    assert_eq!(
        seen,
        ["one", "[too long]", "[too long]", "DROP TABLE", "two"]
    );
}

/// A `ñ` cut by the limit: the line is too long, and the next one comes.
#[test]
fn a_letter_cut_by_the_limit() {
    let data = format!("{}ñ and more\ntwo\n", "x".repeat(63));
    let got = all(data.as_bytes(), 64, End::Newline);
    let Got::TooLong { start, len } = &got[0] else {
        panic!("{got:?}");
    };
    assert_eq!(*len, 74);
    assert_eq!(start.len(), 64);
    assert!(std::str::from_utf8(start).is_err());
    assert_eq!(got[1], whole("two"));
}

/// A line that is not text is a line like the others: the reading goes on.
#[test]
fn bytes_that_are_not_text() {
    let got = all(b"\xff\xfe\none\n", 64, End::Newline);
    assert_eq!(got, [Got::Whole(vec![0xff, 0xfe]), whole("one")]);
}

#[test]
fn the_limit_does_not_count_the_end() {
    let eight = "12345678";
    for (data, expected) in [
        (format!("{eight}\n"), whole(eight)),
        (format!("{eight}\r\n"), whole(eight)),
        (
            format!("{eight}9\n"),
            Got::TooLong {
                start: eight.into(),
                len: 9,
            },
        ),
        (
            format!("{eight}9\r\n"),
            Got::TooLong {
                start: eight.into(),
                len: 9,
            },
        ),
        (eight.to_owned(), Got::Unended(eight.into())),
        (
            format!("{eight}9"),
            Got::TooLong {
                start: eight.into(),
                len: 9,
            },
        ),
    ] {
        assert_eq!(
            all(data.as_bytes(), 8, End::Newline),
            [expected],
            "{data:?}"
        );
    }
    // With a separator alone, the `\r` is a byte of the line.
    assert_eq!(
        all(b"1234567\r\n", 8, End::Only(b'\n')),
        [Got::Whole(b"1234567\r".to_vec())]
    );
    assert!(matches!(
        all(b"12345678\r\n", 8, End::Only(b'\n'))[..],
        [Got::TooLong { len: 9, .. }]
    ));
}

#[test]
fn empty_inputs_and_lines() {
    assert_eq!(all(b"", 8, End::Newline), []);
    assert_eq!(all(b"\n", 8, End::Newline), [whole("")]);
    assert_eq!(all(b"\r\n", 8, End::Newline), [whole("")]);
    assert_eq!(all(b"\n\n", 0, End::Newline), [whole(""), whole("")]);
    // A `\r` without `\n` at the end is kept: the line did not end.
    assert_eq!(
        all(b"a\r", 8, End::Newline),
        [Got::Unended(b"a\r".to_vec())]
    );
}

#[test]
fn limit_zero() {
    assert_eq!(
        all(b"\na\n\r\n", 0, End::Newline),
        [
            whole(""),
            Got::TooLong {
                start: vec![],
                len: 1
            },
            whole(""),
        ]
    );
}

#[test]
fn no_limit() {
    let line = "x".repeat(100_000);
    let data = format!("{line}\n{line}");
    assert_eq!(
        all(data.as_bytes(), usize::MAX, End::Newline),
        [whole(&line), Got::Unended(line.clone().into_bytes())]
    );
}

/// A line much longer than the buffer of the reader, which does not fit in
/// memory either (no 200 MB are stored anywhere).
#[test]
fn a_huge_line() {
    let long = 200_000_000;
    let input = b"one\n"
        .chain(io::repeat(b'x').take(long))
        .chain(&b"\ntwo\n"[..]);
    let mut lines = Lines::new(BufReader::new(input), 64);
    assert_eq!(lines.next().unwrap(), Some(Line::Whole(b"one")));
    assert_eq!(
        lines.next().unwrap(),
        Some(Line::TooLong {
            start: &[b'x'; 64],
            len: long
        })
    );
    assert_eq!(lines.next().unwrap(), Some(Line::Whole(b"two")));
    assert_eq!(lines.next().unwrap(), None);
}

/// A reader that reads one byte at a time, and is interrupted before each
/// read. As `BufRead` says, it does not read while it has a byte.
struct Interrupting<'a> {
    data: &'a [u8],
    has: bool,
    count: usize,
}

impl Read for Interrupting<'_> {
    fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
        unreachable!()
    }
}

impl BufRead for Interrupting<'_> {
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        if !self.has && !self.data.is_empty() {
            self.has = true;
            self.count += 1;
            return Err(io::ErrorKind::Interrupted.into());
        }
        Ok(&self.data[..self.data.len().min(1)])
    }

    fn consume(&mut self, amount: usize) {
        if amount > 0 {
            self.data = &self.data[amount..];
            self.has = false;
        }
    }
}

#[test]
fn interrupted_is_retried() {
    let mut reader = Interrupting {
        data: b"\none\r\ntwo",
        has: false,
        count: 0,
    };
    let got = read_all(&mut Lines::new(&mut reader, 8), 0);
    assert_eq!(
        got,
        [whole(""), whole("one"), Got::Unended(b"two".to_vec())]
    );
    assert_eq!(reader.count, 9);
}

/// A reader that does not keep its bytes when asked again, against what
/// `BufRead` says. It is an error, and not a wrong line.
struct Changing {
    calls: usize,
}

impl Read for Changing {
    fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
        unreachable!()
    }
}

impl BufRead for Changing {
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        self.calls += 1;
        Ok(if self.calls % 2 == 1 {
            b"one\n"
        } else {
            b"other"
        })
    }

    fn consume(&mut self, _: usize) {}
}

#[test]
fn a_reader_that_changes_its_bytes() {
    let mut lines = Lines::new(Changing { calls: 0 }, 8);
    let error = lines.next().unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::InvalidData);
}

/// `get_mut` gives the reader after the line lent from it.
#[test]
fn get_mut_after_a_lent_line() {
    let mut lines = Lines::new(&b"one\ntwo\nthree\n"[..], 8);
    assert_eq!(lines.next().unwrap(), Some(Line::Whole(b"one")));
    let mut rest = String::new();
    lines.get_mut().read_line(&mut rest).unwrap();
    assert_eq!(rest, "two\n");
    assert_eq!(lines.next().unwrap(), Some(Line::Whole(b"three")));
    assert_eq!(lines.max(), 8);
    // `get_ref` does not consume: the line lent is still in the buffer.
    assert_eq!(lines.get_ref(), b"three\n");
    assert_eq!(lines.next().unwrap(), None);
    assert_eq!(lines.get_ref(), b"");
}

/// A line that is all in the buffer of the reader is lent from there, and
/// one that is not is copied.
#[test]
fn lent_without_a_copy() {
    let data = b"one\ntwo\n";
    let range = data.as_ptr_range();
    let mut lines = Lines::new(&data[..], 8);
    while let Some(line) = lines.next().unwrap() {
        let Line::Whole(bytes) = line else {
            panic!("{line:?}");
        };
        assert!(range.contains(&bytes.as_ptr()), "copied: {bytes:?}");
    }
    // In pieces of 2 bytes, each line is copied.
    let reader = BufReader::with_capacity(2, &data[..]);
    let mut lines = Lines::new(reader, 8);
    while let Some(line) = lines.next().unwrap() {
        let Line::Whole(bytes) = line else {
            panic!("{line:?}");
        };
        assert!(!range.contains(&bytes.as_ptr()));
    }
}
