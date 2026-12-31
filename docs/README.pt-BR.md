# maxline

[English](../README.md) · [Español](README.es.md) · **Português** · [Français](README.fr.md) · [Deutsch](README.de.md) · [日本語](README.ja.md) · [简体中文](README.zh-CN.md)

[![Software License](https://img.shields.io/badge/license-MIT-brightgreen.svg?style=social)](../LICENSE)
[![crates.io version](https://img.shields.io/crates/v/maxline?style=social&logo=rust)](https://crates.io/crates/maxline)
[![crates.io downloads](https://img.shields.io/crates/d/maxline?style=social&logo=rust)](https://crates.io/crates/maxline)
[![docs.rs](https://img.shields.io/docsrs/maxline?style=social&logo=docsdotrs)](https://docs.rs/maxline)
[![CI](https://img.shields.io/github/actions/workflow/status/fernandodilland/maxline/ci.yml?style=social&logo=githubactions&label=CI)](https://github.com/fernandodilland/maxline/actions/workflows/ci.yml)

Lê linhas com um limite de tamanho: guarda uma linha até o limite, pula o resto de uma mais longa sem guardá-lo,
avisa e segue com a próxima.

`read_line`, `lines()` e `read_until` leem até o fim da linha, por mais longe que ele esteja, então uma linha
sem fim esgota a memória do programa. As formas comuns de pôr um limite não bastam:

- Verificar o tamanho depois de ler é tarde demais: a memória já foi usada.
- `take(limit)` em cada linha corta uma linha longa em pedaços, e o final dela sai como uma linha à parte. Quem
  envia escolhe o tamanho, então escolhe onde essa linha começa.
- `take(limit)` uma única vez interrompe a leitura na primeira linha longa.

## Uso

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

- `Lines::new(reader, max)` lê um `BufRead`. As linhas terminam com `\n` ou `\r\n`, e `max` não conta o fim.
  `Lines::with_separator(reader, max, b'\0')` usa outro byte como fim.
- `Line::Whole` é uma linha que terminou.
- `Line::Unended` é o fim da entrada sem o separador: um arquivo sem a última quebra de linha, ou uma conexão
  que se fechou no meio de uma linha.
- `Line::TooLong { start, len }` é uma linha que foi pulada: `start` traz os seus primeiros `max` bytes, para
  saber qual era, e `len` traz o seu tamanho.

Nem `Whole` nem `Unended` passam de `max`, então um pedaço de linha não pode ser confundido com uma linha. As
linhas são bytes: se uma não é UTF-8, `std::str::from_utf8` falha só nela, e a leitura continua.

Com a feature `tokio`, `AsyncLines` faz o mesmo com um `AsyncBufRead`. O seu `next()` pode ser cancelado em
qualquer ponto, como em `tokio::select!`, e nada se perde:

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

## Antes de usar

- **Ele não limita o tempo.** Quem envia um byte por minuto continua conectado. Defina um tempo limite de
  leitura no socket, ou use `tokio::time::timeout`: um erro no meio de uma linha conserva o que foi lido, e a
  próxima chamada continua a partir daí.
- Ele não limita quantas linhas chegam.
- O separador é um byte: não `\r` sozinho, nem vários bytes.
- `Line::Unended` pode ser o começo de uma linha que foi cortada. Decida o que fazer com ela: um arquivo muitas
  vezes não tem a última quebra de linha, e um protocolo sempre tem.
- **Com um arquivo que ainda está sendo escrito**, como em `tail -f`, pare em `None`. Se `next()` é chamado de
  novo quando já há mais, o resto de uma linha que era `Unended` ou `TooLong` vem como uma linha à parte.
- `start` em `Line::TooLong` pode terminar no meio de um caractere.
- `get_mut()` e `into_inner()` dão o leitor no início da próxima linha. Com `get_ref()`, a última linha ainda
  pode estar no buffer dele.

## Quando usar outra coisa

- **Dentro de um `Framed` do [tokio-util](https://crates.io/crates/tokio-util)**, use
  `LinesCodec::new_with_max_length`. Depois de uma linha longa, ele dá um erro, e em seguida o stream dá `None`
  uma vez: peça de novo para continuar.
- **Sem E/S, ou com `no_std`**: o [anna](https://crates.io/crates/anna) recebe os bytes em pedaços. Uma linha
  que passa do limite dele é um erro que permanece.
- **Entrada em que você confia**: `read_line` basta.

## Velocidade

Leitura de 1 MB de linhas com um `BufReader` de 8 KB, comparada com `read_until`, que não tem limite e lê para
um `Vec` reutilizado. Medido com o [evenbench](https://crates.io/crates/evenbench)
([speed.rs](../benches/speed.rs)), em um computador com outros trabalhos rodando:

| Tamanho médio das linhas | `read_until` | `maxline` | Tempo |
|---:|---:|---:|---:|
| 20 bytes | 1,60 ms | 753 µs | −53% |
| 80 bytes | 594 µs | 326 µs | −45% |
| 1.000 bytes | 194 µs | 117 µs | −40% |
| 6.000 bytes | 160 µs | 104 µs | −35% |

Ele é mais rápido porque uma linha que está inteira no buffer é emprestada dali, sem cópia. `AsyncLines` copia
cada linha, e não foi medido.

Com uma linha de 100 MB e um limite de 64 bytes, no Linux, a memória do processo cresceu 100 MB com
`read_until`, 12 KB com `Lines` e 16 KB com `AsyncLines`.

## Como foi verificado

- Contra um modelo que divide a entrada inteira de uma vez, com 3.000 entradas aleatórias em cada teste,
  cortadas em qualquer lugar, e com erros no meio de uma linha.
- Contra os decodificadores do tokio-util, também com 3.000 entradas aleatórias para cada um: as mesmas linhas,
  levando em conta as regras próprias deles para `\r`.
- `AsyncLines`, cancelado em pontos aleatórios, dá as mesmas linhas que o modelo.

## O nome

`MAXLINE` é o nome clássico deste limite em C, como em *UNIX Network Programming*, de W. Richard Stevens.

## Versão mínima de Rust suportada

Rust 1.88. Ele usa o [memchr](https://crates.io/crates/memchr), e o `tokio` só com a feature correspondente.

## Como contribuir

Leia primeiro o
[CONTRIBUTING.md](../CONTRIBUTING.md) e use as
[Discussions](https://github.com/fernandodilland/maxline/discussions) para perguntas.

## Licença

O [maxline](https://github.com/fernandodilland/maxline) é distribuído sob a [licença MIT](../LICENSE).
