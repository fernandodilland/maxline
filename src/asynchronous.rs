//! [`AsyncLines`], for the readers of `tokio`.

use super::{Core, Line};
use std::io;
use std::pin::Pin;
use std::task::{Context, Poll, ready};
use tokio::io::AsyncBufRead;

/// The lines of an [`AsyncBufRead`] of `tokio`, each one up to a limit of
/// bytes, as [`Lines`](crate::Lines) does.
///
/// Each line is copied into a buffer of its own, of at most `max` bytes.
/// So [`next`](AsyncLines::next) can be cancelled at any point, as in a
/// branch of `tokio::select!` that loses, or by a timeout: what was read
/// stays here, and the next call goes on from it.
///
/// ```
/// # #[tokio::main(flavor = "current_thread")]
/// # async fn main() -> std::io::Result<()> {
/// use maxline::{AsyncLines, Line};
///
/// let input: &[u8] = b"one\ntwo\n";
/// let mut lines = AsyncLines::new(input, 1024);
/// while let Some(line) = lines.next().await? {
///     if let Line::Whole(bytes) = line {
///         println!("{}", String::from_utf8_lossy(bytes));
///     }
/// }
/// # Ok(())
/// # }
/// ```
#[derive(Debug)]
pub struct AsyncLines<R> {
    reader: R,
    core: Core,
}

impl<R: AsyncBufRead + Unpin> AsyncLines<R> {
    /// Lines that end with `\n` or `\r\n`, of at most `max` bytes without
    /// their end.
    pub fn new(reader: R, max: usize) -> Self {
        Self {
            reader,
            core: Core::new(max, b'\n', true),
        }
    }

    /// Lines that end with `separator` alone, of at most `max` bytes without
    /// it. With `b'\n'`, a `\r` before it stays in the line.
    pub fn with_separator(reader: R, max: usize, separator: u8) -> Self {
        Self {
            reader,
            core: Core::new(max, separator, false),
        }
    }

    /// The limit of a line, in bytes, without its end.
    pub fn max(&self) -> usize {
        self.core.max
    }

    /// The next line, or `None` at the end of the input.
    ///
    /// It can be cancelled: nothing that was read is lost.
    ///
    /// # Errors
    ///
    /// The errors of the reader, except [`ErrorKind::Interrupted`](io::ErrorKind),
    /// which is retried. The line in progress is kept for the next call.
    #[allow(clippy::should_implement_trait)]
    pub async fn next(&mut self) -> io::Result<Option<Line<'_>>> {
        self.core.begin();
        let ended = std::future::poll_fn(|cx| self.poll_end(cx)).await?;
        Ok(if ended {
            Some(self.core.ended())
        } else {
            self.core.end()
        })
    }

    /// Reads until the line ends (`true`) or the input does (`false`). Each
    /// step is kept in `core` before the reader is polled again.
    fn poll_end(&mut self, cx: &mut Context<'_>) -> Poll<io::Result<bool>> {
        loop {
            let buf = match ready!(Pin::new(&mut self.reader).poll_fill_buf(cx)) {
                Ok(buf) => buf,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) => return Poll::Ready(Err(error)),
            };
            if buf.is_empty() {
                return Poll::Ready(Ok(false));
            }
            let (used, ended) = self.core.feed(buf);
            Pin::new(&mut self.reader).consume(used);
            if ended {
                return Poll::Ready(Ok(true));
            }
        }
    }

    /// The reader.
    pub fn get_ref(&self) -> &R {
        &self.reader
    }

    /// The reader, at the start of the line after the last one given, unless
    /// a line was in progress.
    pub fn get_mut(&mut self) -> &mut R {
        &mut self.reader
    }

    /// The reader. What was kept of a line in progress is lost.
    pub fn into_inner(self) -> R {
        self.reader
    }
}
