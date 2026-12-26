// SPDX-License-Identifier: GPL-2.0-or-later
//! The engine from a terminal, for tests. CARD is a file or a device this
//! user may open.
use r36s_card::disk::{Region, Span};
use r36s_card::image::{self, Stage};
use r36s_card::{backup, card, ops, release, system, Code, Error, Result};
use std::fs::{File, OpenOptions};
use std::io::{Seek, SeekFrom, Write};
use std::path::Path;

const USAGE: &str = "r36s-card list | latest | download DIR | check IMG | info CARD | install IMG CARD [MODEL] |
          update IMG CARD BACKUP_DIR | restore CARD BACKUP_DIR | model CARD ID | finish CARD";

/// A listed card (through the system) or a plain file.
fn seen(path: &str) -> Option<system::CardInfo> {
    system::list().ok()?.into_iter().find(|c| c.id == path)
}
fn part(path: &str, span: Span) -> Result<Region> {
    seen(path).map_or_else(|| open(path), |c| system::open_part(&c, span))
}
fn all(path: &str) -> Result<Region> {
    seen(path).map_or_else(|| open(path), |c| system::open_all(&c))
}
/// After a write: the system may let the card go.
fn finish(path: &str) -> Result<()> {
    seen(path).map_or(Ok(()), |c| system::finish(&c))
}
fn open(path: &str) -> Result<Region> {
    if let Some(c) = seen(path) {
        return system::open_read(&c);
    }
    let err = |e| Error::new(Code::CardIo, format!("{path}: {e}"));
    let mut f = OpenOptions::new().read(true).write(true).open(path).map_err(err)?;
    let size = f.seek(SeekFrom::End(0)).map_err(err)?;
    Ok(Region::whole(Box::new(f), size))
}
fn image(path: &str) -> Result<File> {
    File::open(path).map_err(|e| Error::new(Code::LocalIo, format!("{path}: {e}")))
}

fn run(args: &[&str]) -> Result<()> {
    let mut last = (Stage::Check, 101);
    let mut on = move |s: Stage, done: u64, total: u64| {
        let now = (s, done * 100 / total.max(1));
        if now != last {
            last = now;
            eprint!("\r{s:?} {}%   ", now.1);
            let _ = std::io::stderr().flush();
        }
        true
    };
    match args {
        ["list"] => println!("{:#?}", system::list()?),
        ["latest"] => println!("{:#?}", release::latest(release::LATEST)?),
        ["download", dir] => println!("\n{}", release::download(&release::latest(release::LATEST)?, Path::new(dir), &mut on)?.display()),
        ["check", img] => {
            let c = image::check(image(img)?, &mut on)?;
            println!("\np2 {} models {} {:?}", c.p2_sha256, c.models.len(), c.layout);
        }
        ["info", c] => println!("{:#?}", card::inspect(&mut open(c)?)?),
        ["install", img, c, model @ ..] => println!("\ncard {}", ops::install(image(img)?, &mut all(c)?, model.first().copied(), &mut on)?),
        ["finish", c] => finish(c)?,
        ["update", img, c, dir] => {
            let checked = image::check(image(img)?, &mut on)?;
            let state = card::inspect(&mut open(c)?)?;
            ops::may_update(&checked.layout, &Path::new(img).file_name().unwrap_or_default().to_string_lossy(), &state.layout, state.version.as_deref())?;
            backup::save(&mut open(c)?, &state, Path::new(dir), &mut on)?;
            ops::update(image(img)?, part(c, checked.layout.p2)?, &checked.p2_sha256, &mut on)?;
            println!("\np2 {}", checked.p2_sha256);
        }
        ["restore", c, dir] => {
            let key = card::inspect(&mut open(c)?)?.key;
            println!("\n{:?}", backup::restore(Path::new(dir), &key, all(c)?, &mut on)?);
        }
        ["model", c, id] => {
            let span = card::inspect(&mut open(c)?)?.layout.p1;
            ops::change_model(part(c, span)?, span, id, &mut on)?;
        }
        _ => {
            eprintln!("{USAGE}");
            std::process::exit(2);
        }
    }
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Err(e) = run(&args.iter().map(String::as_str).collect::<Vec<_>>()) {
        eprintln!("\n{e}");
        std::process::exit(1);
    }
}
