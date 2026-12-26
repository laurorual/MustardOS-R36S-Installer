// SPDX-License-Identifier: GPL-2.0-or-later
//! Linux: everything goes through UDisks2 on the system bus. It asks for
//! the user's password when a card is opened; the app never runs as root.
use super::{our_shape, CardInfo};
use crate::disk::{Region, Span};
use crate::error::{Code, Error, Result, WithCode};
use std::collections::HashMap;
use std::fs::File;
use std::io::{Seek, SeekFrom};
use std::os::fd::OwnedFd;
use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

const DEST: &str = "org.freedesktop.UDisks2";
const BLOCK: &str = "org.freedesktop.UDisks2.Block";
const DRIVE: &str = "org.freedesktop.UDisks2.Drive";
const PART: &str = "org.freedesktop.UDisks2.Partition";
const TABLE: &str = "org.freedesktop.UDisks2.PartitionTable";
const FS: &str = "org.freedesktop.UDisks2.Filesystem";

type Props = HashMap<String, OwnedValue>;
type Objects = HashMap<OwnedObjectPath, HashMap<String, Props>>;

fn bus(e: zbus::Error) -> Error {
    let text = e.to_string();
    let refused = text.contains("NotAuthorized") || text.contains("AuthorizationFailed");
    Error::new(if refused { Code::PermissionDenied } else { Code::CardIo }, text)
}

fn get<T: TryFrom<OwnedValue>>(p: &Props, key: &str) -> Option<T> {
    p.get(key)?.try_clone().ok()?.try_into().ok()
}
fn flag(p: &Props, key: &str) -> bool {
    get(p, key).unwrap_or(false)
}
fn text(p: &Props, key: &str) -> String {
    get(p, key).unwrap_or_default()
}
/// UDisks2 gives paths as zero-terminated bytes.
fn bytes(v: Vec<u8>) -> String {
    String::from_utf8_lossy(&v).trim_end_matches('\0').to_string()
}

struct Partition {
    path: OwnedObjectPath,
    number: u32,
    span: Span,
    mounts: Vec<String>,
}
struct Found {
    path: OwnedObjectPath,
    info: CardInfo,
    parts: Vec<Partition>,
}

fn objects(c: &Connection) -> Result<Objects> {
    Proxy::new(c, DEST, "/org/freedesktop/UDisks2", "org.freedesktop.DBus.ObjectManager")
        .and_then(|p| p.call("GetManagedObjects", &()))
        .map_err(bus)
}

fn scan(all: &Objects) -> Vec<Found> {
    let mut found: Vec<Found> = all.iter().filter_map(|(path, ifs)| card(all, path, ifs)).collect();
    found.sort_by(|a, b| a.info.id.cmp(&b.info.id));
    found
}

fn card(all: &Objects, path: &OwnedObjectPath, ifs: &HashMap<String, Props>) -> Option<Found> {
    let block = ifs.get(BLOCK)?;
    let size: u64 = get(block, "Size")?;
    let id = bytes(get(block, "Device")?);
    // UDisks2 calls every loop device a system one
    let test = cfg!(feature = "loop-cards") && id.starts_with("/dev/loop");
    if ifs.contains_key(PART) || size == 0 || flag(block, "HintIgnore") || (flag(block, "HintSystem") && !test) {
        return None;
    }
    let drive = all.get(&get::<OwnedObjectPath>(block, "Drive")?).and_then(|d| d.get(DRIVE));
    let name = match drive {
        // cards and sticks have removable media; USB hard disks don't
        Some(d) if flag(d, "MediaRemovable") && flag(d, "MediaAvailable") && !flag(d, "Optical") => {
            format!("{} {}", text(d, "Vendor"), text(d, "Model")).trim().to_string()
        }
        None if test => "loop".to_string(),
        _ => return None,
    };
    let mounts = |i: &HashMap<String, Props>| -> Vec<String> {
        let m = i.get(FS).and_then(|f| get::<Vec<Vec<u8>>>(f, "MountPoints"));
        m.unwrap_or_default().into_iter().map(bytes).collect()
    };
    let mut parts = Vec::new();
    let mut labels = vec![text(block, "IdLabel")];
    for (p, i) in all {
        let Some(part) = i.get(PART).filter(|x| get::<OwnedObjectPath>(x, "Table").as_ref() == Some(path)) else { continue };
        let start: u64 = get(part, "Offset")?;
        let span = Span { start, end: start + get::<u64>(part, "Size")? };
        parts.push(Partition { path: p.clone(), number: get(part, "Number")?, span, mounts: mounts(i) });
        labels.push(i.get(BLOCK).map(|b| text(b, "IdLabel")).unwrap_or_default());
    }
    parts.sort_by_key(|p| p.number);
    // a stick this very system runs from is never a card
    let system = |m: &String| ["/", "/boot", "/home", "/usr", "/var", "/etc", "/sysroot"].contains(&m.as_str()) || m.starts_with("/boot/") || m.starts_with("/run/initramfs");
    if parts.iter().flat_map(|p| &p.mounts).chain(&mounts(ifs)).any(system) {
        return None;
    }
    // an MBR partition's UUID is the disk identifier and its number
    let disk_id = all.values().filter_map(|i| i.get(PART)).find(|x| get::<OwnedObjectPath>(x, "Table").as_ref() == Some(path));
    let disk_id = disk_id.and_then(|p| u32::from_str_radix(text(p, "UUID").split('-').next()?, 16).ok()).unwrap_or(0);
    let dos = ifs.get(TABLE).is_some_and(|t| text(t, "Type") == "dos");
    let spans: Vec<_> = parts.iter().map(|p| (p.number, p.span)).collect();
    labels.retain(|l| !l.is_empty());
    labels.sort();
    let shape = our_shape(size, disk_id, &spans).filter(|_| dos);
    let info = CardInfo { id, name, size, labels, ours: shape.is_some(), shape: shape.unwrap_or_default(), read_only: flag(block, "ReadOnly") };
    Some(Found { path: path.clone(), info, parts })
}

