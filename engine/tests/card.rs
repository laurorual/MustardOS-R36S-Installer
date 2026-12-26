// SPDX-License-Identifier: GPL-2.0-or-later
//! The whole engine on a miniature image (the real layout, small sizes) and
//! cards that are plain files.
use r36s_card::disk::{Disk, Region, Span};
use r36s_card::image::{self, hex, Stage};
use r36s_card::{backup, card, model, ops, Code, Result};
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Cursor, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

const MB: u64 = 1 << 20;
const P1: Span = Span { start: 2 * MB, end: 6 * MB };
const P2: Span = Span { start: 6 * MB, end: 14 * MB };
const P3: Span = Span { start: 14 * MB, end: 16 * MB };
const CARD: u64 = 32 * MB;

fn mbr(disk_id: u32, p2: Span, p3: Span) -> Vec<u8> {
    let mut m = vec![0u8; 512];
    m[440..444].copy_from_slice(&disk_id.to_le_bytes());
    for (i, (s, kind)) in [(P1, 0x0c), (p2, 0x83), (p3, 0x83)].into_iter().enumerate() {
        let o = 446 + 16 * i;
        m[o + 4] = kind;
        m[o + 8..o + 12].copy_from_slice(&((s.start / 512) as u32).to_le_bytes());
        m[o + 12..o + 16].copy_from_slice(&((s.len() / 512) as u32).to_le_bytes());
    }
    m[510..].copy_from_slice(&[0x55, 0xaa]);
    m
}

fn raw_image(version: &str) -> Vec<u8> {
    let mut raw: Vec<u8> = (0..16 * MB).map(|i| if !(2 * MB..=15 * MB).contains(&i) { (i / 7) as u8 } else { 0 }).collect();
    raw[..512].copy_from_slice(&mbr(card::DISK_ID, P2, P3));
    let mut p1 = vec![0u8; P1.len() as usize];
    fatfs::format_volume(Cursor::new(&mut p1[..]), fatfs::FormatVolumeOptions::new().volume_label(*b"MUOSDIAG   ")).unwrap();
    {
        let fs = fatfs::FileSystem::new(Cursor::new(&mut p1[..]), fatfs::FsOptions::new()).unwrap();
        let put = |n: &str, d: &[u8]| fs.root_dir().create_file(n).unwrap().write_all(d).unwrap();
        put("models.txt", b"default\tPanel 0\tuboot-aaa.dtb\npanel-4\tPanel 4\tuboot-aaa.dtb\nclone-1\tClone 1 (clone)\tuboot-bbb.dtb\n");
        put("uboot-aaa.dtb", &[0xaa; 5000]);
        put("uboot-bbb.dtb", &[0xbb; 70000]);
        put("rk3326-muos-r35s-panel0-uboot.dtb", &[0xaa; 5000]);
    }
    raw[P1.start as usize..P1.end as usize].copy_from_slice(&p1);
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("tests/fixtures/p2-{version}.xz"));
    let mut p2 = Vec::new();
    lzma_rust2::XzReader::new(File::open(fixture).unwrap(), false).read_to_end(&mut p2).unwrap();
    raw[P2.start as usize..P2.end as usize].copy_from_slice(&p2);
    raw
}

struct Bench {
    dir: tempfile::TempDir,
}

impl Bench {
    fn new() -> Self {
        Bench { dir: tempfile::tempdir().unwrap() }
    }
    fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }
    fn image(&self, version: &str) -> (Vec<u8>, PathBuf) {
        let raw = raw_image(version);
        let path = self.path(&format!("MustardOS-R36S-port-{version}.img.xz"));
        let mut w = lzma_rust2::XzWriter::new(File::create(&path).unwrap(), lzma_rust2::XzOptions::with_preset(1)).unwrap();
        w.write_all(&raw).unwrap();
        w.finish().unwrap();
        (raw, path)
    }
    /// A card full of old data.
    fn blank(&self, size: u64) -> PathBuf {
        let p = self.path("card");
        fs::write(&p, vec![0xe5u8; size as usize]).unwrap();
        p
    }
    /// A card in use: v installed, p3 grown to the card's end with user data.
    fn used(&self, version: &str) -> PathBuf {
        let mut data = raw_image(version);
        data.resize(CARD as usize, 0);
        let p3 = Span { start: P3.start, end: CARD };
        data[..512].copy_from_slice(&mbr(card::DISK_ID, P2, p3));
        for (i, b) in data[P3.start as usize..].iter_mut().enumerate() {
            *b = (i / 3) as u8;
        }
        let p = self.path("card");
        fs::write(&p, data).unwrap();
        p
    }
}

