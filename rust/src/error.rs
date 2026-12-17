//! Errors. The Java code throws `IllegalArgumentException` for invalid input and `IllegalStateException` for an
//! invalid state; the port returns them as values. `Failed` is what an action reported (any exception in Java).

use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// Invalid input (Java's `IllegalArgumentException`).
    Argument(String),
    /// An operation not allowed in the current state (Java's `IllegalStateException`).
    State(String),
    /// A failure an action reported; it freezes the scheduler that ran it.
    Failed(String),
    /// A state Raft rules out, met at one of a server's two checks that lost writes can reach (Java's
    /// `RaftNode.ImpossibleState`, an `IllegalStateException`; ADR-0038): a server answering before it persists halts
    /// on it, and anywhere else it fails the run like [`Error::State`].
    Impossible(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Argument(m) | Error::State(m) | Error::Failed(m) | Error::Impossible(m) => {
                f.write_str(m)
            }
        }
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;

pub(crate) fn argument<T>(message: impl Into<String>) -> Result<T> {
    Err(Error::Argument(message.into()))
}

pub(crate) fn state<T>(message: impl Into<String>) -> Result<T> {
    Err(Error::State(message.into()))
}

/// Checked `long` arithmetic: `None` from a checked operation is Java's `ArithmeticException` from `Math.*Exact`.
pub(crate) fn exact(value: Option<i64>) -> Result<i64> {
    value.ok_or_else(|| Error::Argument("long overflow".into()))
}
