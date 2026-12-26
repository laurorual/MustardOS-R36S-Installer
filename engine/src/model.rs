// SPDX-License-Identifier: GPL-2.0-or-later
//! The console model, chosen on the boot partition (p1) the way the card's
//! own select-model.sh does: the model's U-Boot DTB copied over the one
//! U-Boot loads, then model.txt; the console applies it at its next start.
use crate::error::{Code, Error, Result, WithCode};
use std::io::{Cursor, Read, Seek, SeekFrom, Write};

const ACTIVE_DTB: &str = "rk3326-muos-r35s-panel0-uboot.dtb";
pub const DEFAULT: &str = "default";

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Model {
    pub id: String,
    pub name: String,
    #[serde(skip)]
    pub uboot: String,
}

type Fat<'a> = fatfs::FileSystem<Cursor<&'a mut [u8]>>;

fn mount(p1: &mut [u8]) -> Result<Fat<'_>> {
    fatfs::FileSystem::new(Cursor::new(p1), fatfs::FsOptions::new()).code(Code::NotOurCard)
}

fn read(fs: &Fat, name: &str) -> Option<Vec<u8>> {
    let mut v = Vec::new();
    fs.root_dir().open_file(name).ok()?.read_to_end(&mut v).ok()?;
    Some(v)
}

fn write(fs: &Fat, name: &str, data: &[u8]) -> std::io::Result<()> {
    let mut f = fs.root_dir().create_file(name)?;
    f.seek(SeekFrom::Start(0))?;
    f.truncate()?;
    f.write_all(data)?;
    f.flush()
}

fn parse(text: &[u8]) -> Vec<Model> {
    String::from_utf8_lossy(text)
        .lines()
        .filter_map(|l| {
            let mut c = l.trim_end_matches('\r').split('\t');
            Some(Model { id: c.next()?.to_string(), name: c.next()?.to_string(), uboot: c.next().unwrap_or("").to_string() })
        })
        .collect()
}

/// The models a boot partition offers (its models.txt).
pub fn list(p1: &mut [u8]) -> Result<Vec<Model>> {
    let fs = mount(p1)?;
    let models = parse(&read(&fs, "models.txt").unwrap_or_default());
    if models.is_empty() {
        return Err(Error::new(Code::NotOurCard, "no models.txt on the boot partition"));
    }
    Ok(models)
}

pub fn current(p1: &mut [u8]) -> Option<String> {
    let text = read(&mount(p1).ok()?, "model.txt")?;
    let id = String::from_utf8_lossy(&text).lines().next()?.trim_start_matches('\u{feff}').trim().to_lowercase();
    (!id.is_empty()).then_some(id)
}

/// Chooses a model on the boot partition held in memory.
pub fn choose(p1: &mut [u8], id: &str) -> Result<()> {
    let model = list(p1)?.into_iter().find(|m| m.id == id).ok_or_else(|| Error::new(Code::UnknownModel, id))?;
    let fs = mount(p1)?;
    if !model.uboot.is_empty() {
        let dtb = read(&fs, &model.uboot).filter(|d| !d.is_empty());
        let dtb = dtb.ok_or_else(|| Error::new(Code::NotOurImage, format!("{} is missing", model.uboot)))?;
        if read(&fs, ACTIVE_DTB).as_deref() != Some(&dtb[..]) {
            write(&fs, ACTIVE_DTB, &dtb).code(Code::NotOurImage)?;
        }
    }
    write(&fs, "model.txt", format!("{id}\n").as_bytes()).code(Code::NotOurImage)?;
    for old in ["model.txt.failed", "model.txt.unknown"] {
        if read(&fs, old).is_some() {
            fs.root_dir().remove(old).code(Code::NotOurImage)?;
        }
    }
    fs.unmount().code(Code::NotOurImage)
}
