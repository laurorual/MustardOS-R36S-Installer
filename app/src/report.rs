// SPDX-License-Identifier: GPL-2.0-or-later
//! Where the operations' log goes: the Downloads folder on every system, or
//! the app's own folder when that one can't be written.
use r36s_card::report::{personal, Log, NAME, START};
use std::fs::File;
use tauri::{AppHandle, Manager};

/// The log, ready for a new operation, and its place as the user knows it.
pub fn start(app: &AppHandle, zone: i32) -> (Log, Option<String>) {
    let (file, place, system) = open(app);
    let home = app.path().home_dir().map(|h| h.to_string_lossy().into_owned()).unwrap_or_default();
    let mut log = Log::new(file, zone, personal(&home));
    log.line(&format!("{START}{}, {system}, {}", app.package_info().version, std::env::consts::ARCH));
    log.line(&format!("Clock: UTC{}{:02}:{:02}", if zone < 0 { '-' } else { '+' }, zone.abs() / 60, zone.abs() % 60));
    (log, place)
}

#[cfg(target_os = "android")]
fn open(app: &AppHandle) -> (Option<File>, Option<String>, String) {
    crate::reader::report(app, NAME)
}

#[cfg(not(target_os = "android"))]
fn open(app: &AppHandle) -> (Option<File>, Option<String>, String) {
    // the operations before this one stay in it
    let file = |p: &std::path::Path| File::options().read(true).write(true).create(true).truncate(false).open(p).ok();
    let downloads = app.path().download_dir().ok().and_then(|d| {
        let folder = d.file_name()?.to_string_lossy().into_owned();
        Some((file(&d.join(NAME))?, format!("{folder}{}{NAME}", std::path::MAIN_SEPARATOR)))
    });
    let own = || {
        let d = app.path().app_local_data_dir().ok()?;
        std::fs::create_dir_all(&d).ok()?;
        let path = d.join(NAME);
        Some((file(&path)?, path.display().to_string()))
    };
    let (file, place) = downloads.or_else(own).unzip();
    (file, place, system())
}

#[cfg(target_os = "linux")]
fn system() -> String {
    let read = |p| std::fs::read_to_string(p).unwrap_or_default();
    let release = read("/etc/os-release");
    let name = release.lines().find_map(|l| l.strip_prefix("PRETTY_NAME=")).unwrap_or("Linux").trim_matches('"').to_string();
    format!("{name}, kernel {}", read("/proc/sys/kernel/osrelease").trim())
}

#[cfg(windows)]
fn system() -> String {
    use windows_sys::Wdk::System::SystemServices::RtlGetVersion;
    use windows_sys::Win32::System::SystemInformation::OSVERSIONINFOW;
    // Windows 11 calls itself 10.0 too, from build 22000 on
    let mut v = OSVERSIONINFOW { dwOSVersionInfoSize: std::mem::size_of::<OSVERSIONINFOW>() as u32, ..Default::default() };
    unsafe { RtlGetVersion(&mut v) };
    format!("Windows {}.{}.{}", v.dwMajorVersion, v.dwMinorVersion, v.dwBuildNumber)
}
