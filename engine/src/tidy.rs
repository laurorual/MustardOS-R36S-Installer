// SPDX-License-Identifier: GPL-2.0-or-later
//! What the app may leave behind when it is closed in the middle of
//! something: only the last copy of a card (backup.rs) is there to stay.
use crate::version;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Files being written right now, by this or another window, are younger.
const IDLE: Duration = Duration::from_secs(60);

fn idle(path: &Path) -> bool {
    fs::metadata(path).and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|e| e > IDLE))
}

fn entries(dir: &Path) -> impl Iterator<Item = (PathBuf, String)> {
    fs::read_dir(dir).into_iter().flatten().flatten().map(|e| (e.path(), e.file_name().to_string_lossy().into_owned()))
}

/// Downloads of another system version than `image`, the newest: nothing
/// goes on from them any more.
pub fn old_images(dir: &Path, image: &str) {
    for (path, name) in entries(dir) {
        let file = name.strip_suffix(".part").unwrap_or(&name);
        if file.ends_with(".img.xz") && file != image && idle(&path) {
            let _ = fs::remove_file(path);
        }
    }
}

/// Downloads of this app (`app-v0.2.0/`), once it is that version or newer.
pub fn old_apps(dir: &Path, current: &str) {
    let current = version::parse(&format!("v{current}"));
    for (path, name) in entries(dir) {
        if name.strip_prefix("app-").and_then(version::parse).is_some_and(|v| Some(v) <= current) {
            let _ = fs::remove_dir_all(path);
        }
    }
}

/// A copy of a card that was cut short: `part`, or `data` without its `info`.
pub(crate) fn unfinished(part: &Path, data: &Path, info: &Path) {
    let orphan = (!info.is_file()).then_some(data);
    for f in std::iter::once(part).chain(orphan).filter(|f| idle(f)) {
        let _ = fs::remove_file(f);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::SystemTime;

    fn file(dir: &Path, name: &str, age: u64) {
        let p = dir.join(name);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, "x").unwrap();
        let f = fs::File::options().write(true).open(&p).unwrap();
        f.set_modified(SystemTime::now() - Duration::from_secs(age)).unwrap();
    }
    fn names(dir: &Path) -> Vec<String> {
        let mut v: Vec<_> = entries(dir).map(|(_, n)| n).collect();
        v.sort();
        v
    }

    #[test]
    fn only_leftovers_go() {
        let dir = std::env::temp_dir().join(format!("r36s-tidy-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        for n in ["a-v1.3.3.img.xz", "a-v1.3.3.img.xz.part", "a-v1.3.4.img.xz.part", "other.txt", "app-v0.1.0/x", "app-v0.2.0/x", "app-v0.3.0/x", "app-data/x"] {
            file(&dir, n, 3600);
        }
        file(&dir, "a-v1.3.2.img.xz.part", 0);
        old_images(&dir, "a-v1.3.4.img.xz");
        old_apps(&dir, "0.2.0");
        assert_eq!(names(&dir), ["a-v1.3.2.img.xz.part", "a-v1.3.4.img.xz.part", "app-data", "app-v0.3.0", "other.txt"]);

        let copies = dir.join("copies");
        let tidy = || unfinished(&copies.join("part"), &copies.join("data"), &copies.join("info"));
        for n in ["part", "data", "info"] {
            file(&copies, n, 3600);
        }
        tidy();
        assert_eq!(names(&copies), ["data", "info"]);
        fs::remove_file(copies.join("info")).unwrap();
        file(&copies, "part", 0);
        tidy();
        assert_eq!(names(&copies), ["part"]);
        fs::remove_dir_all(&dir).unwrap();
    }
}