fn connect() -> Result<Connection> {
    Connection::system().map_err(bus)
}

pub fn list() -> Result<Vec<CardInfo>> {
    Ok(scan(&objects(&connect()?)?).into_iter().map(|f| f.info).collect())
}

/// The same card the user saw: same device, size and kind.
fn again(c: &Connection, card: &CardInfo) -> Result<Found> {
    let same = |f: &Found| f.info.id == card.id && f.info.size == card.size && f.info.name == card.name;
    let found = scan(&objects(c)?).into_iter().find(same);
    let found = found.ok_or_else(|| Error::new(Code::CardIo, format!("{} was taken out or changed", card.id)))?;
    if found.info.read_only {
        return Err(Error::new(Code::WriteProtected, &found.info.id));
    }
    Ok(found)
}

fn unmount(c: &Connection, p: &Partition) -> Result<()> {
    if p.mounts.is_empty() {
        return Ok(());
    }
    let none: HashMap<&str, Value> = HashMap::new();
    Proxy::new(c, DEST, &p.path, FS).and_then(|x| x.call::<_, _, ()>("Unmount", &(none,))).map_err(bus)
}

fn open(c: &Connection, path: &OwnedObjectPath, mode: &str, size: u64) -> Result<File> {
    // exclusive when writing: nobody can mount it meanwhile
    let flags = libc::O_CLOEXEC | if mode == "r" { 0 } else { libc::O_EXCL };
    let options: HashMap<&str, Value> = HashMap::from([("flags", flags.into())]);
    let fd: zbus::zvariant::OwnedFd = Proxy::new(c, DEST, path, BLOCK).and_then(|x| x.call("OpenDevice", &(mode, options))).map_err(bus)?;
    let mut f = File::from(OwnedFd::from(fd));
    let real = f.seek(SeekFrom::End(0)).code(Code::CardIo)?;
    if real != size {
        return Err(Error::new(Code::CardIo, format!("{path} has {real} bytes, expected {size}")));
    }
    Ok(f)
}

pub fn open_read(card: &CardInfo) -> Result<Region> {
    let c = connect()?;
    let f = again(&c, card)?;
    Ok(Region::whole(Box::new(open(&c, &f.path, "r", card.size)?), card.size))
}

pub fn open_part(card: &CardInfo, span: Span) -> Result<Region> {
    let c = connect()?;
    let f = again(&c, card)?;
    let p = f.parts.iter().find(|p| p.span == span).ok_or_else(|| Error::new(Code::NotOurCard, format!("no partition at {span:?}")))?;
    unmount(&c, p)?;
    Ok(Region::partition(Box::new(open(&c, &p.path, "rw", span.len())?), span))
}

pub fn open_all(card: &CardInfo) -> Result<Region> {
    let c = connect()?;
    let f = again(&c, card)?;
    for p in &f.parts {
        unmount(&c, p)?;
    }
    Ok(Region::whole(Box::new(open(&c, &f.path, "rw", card.size)?), card.size))
}

/// The desktop may have mounted the card's volumes again: let them go.
pub fn finish(card: &CardInfo) -> Result<()> {
    let c = connect()?;
    let f = again(&c, card)?;
    f.parts.iter().try_for_each(|p| unmount(&c, p))
}
