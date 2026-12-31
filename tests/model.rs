//! `Lines` against the model, with inputs, limits, pieces and errors at
//! random.

mod common;

use common::{End, Flaky, Got, model, read_all};
use proptest::prelude::*;

/// Bytes that make it hard: the separators, `\r`, and the two of a `ñ`.
fn data() -> impl Strategy<Value = Vec<u8>> {
    prop::collection::vec(
        prop::sample::select(vec![b'a', b'b', b'\n', b'\r', 0, 0xC3, 0xB1]),
        0..200,
    )
}

fn end() -> impl Strategy<Value = End> {
    prop::sample::select(vec![End::Newline, End::Only(b'\n'), End::Only(0)])
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(3000))]

    #[test]
    fn same_as_the_model(
        data in data(),
        max in 0usize..24,
        end in end(),
        cuts in prop::collection::vec(0usize..220, 0..40),
        fails in prop::collection::vec(prop::bool::weighted(0.2), 0..8),
    ) {
        let expected = model(&data, max, end);
        let mut reader = Flaky::new(&data, &cuts, fails);
        let got = {
            let mut lines = end.lines(&mut reader, max);
            read_all(&mut lines, usize::MAX)
        };
        prop_assert_eq!(got, expected);
        // Each time out was returned, and then it went on.
        prop_assert!(reader.errors >= reader.timeouts);
    }

    /// Once it ends, it stays at the end.
    #[test]
    fn after_the_end_there_is_nothing(data in data(), max in 0usize..24) {
        let mut lines = End::Newline.lines(&data[..], max);
        while lines.next().unwrap().is_some() {}
        for _ in 0..3 {
            prop_assert!(lines.next().unwrap().is_none());
        }
    }

    /// The reader that `into_inner` gives is at the start of the next line.
    #[test]
    fn the_reader_is_left_after_the_line(
        data in data(),
        max in 0usize..24,
        take in 0usize..6,
        cuts in prop::collection::vec(0usize..220, 0..10),
    ) {
        let expected = model(&data, max, End::Newline);
        let mut reader = Flaky::new(&data, &cuts, vec![]);
        let mut lines = End::Newline.lines(&mut reader, max);
        let mut got: Vec<Got> = Vec::new();
        for _ in 0..take {
            match lines.next().unwrap() {
                Some(line) => got.push(line.into()),
                None => break,
            }
        }
        let rest = lines.into_inner();
        let mut lines = End::Newline.lines(rest, max);
        got.extend(read_all(&mut lines, 0));
        prop_assert_eq!(got, expected);
    }
}

#[test]
fn the_model_itself() {
    use Got::{TooLong, Unended, Whole};
    let got = model(b"one\r\n\nlong line\r\nend", 4, End::Newline);
    assert_eq!(
        got,
        [
            Whole(b"one".to_vec()),
            Whole(vec![]),
            TooLong {
                start: b"long".to_vec(),
                len: 9
            },
            Unended(b"end".to_vec()),
        ]
    );
    assert_eq!(model(b"", 4, End::Newline), []);
    assert_eq!(
        model(b"a\r\n", 4, End::Only(b'\n')),
        [Whole(b"a\r".to_vec())]
    );
}
