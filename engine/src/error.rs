// SPDX-License-Identifier: GPL-2.0-or-later
//! Errors carry a code the interface translates; `detail` is for reports.
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Code {
    /// The user stopped it.
    Cancelled,
    /// The card is smaller than the image.
    CardTooSmall,
    /// The card has no MustardOS R36S system, or another partition layout.
    NotOurCard,
    /// The file is not a MustardOS R36S card image.
    NotOurImage,
    /// The image file is damaged (checksum or .xz integrity).
    ImageDamaged,
    /// The image is older than what the card has.
    OlderThanCard,
    /// The image's version can't be told from its file name.
    UnknownVersion,
    /// This image has no such console model.
    UnknownModel,
    /// What was read back is not what was written: a bad card or reader.
    VerifyFailed,
    /// No saved copy for this card, or a damaged one.
    NoBackup,
    /// The PC or phone has no room for the download or the saved copy.
    NoSpace,
    Network,
    /// The card can't be opened, read or written.
    CardIo,
    /// The user refused the system's permission question.
    PermissionDenied,
    /// The card's write-protect switch is on.
    WriteProtected,
    /// A programming error: a write outside the allowed range.
    OutOfRange,
    /// Reading or writing a file on the PC or phone.
    LocalIo,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct Error {
    pub code: Code,
    pub detail: String,
}

pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    pub fn new(code: Code, detail: impl fmt::Display) -> Self {
        Error { code, detail: detail.to_string() }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}: {}", self.code, self.detail)
    }
}
impl std::error::Error for Error {}

/// `.code(Code::X)` on any result.
pub trait WithCode<T> {
    fn code(self, code: Code) -> Result<T>;
}
impl<T, E: fmt::Display> WithCode<T> for std::result::Result<T, E> {
    fn code(self, code: Code) -> Result<T> {
        self.map_err(|e| Error::new(code, e))
    }
}

/// A local file error: a full disk gets its own code.
pub fn local(e: std::io::Error) -> Error {
    let code = if e.kind() == std::io::ErrorKind::StorageFull { Code::NoSpace } else { Code::LocalIo };
    Error::new(code, e)
}
