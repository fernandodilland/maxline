//! `Lines` against the decoders of `tokio-util`, an implementation of its
//! own, with inputs at random. Each decoder is asked again after the error
//! of a long line, as its code expects.

mod common;

use bytes::BytesMut;
use common::{End, Got, read_all};
use futures_core::Stream;
use proptest::prelude::*;
use std::pin::Pin;
use tokio_util::codec::{AnyDelimiterCodec, Decoder, FramedRead, LinesCodec};

/// What a decoder gives for `data` all at once: `Some` for a line, `None`
/// for the error of a long one.
fn decode<D: Decoder>(mut codec: D, data: &[u8]) -> Vec<Option<D::Item>> {
    let mut buf = BytesMut::from(data);
    let mut got = Vec::new();
    loop {
        match codec.decode(&mut buf) {
            Ok(Some(line)) => got.push(Some(line)),
            Ok(None) => break,
            Err(_) => got.push(None),
        }
    }
    loop {
        match codec.decode_eof(&mut buf) {
            Ok(Some(line)) => got.push(Some(line)),
            Ok(None) => break,
            Err(_) => got.push(None),
        }
    }
    got
}

fn lines(data: &[u8], max: usize, separator: u8) -> Vec<Got> {
    read_all(&mut End::Only(separator).lines(data, max), 0)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(3000))]

    /// The same as `AnyDelimiterCodec`, which counts and keeps every byte.
    #[test]
    fn same_as_any_delimiter_codec(
        data in prop::collection::vec(prop::sample::select(vec![b'a', b'\n', b'\r', 0, 0xC3]), 0..300),
        max in 0usize..30,
        separator in prop::sample::select(vec![b'\n', 0]),
    ) {
        let codec = AnyDelimiterCodec::new_with_max_length(vec![separator], vec![separator], max);
        let theirs: Vec<Option<Vec<u8>>> =
            decode(codec, &data).into_iter().map(|line| line.map(|b| b.to_vec())).collect();
        let ours: Vec<Option<Vec<u8>>> = lines(&data, max, separator)
            .into_iter()
            .map(|line| match line {
                Got::Whole(bytes) | Got::Unended(bytes) => Some(bytes),
                Got::TooLong { .. } => None,
            })
            .collect();
        prop_assert_eq!(ours, theirs);
    }

    /// The same as `LinesCodec`, with its rules: it counts the `\r` of a
    /// `\r\n` in the limit, takes it out of the last line too, and drops a
    /// last line that is only `\r`. It wants text.
    #[test]
    fn same_as_lines_codec(
        data in prop::collection::vec(prop::sample::select(vec![b'a', b'\n', b'\r']), 0..300),
        max in 0usize..30,
    ) {
        let theirs: Vec<Option<Vec<u8>>> = decode(LinesCodec::new_with_max_length(max), &data)
            .into_iter()
            .map(|line| line.map(String::into_bytes))
            .collect();
        let strip = |bytes: Vec<u8>| bytes.strip_suffix(b"\r").map_or(bytes.clone(), <[u8]>::to_vec);
        let ours: Vec<Option<Vec<u8>>> = lines(&data, max, b'\n')
            .into_iter()
            .filter_map(|line| match line {
                Got::Unended(bytes) if bytes == b"\r" => None,
                Got::Whole(bytes) | Got::Unended(bytes) => Some(Some(strip(bytes))),
                Got::TooLong { .. } => Some(None),
            })
            .collect();
        prop_assert_eq!(ours, theirs);
    }
}

/// With `FramedRead`, a `while let` loop stops at the error of a long line:
/// the stream then gives `None` once. `Lines` goes on.
#[test]
fn framed_read_stops_at_the_long_line() {
    let data = format!("one\n{}\ntwo\n", "x".repeat(100));
    let mut framed = FramedRead::new(data.as_bytes(), LinesCodec::new_with_max_length(64));
    let mut seen = Vec::new();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    runtime.block_on(async {
        while let Some(line) = next(&mut framed).await {
            seen.push(line.map_err(|error| error.to_string()));
        }
    });
    assert_eq!(
        seen,
        [
            Ok("one".to_owned()),
            Err("max line length exceeded".to_owned())
        ]
    );
    // Asked once more, it goes on.
    let more = runtime.block_on(next(&mut framed));
    assert_eq!(more.map(Result::unwrap), Some("two".to_owned()));

    let got = lines(data.as_bytes(), 64, b'\n');
    assert_eq!(got.len(), 3);
    assert_eq!(got[2], Got::Whole(b"two".to_vec()));
}

/// `StreamExt::next`, without a crate for it.
async fn next<R, D>(framed: &mut FramedRead<R, D>) -> Option<Result<D::Item, D::Error>>
where
    R: tokio::io::AsyncRead + Unpin,
    D: Decoder,
{
    std::future::poll_fn(|cx| Pin::new(&mut *framed).poll_next(cx)).await
}
