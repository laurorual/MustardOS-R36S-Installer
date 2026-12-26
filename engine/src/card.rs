// SPDX-License-Identifier: GPL-2.0-or-later
//! What is on a card: the port's partition table, version and model.
use crate::disk::{Region, Span, SECTOR};
use crate::error::{Code, Error, Result};
use ext4_view::{Ext4, Ext4Read};
use std::cell::RefCell;
use std::rc::Rc;

/// The MBR disk identifier of every image of the port ("MUD2").
pub const DISK_ID: u32 = 0x4d55_4432;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Layout {
    pub p1: Span,
    pub p2: Span,
    pub p3: Span,
}

impl Layout {
    /// The port's layout in an MBR sector, or None.
    pub fn parse(mbr: &[u8]) -> Option<Layout> {
        let u32_at = |o: usize| Some(u32::from_le_bytes(mbr.get(o..o + 4)?.try_into().ok()?));
        if mbr.get(510..512)? != [0x55, 0xaa] || u32_at(440)? != DISK_ID {
            return None;
        }
        let part = |n: usize| {
            let o = 446 + 16 * n;
            let (start, len) = (u32_at(o + 8)? as u64, u32_at(o + 12)? as u64);
            (mbr[o + 4] != 0 && start > 0 && len > 0).then_some(Span { start: start * SECTOR, end: (start + len) * SECTOR })
        };
        let l = Layout { p1: part(0)?, p2: part(1)?, p3: part(2)? };
        (l.p1.end <= l.p2.start && l.p2.end <= l.p3.start).then_some(l)
    }

    pub fn read(card: &mut Region) -> Result<Option<Layout>> {
        let mut mbr = [0u8; SECTOR as usize];
        card.read_at(0, &mut mbr)?;
        Ok(Layout::parse(&mbr).filter(|l| l.p2.end <= card.span().end))
    }

    /// Same boot partition and system partition: an update fits. p3 grows to
    /// the card's size at the first start, so it is not compared.
    pub fn same_system(&self, other: &Layout) -> bool {
        self.p1 == other.p1 && self.p2 == other.p2
    }
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct CardState {
    pub layout: Layout,
    /// The installed release ("v1.3.3"); None for a developer image or a
    /// system partition that can't be read (an interrupted update).
    pub version: Option<String>,
    /// Tells this card apart from others (see backup.rs).
    pub key: String,
}

/// Reads the state of a card of the port; NotOurCard for any other card.
pub fn inspect(card: &mut Region) -> Result<CardState> {
    let layout = Layout::read(card)?.ok_or_else(|| Error::new(Code::NotOurCard, "no MustardOS R36S partition table"))?;
    Ok(CardState { layout, version: installed_version(card, layout.p2), key: key(card, &layout)? })
}

/// The part of a key that needs no permission to read.
pub fn shape(size: u64, p3: Span) -> String {
    format!("{size}-{}-{}-", p3.start, p3.end)
}

/// The models the card itself offers.
pub fn models(card: &mut Region) -> Result<Vec<crate::model::Model>> {
    let l = Layout::read(card)?.ok_or_else(|| Error::new(Code::NotOurCard, "no MustardOS R36S partition table"))?;
    let mut p1 = vec![0u8; l.p1.len() as usize];
    card.read_at(l.p1.start, &mut p1)?;
    crate::model::list(&mut p1)
}

/// Card size, p3's place and p3's volume id: changes when the card is
/// installed again, stays through updates.
fn key(card: &mut Region, l: &Layout) -> Result<String> {
    let mut head = [0u8; 2048];
    card.read_at(l.p3.start, &mut head)?;
    let id: &[u8] = if &head[3..11] == b"EXFAT   " {
        &head[100..104]
    } else if head[1024 + 0x38..1024 + 0x3a] == [0x53, 0xef] {
        &head[1024 + 0x68..1024 + 0x78]
    } else {
        &head[67..71] // FAT32
    };
    let id: String = id.iter().map(|b| format!("{b:02x}")).collect();
    Ok(shape(card.span().end, l.p3) + &id)
}

/// The release name in p2's /etc/muos-port-release.
fn installed_version(card: &mut Region, p2: Span) -> Option<String> {
    // ext4-view owns its reader: lend it the card and take it back
    struct Lent(Rc<RefCell<Region>>, Span);
    impl Ext4Read for Lent {
        fn read(&mut self, start: u64, dst: &mut [u8]) -> std::result::Result<(), Box<dyn std::error::Error + Send + Sync>> {
            let end = start + dst.len() as u64;
            let (a, b) = (start / SECTOR * SECTOR, end.div_ceil(SECTOR) * SECTOR);
            if self.1.start + b > self.1.end {
                return Err("past the end of p2".into());
            }
            let mut buf = vec![0u8; (b - a) as usize];
            self.0.borrow_mut().read_at(self.1.start + a, &mut buf)?;
            let o = (start - a) as usize;
            dst.copy_from_slice(&buf[o..o + dst.len()]);
            Ok(())
        }
    }
    let shared = Rc::new(RefCell::new(std::mem::replace(card, Region::empty())));
    let text = Ext4::load(Box::new(Lent(shared.clone(), p2)))
        .and_then(|fs| fs.read_to_string("/etc/muos-port-release"));
    *card = shared.replace(Region::empty());
    crate::version::label(text.ok()?.lines().find_map(|l| l.strip_prefix("release="))?)
}
