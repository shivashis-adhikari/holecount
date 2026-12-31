#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")] // no console behind the window

#[cfg(target_os = "macos")]
mod menu;

use std::path::PathBuf;
use std::sync::Arc;

use holecount_engine::Problem;
use holecount_engine::app::{App as Engine, Keys};
use serde_json::Value;
use tauri::async_runtime::spawn_blocking;
use tauri::path::BaseDirectory;
use tauri::{App, AppHandle, Emitter, Manager, State, WebviewWindow, WebviewWindowBuilder};
use tauri_plugin_dialog::{DialogExt, MessageDialogKind};
use tauri_plugin_window_state::StateFlags;

/// One entry in the system keychain for each model service.
struct Keychain;
impl Keychain {
    fn entry(service: &str) -> Option<keyring::Entry> { keyring::Entry::new("app.holecount.desktop", service).ok() }
}
impl Keys for Keychain {
    fn get(&self, service: &str) -> Option<String> { Self::entry(service)?.get_password().ok() }
    fn set(&self, service: &str, key: Option<&str>) -> Result<(), Problem> {
        let entry = Self::entry(service).ok_or(Problem("keychain"))?;
        match key.map_or_else(|| entry.delete_credential(), |k| entry.set_password(k)) {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => { eprintln!("keychain: {e}"); Err(Problem("keychain")) }
        }
    }
}

#[tauri::command]
async fn engine(state: State<'_, Arc<Engine>>, method: String, args: Value) -> Result<Value, &'static str> {
    let engine = state.inner().clone();
    spawn_blocking(move || engine.call(&method, args)).await.map_err(|_| "other")?.map_err(|p| p.0)
}

#[tauri::command]
async fn pick_files(window: WebviewWindow, kinds: Vec<String>) -> Vec<PathBuf> {
    spawn_blocking(move || {
        let kinds: Vec<&str> = kinds.iter().map(String::as_str).collect();
        let picked = window.dialog().file().set_parent(&window).add_filter("Recordings, transcripts, survey data", &kinds).blocking_pick_files().unwrap_or_default();
        picked.into_iter().filter_map(|f| f.into_path().ok()).collect()
    }).await.unwrap_or_default()
}

#[tauri::command]
async fn save_as(window: WebviewWindow, name: String) -> Option<PathBuf> {
    spawn_blocking(move || {
        let name = name.replace(['\\', '/', ':', '*', '?', '"', '<', '>', '|'], " ");
        let (stem, kind) = name.rsplit_once('.')?;
        let stem: String = stem.trim().chars().take(80).collect();
        let stem = if stem.is_empty() { "Holecount" } else { stem.as_str() };
        let mut ask = window.dialog().file().set_parent(&window).add_filter(kind.to_uppercase(), &[kind]).set_file_name(format!("{stem}.{kind}"));
        if let Ok(documents) = window.path().document_dir() { ask = ask.set_directory(documents); }
        ask.blocking_save_file()?.into_path().ok()
    }).await.ok().flatten()
}

/// The files of the example project that ships with the app.
#[tauri::command]
fn example(app: AppHandle) -> Vec<PathBuf> {
    let folder = if cfg!(debug_assertions) {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("example")
    } else {
        let Ok(f) = app.path().resolve("example", BaseDirectory::Resource) else { return vec![] };
        f
    };
    let mut files: Vec<PathBuf> = std::fs::read_dir(folder).into_iter().flatten().flatten().map(|f| f.path()).filter(|p| p.extension().is_some_and(|e| e == "csv" || e == "txt")).collect();
    files.sort();
    files
}

#[tauri::command]
fn reveal(path: PathBuf) { let _ = tauri_plugin_opener::reveal_item_in_dir(path); }

#[tauri::command]
fn ready(window: WebviewWindow) {
    if window.is_visible().unwrap_or(false) { return; }
    let _ = window.show();
    let _ = window.set_focus();
}

fn start(app: &mut App) -> Result<(), Box<dyn std::error::Error>> {
    let folder = std::env::var_os("HOLECOUNT_DATA").map_or_else(|| app.path().app_data_dir(), |f| Ok(f.into()))?;
    let Ok(engine) = Engine::new(&folder, Box::new(Keychain)) else {
        app.dialog().message(format!("Holecount can't write to {}.", folder.display())).kind(MessageDialogKind::Error).blocking_show();
        std::process::exit(1);
    };
    app.manage(engine);
    let config = &app.config().app.windows[0];
    let window = WebviewWindowBuilder::from_config(app.handle(), config)?.on_navigation(|url| {
        matches!(url.scheme(), "tauri") || matches!(url.host_str(), Some("tauri.localhost")) || cfg!(debug_assertions) && matches!(url.host_str(), Some("localhost"))
    }).build()?;
    #[cfg(target_os = "macos")]
    {
        menu::set(app.handle())?;
        app.on_menu_event(|app, item| { let _ = app.emit("go", &item.id().0); });
        // closing the window leaves the app in the Dock, as Mac apps do, and a run goes on
        window.clone().on_window_event(move |event| if let tauri::WindowEvent::CloseRequested { api, .. } = event {
            api.prevent_close();
            let _ = window.hide();
        });
    }
    #[cfg(not(target_os = "macos"))]
    let _ = window;
    Ok(())
}

fn show(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| show(app)))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_window_state::Builder::new().with_state_flags(StateFlags::all() - StateFlags::VISIBLE - StateFlags::DECORATIONS).build())
        .setup(start)
        .invoke_handler(tauri::generate_handler![engine, pick_files, save_as, example, reveal, ready])
        .build(tauri::generate_context!())
        .expect("couldn't start")
        .run(|_app, _event| {
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { .. } = _event { show(_app); }
        });
}
