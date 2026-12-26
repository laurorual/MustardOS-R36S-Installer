// SPDX-License-Identifier: GPL-2.0-or-later
//! Windows: the card is \\.\PhysicalDriveN. The app runs as administrator.
//! Windows refuses writes under a mounted volume, so the volumes in the way
//! are locked and dismounted for as long as the card is open.
use super::{our_shape, CardInfo};
use crate::card::Layout;
use crate::disk::{Disk, Region, Span, SECTOR};
use crate::error::{Code, Error, Result, WithCode};
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::ptr::{null, null_mut};
use std::time::Duration;
use windows_sys::Win32::Foundation::{ERROR_ACCESS_DENIED, ERROR_WRITE_PROTECT, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{
    BusTypeFileBackedVirtual, BusTypeMmc, BusTypeSd, FindFirstVolumeW, FindNextVolumeW, FindVolumeClose, GetVolumeInformationW, FILE_SHARE_READ, FILE_SHARE_WRITE,
};
use windows_sys::Win32::System::Ioctl::{
    PropertyStandardQuery, StorageDeviceProperty, FSCTL_DISMOUNT_VOLUME, FSCTL_LOCK_VOLUME, IOCTL_DISK_GET_LENGTH_INFO, IOCTL_DISK_IS_WRITABLE, IOCTL_DISK_UPDATE_PROPERTIES,
    IOCTL_STORAGE_EJECT_MEDIA, IOCTL_STORAGE_QUERY_PROPERTY, STORAGE_DEVICE_DESCRIPTOR, STORAGE_PROPERTY_QUERY, VOLUME_DISK_EXTENTS,
};
use windows_sys::Win32::System::SystemInformation::GetSystemWindowsDirectoryW;
use windows_sys::Win32::System::IO::DeviceIoControl;

/// From winioctl.h; windows-sys doesn't have it.
const IOCTL_VOLUME_GET_VOLUME_DISK_EXTENTS: u32 = 0x0056_0000;
/// Windows numbers its disks from 0; far fewer than this on any PC.
const DISKS: u32 = 64;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn narrow(w: &[u16]) -> String {
    String::from_utf16_lossy(w.split(|c| *c == 0).next().unwrap_or_default())
}

fn open(path: &str, write: bool) -> io::Result<File> {
    OpenOptions::new().read(true).write(write).share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE).open(path)
}
/// Enough to ask questions about a volume, not to read it.
fn ask(path: &str) -> io::Result<File> {
    OpenOptions::new().access_mode(0).share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE).open(path)
}

/// `out` holds the answer; the number of bytes is returned. u64: aligned for
/// every structure asked for here.
fn control(f: &File, code: u32, input: &[u8], out: &mut [u64]) -> io::Result<usize> {
    let mut n = 0u32;
    let (i, o) = (if input.is_empty() { null() } else { input.as_ptr().cast() }, if out.is_empty() { null_mut() } else { out.as_mut_ptr().cast() });
    let ok = unsafe { DeviceIoControl(f.as_raw_handle(), code, i, input.len() as u32, o, size_of_val(out) as u32, &mut n, null_mut()) };
    if ok == 0 { Err(io::Error::last_os_error()) } else { Ok(n as usize) }
}

fn failed(e: io::Error) -> Error {
    let code = match e.raw_os_error().map(|c| c as u32) {
        Some(ERROR_ACCESS_DENIED) => Code::PermissionDenied,
        Some(ERROR_WRITE_PROTECT) => Code::WriteProtected,
        _ => Code::CardIo,
    };
    Error::new(code, e)
}

struct Volume {
    /// \\?\Volume{...} without the closing backslash: the device itself.
    path: String,
    disk: u32,
    start: u64,
    end: u64,
}
impl Volume {
    fn label(&self) -> String {
        let mut b = [0u16; 64];
        let ok = unsafe { GetVolumeInformationW(wide(&format!("{}\\", self.path)).as_ptr(), b.as_mut_ptr(), b.len() as u32, null_mut(), null_mut(), null_mut(), null_mut(), 0) };
        if ok == 0 { String::new() } else { narrow(&b) }
    }
}

