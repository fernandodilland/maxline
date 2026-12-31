//! `AsyncLines` against the model, cancelled at random points.
#![cfg(feature = "tokio")]

mod common;

use common::{End, Got, model};
use maxline::{AsyncLines, Line};
use proptest::prelude::*;
use std::future::Future;
use std::io;
use std::pin::{Pin, pin};
use std::task::{Context, Poll, Waker};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncWriteExt, BufReader, ReadBuf};

/// A reader that gives its pieces, and is not ready before each one, or is
/// interrupted.
struct Slow<'a> {
    pieces: Vec<&'a [u8]>,
    ready: bool,
    interrupt: bool,
}

impl<'a> Slow<'a> {
    fn new(data: &'a [u8], cuts: &[usize]) -> Self {
        let mut cuts: Vec<usize> = cuts.iter().map(|&cut| cut.min(data.len())).collect();
        cuts.extend([0, data.len()]);
        cuts.sort_unstable();
        let pieces = cuts
            .windows(2)
            .map(|w| &data[w[0]..w[1]])
            .filter(|piece| !piece.is_empty())
            .collect();
        Self {
            pieces,
            ready: false,
            interrupt: false,
        }
    }
}

impl AsyncRead for Slow<'_> {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let this = self.get_mut();
        let Some(piece) = this.pieces.first_mut() else {
            return Poll::Ready(Ok(()));
        };
        if !this.ready {
            this.ready = true;
            if this.interrupt {
                return Poll::Ready(Err(io::ErrorKind::Interrupted.into()));
            }
            cx.waker().wake_by_ref();
            return Poll::Pending;
        }
        this.ready = false;
        let n = piece.len().min(buf.remaining());
        buf.put_slice(&piece[..n]);
        *piece = &piece[n..];
        if piece.is_empty() {
            this.pieces.remove(0);
        }
        Poll::Ready(Ok(()))
    }
}

/// Every line, dropping the future of `next` after the `Pending` marked in
/// `cancel`. Returns the lines and how many times it cancelled.
fn read_cancelling<R: tokio::io::AsyncBufRead + Unpin>(
    lines: &mut AsyncLines<R>,
    cancel: &[bool],
) -> (Vec<Got>, usize) {
    let mut cx = Context::from_waker(Waker::noop());
    let mut got = Vec::new();
    let mut pending = 0;
    let mut cancelled = 0;
    loop {
        let mut next = pin!(lines.next());
        let result = loop {
            match next.as_mut().poll(&mut cx) {
                Poll::Ready(result) => break Some(result),
                Poll::Pending => {
                    pending += 1;
                    if cancel[pending % cancel.len()] {
                        break None;
                    }
                }
            }
        };
        match result {
            None => cancelled += 1,
            Some(Ok(Some(line))) => got.push(line.into()),
            Some(Ok(None)) => return (got, cancelled),
            Some(Err(error)) => panic!("{error}"),
        }
    }
}

fn data() -> impl Strategy<Value = Vec<u8>> {
    prop::collection::vec(
        prop::sample::select(vec![b'a', b'\n', b'\r', 0, 0xC3]),
        0..200,
    )
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(3000))]

    #[test]
    fn cancelled_anywhere(
        data in data(),
        max in 0usize..24,
        end in prop::sample::select(vec![End::Newline, End::Only(b'\n'), End::Only(0)]),
        cuts in prop::collection::vec(0usize..220, 0..30),
        capacity in 1usize..16,
        cancel in prop::collection::vec(any::<bool>(), 1..8),
    ) {
        let reader = BufReader::with_capacity(capacity, Slow::new(&data, &cuts));
        let mut lines = match end {
            End::Newline => AsyncLines::new(reader, max),
            End::Only(byte) => AsyncLines::with_separator(reader, max, byte),
        };
        let (got, _) = read_cancelling(&mut lines, &cancel);
        prop_assert_eq!(got, model(&data, max, end));
    }
}

/// Cancelled after every `Pending`: it still gives each line once.
#[test]
fn cancelled_every_time() {
    let data = b"one\r\ntwo three\n\nfour";
    let reader = BufReader::with_capacity(2, Slow::new(data, &[1, 2, 3, 5, 8, 13]));
    let mut lines = AsyncLines::new(reader, 8);
    let (got, cancelled) = read_cancelling(&mut lines, &[true]);
    assert_eq!(got, model(data, 8, End::Newline));
    assert!(cancelled > 10, "{cancelled}");
}

/// With `tokio::select!` and a timer, as a program would: a line that comes
/// in two pieces, with the timer in between. The clock does not really wait, so
/// it does not depend on the computer.
#[test]
fn with_select_and_a_timer() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .start_paused(true)
        .build()
        .unwrap();
    let got = runtime.block_on(async {
        let (mut writer, reader) = tokio::io::duplex(64);
        let send = async move {
            writer.write_all(b"hello ").await.unwrap();
            tokio::time::sleep(Duration::from_millis(50)).await;
            writer.write_all(b"world\nbye\n").await.unwrap();
        };
        let read = async {
            let mut lines = AsyncLines::new(BufReader::new(reader), 64);
            let mut got = Vec::new();
            let mut ticks = 0;
            loop {
                tokio::select! {
                    line = lines.next() => match line.unwrap() {
                        Some(Line::Whole(bytes)) => got.push(String::from_utf8(bytes.to_vec()).unwrap()),
                        Some(other) => panic!("{other:?}"),
                        None => break,
                    },
                    () = tokio::time::sleep(Duration::from_millis(10)) => ticks += 1,
                }
            }
            assert!(ticks > 0);
            got
        };
        tokio::join!(send, read).1
    });
    assert_eq!(got, ["hello world", "bye"]);
}

/// `Interrupted` is retried, before each piece.
#[test]
fn interrupted_is_retried() {
    let data = b"one\r\ntwo\n\nthree";
    let mut slow = Slow::new(data, &[1, 2, 5, 8, 9]);
    slow.interrupt = true;
    let mut lines = AsyncLines::new(BufReader::with_capacity(3, slow), 8);
    let (got, cancelled) = read_cancelling(&mut lines, &[false]);
    assert_eq!(got, model(data, 8, End::Newline));
    assert_eq!(cancelled, 0);
}

#[test]
fn the_parts_of_async_lines() {
    let mut lines = AsyncLines::with_separator(&b"a\0b"[..], 4, 0);
    assert_eq!(lines.max(), 4);
    assert_eq!(*lines.get_ref(), b"a\0b");
    let _ = lines.get_mut();
    assert_eq!(lines.into_inner(), b"a\0b");
}
