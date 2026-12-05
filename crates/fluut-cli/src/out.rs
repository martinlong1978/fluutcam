// SPDX-License-Identifier: MIT OR Apache-2.0

//! The one way the command line writes to stdout (issue #93).
//!
//! Rust ignores SIGPIPE, so a write to a pipe that the reader has closed
//! (`fluut calc p.fluut | head`) fails with `BrokenPipe`, and `println!`
//! turns that into a panic and a crash report. Every stdout write goes
//! through [`Out`] instead (`outln!`, `out!`, or `Out` as an `io::Write`);
//! a closed pipe then ends the program quietly with status 0.
//!
//! Status 0 because the reader ended the output, which is a normal end
//! (`ripgrep` and `fd` do the same). A tool killed by SIGPIPE reports 141 on
//! Linux and macOS, but Windows has no such signal, and a status that
//! differs by platform would make scripts harder to write. Any other write
//! error still panics, as `println!` does, and a write to stderr is not
//! touched.
//!
//! `#![deny(clippy::print_stdout)]` in `main.rs` stops `println!` and
//! `print!` from coming back; this is the only place that writes to stdout.

use std::io::{self, Write};

/// True when `e` says the reader closed the pipe. std maps the Windows
/// errors 109 (`ERROR_BROKEN_PIPE`) and 232 (`ERROR_NO_DATA`, "the pipe is
/// being closed") and the Unix `EPIPE` (32) to `BrokenPipe`.
fn is_closed_pipe(e: &io::Error) -> bool {
    e.kind() == io::ErrorKind::BrokenPipe
}

/// Ends the program quietly: the reader is gone.
fn closed() -> ! {
    std::process::exit(0)
}

/// Standard output that ends the program quietly when its pipe is closed.
#[derive(Clone, Copy, Debug, Default)]
pub struct Out;

impl Write for Out {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        io::stdout().write(buf).inspect_err(|e| {
            if is_closed_pipe(e) {
                closed();
            }
        })
    }

    fn flush(&mut self) -> io::Result<()> {
        io::stdout().flush().inspect_err(|e| {
            if is_closed_pipe(e) {
                closed();
            }
        })
    }
}

/// Like `print!`, to stdout through [`Out`].
macro_rules! out {
    ($($arg:tt)*) => {{
        use ::std::io::Write as _;
        $crate::out::Out
            .write_fmt(format_args!($($arg)*))
            .expect("failed printing to stdout");
    }};
}

/// Like `println!`, to stdout through [`Out`].
macro_rules! outln {
    ($($arg:tt)*) => {{
        use ::std::io::Write as _;
        $crate::out::Out
            .write_fmt(format_args!("{}\n", format_args!($($arg)*)))
            .expect("failed printing to stdout");
    }};
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_closed_pipe_errors_of_every_platform_are_broken_pipe() {
        assert!(is_closed_pipe(&io::Error::from(io::ErrorKind::BrokenPipe)));
        assert!(!is_closed_pipe(&io::Error::from(io::ErrorKind::Other)));
        // The raw errors of each platform's closed pipe.
        #[cfg(windows)]
        for code in [109, 232] {
            let e = io::Error::from_raw_os_error(code);
            assert!(is_closed_pipe(&e), "os error {code} is {:?}", e.kind());
        }
        #[cfg(unix)]
        {
            let e = io::Error::from_raw_os_error(32);
            assert!(is_closed_pipe(&e), "EPIPE is {:?}", e.kind());
        }
    }
}
