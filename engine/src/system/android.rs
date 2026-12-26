// SPDX-License-Identifier: GPL-2.0-or-later
//! Android: the card sits in a USB reader, which the app drives itself
//! (scsi.rs); a phone's own card slot can't be written without root. The
//! app's Kotlin side asks for the permission and hands over the open reader.
use super::{our_shape, CardInfo};
use crate::card::Layout;
use crate::disk::{Disk, Region, Span, SECTOR};
use crate::error::{Code, Error, Result, WithCode};
use crate::scsi::{Pipe, PipeError, Reader};
use nusb::transfer::{Buffer, Bulk, ControlIn, ControlOut, ControlType, Direction, In, Out, Recipient, TransferError};
use nusb::{Endpoint, Interface, MaybeFuture};
use std::os::fd::OwnedFd;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::Duration;

/// What the app's Kotlin side does.
pub trait Host: Send + Sync {
    /// The readers plugged in that the user allowed; asks for the others.
    fn readers(&self) -> Result<Vec<String>>;
    fn open(&self, id: &str) -> Result<OwnedFd>;
}
static HOST: OnceLock<Box<dyn Host>> = OnceLock::new();
pub fn set_host(host: Box<dyn Host>) {
    let _ = HOST.set(host);
}

struct Usb {
    interface: Interface,
    reading: Endpoint<Bulk, In>,
    writing: Endpoint<Bulk, Out>,
}
/// The reader in use. It stays open: opening it takes it from Android,
/// which would show its "new storage" messages again each time.
type Shared = Arc<Mutex<Usb>>;
static OPEN: Mutex<Option<(String, Shared)>> = Mutex::new(None);

/// Some cards stop for many seconds to tidy up in the middle of a write.
const PATIENCE: Duration = Duration::from_secs(60);
const QUICK: Duration = Duration::from_secs(5);

impl Usb {
    fn new(fd: OwnedFd) -> Result<Usb> {
        let device = nusb::Device::from_fd(fd).wait().code(Code::CardIo)?;
        let config = device.active_configuration().code(Code::CardIo)?;
        // mass storage, SCSI, Bulk-Only
        let alt = config.interface_alt_settings().find(|i| (i.class(), i.subclass(), i.protocol()) == (8, 6, 0x50) && i.alternate_setting() == 0);
        let alt = alt.ok_or_else(|| Error::new(Code::CardIo, "not a card reader"))?;
        let pipe = |d: Direction| alt.endpoints().find(|e| e.direction() == d && e.transfer_type() == nusb::descriptors::TransferType::Bulk).map(|e| e.address());
        let (Some(r), Some(w)) = (pipe(Direction::In), pipe(Direction::Out)) else {
            return Err(Error::new(Code::CardIo, "the reader has no bulk pipes"));
        };
        let interface = device.detach_and_claim_interface(alt.interface_number()).wait().code(Code::CardIo)?;
        let reading = interface.endpoint(r).code(Code::CardIo)?;
        let writing = interface.endpoint(w).code(Code::CardIo)?;
        Ok(Usb { interface, reading, writing })
    }
}

fn failed(e: TransferError) -> PipeError {
    match e {
        TransferError::Stall => PipeError::Stall,
        e => PipeError::Gone(e.to_string()),
    }
}

impl Pipe for Usb {
    fn write(&mut self, data: &[u8]) -> std::result::Result<(), PipeError> {
        let done = self.writing.transfer_blocking(Buffer::from(data.to_vec()), PATIENCE);
        done.status.map_err(failed)?;
        if done.actual_len != data.len() {
            return Err(PipeError::Gone(format!("{} of {} bytes sent", done.actual_len, data.len())));
        }
        Ok(())
    }
    fn read(&mut self, buf: &mut [u8]) -> std::result::Result<usize, PipeError> {
        // USB asks for whole packets
        let len = buf.len().next_multiple_of(self.reading.max_packet_size());
        let done = self.reading.transfer_blocking(Buffer::new(len), PATIENCE);
        done.status.map_err(failed)?;
        let got = &done.buffer[..done.actual_len];
        let room = buf.len();
        let into = buf.get_mut(..got.len()).ok_or_else(|| PipeError::Gone(format!("{} bytes for {room}: {:02x?}", got.len(), &got[..got.len().min(40)])))?;
        into.copy_from_slice(got);
        Ok(got.len())
    }
    fn clear_halt(&mut self, reading: bool) -> std::result::Result<(), PipeError> {
        let r = if reading { self.reading.clear_halt().wait() } else { self.writing.clear_halt().wait() };
        r.map_err(|e| PipeError::Gone(e.to_string()))
    }
    fn reset(&mut self) -> std::result::Result<(), PipeError> {
        let index = self.interface.interface_number().into();
        let r = ControlOut { control_type: ControlType::Class, recipient: Recipient::Interface, request: 0xff, value: 0, index, data: &[] };
        self.interface.control_out(r, QUICK).wait().map_err(failed)
    }
    fn max_lun(&mut self) -> u8 {
        let index = self.interface.interface_number().into();
        let r = ControlIn { control_type: ControlType::Class, recipient: Recipient::Interface, request: 0xfe, value: 0, index, length: 1 };
        self.interface.control_in(r, QUICK).wait().ok().and_then(|b| b.first().copied()).unwrap_or(0)
    }
}