/// Where a volume is; None for one spread over several disks, and for CDs.
fn place(path: &str) -> Option<Volume> {
    let mut b = [0u64; 16];
    control(&ask(path).ok()?, IOCTL_VOLUME_GET_VOLUME_DISK_EXTENTS, &[], &mut b).ok()?;
    let v = unsafe { &*b.as_ptr().cast::<VOLUME_DISK_EXTENTS>() };
    let e = &v.Extents[0];
    let start = e.StartingOffset as u64;
    (v.NumberOfDiskExtents == 1).then(|| Volume { path: path.to_string(), disk: e.DiskNumber, start, end: start + e.ExtentLength as u64 })
}

fn volumes() -> Vec<Volume> {
    let mut found = Vec::new();
    let mut b = [0u16; 128];
    let h = unsafe { FindFirstVolumeW(b.as_mut_ptr(), b.len() as u32) };
    if h == INVALID_HANDLE_VALUE {
        return found;
    }
    loop {
        found.extend(place(narrow(&b).trim_end_matches('\\')));
        if unsafe { FindNextVolumeW(h, b.as_mut_ptr(), b.len() as u32) } == 0 {
            break;
        }
    }
    unsafe { FindVolumeClose(h) };
    found
}

/// The disk Windows runs from, which may be a USB one.
fn system_disk() -> Option<u32> {
    let mut b = [0u16; 260];
    unsafe { GetSystemWindowsDirectoryW(b.as_mut_ptr(), b.len() as u32) };
    let letter = narrow(&b).chars().next()?;
    place(&format!(r"\\.\{letter}:")).map(|v| v.disk)
}

/// The disk's name, if it is a card or a stick.
fn removable(f: &File) -> Option<String> {
    let q = STORAGE_PROPERTY_QUERY { PropertyId: StorageDeviceProperty, QueryType: PropertyStandardQuery, AdditionalParameters: [0] };
    let q = unsafe { std::slice::from_raw_parts((&raw const q).cast::<u8>(), size_of_val(&q)) };
    let mut b = [0u64; 128];
    let n = control(f, IOCTL_STORAGE_QUERY_PROPERTY, q, &mut b).ok()?;
    let d = unsafe { &*b.as_ptr().cast::<STORAGE_DEVICE_DESCRIPTOR>() };
    let test = cfg!(feature = "loop-cards") && d.BusType == BusTypeFileBackedVirtual;
    // USB hard disks don't have removable media
    if !d.RemovableMedia && ![BusTypeSd, BusTypeMmc].contains(&d.BusType) && !test {
        return None;
    }
    let raw = unsafe { std::slice::from_raw_parts(b.as_ptr().cast::<u8>(), n.min(size_of_val(&b))) };
    let text = |o: u32| match raw.get(o as usize..) {
        Some(t) if o > 0 => String::from_utf8_lossy(t.split(|c| *c == 0).next().unwrap_or_default()).trim().to_string(),
        _ => String::new(),
    };
    Some(format!("{} {}", text(d.VendorIdOffset), text(d.ProductIdOffset)).trim().to_string())
}

fn card(n: u32, volumes: &[Volume]) -> Option<CardInfo> {
    let id = format!(r"\\.\PhysicalDrive{n}");
    let name = removable(&ask(&id).ok()?)?;
    let f = open(&id, false).ok()?;
    let mut b = [0u64; 1];
    // an empty reader has no length
    control(&f, IOCTL_DISK_GET_LENGTH_INFO, &[], &mut b).ok()?;
    let size = b[0] / SECTOR * SECTOR;
    if size == 0 {
        return None;
    }
    let read_only = control(&f, IOCTL_DISK_IS_WRITABLE, &[], &mut []).is_err_and(|e| e.raw_os_error() == Some(ERROR_WRITE_PROTECT as i32));
    let layout = Layout::read(&mut Region::whole(Box::new(f), size)).ok()?;
    let shape = layout.and_then(|l| our_shape(size, crate::card::DISK_ID, &[(1, l.p1), (2, l.p2), (3, l.p3)]));
    let mut labels: Vec<_> = volumes.iter().filter(|v| v.disk == n).map(Volume::label).filter(|l| !l.is_empty()).collect();
    labels.sort();
    Some(CardInfo { id, name, size, labels, ours: shape.is_some(), shape: shape.unwrap_or_default(), read_only })
}

