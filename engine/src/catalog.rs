// SPDX-License-Identifier: GPL-2.0-or-later
//! The console models of a release, with what is known about each, from the
//! port's repository at the release's tag (so before the image is here).
use crate::error::{Code, Error, Result, WithCode};
use crate::model::Model;
use crate::release::fetch_text;
use std::collections::HashMap;

const RAW: &str = "https://raw.githubusercontent.com/laurorual/MustardOS-R36S-port";

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Entry {
    pub id: String,
    pub name: String,
    pub clone: bool,
    /// tested, works, partial or untested (docs/supported-devices.md)
    pub status: String,
    pub note_en: String,
    pub note_pt: String,
}

#[derive(serde::Deserialize, Default)]
struct Known {
    status: String,
    #[serde(default)]
    en: String,
    #[serde(default)]
    pt: String,
}
#[derive(serde::Deserialize)]
struct Supported {
    models: HashMap<String, Known>,
}

pub fn online(version: &str) -> Result<Vec<Entry>> {
    let models = fetch_text(&format!("{RAW}/{version}/port/packaging/models.txt"))?;
    let supported = fetch_text(&format!("{RAW}/{version}/port/packaging/supported-devices.json"))?;
    parse(&models, &supported)
}

/// The models without the default one (it has its own button).
pub fn parse(models: &str, supported: &str) -> Result<Vec<Entry>> {
    let known: Supported = serde_json::from_str(supported).code(Code::Network)?;
    let mut out: Vec<Entry> = Vec::new();
    for line in models.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let mut words = line.splitn(3, ' ');
        let (Some(id), Some(second), Some(rest)) = (words.next(), words.next(), words.next()) else { continue };
        if id.contains('@') {
            continue; // a clone's U-Boot DTB
        }
        let (name, clone) = match second.strip_prefix('+') {
            // ID +BASE DT-CHANGE NAME
            Some(base) => (rest.split_once(' ').map_or("", |r| r.1), out.iter().any(|e| e.id == base && e.clone)),
            // ID SHA256 DIR/NAME/FILE
            None => (rest.rsplit('/').nth(1).unwrap_or(""), rest.starts_with("clone/")),
        };
        out.push(entry(id, name.to_string() + if clone { " (clone)" } else { "" }, known.models.get(id)));
    }
    if out.is_empty() {
        return Err(Error::new(Code::Network, "no models in the release's list"));
    }
    Ok(out)
}

/// The same from an image's or card's own list, without any notes.
pub fn from_card(models: Vec<Model>) -> Vec<Entry> {
    models.into_iter().filter(|m| m.id != crate::model::DEFAULT).map(|m| entry(&m.id, m.name, None)).collect()
}

fn entry(id: &str, name: String, known: Option<&Known>) -> Entry {
    let k = known.map_or(("untested", "", ""), |k| (&k.status, &k.en, &k.pt));
    Entry { id: id.into(), clone: name.ends_with("(clone)"), name, status: k.0.into(), note_en: k.1.into(), note_pt: k.2.into() }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// The names shown before the download are the image's own.
    #[test]
    fn same_as_the_image() {
        let got = parse(include_str!("../tests/fixtures/port-models.txt"), include_str!("../tests/fixtures/supported-devices.json")).unwrap();
        let image = include_str!("../tests/fixtures/image-models.txt").lines().skip(1);
        let want: Vec<_> = image.map(|l| l.split('\t').take(2).collect::<Vec<_>>().join("|")).collect();
        assert_eq!(got.iter().map(|e| format!("{}|{}", e.id, e.name)).collect::<Vec<_>>(), want);
        assert_eq!(got.iter().find(|e| e.id == "r36s-v12-2023-08-18-panel-4").unwrap().status, "works");
    }
}
