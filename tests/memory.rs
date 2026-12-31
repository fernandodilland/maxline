//! The memory, measured from outside: the peak of the process (`VmHWM` of
//! Linux), in a process of its own for each way of reading. A line of
//! 100 MB between two short ones, with a limit of 64 bytes.
#![cfg(target_os = "linux")]

use maxline::{Line, Lines};
use std::io::{self, BufRead, BufReader, Read};
use std::process::Command;

const LONG: u64 = 100_000_000;

/// The peak of this process so far, in bytes.
fn peak() -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    let line = status
        .lines()
        .find(|line| line.starts_with("VmHWM:"))
        .unwrap();
    let kb: u64 = line.split_whitespace().nth(1).unwrap().parse().unwrap();
    kb * 1024
}

fn input() -> impl Read {
    b"one\n"
        .chain(io::repeat(b'x').take(LONG))
        .chain(&b"\ntwo\n"[..])
}

/// What one way of reading gives, as text.
fn read(form: &str) -> Vec<String> {
    let mut seen = Vec::new();
    match form {
        "maxline" => {
            let mut lines = Lines::new(BufReader::new(input()), 64);
            while let Some(line) = lines.next().unwrap() {
                seen.push(match line {
                    Line::Whole(bytes) => String::from_utf8_lossy(bytes).into_owned(),
                    other => format!("{other:?}").chars().take(8).collect(),
                });
            }
        }
        #[cfg(feature = "tokio")]
        "AsyncLines" => {
            use std::future::Future;
            use tokio::io::AsyncReadExt;
            // `&[u8]` reads in both ways: say which.
            let start = AsyncReadExt::take(tokio::io::repeat(b'x'), LONG);
            let start = AsyncReadExt::chain(&b"one\n"[..], start);
            let input = AsyncReadExt::chain(start, &b"\ntwo\n"[..]);
            let mut lines = maxline::AsyncLines::new(tokio::io::BufReader::new(input), 64);
            let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
            loop {
                let mut next = std::pin::pin!(lines.next());
                let line = loop {
                    if let std::task::Poll::Ready(line) = next.as_mut().poll(&mut cx) {
                        break line.unwrap();
                    }
                };
                match line {
                    Some(Line::Whole(bytes)) => {
                        seen.push(String::from_utf8_lossy(bytes).into_owned());
                    }
                    Some(other) => seen.push(format!("{other:?}").chars().take(8).collect()),
                    None => break,
                }
            }
        }
        "read_until" => {
            let mut reader = BufReader::new(input());
            let mut line = Vec::new();
            while reader.read_until(b'\n', &mut line).unwrap() > 0 {
                seen.push(if line.len() > 65 {
                    "TooLong ".to_owned()
                } else {
                    String::from_utf8_lossy(&line).trim_end().to_owned()
                });
                line.clear();
            }
        }
        _ => unreachable!("{form}"),
    }
    seen
}

/// Run alone, by `the_memory_is_bounded`.
#[test]
fn helper() {
    let (Some(form), Some(result)) = (
        std::env::var_os("MAXLINE_FORM"),
        std::env::var_os("MAXLINE_RESULT"),
    ) else {
        return;
    };
    let before = peak();
    let seen = read(form.to_str().unwrap());
    let grew = peak() - before;
    std::fs::write(result, format!("{grew}\n{}", seen.join("|"))).unwrap();
}

#[test]
fn the_memory_is_bounded() {
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let mut forms = vec!["maxline", "read_until"];
    if cfg!(feature = "tokio") {
        forms.insert(1, "AsyncLines");
    }
    for form in forms {
        let result = dir.join(format!("memory-{form}"));
        let status = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "helper", "--quiet", "--test-threads=1"])
            .env("MAXLINE_FORM", form)
            .env("MAXLINE_RESULT", &result)
            .status()
            .unwrap();
        assert!(status.success());
        let said = std::fs::read_to_string(&result).unwrap();
        let (grew, seen) = said.split_once('\n').unwrap();
        let grew: u64 = grew.parse().unwrap();
        println!("{form:<12} {:>9} KB  {seen}", grew / 1024);
        assert_eq!(seen, "one|TooLong |two", "{form}");
        if form == "read_until" {
            // The measure sees it: this one holds the line.
            assert!(grew > LONG / 2, "{grew}");
        } else {
            assert!(grew < 1_000_000, "{form}: {grew}");
        }
    }
}
