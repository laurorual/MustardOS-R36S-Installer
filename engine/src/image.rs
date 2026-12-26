// SPDX-License-Identifier: GPL-2.0-or-later
//! The release's card image (.img.xz): one file installs and updates.
use crate::card::Layout;
use crate::disk::{Span, CHUNK, SECTOR};
use crate::error::{Code, Error, Result, WithCode};
use crate::model::{self, Model};
use lzma_rust2::XzReaderMt;
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};

/// What the bar is showing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Stage {
    Download,
    Check,
    Backup,
    Write,
    Verify,
}

/// Called with (stage, done, total) in bytes; false stops the operation.
pub type OnProgress<'a> = dyn FnMut(Stage, u64, u64) -> bool + 'a;

pub fn step(on: &mut OnProgress, stage: Stage, done: u64, total: u64) -> Result<()> {
    if on(stage, done, total) { Ok(()) } else { Err(Error::new(Code::Cancelled, "stopped by the user")) }
}

pub fn hex(digest: impl AsRef<[u8]>) -> String {
    digest.as_ref().iter().map(|b| format!("{b:02x}")).collect()
}

/// The unpacked image, read front to back.
pub struct Image {
    reader: Box<dyn Read>,
    pos: u64,
    pub layout: Layout,
    /// The first sector, already taken from the reader.
    first: Vec<u8>,
}

fn damaged(e: std::io::Error) -> Error {
    Error::new(Code::ImageDamaged, e)
}

impl Image {
    pub fn open(mut file: File) -> Result<Image> {
        file.seek(SeekFrom::Start(0)).code(Code::LocalIo)?;
        let mut magic = [0u8; 6];
        file.read_exact(&mut magic).code(Code::NotOurImage)?;
        if magic != *b"\xfd7zXZ\0" {
            return Err(Error::new(Code::NotOurImage, "not an .xz file"));
        }
        file.seek(SeekFrom::Start(0)).code(Code::LocalIo)?;
        let workers = std::thread::available_parallelism().map_or(1, |n| n.get().min(4)) as u32;
        let mut reader = Box::new(XzReaderMt::new(file, false, workers).map_err(damaged)?);
        let mut first = vec![0u8; SECTOR as usize];
        reader.read_exact(&mut first).map_err(damaged)?;
        let layout = Layout::parse(&first).ok_or_else(|| Error::new(Code::NotOurImage, "no MustardOS R36S partition table"))?;
        Ok(Image { reader, pos: 0, layout, first })
    }

    /// The unpacked size.
    pub fn size(&self) -> u64 {
        self.layout.p3.end
    }
    pub fn pos(&self) -> u64 {
        self.pos
    }

    pub fn read_exact(&mut self, buf: &mut [u8]) -> Result<()> {
        let held = self.first.get(self.pos as usize..).unwrap_or_default();
        let n = held.len().min(buf.len());
        buf[..n].copy_from_slice(&held[..n]);
        self.reader.read_exact(&mut buf[n..]).map_err(damaged)?;
        self.pos += buf.len() as u64;
        Ok(())
    }

    pub fn skip_to(&mut self, to: u64) -> Result<()> {
        let mut buf = vec![0u8; CHUNK];
        while self.pos < to {
            let n = (to - self.pos).min(CHUNK as u64) as usize;
            self.read_exact(&mut buf[..n])?;
        }
        Ok(())
    }

    /// Reads to the end: the .xz's own checks have then passed.
    pub fn finish(mut self) -> Result<()> {
        self.skip_to(self.size())?;
        match self.reader.read(&mut [0u8; 1]).map_err(damaged)? {
            0 => Ok(()),
            _ => Err(Error::new(Code::NotOurImage, "longer than its partition table says")),
        }
    }
}

/// What a whole image holds, found by unpacking it once without writing.
#[derive(Debug, Clone)]
pub struct Checked {
    pub layout: Layout,
    pub p2_sha256: String,
    pub models: Vec<Model>,
}

/// The models an image offers, without unpacking the rest.
pub fn models(file: File) -> Result<Vec<Model>> {
    let mut img = Image::open(file)?;
    img.skip_to(img.layout.p1.start)?;
    let mut p1 = vec![0u8; img.layout.p1.len() as usize];
    img.read_exact(&mut p1)?;
    model::list(&mut p1)
}

/// Unpacks the whole file before the card is touched.
pub fn check(file: File, on: &mut OnProgress) -> Result<Checked> {
    let mut img = Image::open(file)?;
    let (layout, total) = (img.layout, img.size());
    img.skip_to(layout.p1.start)?;
    let mut p1 = vec![0u8; layout.p1.len() as usize];
    img.read_exact(&mut p1)?;
    let models = model::list(&mut p1).map_err(|e| Error::new(Code::NotOurImage, e.detail))?;
    img.skip_to(layout.p2.start)?;
    let mut hash = Sha256::new();
    let mut buf = vec![0u8; CHUNK];
    each_chunk(layout.p2, |at, n| {
        img.read_exact(&mut buf[..n])?;
        hash.update(&buf[..n]);
        step(on, Stage::Check, at, total)
    })?;
    img.finish()?;
    step(on, Stage::Check, total, total)?;
    Ok(Checked { layout, p2_sha256: hex(hash.finalize()), models })
}

/// Calls f(position, length) over a span, in chunks.
pub fn each_chunk(span: Span, mut f: impl FnMut(u64, usize) -> Result<()>) -> Result<()> {
    let mut at = span.start;
    while at < span.end {
        let n = (span.end - at).min(CHUNK as u64) as usize;
        f(at, n)?;
        at += n as u64;
    }
    Ok(())
}
