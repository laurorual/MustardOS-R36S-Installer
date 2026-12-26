// SPDX-License-Identifier: GPL-2.0-or-later
//! A card reader spoken to directly over USB: SCSI commands in the
//! Bulk-Only Transport ("BOT"). Android has no other way to write a whole
//! card without root. Nothing here depends on Android: the tests drive a
//! reader made of memory.
use crate::disk::{Disk, SECTOR};
use std::io::{self, Read, Seek, SeekFrom, Write};

/// The two bulk pipes and the control requests of the reader's interface.
pub trait Pipe: Send {
    fn write(&mut self, data: &[u8]) -> Result<(), PipeError>;
    /// Reads up to `buf.len()` bytes; a short answer is not an error.
    fn read(&mut self, buf: &mut [u8]) -> Result<usize, PipeError>;
    /// Clears a halted pipe: the reading one, or the writing one.
    fn clear_halt(&mut self, reading: bool) -> Result<(), PipeError>;
    /// The class request "Bulk-Only Mass Storage Reset".
    fn reset(&mut self) -> Result<(), PipeError>;
    /// The class request "Get Max LUN"; a reader may not know it.
    fn max_lun(&mut self) -> u8;
}

#[derive(Debug)]
pub enum PipeError {
    /// The reader refused the transfer; clear_halt goes on from it.
    Stall,
    /// Unplugged, timed out: nothing more to do.
    Gone(String),
}

fn gone(e: impl std::fmt::Display) -> io::Error {
    io::Error::new(io::ErrorKind::NotConnected, e.to_string())
}

/// Why a command failed, as the reader tells it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sense {
    pub key: u8,
    pub asc: u8,
    pub ascq: u8,
}

#[derive(Debug)]
pub enum Fail {
    Sense(Sense),
    Io(io::Error),
}

impl From<Fail> for io::Error {
    fn from(f: Fail) -> io::Error {
        match f {
            Fail::Io(e) => e,
            // DATA PROTECT: the switch on the card
            Fail::Sense(s) if s.key == 7 => io::Error::new(io::ErrorKind::ReadOnlyFilesystem, format!("{s:?}")),
            Fail::Sense(s) => io::Error::other(format!("the reader says {s:?}")),
        }
    }
}

