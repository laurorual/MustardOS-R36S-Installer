// SPDX-License-Identifier: GPL-2.0-or-later
fn main() {
    // Windows asks for the administrator when the app opens: nobody else may
    // write a whole card. The rest is Tauri's own manifest.
    let windows = tauri_build::WindowsAttributes::new().app_manifest(include_str!("windows.manifest"));
    tauri_build::try_build(tauri_build::Attributes::new().windows_attributes(windows)).expect("tauri-build")
}
