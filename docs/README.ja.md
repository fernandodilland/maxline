# maxline

[English](../README.md) · [Español](README.es.md) · [Português](README.pt-BR.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · **日本語** · [简体中文](README.zh-CN.md)

[![Software License](https://img.shields.io/badge/license-MIT-brightgreen.svg?style=social)](../LICENSE)
[![crates.io version](https://img.shields.io/crates/v/maxline?style=social&logo=rust)](https://crates.io/crates/maxline)
[![crates.io downloads](https://img.shields.io/crates/d/maxline?style=social&logo=rust)](https://crates.io/crates/maxline)
[![docs.rs](https://img.shields.io/docsrs/maxline?style=social&logo=docsdotrs)](https://docs.rs/maxline)
[![CI](https://img.shields.io/github/actions/workflow/status/fernandodilland/maxline/ci.yml?style=social&logo=githubactions&label=CI)](https://github.com/fernandodilland/maxline/actions/workflows/ci.yml)

長さの上限を決めて行を読みます。上限までの行はそのまま保持し、それより長い行の残りはため込まずに飛ばします。飛ばしたことを知らせて、次の行に進みます。

`read_line`、`lines()`、`read_until` は、行の終わりがどれほど先でも、そこまで読みます。そのため、終わりのない行はプログラムのメモリを使い切ってしまいます。上限を設けるよくある方法では、これを防げません。

- 読んだ後で長さを調べるのでは遅すぎます。メモリはすでに使われています。
- 行ごとに `take(limit)` を使うと、長い行が細かく切られ、その終わりの部分が独立した行として出てきます。長さを決めるのは送る側なので、その行がどこから始まるかも送る側が決められます。
- `take(limit)` を一度だけ使うと、最初の長い行で読み取りが止まります。

## 使い方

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

- `Lines::new(reader, max)` は `BufRead` を読みます。行は `\n` か `\r\n` で終わり、`max` にその終わりは含まれません。`Lines::with_separator(reader, max, b'\0')` では、別のバイトを行の終わりにします。
- `Line::Whole` は、終わりまで届いた行です。
- `Line::Unended` は、区切りがないまま入力が終わったものです。最後の改行がないファイルや、行の途中で閉じられた接続がこれに当たります。
- `Line::TooLong { start, len }` は、飛ばされた行です。`start` には、どの行か分かるように最初の `max` バイトが入り、`len` にはその長さが入ります。

`Whole` も `Unended` も、`max` より長くなることは決してないので、行の切れ端が行と取り違えられることはありません。行はバイト列です。UTF-8 でない行があっても、`std::str::from_utf8` が失敗するのはその行だけで、読み取りは続きます。

フィーチャー `tokio` を有効にすると、`AsyncLines` を使って `AsyncBufRead` でも同じことができます。その `next()` は、`tokio::select!` の中のように、どの時点でキャンセルしても、何も失われません。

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

## 使う前に

- **時間は制限しません。** 一分に一バイトずつ送ってくる相手も、接続したままになります。ソケットに読み取りのタイムアウトを設けるか、`tokio::time::timeout` を使ってください。行の途中でエラーになっても、読んだ分は残り、次の呼び出しはその続きから始まります。
- 届く行の数は制限しません。
- 区切りは一バイトです。`\r` だけの区切りや、複数バイトの区切りは使えません。
- `Line::Unended` は、途中で切れた行の始まりかもしれません。どう扱うかを決めてください。ファイルには最後の改行がないことがよくありますが、プロトコルには必ずあります。
- **まだ書き込まれているファイル**では、`tail -f` のときのように、`None` で止まってください。続きが増えてからもう一度 `next()` を呼ぶと、`Unended` や `TooLong` だった行の残りが、独立した行として出てきます。
- `Line::TooLong` の `start` は、文字の途中で終わることがあります。
- `get_mut()` と `into_inner()` は、次の行の先頭にあるリーダーを返します。`get_ref()` では、最後の行がまだそのバッファに残っていることがあります。

## ほかのものを使うほうがよい場合

- **[tokio-util](https://crates.io/crates/tokio-util) の `Framed` の中**では、`LinesCodec::new_with_max_length` を使ってください。長い行の後にはエラーを返し、その次にストリームが一度 `None` を返します。続けるには、もう一度呼び出してください。
- **I/O を使わない場合や、`no_std` の場合**は、[anna](https://crates.io/crates/anna) があります。バイトを少しずつ受け取ります。上限を超えた行は、そのまま残り続けるエラーになります。
- **信頼できる入力**なら、`read_line` で十分です。

## 速度

8 KB の `BufReader` で 1 MB 分の行を読む時間を、使い回す `Vec` に `read_until` で上限なしに読み込む場合と比べました。[evenbench](https://crates.io/crates/evenbench) を使い（[speed.rs](../benches/speed.rs)）、ほかの処理も動いているコンピューターで測りました。

| 行の平均の長さ | `read_until` | `maxline` | 時間 |
|---:|---:|---:|---:|
| 20 バイト | 1.60 ms | 753 µs | −53% |
| 80 バイト | 594 µs | 326 µs | −45% |
| 1,000 バイト | 194 µs | 117 µs | −40% |
| 6,000 バイト | 160 µs | 104 µs | −35% |

速いのは、全体がバッファに入っている行を、コピーせずにそこから直接貸し出すからです。`AsyncLines` は行ごとにコピーします。こちらは測定していません。

Linux で、100 MB の行を 64 バイトの上限で読んだとき、プロセスのメモリの増加は、`read_until` で 100 MB、`Lines` で 12 KB、`AsyncLines` で 16 KB でした。

## テスト方法

- 入力全体を一度に分割するモデルと比べます。テストごとに 3,000 件のランダムな入力を使い、任意の位置で切り、行の途中にエラーも入れます。
- tokio-util のデコーダーとも、それぞれ 3,000 件のランダムな入力で比べます。`\r` についての独自の規則を考慮すれば、同じ行になります。
- `AsyncLines` は、ランダムな時点でキャンセルしても、モデルと同じ行を返します。

## 名前

`MAXLINE` は、C でこの上限に使われてきた古典的な名前です。たとえば、W. Richard Stevens の *UNIX Network Programming* に出てきます。

## サポートする最小の Rust バージョン

Rust 1.88 です。[memchr](https://crates.io/crates/memchr) を使います。`tokio` を使うのは、そのフィーチャーを有効にしたときだけです。

## コントリビューション

まず [CONTRIBUTING.md](../CONTRIBUTING.md) をお読みください。質問には [Discussions](https://github.com/fernandodilland/maxline/discussions) をご利用ください。

## ライセンス

[maxline](https://github.com/fernandodilland/maxline) は [MIT ライセンス](../LICENSE)の下で公開されています。