fn open(p: &Path) -> Region {
    let f = OpenOptions::new().read(true).write(true).open(p).unwrap();
    let size = f.metadata().unwrap().len();
    Region::whole(Box::new(f), size)
}
fn quiet(_: Stage, _: u64, _: u64) -> bool {
    true
}
fn code<T: std::fmt::Debug>(r: Result<T>) -> Code {
    r.unwrap_err().code
}
fn part(d: &[u8], s: Span) -> &[u8] {
    &d[s.start as usize..s.end as usize]
}
fn update(img: &Path, card_file: &Path) -> Result<()> {
    let checked = image::check(File::open(img).unwrap(), &mut quiet)?;
    let state = card::inspect(&mut open(card_file))?;
    ops::may_update(&checked.layout, img.file_name().unwrap().to_str().unwrap(), &state.layout, state.version.as_deref())?;
    ops::update(File::open(img).unwrap(), open(card_file), &checked.p2_sha256, &mut quiet)
}

#[test]
fn install_default_is_the_image() {
    let b = Bench::new();
    let (raw, img) = b.image("v1.3.3");
    let c = b.blank(CARD);
    let hash = ops::install(File::open(img).unwrap(), &mut open(&c), None, &mut quiet).unwrap();
    let got = fs::read(&c).unwrap();
    assert!(got[..raw.len()] == raw[..]);
    assert!(got[raw.len()..].iter().all(|b| *b == 0xe5));
    assert_eq!(hash, hex(Sha256::digest(&raw)));
    assert_eq!(card::inspect(&mut open(&c)).unwrap().version.as_deref(), Some("v1.3.3"));
}

#[test]
fn install_with_a_clone_model() {
    let b = Bench::new();
    let (raw, img) = b.image("v1.3.3");
    let c = b.blank(CARD);
    ops::install(File::open(&img).unwrap(), &mut open(&c), Some("clone-1"), &mut quiet).unwrap();
    let got = fs::read(&c).unwrap();
    let mut p1 = part(&got, P1).to_vec();
    assert_eq!(model::current(&mut p1).as_deref(), Some("clone-1"));
    let fs_ = fatfs::FileSystem::new(Cursor::new(&mut p1[..]), fatfs::FsOptions::new()).unwrap();
    let mut dtb = Vec::new();
    fs_.root_dir().open_file("rk3326-muos-r35s-panel0-uboot.dtb").unwrap().read_to_end(&mut dtb).unwrap();
    assert!(dtb == vec![0xbb; 70000]);
    assert!(got[..P1.start as usize] == raw[..P1.start as usize] && got[P1.end as usize..raw.len()] == raw[P1.end as usize..]);
    assert_eq!(code(ops::install(File::open(&img).unwrap(), &mut open(&c), Some("nope"), &mut quiet)), Code::UnknownModel);
}

#[test]
fn update_touches_only_p2() {
    let b = Bench::new();
    let (raw, img) = b.image("v1.3.3");
    let c = b.used("v1.3.2.1");
    let before = fs::read(&c).unwrap();
    let key = card::inspect(&mut open(&c)).unwrap().key;
    update(&img, &c).unwrap();
    let after = fs::read(&c).unwrap();
    assert!(part(&after, P2) == part(&raw, P2));
    assert!(after[..P2.start as usize] == before[..P2.start as usize]);
    assert!(after[P2.end as usize..] == before[P2.end as usize..]);
    let state = card::inspect(&mut open(&c)).unwrap();
    assert_eq!((state.version.as_deref(), state.key), (Some("v1.3.3"), key));
}

