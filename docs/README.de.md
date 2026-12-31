# maxline

[English](../README.md) · [Español](README.es.md) · [Português](README.pt-BR.md) · [Français](README.fr.md) · **Deutsch** · [日本語](README.ja.md) · [简体中文](README.zh-CN.md)

[![Software License](https://img.shields.io/badge/license-MIT-brightgreen.svg?style=social)](../LICENSE)
[![crates.io version](https://img.shields.io/crates/v/maxline?style=social&logo=rust)](https://crates.io/crates/maxline)
[![crates.io downloads](https://img.shields.io/crates/d/maxline?style=social&logo=rust)](https://crates.io/crates/maxline)
[![docs.rs](https://img.shields.io/docsrs/maxline?style=social&logo=docsdotrs)](https://docs.rs/maxline)
[![CI](https://img.shields.io/github/actions/workflow/status/fernandodilland/maxline/ci.yml?style=social&logo=githubactions&label=CI)](https://github.com/fernandodilland/maxline/actions/workflows/ci.yml)

Liest Zeilen mit einer Höchstlänge: Es behält eine Zeile bis zum Limit, überspringt den Rest einer längeren,
ohne ihn zu speichern, sagt Bescheid und macht mit der nächsten weiter.

`read_line`, `lines()` und `read_until` lesen bis zum Ende der Zeile, egal wie weit es entfernt ist. Eine Zeile
ohne Ende braucht deshalb den Speicher des Programms auf. Die üblichen Wege, ein Limit zu setzen, reichen nicht:

- Die Länge erst nach dem Lesen zu prüfen ist zu spät: Der Speicher ist schon belegt.
- `take(limit)` bei jeder Zeile schneidet eine lange Zeile in Stücke, und ihr Ende kommt als eigene Zeile
  heraus. Wer sendet, bestimmt die Länge und damit auch, wo diese Zeile anfängt.
- `take(limit)` nur einmal beendet das Lesen bei der ersten langen Zeile.

## Verwendung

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

- `Lines::new(reader, max)` liest ein `BufRead`. Zeilen enden mit `\n` oder `\r\n`, und `max` zählt dieses Ende
  nicht mit. `Lines::with_separator(reader, max, b'\0')` nimmt ein anderes Byte als Ende.
- `Line::Whole` ist eine Zeile, die zu Ende ist.
- `Line::Unended` ist das Ende der Eingabe ohne das Trennzeichen: eine Datei ohne letzten Zeilenumbruch oder
  eine Verbindung, die mitten in einer Zeile geschlossen wurde.
- `Line::TooLong { start, len }` ist eine Zeile, die übersprungen wurde: `start` enthält ihre ersten `max`
  Bytes, damit man erkennt, welche es war, und `len` ihre Länge.

Weder `Whole` noch `Unended` ist jemals länger als `max`, ein Stück einer Zeile kann also nicht mit einer Zeile
verwechselt werden. Zeilen sind Bytes: Ist eine kein UTF-8, schlägt `std::str::from_utf8` nur bei dieser fehl,
und das Lesen geht weiter.

Mit dem Feature `tokio` macht `AsyncLines` dasselbe mit einem `AsyncBufRead`. Sein `next()` lässt sich an jeder
Stelle abbrechen, wie in `tokio::select!`, und nichts geht verloren:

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

## Bevor du es verwendest

- **Es begrenzt nicht die Zeit.** Wer ein Byte pro Minute sendet, bleibt verbunden. Gib dem Socket ein Zeitlimit
  zum Lesen oder nimm `tokio::time::timeout`: Bei einem Fehler mitten in einer Zeile bleibt das Gelesene
  erhalten, und der nächste Aufruf macht dort weiter.
- Es begrenzt nicht, wie viele Zeilen ankommen.
- Das Trennzeichen ist ein einzelnes Byte: nicht `\r` allein und auch nicht mehrere Bytes.
- `Line::Unended` kann der Anfang einer abgeschnittenen Zeile sein. Entscheide, was du damit machst: Einer Datei
  fehlt oft der letzte Zeilenumbruch, ein Protokoll hat ihn immer.
- **Bei einer Datei, in die noch geschrieben wird**, wie bei `tail -f`, hör bei `None` auf. Wird `next()` noch
  einmal aufgerufen, wenn mehr da ist, kommt der Rest einer Zeile, die `Unended` oder `TooLong` war, als eigene
  Zeile.
- `start` in `Line::TooLong` kann mitten in einem Zeichen enden.
- `get_mut()` und `into_inner()` liefern den Reader am Anfang der nächsten Zeile. Bei `get_ref()` kann die
  letzte Zeile noch in seinem Puffer stehen.

## Wann etwas anderes besser passt

- **In einem `Framed` von [tokio-util](https://crates.io/crates/tokio-util)** nimm
  `LinesCodec::new_with_max_length`. Nach einer langen Zeile gibt es einen Fehler, und danach liefert der Stream
  einmal `None`: Frag ihn noch einmal ab, um weiterzumachen.
- **Ohne Ein- und Ausgabe oder mit `no_std`**: [anna](https://crates.io/crates/anna) nimmt die Bytes in Stücken
  an. Eine Zeile über seinem Limit ist ein Fehler, der bestehen bleibt.
- **Eingaben, denen du vertraust**: `read_line` reicht.

## Geschwindigkeit

Gelesen wird 1 MB an Zeilen mit einem `BufReader` von 8 KB, verglichen mit `read_until`, das kein Limit hat und
in einen wiederverwendeten `Vec` liest. Gemessen mit [evenbench](https://crates.io/crates/evenbench)
([speed.rs](../benches/speed.rs)), auf einem Computer, auf dem noch anderes lief:

| Zeilenlänge im Schnitt | `read_until` | `maxline` | Zeit |
|---:|---:|---:|---:|
| 20 Byte | 1,60 ms | 753 µs | −53 % |
| 80 Byte | 594 µs | 326 µs | −45 % |
| 1.000 Byte | 194 µs | 117 µs | −40 % |
| 6.000 Byte | 160 µs | 104 µs | −35 % |

Es ist schneller, weil eine Zeile, die ganz im Puffer steht, direkt von dort geliehen wird, ohne Kopie.
`AsyncLines` kopiert jede Zeile und wurde nicht gemessen.

Bei einer Zeile von 100 MB und einem Limit von 64 Byte wuchs unter Linux der Speicher des Prozesses mit
`read_until` um 100 MB, mit `Lines` um 12 KB und mit `AsyncLines` um 16 KB.

## Wie es geprüft wurde

- Gegen ein Modell, das die ganze Eingabe auf einmal aufteilt, mit 3.000 zufälligen Eingaben pro Test, an
  beliebigen Stellen geschnitten und mit Fehlern mitten in einer Zeile.
- Gegen die Decoder von tokio-util, ebenfalls mit je 3.000 zufälligen Eingaben: dieselben Zeilen, wenn man ihre
  eigenen Regeln für `\r` berücksichtigt.
- `AsyncLines`, an zufälligen Stellen abgebrochen, liefert dieselben Zeilen wie das Modell.

## Der Name

`MAXLINE` ist der klassische Name dieses Limits in C, wie in *UNIX Network Programming* von W. Richard Stevens.

## Minimal unterstützte Rust-Version

Rust 1.88. Es benutzt [memchr](https://crates.io/crates/memchr) und `tokio` nur mit dem zugehörigen Feature.

## Mitwirken

Lies zuerst [CONTRIBUTING.md](../CONTRIBUTING.md) und
nutze die [Discussions](https://github.com/fernandodilland/maxline/discussions) für Fragen.

## Lizenz

[maxline](https://github.com/fernandodilland/maxline) wird unter der [MIT-Lizenz](../LICENSE) veröffentlicht.
