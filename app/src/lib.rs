// SPDX-License-Identifier: GPL-2.0-or-later
//! The window: it shows what the engine finds and starts one job at a time.
use r36s_card::catalog::{self, Entry};
use r36s_card::image::{self, Stage};
use r36s_card::release::{self, Release};
use r36s_card::system::{self, CardInfo};
use r36s_card::{backup, card, model, ops, tidy, version, Code, Error, Result};
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, State};

mod reader;
mod selfupdate;

#[derive(Default)]
struct Job {
    running: AtomicBool,
    stop: AtomicBool,
}

/// An image the user already has.
#[derive(serde::Serialize)]
struct Local {
    path: PathBuf,
    version: String,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "kebab-case", tag = "kind")]
enum Task {
    Install { card: CardInfo, file: Option<PathBuf>, model: String },
    Update { card: CardInfo, file: Option<PathBuf> },
    Model { card: CardInfo, model: String },
    Restore { card: CardInfo },
    App,
}

#[derive(Clone, serde::Serialize)]
struct Progress {
    stage: Stage,
    done: u64,
    total: u64,
}

fn downloads(app: &AppHandle) -> Result<PathBuf> {
    app.path().app_cache_dir().map_err(|e| Error::new(Code::LocalIo, e))
}
fn saved(app: &AppHandle) -> Result<PathBuf> {
    app.path().app_local_data_dir().map_err(|e| Error::new(Code::LocalIo, e))
}
/// A file of ours, or the one the user chose: on Android that one is a
/// "content://" address.
fn open(app: &AppHandle, path: &Path) -> Result<File> {
    #[cfg(target_os = "android")]
    let file = {
        use tauri_plugin_fs::{FilePath, FsExt, OpenOptions};
        let path = path.to_string_lossy().parse::<FilePath>().expect("never fails");
        app.fs().open(path, OpenOptions::new().read(true).clone())
    };
    #[cfg(not(target_os = "android"))]
    let file = {
        let _ = app;
        File::open(path)
    };
    file.map_err(|e| Error::new(Code::LocalIo, format!("{}: {e}", path.display())))
}
fn name(app: &AppHandle, path: &Path) -> String {
    app.path().file_name(&path.to_string_lossy()).unwrap_or_default()
}

#[tauri::command(async)]
fn cards() -> Result<Vec<CardInfo>> {
    system::list()
}

#[tauri::command(async)]
fn latest(app: AppHandle) -> Result<Release> {
    let newest = release::latest(release::LATEST)?;
    tidy::old_images(&downloads(&app)?, &newest.image);
    Ok(newest)
}

/// A newer version of this app, if there is one.
#[tauri::command(async)]
fn app_update(app: AppHandle) -> Result<Option<String>> {
    Ok(selfupdate::find(&app)?.map(|r| r.version))
}
#[tauri::command]
fn app_version(app: AppHandle) -> String {
    format!("v{}", app.package_info().version)
}

/// The version of the system saved from a card like this one.
#[tauri::command(async)]
fn previous(app: AppHandle, card: CardInfo) -> Option<String> {
    let s = backup::maybe(&saved(&app).ok()?, &card.shape).filter(|_| card.ours)?;
    Some(s.version.unwrap_or_default())
}

/// The version on the card, where looking needs no password (not on Linux).
#[tauri::command(async)]
fn installed(card: CardInfo) -> Option<String> {
    if cfg!(target_os = "linux") || !card.ours {
        return None;
    }
    card::inspect(&mut system::open_read(&card).ok()?).ok()?.version
}

#[tauri::command(async)]
fn local(app: AppHandle, path: PathBuf) -> Result<Local> {
    image::Image::open(open(&app, &path)?)?;
    let name = name(&app, &path);
    let version = version::label(&name).ok_or_else(|| Error::new(Code::UnknownVersion, name))?;
    Ok(Local { path, version })
}

/// The models of the file, of the card, or of a release.
#[tauri::command(async)]
fn models(app: AppHandle, file: Option<PathBuf>, card: Option<CardInfo>, version: Option<String>) -> Result<Vec<Entry>> {
    if let Some(f) = file {
        return Ok(catalog::from_card(image::models(open(&app, &f)?)?));
    }
    let Some(c) = card else { return catalog::online(&version.unwrap_or_default()) };
    let own = catalog::from_card(card::models(&mut system::open_read(&c)?)?);
    // the card says which models it has; the release adds what is known
    let known = version.and_then(|v| catalog::online(&v).ok()).unwrap_or_default();
    Ok(own.into_iter().map(|m| known.iter().find(|k| k.id == m.id).cloned().unwrap_or(m)).collect())
}

