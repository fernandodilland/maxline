# Changelog

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and
this project adheres to [Semantic Versioning](https://semver.org/).

## [Unreleased]

## [1.0.0] - 2026-12-30

First release.

### Added

- `Lines`: the lines of a `BufRead`, each one up to a limit. A longer line is
  skipped without storing it and comes as `Line::TooLong`; the reading goes on
  with the next one. A line that is all in the buffer of the reader is lent from
  there.
- `Line`: `Whole`, `Unended` (the end of the input without the separator) and
  `TooLong { start, len }`.
- `Lines::with_separator`, for another byte as the end, such as `b'\0'`.
- `AsyncLines`, with the feature `tokio`: the same for an `AsyncBufRead`, and it
  can be cancelled without losing a byte.

[Unreleased]: https://github.com/fernandodilland/maxline/compare/v1.0.0...HEAD
[1.0.0]: https://github.com/fernandodilland/maxline/releases/tag/v1.0.0