/// Linux opens p2 alone: positions are still the card's.
#[test]
fn update_through_the_partition_alone() {
    let b = Bench::new();
    let (raw, img) = b.image("v1.3.3");
    let p = b.path("p2");
    fs::write(&p, vec![0u8; P2.len() as usize]).unwrap();
    let want = image::check(File::open(&img).unwrap(), &mut quiet).unwrap().p2_sha256;
    let f = OpenOptions::new().read(true).write(true).open(&p).unwrap();
    ops::update(File::open(&img).unwrap(), Region::partition(Box::new(f), P2), &want, &mut quiet).unwrap();
    assert!(fs::read(&p).unwrap() == part(&raw, P2));
}

#[test]
fn backup_and_the_way_back() {
    let b = Bench::new();
    let (_, img) = b.image("v1.3.3");
    let c = b.used("v1.3.2.1");
    let before = fs::read(&c).unwrap();
    let state = card::inspect(&mut open(&c)).unwrap();
    let dir = b.path("backup");
    backup::save(&mut open(&c), &state, &dir, &mut quiet).unwrap();
    update(&img, &c).unwrap();
    // the console changed p1 (a new kernel) and the user played
    let mut data = fs::read(&c).unwrap();
    data[P1.start as usize + 9000] ^= 0xff;
    data[P3.start as usize + 90000] ^= 0xff;
    fs::write(&c, &data).unwrap();
    let key = card::inspect(&mut open(&c)).unwrap().key;
    assert_eq!(backup::find(&dir, &key).unwrap().version.as_deref(), Some("v1.3.2.1"));
    assert!(backup::find(&dir, "another card").is_none());
    backup::restore(&dir, &key, open(&c), &mut quiet).unwrap();
    let after = fs::read(&c).unwrap();
    assert!(after[..P2.end as usize] == before[..P2.end as usize]);
    assert!(after[P3.start as usize..] == data[P3.start as usize..]);
    // a damaged copy never reaches the card
    let z = dir.join("previous-system.zst");
    let mut copy = fs::read(&z).unwrap();
    let mid = copy.len() / 2;
    copy[mid] ^= 0xff;
    fs::write(&z, copy).unwrap();
    assert_eq!(code(backup::restore(&dir, &key, open(&c), &mut quiet)), Code::NoBackup);
    assert!(fs::read(&c).unwrap() == after);
}

#[test]
fn an_interrupted_update_can_be_repeated() {
    let b = Bench::new();
    let (raw, img) = b.image("v1.3.3");
    let c = b.used("v1.3.2.1");
    let want = image::check(File::open(&img).unwrap(), &mut quiet).unwrap().p2_sha256;
    let mut half = |s: Stage, done: u64, total: u64| !(s == Stage::Write && done >= total / 2);
    assert_eq!(code(ops::update(File::open(&img).unwrap(), open(&c), &want, &mut half)), Code::Cancelled);
    assert!(card::inspect(&mut open(&c)).is_ok(), "still our card");
    update(&img, &c).unwrap();
    assert!(part(&fs::read(&c).unwrap(), P2) == part(&raw, P2));
}

#[test]
fn an_interrupted_install_is_an_empty_card() {
    let b = Bench::new();
    let (_, img) = b.image("v1.3.3");
    let c = b.used("v1.3.2.1");
    let mut half = |s: Stage, done: u64, total: u64| !(s == Stage::Write && done >= total / 2);
    assert_eq!(code(ops::install(File::open(&img).unwrap(), &mut open(&c), None, &mut half)), Code::Cancelled);
    assert_eq!(code(card::inspect(&mut open(&c))), Code::NotOurCard);
}