enum Data<'a> {
    None,
    In(&'a mut [u8]),
    Out(&'a [u8]),
}

/// How much one command moves. Every reader takes this much.
const MOVE: usize = 64 << 10;

/// One slot of a reader, with a card in it.
pub struct Reader<P: Pipe> {
    pipe: P,
    lun: u8,
    tag: u32,
    /// The card's own block size, 512 on every microSD card.
    blocks: u64,
    at: u64,
}

impl<P: Pipe> Reader<P> {
    /// The first slot that has a card; None if all are empty.
    pub fn open(pipe: P) -> io::Result<Option<Self>> {
        let mut r = Reader { pipe, lun: 0, tag: 0, blocks: 0, at: 0 };
        for lun in 0..=r.pipe.max_lun().min(15) {
            r.lun = lun;
            if r.ready()? {
                r.blocks = r.capacity()?;
                if r.blocks > 0 {
                    return Ok(Some(r));
                }
            }
        }
        Ok(None)
    }

    pub fn size(&self) -> u64 {
        self.blocks * SECTOR
    }

    /// "Generic STORAGE DEVICE", as the reader calls itself.
    pub fn name(&mut self) -> io::Result<String> {
        let mut b = [0u8; 36];
        self.command(&[0x12, 0, 0, 0, 36, 0], Data::In(&mut b))?;
        let text = String::from_utf8_lossy(&b[8..32]).replace(|c: char| c.is_control(), " ");
        Ok(text.split_whitespace().collect::<Vec<_>>().join(" "))
    }

    /// The card's write-protect switch. Readers that can't say it are taken
    /// as writable: a refused write says it then.
    pub fn read_only(&mut self) -> bool {
        let mut b = [0u8; 4];
        self.command(&[0x1a, 0, 0x3f, 0, 4, 0], Data::In(&mut b)).is_ok() && b[2] & 0x80 != 0
    }

    /// A card is in and answers. A fresh one first says "changed" or
    /// "becoming ready".
    fn ready(&mut self) -> io::Result<bool> {
        for wait in [0, 50, 100, 200, 400, 800] {
            std::thread::sleep(std::time::Duration::from_millis(wait));
            match self.command(&[0; 6], Data::None) {
                Ok(()) => return Ok(true),
                Err(Fail::Sense(s)) if s.asc == 0x3a => {
                    eprintln!("slot {}: empty {s:?}", self.lun);
                    return Ok(false);
                }
                Err(Fail::Sense(s)) => eprintln!("slot {}: {s:?}", self.lun),
                Err(Fail::Io(e)) => return Err(e),
            }
        }
        Ok(false)
    }

    /// The number of blocks.
    fn capacity(&mut self) -> io::Result<u64> {
        let mut b = [0u8; 8];
        self.command(&[0x25, 0, 0, 0, 0, 0, 0, 0, 0, 0], Data::In(&mut b))?;
        let last = u32::from_be_bytes(b[..4].try_into().unwrap());
        let block = u32::from_be_bytes(b[4..].try_into().unwrap());
        // 10-byte commands reach 2 TiB, the largest card there is
        if u64::from(block) != SECTOR || last == u32::MAX {
            return Err(io::Error::new(io::ErrorKind::Unsupported, format!("{last} blocks of {block} bytes")));
        }
        Ok(u64::from(last) + 1)
    }

    /// One command, tried again when the reader only wanted to say that the
    /// card is new or was reset (UNIT ATTENTION).
    fn command(&mut self, cdb: &[u8], mut data: Data) -> Result<(), Fail> {
        for last in [false, false, true] {
            match self.once(cdb, &mut data) {
                Err(Fail::Sense(s)) if s.key == 6 && !last && cdb[0] != 0 => {}
                r => return r,
            }
        }
        unreachable!()
    }

    fn once(&mut self, cdb: &[u8], data: &mut Data) -> Result<(), Fail> {
        let told = |e: io::Error| Fail::Io(io::Error::new(e.kind(), format!("command {:02x}: {e}", cdb[0])));
        if self.transport(cdb, data).map_err(told)? {
            return Ok(());
        }
        // REQUEST SENSE says why
        let mut b = [0u8; 18];
        let told = self.transport(&[0x03, 0, 0, 0, 18, 0], &mut Data::In(&mut b)).map_err(Fail::Io)?;
        Err(match told {
            true => Fail::Sense(Sense { key: b[2] & 15, asc: b[12], ascq: b[13] }),
            false => Fail::Io(io::Error::other("the reader refused a command and doesn't say why")),
        })
    }

    /// Command, data, status. False: the reader did the talk but not the
    /// command.
    fn transport(&mut self, cdb: &[u8], data: &mut Data) -> io::Result<bool> {
        self.tag = self.tag.wrapping_add(1);
        let (len, flags) = match data {
            Data::None => (0, 0),
            Data::In(b) => (b.len(), 0x80),
            Data::Out(b) => (b.len(), 0),
        };
        let mut cbw = [0u8; 31];
        cbw[..4].copy_from_slice(b"USBC");
        cbw[4..8].copy_from_slice(&self.tag.to_le_bytes());
        cbw[8..12].copy_from_slice(&(len as u32).to_le_bytes());
        cbw[12] = flags;
        cbw[13] = self.lun;
        cbw[14] = cdb.len() as u8;
        cbw[15..15 + cdb.len()].copy_from_slice(cdb);
        if self.pipe.write(&cbw).is_err() {
            self.recover()?;
            self.pipe.write(&cbw).map_err(|e| gone(format!("{e:?}")))?;
        }
        let mut moved = len;
        match data {
            Data::None => {}
            Data::In(b) => {
                moved = 0;
                while moved < b.len() {
                    match self.pipe.read(&mut b[moved..]) {
                        Ok(0) => break,
                        Ok(n) => {
                            moved += n;
                            // a short packet ends the data
                            if n % 512 != 0 {
                                break;
                            }
                        }
                        Err(PipeError::Stall) => {
                            self.halt(true)?;
                            break;
                        }
                        Err(e) => return Err(gone(format!("{e:?}"))),
                    }
                }
            }
            Data::Out(b) => match self.pipe.write(b) {
                Ok(()) => {}
                Err(PipeError::Stall) => self.halt(false)?,
                Err(e) => return Err(gone(format!("{e:?}"))),
            },
        }
        // 13 bytes; some readers fill the packet up
        let mut csw = [0u8; 64];
        let n = match self.pipe.read(&mut csw) {
            Err(PipeError::Stall) => {
                self.halt(true)?;
                self.pipe.read(&mut csw)
            }
            // an empty packet after the data, from some readers
            Ok(0) => self.pipe.read(&mut csw),
            r => r,
        }
        .map_err(|e| gone(format!("{e:?}")))?;
        if n < 13 || &csw[..4] != b"USBS" || csw[4..8] != self.tag.to_le_bytes() || csw[12] > 1 {
            self.recover()?;
            return Err(io::Error::other("the reader lost the thread"));
        }
        if csw[12] == 1 {
            return Ok(false);
        }
        // "all fine" with less data than asked is not fine: never let a
        // hole through
        let residue = u32::from_le_bytes(csw[8..12].try_into().unwrap()) as usize;
        if whole(cdb[0]) && (moved != len || residue != 0) {
            return Err(io::Error::other(format!("{moved} of {len} bytes, {residue} left out")));
        }
        Ok(true)
    }

    fn halt(&mut self, reading: bool) -> io::Result<()> {
        self.pipe.clear_halt(reading).map_err(|e| gone(format!("{e:?}")))
    }

    /// The transport's reset recovery.
    fn recover(&mut self) -> io::Result<()> {
        self.pipe.reset().map_err(|e| gone(format!("{e:?}")))?;
        self.halt(true)?;
        self.halt(false)
    }

    /// Checks a transfer at the current position: (block, blocks).
    fn span(&self, len: usize) -> io::Result<(u32, u16)> {
        let inside = self.at + len as u64 <= self.size();
        if !inside || !self.at.is_multiple_of(SECTOR) || !(len as u64).is_multiple_of(SECTOR) {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, format!("{len} bytes at {}", self.at)));
        }
        Ok(((self.at / SECTOR) as u32, (len as u64 / SECTOR) as u16))
    }
}

