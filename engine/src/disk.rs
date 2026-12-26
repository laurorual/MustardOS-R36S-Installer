// SPDX-License-Identifier: GPL-2.0-or-later
//! Access to a card, limited to the range an operation may touch.
use crate::error::{Code, Error, Result, WithCode};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};

pub const SECTOR: u64 = 512;
pub const CHUNK: usize = 4 << 20;

/// An open card, partition or file.
pub trait Disk: Read + Write + Seek + Send {
    /// Everything written is on the card.
    fn sync(&mut self) -> io::Result<()>;
    /// The next reads come from the card, not from memory.
    fn drop_cache(&mut self) -> io::Result<()>;
}

impl Disk for File {
    fn sync(&mut self) -> io::Result<()> {
        self.sync_data()
    }
    fn drop_cache(&mut self) -> io::Result<()> {
        #[cfg(any(target_os = "linux", target_os = "android"))]
        {
            use std::os::fd::AsRawFd;
            let e = unsafe { libc::posix_fadvise(self.as_raw_fd(), 0, 0, libc::POSIX_FADV_DONTNEED) };
            if e != 0 {
                return Err(io::Error::from_raw_os_error(e));
            }
        }
        Ok(())
    }
}

/// Bytes `start..end` of the card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Span {
    pub start: u64,
    pub end: u64,
}

impl Span {
    pub fn len(&self) -> u64 {
        self.end - self.start
    }
    pub fn is_empty(&self) -> bool {
        self.end <= self.start
    }
}

/// A disk addressed by the card's own byte positions, refusing any access
/// outside `span`. Offsets and lengths are whole sectors (Windows needs it).
pub struct Region {
    dev: Box<dyn Disk>,
    base: u64,
    span: Span,
}

impl Region {
    /// `dev` is the whole card of `size` bytes.
    pub fn whole(dev: Box<dyn Disk>, size: u64) -> Self {
        Region { dev, base: 0, span: Span { start: 0, end: size } }
    }
    /// `dev` is only the partition at `span`.
    pub fn partition(dev: Box<dyn Disk>, span: Span) -> Self {
        Region { dev, base: span.start, span }
    }
    /// Nothing at all: every access is refused.
    pub fn empty() -> Self {
        struct Nothing;
        impl Read for Nothing {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                Ok(0)
            }
        }
        impl Write for Nothing {
            fn write(&mut self, _: &[u8]) -> io::Result<usize> {
                Ok(0)
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        impl Seek for Nothing {
            fn seek(&mut self, _: SeekFrom) -> io::Result<u64> {
                Ok(0)
            }
        }
        impl Disk for Nothing {
            fn sync(&mut self) -> io::Result<()> {
                Ok(())
            }
            fn drop_cache(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        Region { dev: Box::new(Nothing), base: 0, span: Span { start: 0, end: 0 } }
    }
    /// The same disk, limited further.
    pub fn limit(mut self, span: Span) -> Result<Self> {
        self.check(span.start, span.len())?;
        self.span = span;
        Ok(self)
    }
    pub fn span(&self) -> Span {
        self.span
    }

    fn check(&self, at: u64, len: u64) -> Result<()> {
        let inside = at >= self.span.start && at.checked_add(len).is_some_and(|e| e <= self.span.end);
        if !inside || !at.is_multiple_of(SECTOR) || !len.is_multiple_of(SECTOR) {
            return Err(Error::new(Code::OutOfRange, format!("{len} bytes at {at}, allowed {:?}", self.span)));
        }
        Ok(())
    }

    pub fn read_at(&mut self, at: u64, buf: &mut [u8]) -> Result<()> {
        self.check(at, buf.len() as u64)?;
        self.dev.seek(SeekFrom::Start(at - self.base)).code(Code::CardIo)?;
        self.dev.read_exact(buf).code(Code::CardIo)
    }

    pub fn write_at(&mut self, at: u64, buf: &[u8]) -> Result<()> {
        self.check(at, buf.len() as u64)?;
        self.dev.seek(SeekFrom::Start(at - self.base)).code(Code::CardIo)?;
        self.dev.write_all(buf).map_err(|e| {
            // EROFS and Windows' ERROR_WRITE_PROTECT
            let protected = e.kind() == io::ErrorKind::ReadOnlyFilesystem || (cfg!(windows) && e.raw_os_error() == Some(19));
            Error::new(if protected { Code::WriteProtected } else { Code::CardIo }, e)
        })
    }

    pub fn sync(&mut self) -> Result<()> {
        self.dev.sync().code(Code::CardIo)
    }
    pub fn drop_cache(&mut self) -> Result<()> {
        self.dev.drop_cache().code(Code::CardIo)
    }
}
