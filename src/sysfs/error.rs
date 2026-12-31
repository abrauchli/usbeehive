//! Error type for fallible sysfs operations.

use std::fmt;
use std::path::PathBuf;

/// Errors of the sysfs backend, reserved for misconfiguration: a missing attribute is normal and
/// reads as empty.
#[derive(Debug)]
pub enum Error {
    /// The supplied sysfs root does not exist or is not a directory.
    InvalidRoot(PathBuf),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::InvalidRoot(p) => {
                write!(f, "sysfs root {} is not a directory", p.display())
            }
        }
    }
}

impl std::error::Error for Error {}

/// Result alias for [`Error`].
pub type Result<T> = std::result::Result<T, Error>;