/// Commands that must move every byte they were asked for.
fn whole(op: u8) -> bool {
    matches!(op, 0x25 | 0x28 | 0x2a)
}

fn rw(op: u8, block: u32, n: u16) -> [u8; 10] {
    let (b, n) = (block.to_be_bytes(), n.to_be_bytes());
    [op, 0, b[0], b[1], b[2], b[3], 0, n[0], n[1], 0]
}

impl<P: Pipe> Read for Reader<P> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = buf.len().min(MOVE);
        if n == 0 {
            return Ok(0);
        }
        let (block, count) = self.span(n)?;
        self.command(&rw(0x28, block, count), Data::In(&mut buf[..n]))?;
        self.at += n as u64;
        Ok(n)
    }
}

impl<P: Pipe> Write for Reader<P> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let n = buf.len().min(MOVE);
        if n == 0 {
            return Ok(0);
        }
        let (block, count) = self.span(n)?;
        self.command(&rw(0x2a, block, count), Data::Out(&buf[..n]))?;
        self.at += n as u64;
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl<P: Pipe> Seek for Reader<P> {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let to = match to {
            SeekFrom::Start(n) => Some(n),
            SeekFrom::End(n) => self.size().checked_add_signed(n),
            SeekFrom::Current(n) => self.at.checked_add_signed(n),
        };
        self.at = to.ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
        Ok(self.at)
    }
}