pub fn list() -> Result<Vec<CardInfo>> {
    let (system, volumes) = (system_disk(), volumes());
    Ok((0..DISKS).filter(|n| Some(*n) != system).filter_map(|n| card(n, &volumes)).collect())
}

/// The same card the user saw, by its number.
fn again(card: &CardInfo) -> Result<u32> {
    let same = |c: &CardInfo| c.id == card.id && c.size == card.size && c.name == card.name && c.shape == card.shape;
    let found = list()?.into_iter().find(same);
    let found = found.ok_or_else(|| Error::new(Code::CardIo, format!("{} was taken out or changed", card.id)))?;
    if found.read_only {
        return Err(Error::new(Code::WriteProtected, &found.id));
    }
    found.id.trim_start_matches(|c: char| !c.is_ascii_digit()).parse().code(Code::CardIo)
}

/// The volume, unmounted until the file is closed. A virus scanner or the
/// Explorer may hold it for a moment.
fn lock(v: &Volume) -> Result<File> {
    let f = open(&v.path, true).map_err(failed)?;
    let mut tries = 0;
    while let Err(e) = control(&f, FSCTL_LOCK_VOLUME, &[], &mut []) {
        tries += 1;
        if tries == 20 {
            return Err(Error::new(Code::CardIo, format!("another program is using the card: {e}")));
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    control(&f, FSCTL_DISMOUNT_VOLUME, &[], &mut []).map_err(failed)?;
    Ok(f)
}

/// The volumes of disk `n` that touch `span`.
fn locks(n: u32, span: Span) -> Result<Vec<File>> {
    volumes().iter().filter(|v| v.disk == n && v.start < span.end && v.end > span.start).map(lock).collect()
}

/// The whole disk, with the volumes in the way locked. Windows keeps nothing
/// of a disk opened like this in memory.
struct Held {
    disk: File,
    _locks: Vec<File>,
}
impl Read for Held {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.disk.read(buf)
    }
}
impl Write for Held {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.disk.write(buf)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.disk.flush()
    }
}
impl Seek for Held {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        self.disk.seek(to)
    }
}
impl Disk for Held {
    fn sync(&mut self) -> io::Result<()> {
        self.disk.sync()
    }
    fn drop_cache(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn held(card: &CardInfo, span: Span) -> Result<Region> {
    let n = again(card)?;
    let locks = locks(n, span)?;
    let disk = open(&card.id, true).map_err(failed)?;
    Region::whole(Box::new(Held { disk, _locks: locks }), card.size).limit(span)
}

pub fn open_read(card: &CardInfo) -> Result<Region> {
    again(card)?;
    Ok(Region::whole(Box::new(open(&card.id, false).map_err(failed)?), card.size))
}
pub fn open_part(card: &CardInfo, span: Span) -> Result<Region> {
    held(card, span)
}
pub fn open_all(card: &CardInfo) -> Result<Region> {
    held(card, Span { start: 0, end: card.size })
}

/// Ejects the card: Windows would offer to format the partitions it doesn't
/// know. A reader that can't eject: Windows reads the new partitions.
pub fn finish(card: &CardInfo) -> Result<()> {
    let disk = open(&card.id, true).map_err(failed)?;
    let n = card.id.trim_start_matches(|c: char| !c.is_ascii_digit()).parse().code(Code::CardIo)?;
    let locks = locks(n, Span { start: 0, end: card.size });
    if locks.is_ok() && control(&disk, IOCTL_STORAGE_EJECT_MEDIA, &[], &mut []).is_ok() {
        return Ok(());
    }
    drop(locks);
    control(&disk, IOCTL_DISK_UPDATE_PROPERTIES, &[], &mut []).map(|_| ()).map_err(failed)
}
