# maxline

**English** · [Español](docs/README.es.md) · [Português](docs/README.pt-BR.md) · [Français](docs/README.fr.md) · [Deutsch](docs/README.de.md) · [日本語](docs/README.ja.md) · [简体中文](docs/README.zh-CN.md)

[![Software License](https://img.shields.io/badge/license-MIT-brightgreen.svg?style=social)](LICENSE)
[![crates.io version](https://img.shields.io/crates/v/maxline?style=social&logo=rust)](https://crates.io/crates/maxline)
[![crates.io downloads](https://img.shields.io/crates/d/maxline?style=social&logo=rust)](https://crates.io/crates/maxline)
[![docs.rs](https://img.shields.io/docsrs/maxline?style=social&logo=docsdotrs)](https://docs.rs/maxline)
[![CI](https://img.shields.io/github/actions/workflow/status/fernandodilland/maxline/ci.yml?style=social&logo=githubactions&label=CI)](https://github.com/fernandodilland/maxline/actions/workflows/ci.yml)

Reads lines with a length limit: it keeps a line up to the limit, skips the rest of a longer one
without storing it, says so, and goes on with the next.

`read_line`, `lines()` and `read_until` read until the end of the line, however far it is, so a line
with no end uses up the memory of the program. The usual ways to set a limit do not hold:

- Checking the length after reading is too late: the memory is already used.
- `take(limit)` on each line cuts a long line into pieces, and its end comes out as a line of
  its own. The sender chooses the length, so it chooses where that line starts.
- `take(limit)` once stops the reading at the first long line.

## Usage

```sh
cargo add maxline
```

```rust
use maxline::{Line, Lines};

fn main() -> std::io::Result<()> {
    let input = format!("one\n{}DROP TABLE\ntwo\r\n", "x".repeat(130));
    let mut lines = Lines::new(input.as_bytes(), 64);
    let mut seen = Vec::new();
    while let Some(line) = lines.next()? {
        match line {
            Line::Whole(bytes) => seen.push(String::from_utf8_lossy(bytes).into_owned()),
            Line::TooLong { len, .. } => seen.push(format!("[skipped, {len} bytes]")),
            Line::Unended(bytes) => seen.push(format!("[cut, {} bytes]", bytes.len())),
        }
    }
    assert_eq!(seen, ["one", "[skipped, 140 bytes]", "two"]);
    Ok(())
}
```

- `Lines::new(reader, max)` reads a `BufRead`. Lines end with `\n` or `\r\n`, and `max` does not
  count the end. `Lines::with_separator(reader, max, b'\0')` takes another byte as the end.
- `Line::Whole` is a line that ended.
- `Line::Unended` is the end of the input without the separator: a file without a last line break,
  or a connection that closed in the middle of a line.
- `Line::TooLong { start, len }` is a line that was skipped: `start` holds its first `max` bytes, to
  tell which one it was, and `len` its length.

Neither `Whole` nor `Unended` is ever longer than `max`, so a piece of a line cannot be taken for a
line. Lines are bytes: if one is not UTF-8, `std::str::from_utf8` fails for that line alone, and the
reading goes on.

With the feature `tokio`, `AsyncLines` does the same with an `AsyncBufRead`. Its `next()` can be
cancelled at any point, as in `tokio::select!`, and nothing is lost:

```rust
use maxline::AsyncLines;
use tokio::io::AsyncBufRead;

async fn serve(reader: impl AsyncBufRead + Unpin) -> std::io::Result<()> {
    let mut lines = AsyncLines::new(reader, 64 * 1024);
    while let Some(line) = lines.next().await? {
        println!("{line:?}");
    }
    Ok(())
}
```

## Before you use it

- **It does not limit the time.** Whoever sends a byte a minute stays connected. Give the socket a
  read timeout, or use `tokio::time::timeout`: an error in the middle of a line keeps what was read,
  and the next call goes on with it.
- It does not limit how many lines come.
- The separator is one byte: not `\r` alone, nor several bytes.
- `Line::Unended` may be the start of a line that was cut. Decide what to do with it: a file often has
  no last line break, and a protocol always has one.
- **With a file that is still being written**, as in `tail -f`, stop at `None`. If `next()` is called
  again when there is more, the rest of a line that was `Unended` or `TooLong` comes as a line of its
  own.
- `start` in `Line::TooLong` may end inside a character.
- `get_mut()` and `into_inner()` give the reader at the start of the next line. With `get_ref()`, the
  last line may still be in its buffer.

## When to use something else

- **Inside a `Framed` of [tokio-util](https://crates.io/crates/tokio-util)**, use
  `LinesCodec::new_with_max_length`. After a long line it gives an error, and then the stream gives
  `None` once: ask it again to go on.
- **Without I/O, or `no_std`**: [anna](https://crates.io/crates/anna) takes the bytes in pieces. A line
  past its limit is an error that stays.
- **Input that you trust**: `read_line` is enough.

## Speed

Reading 1 MB of lines through a `BufReader` of 8 KB, against `read_until` into a `Vec` that is reused,
which has no limit. Measured with [evenbench](https://crates.io/crates/evenbench)
([speed.rs](benches/speed.rs)), on a busy computer:

| Lines of, on average | `read_until` | `maxline` | Time |
|---:|---:|---:|---:|
| 20 bytes | 1.60 ms | 753 µs | −53% |
| 80 bytes | 594 µs | 326 µs | −45% |
| 1,000 bytes | 194 µs | 117 µs | −40% |
| 6,000 bytes | 160 µs | 104 µs | −35% |

It is faster because a line that is all in the buffer is lent from there, without a copy.
`AsyncLines` copies each line, and was not measured.

With a line of 100 MB and a limit of 64 bytes, on Linux, the memory of the process grew by 100 MB with
`read_until`, 12 KB with `Lines` and 16 KB with `AsyncLines`.

## How it was checked

- Against a model that splits the whole input at once, with 3,000 inputs at random for each test, cut
  anywhere, and with errors in the middle of a line.
- Against the decoders of tokio-util, also with 3,000 inputs at random for each one: the same lines,
  once their own rules for `\r` are taken into account.
- `AsyncLines`, cancelled at random points, gives the same lines as the model.

## The name

`MAXLINE` is the classic name of this limit in C, as in *UNIX Network Programming*, by W. Richard Stevens.

## Minimum supported Rust version

Rust 1.88. It uses [memchr](https://crates.io/crates/memchr), and `tokio` only with its feature.

## Contributing

Read [CONTRIBUTING.md](CONTRIBUTING.md) first, and use
[Discussions](https://github.com/fernandodilland/maxline/discussions) for questions.

## License

[maxline](https://github.com/fernandodilland/maxline) is released under the [MIT license](LICENSE).