#[tauri::command]
fn stop(job: State<Job>) {
    job.stop.store(true, SeqCst);
}

#[tauri::command]
fn start(app: AppHandle, job: State<Job>, task: Task) -> bool {
    if job.running.swap(true, SeqCst) {
        return false;
    }
    job.stop.store(false, SeqCst);
    std::thread::spawn(move || {
        reader::busy(&app, true);
        let r = run_task(&app, task);
        reader::busy(&app, false);
        app.state::<Job>().running.store(false, SeqCst);
        let _ = match r {
            Ok(()) => app.emit("done", ()),
            Err(e) => app.emit("failed", e),
        };
    });
    true
}

fn run_task(app: &AppHandle, task: Task) -> Result<()> {
    let mut last: Option<(Stage, Instant)> = None;
    let mut on = |stage: Stage, done: u64, total: u64| {
        if done >= total || last.is_none_or(|(s, t)| s != stage || t.elapsed() > Duration::from_millis(100)) {
            last = Some((stage, Instant::now()));
            let _ = app.emit("progress", Progress { stage, done, total });
        }
        !app.state::<Job>().stop.load(SeqCst)
    };
    match task {
        Task::Install { card, file, model } => {
            let img = fetch(app, &file, &mut on)?;
            if file.is_some() {
                image::check(open(app, &img)?, &mut on)?;
            }
            ops::install(open(app, &img)?, &mut system::open_all(&card)?, Some(model.as_str()).filter(|m| *m != model::DEFAULT), &mut on)?;
            let _ = system::finish(&card);
            forget(&file, &img);
        }
        Task::Update { card, file } => {
            let img = fetch(app, &file, &mut on)?;
            let checked = image::check(open(app, &img)?, &mut on)?;
            {
                let mut whole = system::open_read(&card)?;
                let state = card::inspect(&mut whole)?;
                let name = name(app, &img);
                ops::may_update(&checked.layout, &name, &state.layout, state.version.as_deref())?;
                let dir = saved(app)?;
                // the copy kept is of another version: not replaced by this
                // same one, nor by the rest of an interrupted update
                let new = state.version.is_some() && state.version != version::label(&name);
                if new || backup::find(&dir, &state.key).is_none() {
                    backup::save(&mut whole, &state, &dir, &mut on)?;
                }
            }
            ops::update(open(app, &img)?, system::open_part(&card, checked.layout.p2)?, &checked.p2_sha256, &mut on)?;
            let _ = system::finish(&card);
            forget(&file, &img);
        }
        Task::Model { card, model } => {
            let span = card::inspect(&mut system::open_read(&card)?)?.layout.p1;
            ops::change_model(system::open_part(&card, span)?, span, &model, &mut on)?;
            let _ = system::finish(&card);
        }
        Task::App => selfupdate::run(app, &downloads(app)?, &mut on)?,
        Task::Restore { card } => {
            let key = card::inspect(&mut system::open_read(&card)?)?.key;
            backup::restore(&saved(app)?, &key, system::open_all(&card)?, &mut on)?;
            let _ = system::finish(&card);
        }
    }
    Ok(())
}

/// The image to use: the user's file, or the newest release downloaded.
fn fetch(app: &AppHandle, file: &Option<PathBuf>, on: &mut image::OnProgress) -> Result<PathBuf> {
    match file {
        Some(f) => Ok(f.clone()),
        None => release::download(&release::latest(release::LATEST)?, &downloads(app)?, on),
    }
}

/// A download that did its job frees its space; the user's file stays.
fn forget(file: &Option<PathBuf>, img: &Path) {
    if file.is_none() {
        let _ = fs::remove_file(img);
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app = tauri::Builder::default().plugin(tauri_plugin_dialog::init()).plugin(tauri_plugin_fs::init()).plugin(reader::init());
    #[cfg(desktop)]
    let app = app.on_window_event(|w, e| {
        // closing the window in the middle of a write would ruin the card
        if let tauri::WindowEvent::CloseRequested { api, .. } = e {
            if w.state::<Job>().running.load(SeqCst) {
                api.prevent_close();
                let _ = w.emit("busy", ());
            }
        }
    });
    app.manage(Job::default())
        .setup(|app| {
            let app = app.handle();
            tidy::old_apps(&downloads(app)?, &app.package_info().version.to_string());
            backup::tidy(&saved(app)?);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![cards, latest, app_update, app_version, previous, installed, local, models, start, stop])
        .run(tauri::generate_context!())
        .expect("the window can't be opened");
}
