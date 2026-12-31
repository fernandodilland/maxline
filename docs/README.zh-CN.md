# maxline

[English](../README.md) · [Español](README.es.md) · [Português](README.pt-BR.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · [日本語](README.ja.md) · **简体中文**

[![Software License](https://img.shields.io/badge/license-MIT-brightgreen.svg?style=social)](../LICENSE)
[![crates.io version](https://img.shields.io/crates/v/maxline?style=social&logo=rust)](https://crates.io/crates/maxline)
[![crates.io downloads](https://img.shields.io/crates/d/maxline?style=social&logo=rust)](https://crates.io/crates/maxline)
[![docs.rs](https://img.shields.io/docsrs/maxline?style=social&logo=docsdotrs)](https://docs.rs/maxline)
[![CI](https://img.shields.io/github/actions/workflow/status/fernandodilland/maxline/ci.yml?style=social&logo=githubactions&label=CI)](https://github.com/fernandodilland/maxline/actions/workflows/ci.yml)

按长度上限逐行读取：上限以内的行原样保留；对于更长的行，跳过其余部分而不存储，并告诉你，然后继续读下一行。

`read_line`、`lines()` 和 `read_until` 会一直读到行尾，无论行尾有多远，所以没有尽头的一行会耗尽程序的内存。设置上限的常见做法都不够用：

- 读完之后再检查长度就太晚了：内存已经用掉了。
- 对每一行使用 `take(limit)`，会把长行切成几段，它的结尾会作为单独的一行出现。长度由发送方决定，所以这一行从哪里开始也由发送方决定。
- 只使用一次 `take(limit)`，读取会在遇到第一个长行时停止。

## 用法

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

- `Lines::new(reader, max)` 读取一个 `BufRead`。行以 `\n` 或 `\r\n` 结尾，`max` 不计入行尾。`Lines::with_separator(reader, max, b'\0')` 用另一个字节作为行尾。
- `Line::Whole` 是已经结束的一行。
- `Line::Unended` 表示输入结束时没有分隔符：例如末尾没有换行符的文件，或者在一行中间关闭的连接。
- `Line::TooLong { start, len }` 是被跳过的一行：`start` 保存它的前 `max` 个字节，让你知道是哪一行，`len` 是它的长度。

`Whole` 和 `Unended` 都绝不会超过 `max`，所以一行中的一段不会被当成一行。行由字节组成：如果某一行不是 UTF-8，`std::str::from_utf8` 只会在这一行上失败，读取会继续。

启用 feature `tokio` 后，`AsyncLines` 可以对 `AsyncBufRead` 做同样的事。它的 `next()` 可以在任何时刻取消，例如在 `tokio::select!` 中，不会丢失任何内容：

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

## 使用之前

- **它不限制时间。** 对方即使每分钟只发一个字节，也会一直保持连接。请给套接字设置读取超时，或者使用 `tokio::time::timeout`：如果在一行中间出错，已读取的内容会保留，下一次调用会从那里继续。
- 它不限制会收到多少行。
- 分隔符是一个字节：不能是单独的 `\r`，也不能是多个字节。
- `Line::Unended` 可能是被截断的一行的开头。请决定如何处理它：文件末尾常常没有换行符，而协议总是有。
- **如果文件还在写入**，例如 `tail -f` 的情况，请在 `None` 处停下。如果等到有了更多内容再次调用 `next()`，原来是 `Unended` 或 `TooLong` 的那一行，其余部分会作为单独的一行出现。
- `Line::TooLong` 中的 `start` 可能在一个字符的中间结束。
- `get_mut()` 和 `into_inner()` 给出的读取器位于下一行的开头。使用 `get_ref()` 时，最后一行可能还在它的缓冲区中。

## 什么时候该用别的

- **在 [tokio-util](https://crates.io/crates/tokio-util) 的 `Framed` 里**，请使用 `LinesCodec::new_with_max_length`。遇到长行后，它会报错，然后流会给出一次 `None`：再次调用它即可继续。
- **没有 I/O，或者使用 `no_std` 时**：[anna](https://crates.io/crates/anna) 分段接收字节。超过其上限的行会变成一个一直存在的错误。
- **你信任的输入**：`read_line` 就够了。

## 速度

用 8 KB 的 `BufReader` 读取 1 MB 的行，与用 `read_until` 读入重复使用的 `Vec` 对比，后者没有上限。使用 [evenbench](https://crates.io/crates/evenbench)（[speed.rs](../benches/speed.rs)）测得，当时电脑上还有其他任务在运行：

| 每行平均长度 | `read_until` | `maxline` | 时间 |
|---:|---:|---:|---:|
| 20 字节 | 1.60 ms | 753 µs | −53% |
| 80 字节 | 594 µs | 326 µs | −45% |
| 1,000 字节 | 194 µs | 117 µs | −40% |
| 6,000 字节 | 160 µs | 104 µs | −35% |

它更快，是因为整行都在缓冲区中时，会直接从那里借出，不用复制。`AsyncLines` 会复制每一行，没有测量过。

在 Linux 上，一行有 100 MB、上限为 64 字节时，进程的内存用 `read_until` 增加了 100 MB，用 `Lines` 增加了 12 KB，用 `AsyncLines` 增加了 16 KB。

## 它是如何检验的

- 与一个一次性切分整个输入的模型对比，每个测试使用 3,000 个随机输入，在任意位置切开，并在一行中间加入错误。
- 与 tokio-util 的解码器对比，每个解码器同样使用 3,000 个随机输入：考虑到它们自己对 `\r` 的规则，得到的行相同。
- `AsyncLines` 在随机的时刻被取消后，给出的行与模型相同。

## 名称

`MAXLINE` 是这个上限在 C 语言中的经典名称，例如 W. Richard Stevens 的 *UNIX Network Programming* 就用了它。

## 最低支持的 Rust 版本

Rust 1.88。它使用 [memchr](https://crates.io/crates/memchr)，只有启用相应的 feature 时才使用 `tokio`。

## 参与贡献

请先阅读 [CONTRIBUTING.md](../CONTRIBUTING.md)，有问题请到 [Discussions](https://github.com/fernandodilland/maxline/discussions) 提问。

## 许可证

[maxline](https://github.com/fernandodilland/maxline) 基于 [MIT 许可证](../LICENSE)发布。
