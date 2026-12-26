// SPDX-License-Identifier: GPL-2.0-or-later
//! The app's own update: the newest release's file for this platform takes
//! the place of the running one.
use r36s_card::image::OnProgress;
use r36s_card::release::{self, Release};
use r36s_card::{Code, Error, Result};
use std::path::Path;
use tauri::AppHandle;

#[cfg(target_os = "linux")]
const FILE: &str = "-x86_64.AppImage";
#[cfg(windows)]
const FILE: &str = "-windows-setup.exe";
#[cfg(target_os = "android")]
const FILE: &str = "-android.apk";

pub fn find(app: &AppHandle) -> Result<Option<Release>> {
    // built from source, not the AppImage: there is no file to replace
    if cfg!(target_os = "linux") && std::env::var_os("APPIMAGE").is_none() {
        return Ok(None);
    }
    release::app_update(release::APP, FILE, &app.package_info().version.to_string())
}

/// On a PC this ends the program and starts the new one.
pub fn run(app: &AppHandle, downloads: &Path, on: &mut OnProgress) -> Result<()> {
    let new = find(app)?.ok_or_else(|| Error::new(Code::Network, "no newer version"))?;
    // a folder for each version: an old, unfinished download is another file
    let file = release::download(&new, &downloads.join(format!("app-{}", new.version)), on)?;
    install(app, &file)
}

#[cfg(target_os = "linux")]
fn install(app: &AppHandle, file: &Path) -> Result<()> {
    use r36s_card::error::local;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    let own = std::env::var_os("APPIMAGE").map(std::path::PathBuf::from).ok_or_else(|| Error::new(Code::LocalIo, "not an AppImage"))?;
    // beside the old one first, so that the change itself is all or nothing
    let next = own.with_extension("new");
    let put = fs::copy(file, &next).and_then(|_| fs::set_permissions(&next, fs::Permissions::from_mode(0o755))).and_then(|_| fs::rename(&next, &own));
    if let Err(e) = put {
        let _ = fs::remove_file(&next);
        return Err(local(e));
    }
    let _ = file.parent().map(fs::remove_dir_all);
    app.request_restart();
    Ok(())
}

#[cfg(windows)]
fn install(app: &AppHandle, file: &Path) -> Result<()> {
    // the installer shows its progress, asks nothing and opens the app again
    std::process::Command::new(file).args(["/P", "/R", "/UPDATE"]).spawn().map_err(r36s_card::error::local)?;
    app.exit(0);
    Ok(())
}

/// Android asks the user, and closes the app when it installs.
#[cfg(target_os = "android")]
fn install(app: &AppHandle, file: &Path) -> Result<()> {
    crate::reader::install(app, file)
}
