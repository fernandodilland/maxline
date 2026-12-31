# maxline

[English](../README.md) · [Español](README.es.md) · [Português](README.pt-BR.md) · **Français** · [Deutsch](README.de.md) · [日本語](README.ja.md) · [简体中文](README.zh-CN.md)

[![Software License](https://img.shields.io/badge/license-MIT-brightgreen.svg?style=social)](../LICENSE)
[![crates.io version](https://img.shields.io/crates/v/maxline?style=social&logo=rust)](https://crates.io/crates/maxline)
[![crates.io downloads](https://img.shields.io/crates/d/maxline?style=social&logo=rust)](https://crates.io/crates/maxline)
[![docs.rs](https://img.shields.io/docsrs/maxline?style=social&logo=docsdotrs)](https://docs.rs/maxline)
[![CI](https://img.shields.io/github/actions/workflow/status/fernandodilland/maxline/ci.yml?style=social&logo=githubactions&label=CI)](https://github.com/fernandodilland/maxline/actions/workflows/ci.yml)

Lit des lignes avec une limite de longueur : il garde une ligne jusqu'à la limite, saute le reste d'une ligne
plus longue sans le garder, vous prévient et passe à la suivante.

`read_line`, `lines()` et `read_until` lisent jusqu'à la fin de la ligne, aussi loin qu'elle soit : une ligne
sans fin épuise donc la mémoire du programme. Les façons habituelles de fixer une limite ne suffisent pas :

- Vérifier la longueur après la lecture, c'est trop tard : la mémoire est déjà utilisée.
- `take(limit)` sur chaque ligne coupe une ligne longue en morceaux, et sa fin ressort comme une ligne à part.
  Celui qui envoie choisit la longueur : il choisit donc où cette ligne commence.
- `take(limit)` une seule fois arrête la lecture à la première ligne trop longue.

## Utilisation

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

- `Lines::new(reader, max)` lit un `BufRead`. Les lignes se terminent par `\n` ou `\r\n`, et `max` ne compte pas
  cette fin. `Lines::with_separator(reader, max, b'\0')` prend un autre octet comme fin.
- `Line::Whole` est une ligne qui s'est terminée.
- `Line::Unended` est la fin de l'entrée sans le séparateur : un fichier sans dernier saut de ligne, ou une
  connexion qui s'est fermée au milieu d'une ligne.
- `Line::TooLong { start, len }` est une ligne qui a été sautée : `start` contient ses `max` premiers octets,
  pour savoir laquelle c'était, et `len` sa longueur.

Ni `Whole` ni `Unended` ne dépassent jamais `max` : un morceau de ligne ne peut donc pas être pris pour une
ligne. Les lignes sont des octets : si l'une d'elles n'est pas en UTF-8, `std::str::from_utf8` échoue pour elle
seule, et la lecture continue.

Avec la fonctionnalité `tokio`, `AsyncLines` fait la même chose avec un `AsyncBufRead`. Son `next()` peut être
annulé à tout moment, comme dans `tokio::select!`, et rien n'est perdu :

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

## Avant de l'utiliser

- **Il ne limite pas le temps.** Celui qui envoie un octet par minute reste connecté. Donnez au socket un délai
  d'expiration en lecture, ou utilisez `tokio::time::timeout` : une erreur au milieu d'une ligne conserve ce qui
  a été lu, et l'appel suivant reprend à cet endroit.
- Il ne limite pas le nombre de lignes reçues.
- Le séparateur est un seul octet : pas `\r` seul, ni plusieurs octets.
- `Line::Unended` peut être le début d'une ligne coupée. Décidez quoi en faire : un fichier n'a souvent pas de
  dernier saut de ligne, et un protocole en a toujours un.
- **Avec un fichier encore en cours d'écriture**, comme dans `tail -f`, arrêtez-vous à `None`. Si `next()` est
  rappelé quand il y a du nouveau, le reste d'une ligne qui était `Unended` ou `TooLong` arrive comme une ligne
  à part.
- `start` dans `Line::TooLong` peut se terminer au milieu d'un caractère.
- `get_mut()` et `into_inner()` donnent le lecteur au début de la ligne suivante. Avec `get_ref()`, la dernière
  ligne peut encore se trouver dans son tampon.

## Quand utiliser autre chose

- **Dans un `Framed` de [tokio-util](https://crates.io/crates/tokio-util)**, utilisez
  `LinesCodec::new_with_max_length`. Après une ligne trop longue, il donne une erreur, puis le stream donne
  `None` une fois : interrogez-le de nouveau pour continuer.
- **Sans entrées-sorties, ou en `no_std`** : [anna](https://crates.io/crates/anna) reçoit les octets par
  morceaux. Une ligne qui dépasse sa limite est une erreur qui reste.
- **Une entrée à laquelle vous faites confiance** : `read_line` suffit.

## Vitesse

Lecture de 1 Mo de lignes avec un `BufReader` de 8 Ko, comparée à `read_until`, qui n'a pas de limite et lit
dans un `Vec` réutilisé. Mesuré avec [evenbench](https://crates.io/crates/evenbench)
([speed.rs](../benches/speed.rs)), sur un ordinateur où d'autres travaux étaient en cours :

| Longueur moyenne des lignes | `read_until` | `maxline` | Temps |
|---:|---:|---:|---:|
| 20 octets | 1,60 ms | 753 µs | −53 % |
| 80 octets | 594 µs | 326 µs | −45 % |
| 1 000 octets | 194 µs | 117 µs | −40 % |
| 6 000 octets | 160 µs | 104 µs | −35 % |

Il est plus rapide parce qu'une ligne qui se trouve entière dans le tampon est prêtée directement, sans copie.
`AsyncLines` copie chaque ligne, et n'a pas été mesuré.

Avec une ligne de 100 Mo et une limite de 64 octets, sous Linux, la mémoire du processus a augmenté de 100 Mo
avec `read_until`, de 12 Ko avec `Lines` et de 16 Ko avec `AsyncLines`.

## Comment il a été vérifié

- Comparé à un modèle qui découpe toute l'entrée d'un coup, avec 3 000 entrées aléatoires pour chaque test,
  coupées n'importe où, et avec des erreurs au milieu d'une ligne.
- Comparé aux décodeurs de tokio-util, également avec 3 000 entrées aléatoires pour chacun : les mêmes lignes,
  compte tenu de leurs propres règles pour `\r`.
- `AsyncLines`, annulé à des moments aléatoires, donne les mêmes lignes que le modèle.

## Le nom

`MAXLINE` est le nom classique de cette limite en C, comme dans *UNIX Network Programming*, de W. Richard
Stevens.

## Version minimale de Rust prise en charge

Rust 1.88. Il utilise [memchr](https://crates.io/crates/memchr), et `tokio` seulement avec sa fonctionnalité.

## Contribuer

Lisez d'abord
[CONTRIBUTING.md](../CONTRIBUTING.md), et utilisez les
[Discussions](https://github.com/fernandodilland/maxline/discussions) pour vos questions.

## Licence

[maxline](https://github.com/fernandodilland/maxline) est distribué sous la [licence MIT](../LICENSE).
