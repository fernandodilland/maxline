//! With `anysplit`: the same lines wherever the input is cut.

mod common;

use common::{End, model, read_all};

fn check(input: &[u8], max: usize, end: End) {
    let got = anysplit::check(input, |pieces| {
        let mut lines = end.lines(anysplit::Reader::new(pieces), max);
        read_all(&mut lines, 0)
    });
    assert_eq!(
        got,
        model(input, max, end),
        "{:?}",
        String::from_utf8_lossy(input)
    );
}

#[test]
fn wherever_it_is_cut() {
    let long = format!("one\n{}DROP TABLE\ntwo\n", "x".repeat(118));
    let inputs: [&[u8]; 9] = [
        b"one\r\ntwo\r\n",
        b"\r\n\r\n\n",
        b"exactly8\r\nexactly8\nnine bytes\r\n",
        "un niño\nuna niña\n".as_bytes(),
        b"a\rb\r\r\n\rc",
        b"no end",
        b"zero\0separated\0",
        long.as_bytes(),
        b"",
    ];
    for input in inputs {
        for max in [0, 1, 7, 8, 9, 64, usize::MAX] {
            for end in [End::Newline, End::Only(b'\n'), End::Only(0)] {
                check(input, max, end);
            }
        }
    }
}
