//! Running commands in the terminal of the library.

// Commands that report their directory need Unix.
#[cfg(unix)]
mod unix;
