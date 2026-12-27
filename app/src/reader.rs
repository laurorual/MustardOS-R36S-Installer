// SPDX-License-Identifier: GPL-2.0-or-later
//! The Kotlin side of the Android app (ReaderPlugin.kt): USB permission,
//! screen on, "back" off. Nothing to do on a PC.
use tauri::plugin::{Builder, TauriPlugin};
use tauri::{AppHandle, Wry};

#[cfg(target_os = "android")]
mod android {
    use r36s_card::system::{set_host, Host};
    use r36s_card::{Code, Error, Result};
    use serde::Deserialize;
    use serde_json::json;
    use std::os::fd::{FromRawFd, OwnedFd};
    use tauri::plugin::PluginHandle;
    use tauri::{AppHandle, Manager, Wry};

    #[derive(Clone)]
    pub struct Kotlin(PluginHandle<Wry>);

    #[derive(Deserialize)]
    struct Readers {
        ids: Vec<String>,
    }
    #[derive(Deserialize)]
    struct Opened {
        fd: i32,
    }

    impl Host for Kotlin {
        fn readers(&self) -> Result<Vec<String>> {
            let r: Readers = self.0.run_mobile_plugin("readers", ()).map_err(|e| Error::new(Code::CardIo, e))?;
            Ok(r.ids)
        }
        fn open(&self, id: &str) -> Result<OwnedFd> {
            let r: Opened = self.0.run_mobile_plugin("open", json!({ "id": id })).map_err(|e| Error::new(Code::PermissionDenied, e))?;
            // detachFd() in Kotlin gave it away: nobody else closes it
            Ok(unsafe { OwnedFd::from_raw_fd(r.fd) })
        }
    }

    pub fn setup(app: &AppHandle, api: tauri::plugin::PluginApi<Wry, ()>) -> std::result::Result<(), Box<dyn std::error::Error>> {
        let kotlin = Kotlin(api.register_android_plugin("io.github.laurorual.MustardOSR36SInstaller", "ReaderPlugin")?);
        set_host(Box::new(kotlin.clone()));
        app.manage(kotlin);
        Ok(())
    }

    #[derive(Deserialize)]
    struct Report {
        system: String,
        fd: Option<i32>,
        place: Option<String>,
    }

    /// The operations' log, to read and write; its place; the phone and its Android.
    pub fn report(app: &AppHandle, name: &str) -> (Option<std::fs::File>, Option<String>, String) {
        match app.state::<Kotlin>().0.run_mobile_plugin::<Report>("report", json!({ "name": name })) {
            // detachFd() here too
            Ok(r) => (r.fd.map(|fd| unsafe { OwnedFd::from_raw_fd(fd) }.into()), r.place, r.system),
            Err(e) => {
                eprintln!("no log: {e}"); // logcat
                (None, None, "Android".into())
            }
        }
    }

    pub fn install(app: &AppHandle, apk: &std::path::Path) -> Result<()> {
        let r = app.state::<Kotlin>().0.run_mobile_plugin::<serde_json::Value>("install", json!({ "path": apk }));
        r.map(|_| ()).map_err(|e| Error::new(Code::LocalIo, e))
    }

    pub fn busy(app: &AppHandle, on: bool) {
        let _ = app.state::<Kotlin>().0.run_mobile_plugin::<serde_json::Value>("busy", json!({ "on": on }));
    }
}

#[cfg(target_os = "android")]
pub use android::{install, report};

pub fn init() -> TauriPlugin<Wry> {
    let b = Builder::new("reader");
    #[cfg(target_os = "android")]
    let b = b.setup(android::setup);
    b.build()
}

/// A job starts or ends.
pub fn busy(app: &AppHandle, on: bool) {
    #[cfg(target_os = "android")]
    android::busy(app, on);
    #[cfg(not(target_os = "android"))]
    let _ = (app, on);
}
