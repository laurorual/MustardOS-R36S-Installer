// SPDX-License-Identifier: GPL-2.0-or-later
//! The card engine: no user interface, works on anything that can be read,
//! written and seeked (a card, or a plain file in the tests).
//!
//! Vocabulary: p1 = the small FAT boot partition, p2 = the system, p3 = the
//! user's games, saves and settings. An update writes p2 and nothing else.
pub mod backup;
pub mod card;
pub mod catalog;
pub mod disk;
pub mod error;
pub mod image;
pub mod model;
pub mod ops;
pub mod release;
pub mod report;
pub mod scsi;
pub mod system;
pub mod tidy;
pub mod version;

pub use error::{Code, Error, Result};
