// SPDX-License-Identifier: GPL-2.0-or-later
//! The newest release on GitHub, and its download.
use crate::error::{local, Code, Error, Result, WithCode};
use crate::image::{hex, step, OnProgress, Stage};
use crate::version;
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

pub const LATEST: &str = "https://api.github.com/repos/laurorual/MustardOS-R36S-port/releases/latest";

#[derive(Debug, Clone, serde::Serialize)]
pub struct Release {
    /// "v1.3.3"
    pub version: String,
    pub image: String,
    pub url: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(serde::Deserialize)]
struct ApiRelease {
    assets: Vec<ApiAsset>,
}
#[derive(serde::Deserialize)]
struct ApiAsset {
    name: String,
    size: u64,
    digest: Option<String>,
    browser_download_url: String,
}

fn get(url: &str, from: u64) -> Result<ureq::http::Response<ureq::Body>> {
    let mut r = ureq::get(url).header("User-Agent", "r36s-installer").header("Accept", "application/vnd.github+json, */*");
    if from > 0 {
        r = r.header("Range", format!("bytes={from}-"));
    }
    r.call().code(Code::Network)
}

pub fn fetch_text(url: &str) -> Result<String> {
    get(url, 0)?.body_mut().read_to_string().code(Code::Network)
}

pub fn latest(api: &str) -> Result<Release> {
    parse(&fetch_text(api)?)
}

pub fn parse(json: &str) -> Result<Release> {
    let r: ApiRelease = serde_json::from_str(json).code(Code::Network)?;
    let a = r.assets.into_iter().find(|a| a.name.ends_with(".img.xz")).ok_or_else(|| Error::new(Code::Network, "no .img.xz in the release"))?;
    let sha256 = a.digest.as_deref().and_then(|d| d.strip_prefix("sha256:")).filter(|d| d.len() == 64);
    let sha256 = sha256.ok_or_else(|| Error::new(Code::Network, "the release has no checksum"))?.to_string();
    let version = version::label(&a.name).ok_or_else(|| Error::new(Code::Network, "the release has no version"))?;
    Ok(Release { version, image: a.name, url: a.browser_download_url, size: a.size, sha256 })
}

fn hash_file(path: &Path, on: &mut OnProgress) -> Result<String> {
    let mut f = File::open(path).map_err(local)?;
    let total = f.metadata().map_err(local)?.len();
    let (mut hash, mut buf, mut done) = (Sha256::new(), vec![0u8; 1 << 20], 0);
    loop {
        let n = f.read(&mut buf).map_err(local)?;
        if n == 0 {
            return Ok(hex(hash.finalize()));
        }
        hash.update(&buf[..n]);
        done += n as u64;
        step(on, Stage::Check, done, total)?;
    }
}

/// Downloads into `dir`, going on from an interrupted try, and returns the
/// file only when its checksum is right.
pub fn download(r: &Release, dir: &Path, on: &mut OnProgress) -> Result<PathBuf> {
    fs::create_dir_all(dir).map_err(local)?;
    let (file, part) = (dir.join(&r.image), dir.join(format!("{}.part", r.image)));
    if file.is_file() {
        if hash_file(&file, on)? == r.sha256 {
            return Ok(file);
        }
        fs::remove_file(&file).map_err(local)?;
    }
    let mut have = fs::metadata(&part).map_or(0, |m| m.len());
    if have > r.size {
        fs::remove_file(&part).map_err(local)?;
        have = 0;
    }
    if have < r.size {
        let mut resp = get(&r.url, have)?;
        if have > 0 && resp.status().as_u16() != 206 {
            have = 0; // the server starts over
        }
        let mut out = OpenOptions::new().create(true).write(true).append(have > 0).truncate(have == 0).open(&part).map_err(local)?;
        let mut body = resp.body_mut().with_config().limit(u64::MAX).reader();
        let mut buf = vec![0u8; 256 << 10];
        loop {
            let n = body.read(&mut buf).code(Code::Network)?;
            if n == 0 {
                break;
            }
            out.write_all(&buf[..n]).map_err(local)?;
            have += n as u64;
            step(on, Stage::Download, have, r.size)?;
        }
        if have != r.size {
            return Err(Error::new(Code::Network, format!("{have} of {} bytes", r.size)));
        }
    }
    if hash_file(&part, on)? != r.sha256 {
        fs::remove_file(&part).map_err(local)?;
        return Err(Error::new(Code::ImageDamaged, "the download's checksum is wrong"));
    }
    fs::rename(&part, &file).map_err(local)?;
    Ok(file)
}
