// SPDX-License-Identifier: GPL-2.0-or-later
//! What the buttons do. Every operation reads back what it wrote.
use crate::card::Layout;
use crate::disk::{Region, Span};
use crate::error::{Code, Error, Result};
use crate::image::{each_chunk, hex, step, Image, OnProgress, Stage};
use crate::model;
use crate::version;
use sha2::{Digest, Sha256};
use std::fs::File;

/// The hash of a span as the card returns it, not as memory remembers it.
pub fn read_back(card: &mut Region, span: Span, on: &mut OnProgress) -> Result<String> {
    card.sync()?;
    card.drop_cache()?;
    let mut hash = Sha256::new();
    let mut buf = vec![0u8; crate::disk::CHUNK];
    each_chunk(span, |at, n| {
        card.read_at(at, &mut buf[..n])?;
        hash.update(&buf[..n]);
        step(on, Stage::Verify, at + n as u64 - span.start, span.len())
    })?;
    Ok(hex(hash.finalize()))
}

fn verify(card: &mut Region, span: Span, want: &str, on: &mut OnProgress) -> Result<()> {
    let got = read_back(card, span, on)?;
    if got != want {
        return Err(Error::new(Code::VerifyFailed, format!("read back {got}, wrote {want}")));
    }
    Ok(())
}

/// Writes the whole image, with the chosen model, over everything. The
/// partition table goes last: an interrupted card is an empty card, never a
/// half system. Returns the hash of what the card now holds.
pub fn install(image: File, card: &mut Region, model_id: Option<&str>, on: &mut OnProgress) -> Result<String> {
    let mut img = Image::open(image)?;
    let (l, total) = (img.layout, img.size());
    if card.span().end < total {
        return Err(Error::new(Code::CardTooSmall, format!("{} bytes, the image needs {total}", card.span().end)));
    }
    let mut hash = Sha256::new();
    let mut head = vec![0u8; l.p1.start as usize];
    img.read_exact(&mut head)?;
    let mut p1 = vec![0u8; l.p1.len() as usize];
    img.read_exact(&mut p1)?;
    if let Some(id) = model_id {
        model::choose(&mut p1, id)?;
    }
    hash.update(&head);
    hash.update(&p1);
    let table = head.len().min(1 << 20);
    card.write_at(0, &vec![0u8; table])?;
    card.sync()?;
    write_slice(card, table as u64, &head[table..], total, on)?;
    write_slice(card, l.p1.start, &p1, total, on)?;
    let mut buf = vec![0u8; crate::disk::CHUNK];
    each_chunk(Span { start: l.p1.end, end: total }, |at, n| {
        img.read_exact(&mut buf[..n])?;
        hash.update(&buf[..n]);
        card.write_at(at, &buf[..n])?;
        step(on, Stage::Write, at + n as u64, total)
    })?;
    img.finish()?;
    card.sync()?;
    card.write_at(0, &head[..table])?;
    let want = hex(hash.finalize());
    verify(card, Span { start: 0, end: total }, &want, on)?;
    Ok(want)
}

fn write_slice(card: &mut Region, start: u64, data: &[u8], total: u64, on: &mut OnProgress) -> Result<()> {
    each_chunk(Span { start, end: start + data.len() as u64 }, |at, n| {
        let o = (at - start) as usize;
        card.write_at(at, &data[o..o + n])?;
        step(on, Stage::Write, at + n as u64, total)
    })
}

/// Refuses an update that doesn't fit this card or goes back in time (a
/// system from before v1.3.0 may show no picture on the 5.10 kernel).
pub fn may_update(image: &Layout, image_name: &str, card: &Layout, installed: Option<&str>) -> Result<()> {
    if !card.same_system(image) {
        return Err(Error::new(Code::NotOurCard, "another partition layout: install instead"));
    }
    let new = version::parse(image_name).ok_or_else(|| Error::new(Code::UnknownVersion, image_name))?;
    match installed.and_then(version::parse) {
        Some(old) if new < old => Err(Error::new(Code::OlderThanCard, format!("{image_name}, the card has {installed:?}"))),
        _ => Ok(()),
    }
}

/// Writes the image's p2 and nothing else. `p2` may be opened as the
/// partition alone; it is limited to p2's span here in any case. `want` is
/// p2's published or checked hash.
pub fn update(image: File, p2: Region, want: &str, on: &mut OnProgress) -> Result<()> {
    let mut img = Image::open(image)?;
    let span = img.layout.p2;
    let mut p2 = p2.limit(span)?;
    img.skip_to(span.start)?;
    let mut buf = vec![0u8; crate::disk::CHUNK];
    let mut hash = Sha256::new();
    each_chunk(span, |at, n| {
        img.read_exact(&mut buf[..n])?;
        hash.update(&buf[..n]);
        p2.write_at(at, &buf[..n])?;
        step(on, Stage::Write, at + n as u64 - span.start, span.len())
    })?;
    let wrote = hex(hash.finalize());
    if wrote != want {
        return Err(Error::new(Code::ImageDamaged, format!("p2 is {wrote}, expected {want}")));
    }
    verify(&mut p2, span, want, on)
}

/// Changes the model on an installed card: only p1's changed blocks are
/// written. `p1` may be opened as the partition alone.
pub fn change_model(p1: Region, span: Span, id: &str, on: &mut OnProgress) -> Result<()> {
    let mut card = p1.limit(span)?;
    let mut old = vec![0u8; span.len() as usize];
    read_all(&mut card, span, &mut old, on)?;
    let mut new = old.clone();
    model::choose(&mut new, id)?;
    const BLOCK: usize = 64 << 10;
    for (i, (a, b)) in old.chunks(BLOCK).zip(new.chunks(BLOCK)).enumerate() {
        if a != b {
            card.write_at(span.start + (i * BLOCK) as u64, b)?;
        }
    }
    verify(&mut card, span, &hex(Sha256::digest(&new)), on)
}

fn read_all(card: &mut Region, span: Span, into: &mut [u8], on: &mut OnProgress) -> Result<()> {
    each_chunk(span, |at, n| {
        let o = (at - span.start) as usize;
        card.read_at(at, &mut into[o..o + n])?;
        step(on, Stage::Write, at + n as u64 - span.start, span.len())
    })
}
