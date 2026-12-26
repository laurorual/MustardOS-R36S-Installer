// SPDX-License-Identifier: GPL-2.0-or-later
//! The way back: before an update, everything from sector 1 to the end of
//! p2 (boot records, bootloader, p1, p2) is saved on the PC or phone. Only
//! the last copy is kept. The user's partition (p3) is never in it.
use crate::card::CardState;
use crate::disk::{Region, Span, CHUNK, SECTOR};
use crate::error::{local, Code, Error, Result, WithCode};
use crate::image::{each_chunk, hex, step, OnProgress, Stage};
use crate::ops::read_back;
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::Path;

const DATA: &str = "previous-system.zst";
const INFO: &str = "previous-system.json";
const PART: &str = "previous-system.part";

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Saved {
    /// CardState::key of the card it came from.
    pub key: String,
    pub version: Option<String>,
    pub span: Span,
    pub sha256: String,
}

fn no_backup(e: impl std::fmt::Display) -> Error {
    Error::new(Code::NoBackup, e)
}

/// The copy in `dir`, if it came from this card.
pub fn find(dir: &Path, key: &str) -> Option<Saved> {
    any(dir).filter(|s| s.key == key)
}

/// The copy in `dir`, if a card of this shape (card::shape) may be its card.
pub fn maybe(dir: &Path, shape: &str) -> Option<Saved> {
    any(dir).filter(|s| s.key.starts_with(shape))
}

fn any(dir: &Path) -> Option<Saved> {
    let saved: Saved = serde_json::from_slice(&fs::read(dir.join(INFO)).ok()?).ok()?;
    dir.join(DATA).is_file().then_some(saved)
}

/// Removes what a save that was cut short left in `dir`.
pub fn tidy(dir: &Path) {
    crate::tidy::unfinished(&dir.join(PART), &dir.join(DATA), &dir.join(INFO));
}

pub fn save(card: &mut Region, state: &CardState, dir: &Path, on: &mut OnProgress) -> Result<Saved> {
    fs::create_dir_all(dir).map_err(local)?;
    let part = dir.join(PART);
    let r = write_copy(card, state, &part, on);
    if r.is_err() {
        let _ = fs::remove_file(&part);
    }
    let saved = r?;
    // the old copy goes only once the new one is complete
    let _ = fs::remove_file(dir.join(INFO));
    fs::rename(&part, dir.join(DATA)).map_err(local)?;
    fs::write(dir.join(INFO), serde_json::to_vec_pretty(&saved).code(Code::LocalIo)?).map_err(local)?;
    Ok(saved)
}

fn write_copy(card: &mut Region, state: &CardState, part: &Path, on: &mut OnProgress) -> Result<Saved> {
    let span = Span { start: SECTOR, end: state.layout.p2.end };
    let mut out = zstd::Encoder::new(File::create(part).map_err(local)?, 1).map_err(local)?;
    let mut hash = Sha256::new();
    let mut buf = vec![0u8; CHUNK];
    each_chunk(span, |at, n| {
        card.read_at(at, &mut buf[..n])?;
        hash.update(&buf[..n]);
        out.write_all(&buf[..n]).map_err(local)?;
        step(on, Stage::Backup, at + n as u64 - span.start, span.len())
    })?;
    out.finish().map_err(local)?.sync_all().map_err(local)?;
    Ok(Saved { key: state.key.clone(), version: state.version.clone(), span, sha256: hex(hash.finalize()) })
}

/// Puts the saved system back; p3 and the partition table are not touched.
pub fn restore(dir: &Path, key: &str, card: Region, on: &mut OnProgress) -> Result<Saved> {
    let saved = find(dir, key).ok_or_else(|| no_backup("no saved copy of this card"))?;
    let mut buf = vec![0u8; CHUNK];
    let open = || zstd::Decoder::new(File::open(dir.join(DATA))?);
    // the whole copy is checked before the card is touched
    let mut hash = Sha256::new();
    let mut data = open().map_err(no_backup)?;
    each_chunk(saved.span, |at, n| {
        data.read_exact(&mut buf[..n]).map_err(no_backup)?;
        hash.update(&buf[..n]);
        step(on, Stage::Check, at + n as u64 - saved.span.start, saved.span.len())
    })?;
    if hex(hash.finalize()) != saved.sha256 {
        return Err(no_backup("the saved copy is damaged"));
    }
    let mut card = card.limit(saved.span)?;
    let mut data = open().map_err(no_backup)?;
    each_chunk(saved.span, |at, n| {
        data.read_exact(&mut buf[..n]).map_err(no_backup)?;
        card.write_at(at, &buf[..n])?;
        step(on, Stage::Write, at + n as u64 - saved.span.start, saved.span.len())
    })?;
    let got = read_back(&mut card, saved.span, on)?;
    if got != saved.sha256 {
        return Err(Error::new(Code::VerifyFailed, format!("read back {got}, wrote {}", saved.sha256)));
    }
    Ok(saved)
}
