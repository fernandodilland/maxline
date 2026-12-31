# maxline

[English](../README.md) · **Español** · [Português](README.pt-BR.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · [日本語](README.ja.md) · [简体中文](README.zh-CN.md)

[![Software License](https://img.shields.io/badge/license-MIT-brightgreen.svg?style=social)](../LICENSE)
[![crates.io version](https://img.shields.io/crates/v/maxline?style=social&logo=rust)](https://crates.io/crates/maxline)
[![crates.io downloads](https://img.shields.io/crates/d/maxline?style=social&logo=rust)](https://crates.io/crates/maxline)
[![docs.rs](https://img.shields.io/docsrs/maxline?style=social&logo=docsdotrs)](https://docs.rs/maxline)
[![CI](https://img.shields.io/github/actions/workflow/status/fernandodilland/maxline/ci.yml?style=social&logo=githubactions&label=CI)](https://github.com/fernandodilland/maxline/actions/workflows/ci.yml)

Lee renglones con un tope de largo: guarda un renglón hasta el tope, se salta el resto de uno más largo
sin guardarlo, avisa y sigue con el siguiente.

`read_line`, `lines()` y `read_until` leen hasta el fin del renglón, esté donde esté, así que un renglón
sin fin agota la memoria del programa. Las formas de siempre de poner un tope no alcanzan:

- Revisar el largo después de leer es tarde: la memoria ya se gastó.
- `take(limit)` en cada renglón parte un renglón largo en pedazos, y su final sale como un renglón
  aparte. Quien manda elige el largo, así que elige dónde empieza ese renglón.
- `take(limit)` una sola vez detiene la lectura en el primer renglón largo.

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

- `Lines::new(reader, max)` lee un `BufRead`. Los renglones terminan con `\n` o `\r\n`, y `max` no
  cuenta el fin. `Lines::with_separator(reader, max, b'\0')` toma otro byte como fin.
- `Line::Whole` es un renglón que terminó.
- `Line::Unended` es el final de la entrada sin separador: un archivo sin el último salto de renglón, o
  una conexión que se cerró a medio renglón.
- `Line::TooLong { start, len }` es un renglón que se saltó: `start` trae sus primeros `max` bytes,
  para saber cuál era, y `len` su largo.

Ni `Whole` ni `Unended` pasan nunca de `max`, así que un pedazo de renglón no se puede tomar por un
renglón. Los renglones son bytes: si uno no es UTF-8, `std::str::from_utf8` falla solo para ese, y la
lectura sigue.

Con la opción `tokio`, `AsyncLines` hace lo mismo con un `AsyncBufRead`. Su `next()` se puede cancelar en
cualquier punto, como en `tokio::select!`, sin perder nada:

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

## Antes de usarla

- **No limita el tiempo.** Quien manda un byte por minuto sigue conectado. Dale al socket un tiempo límite
  de lectura, o usa `tokio::time::timeout`: un error a medio renglón guarda lo leído, y la siguiente
  llamada sigue desde ahí.
- No limita cuántos renglones llegan.
- El separador es un byte: no `\r` solo, ni varios bytes.
- `Line::Unended` puede ser el inicio de un renglón cortado. Decide qué hacer con él: un archivo muchas
  veces no tiene el último salto de renglón, y un protocolo siempre lo tiene.
- **Con un archivo que se sigue escribiendo**, como en `tail -f`, detente en `None`. Si se llama otra vez a
  `next()` cuando ya hay más, el resto de un renglón que fue `Unended` o `TooLong` sale como un renglón
  aparte.
- `start` en `Line::TooLong` puede terminar a la mitad de un carácter.
- `get_mut()` e `into_inner()` dan el lector al inicio del renglón siguiente. Con `get_ref()`, el último
  renglón puede seguir en su memoria.

## Cuándo conviene otra cosa

- **Dentro de un `Framed` de [tokio-util](https://crates.io/crates/tokio-util)**, usa
  `LinesCodec::new_with_max_length`. Después de un renglón largo da un error, y luego el stream da `None`
  una vez: vuelve a preguntarle para seguir.
- **Sin entrada ni salida, o `no_std`**: [anna](https://crates.io/crates/anna) recibe los bytes en pedazos.
  Un renglón que pasa su tope es un error que se queda.
- **Entrada de confianza**: basta `read_line`.

## Rapidez

Leer 1 MB de renglones con un `BufReader` de 8 KB, contra `read_until` a un `Vec` que se reusa, que no tiene
tope. Medido con [evenbench](https://crates.io/crates/evenbench) ([speed.rs](../benches/speed.rs)), en una
computadora ocupada:

| Renglones de, en promedio | `read_until` | `maxline` | Tiempo |
|---:|---:|---:|---:|
| 20 bytes | 1.60 ms | 753 µs | −53% |
| 80 bytes | 594 µs | 326 µs | −45% |
| 1,000 bytes | 194 µs | 117 µs | −40% |
| 6,000 bytes | 160 µs | 104 µs | −35% |

Es más rápida porque un renglón que está entero en la memoria del lector se presta desde ahí, sin copiarlo.
`AsyncLines` copia cada renglón, y no se midió.

Con un renglón de 100 MB y un tope de 64 bytes, en Linux, la memoria del proceso creció 100 MB con
`read_until`, 12 KB con `Lines` y 16 KB con `AsyncLines`.

## Cómo se comprobó

- Contra un modelo que parte la entrada completa de una vez, con 3,000 entradas al azar en cada prueba,
  cortadas en cualquier lugar, y con errores a medio renglón.
- Contra los decodificadores de tokio-util, también con 3,000 entradas al azar para cada uno: los mismos
  renglones, tomando en cuenta sus propias reglas para `\r`.
- `AsyncLines`, cancelada en puntos al azar, da los mismos renglones que el modelo.

## El nombre

`MAXLINE` es el nombre clásico de este tope en C, como en *UNIX Network Programming*, de W. Richard Stevens.

## Versión mínima de Rust

Rust 1.88. Usa [memchr](https://crates.io/crates/memchr), y `tokio` solo con su opción.

## Cómo contribuir

Lee primero [CONTRIBUTING.md](../CONTRIBUTING.md), y usa
[Discussions](https://github.com/fernandodilland/maxline/discussions) para las preguntas.

## Licencia

[maxline](https://github.com/fernandodilland/maxline) se publica bajo la [licencia MIT](../LICENSE).