#[test]
fn refusals_leave_the_card_alone() {
    let b = Bench::new();
    let (_, img) = b.image("v1.3.3");
    let (_, old) = b.image("v1.2.1");
    let c = b.used("v1.3.2.1");
    let before = fs::read(&c).unwrap();
    assert_eq!(code(update(&old, &c)), Code::OlderThanCard);
    let mut broken = fs::read(&img).unwrap();
    let mid = broken.len() / 2;
    broken[mid] ^= 0x55;
    let bad = b.path("MustardOS-R36S-port-v1.3.3-bad.img.xz");
    fs::write(&bad, &broken).unwrap();
    assert_eq!(code(update(&bad, &c)), Code::ImageDamaged);
    fs::write(&bad, &fs::read(&img).unwrap()[..mid]).unwrap();
    assert_eq!(code(update(&bad, &c)), Code::ImageDamaged);
    fs::write(&bad, b"PK\x03\x04 not an image").unwrap();
    assert_eq!(code(update(&bad, &c)), Code::NotOurImage);
    assert!(fs::read(&c).unwrap() == before);
    // too small, another system, another layout
    let small = b.blank(8 * MB);
    assert_eq!(code(ops::install(File::open(&img).unwrap(), &mut open(&small), None, &mut quiet)), Code::CardTooSmall);
    assert!(fs::read(&small).unwrap().iter().all(|b| *b == 0xe5));
    assert_eq!(code(update(&img, &b.blank(CARD))), Code::NotOurCard);
    let mut other = vec![0u8; CARD as usize];
    let p2 = Span { start: P2.start, end: P2.end - MB };
    other[..512].copy_from_slice(&mbr(card::DISK_ID, p2, P3));
    fs::write(b.path("card"), &other).unwrap();
    assert_eq!(code(update(&img, &b.path("card"))), Code::NotOurCard);
    other[..512].copy_from_slice(&mbr(0x1234_5678, P2, P3));
    fs::write(b.path("card"), &other).unwrap();
    assert_eq!(code(update(&img, &b.path("card"))), Code::NotOurCard);
}

#[test]
fn change_model_keeps_everything_else() {
    let b = Bench::new();
    let c = b.used("v1.3.3");
    let before = fs::read(&c).unwrap();
    let ids: Vec<_> = r36s_card::card::models(&mut open(&c)).unwrap().into_iter().map(|m| m.id).collect();
    assert_eq!(ids, ["default", "panel-4", "clone-1"]);
    ops::change_model(open(&c), P1, "clone-1", &mut quiet).unwrap();
    ops::change_model(open(&c), P1, "panel-4", &mut quiet).unwrap();
    let after = fs::read(&c).unwrap();
    assert_eq!(model::current(&mut part(&after, P1).to_vec()).as_deref(), Some("panel-4"));
    assert!(after[..P1.start as usize] == before[..P1.start as usize] && after[P1.end as usize..] == before[P1.end as usize..]);
}

/// A fake-capacity or worn card: writes above `good` are lost.
struct Liar(File, u64);
impl Read for Liar {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        self.0.read(b)
    }
}
impl Seek for Liar {
    fn seek(&mut self, p: SeekFrom) -> io::Result<u64> {
        self.0.seek(p)
    }
}
impl Write for Liar {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        if self.0.stream_position()? >= self.1 {
            self.0.seek(SeekFrom::Current(b.len() as i64))?;
            return Ok(b.len());
        }
        self.0.write(b)
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
impl Disk for Liar {
    fn sync(&mut self) -> io::Result<()> {
        Ok(())
    }
    fn drop_cache(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn a_bad_card_is_noticed() {
    let b = Bench::new();
    let (_, img) = b.image("v1.3.3");
    let c = b.blank(CARD);
    let f = OpenOptions::new().read(true).write(true).open(&c).unwrap();
    let mut card = Region::whole(Box::new(Liar(f, 7 * MB)), CARD);
    assert_eq!(code(ops::install(File::open(&img).unwrap(), &mut card, None, &mut quiet)), Code::VerifyFailed);
}

#[test]
fn nothing_outside_the_span() {
    let b = Bench::new();
    let c = b.blank(CARD);
    let mut r = open(&c).limit(P2).unwrap();
    let s = [0u8; 512];
    for at in [0, P2.start - 512, P2.end, P2.end - 256, u64::MAX - 511] {
        assert_eq!(code(r.write_at(at, &s)), Code::OutOfRange, "{at}");
    }
    assert!(r.write_at(P2.end - 512, &s).is_ok());
    assert_eq!(code(r.limit(P1).map(|_| ())), Code::OutOfRange);
}