impl<P: Pipe> Disk for Reader<P> {
    /// SYNCHRONIZE CACHE. Many readers have no cache and don't know the
    /// command (ILLEGAL REQUEST): nothing to wait for then.
    fn sync(&mut self) -> io::Result<()> {
        match self.command(&[0x35, 0, 0, 0, 0, 0, 0, 0, 0, 0], Data::None) {
            Ok(()) | Err(Fail::Sense(Sense { key: 5, .. })) => Ok(()),
            Err(e) => Err(e.into()),
        }
    }
    /// Every read is a command to the card: there is no memory in between.
    fn drop_cache(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::disk::{Region, Span};
    use std::sync::{Arc, Mutex};

    /// A reader with an empty slot 0 and a card in slot 1.
    #[derive(Default)]
    struct Fake {
        card: Vec<u8>,
        reply: std::collections::VecDeque<Vec<u8>>,
        out: Option<([u8; 31], usize)>,
        sense: (u8, u8),
        attention: bool,
        protected: bool,
        /// Stop taking data after so many writes, as a card pulled out.
        writes_left: Option<usize>,
        /// Answer reads with fewer bytes but status "fine".
        lies: bool,
        halted: bool,
        halted_out: bool,
        max_lun: u8,
        cleared: usize,
        largest: usize,
    }
    #[derive(Clone)]
    struct Shared(Arc<Mutex<Fake>>);

    impl Fake {
        fn status(&mut self, cbw: &[u8; 31], ok: bool, residue: u32) {
            let mut s = b"USBS".to_vec();
            s.extend(&cbw[4..8]);
            s.extend(residue.to_le_bytes());
            s.push(!ok as u8);
            s.extend([0; 3]); // as the Android emulator's reader
            self.reply.push_back(s);
        }
        fn refuse(&mut self, cbw: &[u8; 31], key: u8, asc: u8) {
            self.sense = (key, asc);
            // data was expected: the pipe halts first
            self.halted = cbw[12] & 0x80 != 0 && cbw[8..12] != [0; 4];
            self.halted_out = cbw[15] == 0x2a;
            self.status(cbw, false, 0);
        }
        fn start(&mut self, cbw: [u8; 31]) {
            let c = &cbw[15..];
            let at = u32::from_be_bytes(c[2..6].try_into().unwrap()) as usize * 512;
            let n = u16::from_be_bytes(c[7..9].try_into().unwrap()) as usize * 512;
            let data = match c[0] {
                0x03 => {
                    let mut s = vec![0u8; 18];
                    (s[2], s[12]) = self.sense;
                    s
                }
                _ if cbw[13] == 0 => return self.refuse(&cbw, 2, 0x3a),
                _ if std::mem::take(&mut self.attention) => return self.refuse(&cbw, 6, 0x28),
                0x00 => vec![],
                0x12 => [&[0u8; 8][..], b"Generic STORAGE DEVICE  1532"].concat(),
                0x1a => vec![3, 0, (self.protected as u8) << 7, 0],
                0x25 => [((self.card.len() / 512 - 1) as u32).to_be_bytes(), 512u32.to_be_bytes()].concat(),
                0x28 => {
                    self.largest = self.largest.max(n);
                    self.card[at..at + n - if self.lies { 512 } else { 0 }].to_vec()
                }
                0x2a if self.protected => return self.refuse(&cbw, 7, 0x27),
                0x2a => {
                    self.out = Some((cbw, at));
                    return;
                }
                _ => return self.refuse(&cbw, 5, 0x20),
            };
            let short = self.lies && c[0] == 0x28;
            if !data.is_empty() {
                self.reply.push_back(data);
            }
            self.status(&cbw, true, if short { 512 } else { 0 });
        }
    }

    impl Pipe for Shared {
        fn write(&mut self, data: &[u8]) -> Result<(), PipeError> {
            let mut f = self.0.lock().unwrap();
            if f.halted_out {
                return Err(PipeError::Stall);
            }
            let Some((cbw, at)) = f.out.take() else {
                f.start(data.try_into().expect("a command"));
                return Ok(());
            };
            if let Some(n) = &mut f.writes_left {
                *n = n.checked_sub(1).ok_or(PipeError::Gone("unplugged".into()))?;
            }
            f.largest = f.largest.max(data.len());
            f.card[at..at + data.len()].copy_from_slice(data);
            f.status(&cbw, true, 0);
            Ok(())
        }
        fn read(&mut self, buf: &mut [u8]) -> Result<usize, PipeError> {
            let mut f = self.0.lock().unwrap();
            if f.halted {
                return Err(PipeError::Stall);
            }
            let d = f.reply.pop_front().ok_or(PipeError::Gone("nothing to say".into()))?;
            buf[..d.len()].copy_from_slice(&d);
            Ok(d.len())
        }
        fn clear_halt(&mut self, reading: bool) -> Result<(), PipeError> {
            let mut f = self.0.lock().unwrap();
            if reading {
                f.halted = false;
            } else {
                f.halted_out = false;
            }
            f.cleared += 1;
            Ok(())
        }
        fn reset(&mut self) -> Result<(), PipeError> {
            self.0.lock().unwrap().reply.clear();
            Ok(())
        }
        fn max_lun(&mut self) -> u8 {
            self.0.lock().unwrap().max_lun
        }
    }

    fn fake(change: impl FnOnce(&mut Fake)) -> Shared {
        let mut f = Fake { card: (0..4 << 20).map(|i: u32| (i / 512) as u8).collect(), attention: true, max_lun: 1, ..Default::default() };
        change(&mut f);
        Shared(Arc::new(Mutex::new(f)))
    }

    #[test]
    fn finds_the_card_and_its_size() {
        let f = fake(|_| ());
        let mut r = Reader::open(f.clone()).unwrap().unwrap();
        assert_eq!((r.lun, r.size()), (1, 4 << 20));
        assert_eq!(r.name().unwrap(), "Generic STORAGE DEVICE");
        assert!(!r.read_only());
        r.sync().unwrap(); // unknown to this reader
    }

    #[test]
    fn an_empty_reader_is_no_card() {
        assert!(Reader::open(fake(|f| f.max_lun = 0)).unwrap().is_none());
    }

    #[test]
    fn writes_and_reads_back_inside_its_span() {
        let f = fake(|_| ());
        let before = f.0.lock().unwrap().card.clone();
        let r = Reader::open(f.clone()).unwrap().unwrap();
        let size = r.size();
        let mut p = Region::whole(Box::new(r), size).limit(Span { start: 1 << 20, end: 2 << 20 }).unwrap();
        let data: Vec<u8> = (0..1 << 20).map(|i: u32| (i * 7 / 3) as u8).collect();
        p.write_at(1 << 20, &data).unwrap();
        p.sync().unwrap();
        let mut back = vec![0; 1 << 20];
        p.read_at(1 << 20, &mut back).unwrap();
        assert!(back == data);
        assert!(p.write_at(2 << 20, &data[..512]).is_err());
        let f = f.0.lock().unwrap();
        assert!(f.card[..1 << 20] == before[..1 << 20] && f.card[2 << 20..] == before[2 << 20..]);
        assert_eq!(f.largest, MOVE);
    }

    #[test]
    fn a_new_card_is_asked_again() {
        let f = fake(|_| ());
        let mut r = Reader::open(f.clone()).unwrap().unwrap();
        f.0.lock().unwrap().attention = true;
        let mut b = [0; 512];
        r.seek(SeekFrom::Start(512 * 9)).unwrap();
        r.read_exact(&mut b).unwrap();
        assert_eq!(b, [9; 512]);
        assert!(f.0.lock().unwrap().cleared > 0); // the halted pipe went on
    }

    #[test]
    fn the_switch_is_told_apart() {
        let f = fake(|f| f.protected = true);
        let mut r = Reader::open(f).unwrap().unwrap();
        assert!(r.read_only());
        assert_eq!(r.write(&[0; 512]).unwrap_err().kind(), io::ErrorKind::ReadOnlyFilesystem);
    }

    #[test]
    fn unplugged_or_short_is_an_error() {
        let f = fake(|f| f.writes_left = Some(2));
        let mut r = Reader::open(f).unwrap().unwrap();
        assert_eq!(r.write_all(&[1; 5 * MOVE]).unwrap_err().kind(), io::ErrorKind::NotConnected);
        let f = fake(|f| f.lies = true);
        let mut r = Reader::open(f).unwrap().unwrap();
        assert!(r.read_exact(&mut [0; 4096]).is_err());
    }
}