/// The shared reader, one transfer at a time.
struct Lent(Shared);
impl Lent {
    fn usb(&self) -> MutexGuard<'_, Usb> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}
impl Pipe for Lent {
    fn write(&mut self, data: &[u8]) -> std::result::Result<(), PipeError> {
        self.usb().write(data)
    }
    fn read(&mut self, buf: &mut [u8]) -> std::result::Result<usize, PipeError> {
        self.usb().read(buf)
    }
    fn clear_halt(&mut self, reading: bool) -> std::result::Result<(), PipeError> {
        self.usb().clear_halt(reading)
    }
    fn reset(&mut self) -> std::result::Result<(), PipeError> {
        self.usb().reset()
    }
    fn max_lun(&mut self) -> u8 {
        self.usb().max_lun()
    }
}

fn host() -> Result<&'static dyn Host> {
    HOST.get().map(|h| h.as_ref()).ok_or_else(|| Error::new(Code::CardIo, "no USB access"))
}

/// The card in the reader `id`, None if the reader is empty.
fn reader(id: &str) -> Result<Option<Reader<Lent>>> {
    let mut open = OPEN.lock().unwrap_or_else(|e| e.into_inner());
    let usb = match open.as_ref().filter(|(i, _)| i == id) {
        Some((_, usb)) => usb.clone(),
        None => {
            // one reader at a time: the other goes back
            *open = None;
            let usb = Arc::new(Mutex::new(Usb::new(host()?.open(id)?)?));
            *open = Some((id.to_string(), usb.clone()));
            usb
        }
    };
    let r = Reader::open(Lent(usb)).code(Code::CardIo);
    if r.is_err() {
        *open = None; // unplugged, or it lost its way: open it again next time
    }
    r
}

fn look(id: &str) -> Result<Option<CardInfo>> {
    let Some(mut r) = reader(id)? else { return Ok(None) };
    let (size, name, read_only) = (r.size(), r.name().code(Code::CardIo)?, r.read_only());
    let layout = Layout::read(&mut Region::whole(Box::new(r), size))?;
    let shape = layout.and_then(|l| our_shape(size, crate::card::DISK_ID, &[(1, l.p1), (2, l.p2), (3, l.p3)]));
    Ok(Some(CardInfo { id: id.to_string(), name, size, labels: vec![], ours: shape.is_some(), shape: shape.unwrap_or_default(), read_only }))
}

/// The first reader with a card. Two readers on one phone: one after the
/// other.
pub fn list() -> Result<Vec<CardInfo>> {
    for id in host()?.readers()? {
        match look(&id) {
            Ok(Some(card)) => return Ok(vec![card]),
            Ok(None) => {}
            Err(e) => eprintln!("reader {id}: {e}"), // logcat
        }
    }
    Ok(vec![])
}

/// The same card the user saw.
fn again(card: &CardInfo) -> Result<Region> {
    if look(&card.id)?.as_ref() != Some(card) {
        return Err(Error::new(Code::CardIo, "the card was taken out or changed"));
    }
    let r = reader(&card.id)?.ok_or_else(|| Error::new(Code::CardIo, "no card"))?;
    let disk: Box<dyn Disk> = Box::new(r);
    Ok(Region::whole(disk, card.size / SECTOR * SECTOR))
}

pub fn open_read(card: &CardInfo) -> Result<Region> {
    again(card)
}
pub fn open_part(card: &CardInfo, span: Span) -> Result<Region> {
    open_all(card)?.limit(span)
}
pub fn open_all(card: &CardInfo) -> Result<Region> {
    if card.read_only {
        return Err(Error::new(Code::WriteProtected, &card.name));
    }
    again(card)
}
/// Nothing is mounted, and everything was read back from the card.
pub fn finish(_: &CardInfo) -> Result<()> {
    Ok(())
}
