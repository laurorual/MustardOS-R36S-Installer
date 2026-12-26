// SPDX-License-Identifier: GPL-2.0-or-later
//! The cards the computer sees. Each platform has the same functions:
//!
//!   list()                 removable cards with something in them
//!   open_read(card)        the whole card, to read
//!   open_part(card, span)  one partition, unmounted, to write
//!   open_all(card)         the whole card, everything unmounted, to write
//!   finish(card)           the card may be taken out
use crate::disk::Span;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::*;

#[cfg(target_os = "android")]
mod android;
#[cfg(target_os = "android")]
pub use android::*;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::*;

/// A card as the first screen shows it. No permission is needed for this.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CardInfo {
    /// The system's name for it; opening checks it is still the same card.
    pub id: String,
    /// "Generic STORAGE DEVICE", as the reader or card calls itself.
    pub name: String,
    pub size: u64,
    /// Names of its volumes, to help tell cards apart.
    pub labels: Vec<String>,
    /// Holds the port's system (by its partition table): it can be updated.
    pub ours: bool,
    /// card::shape of a card of ours, to look for its saved copy.
    pub shape: String,
    pub read_only: bool,
}

/// The shape of a card with the port's partition table, else None.
pub(crate) fn our_shape(size: u64, id: u32, parts: &[(u32, Span)]) -> Option<String> {
    let find = |n| parts.iter().find(|p| p.0 == n).map(|p| p.1);
    find(1).and(find(2)).filter(|_| id == crate::card::DISK_ID)?;
    Some(crate::card::shape(size, find(3)?))
}
