//! The desktop app: a window over the interface in `ui/`, and the few commands it needs.

// No console next to the window on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod library;

use anyhow::{Context, Result, ensure};
use library::Library;
use serde_json::Value;
use tauri::{AppHandle, Manager, State, WebviewWindowBuilder};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;
use vaultbook_core::api::Request;

type Answer<T> = Result<T, String>;

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            // The book first: the page asks for it as soon as the window exists.
            app.manage(Library::open(app.path().app_data_dir()?)?);
            WebviewWindowBuilder::from_config(app.handle(), &app.config().app.windows[0])?.build()?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![call, open_link, vault, choose_vault, use_built_in])
        .run(tauri::generate_context!())
        .expect("the window cannot be opened");
}

/// Everything about the book goes through here.
#[tauri::command(async)]
fn call(library: State<'_, Library>, request: Request) -> Answer<Value> {
    library.book().call(request).map_err(message)
}

/// Opens a link of the book in the browser of the system.
#[tauri::command(async)]
fn open_link(app: AppHandle, url: &str) -> Answer<()> {
    let open = || -> Result<()> {
        ensure!(["https://", "http://", "mailto:"].iter().any(|s| url.starts_with(s)), "not a web link: {url}");
        app.opener().open_url(url, None::<&str>).context("cannot open the browser")
    };
    open().map_err(message)
}

/// Folder the book is read from, or null for the built-in book.
#[tauri::command(async)]
fn vault(library: State<'_, Library>) -> Option<String> {
    library.folder().map(|f| f.display().to_string())
}

/// Asks for a folder of notes and opens it. False if none was chosen.
#[tauri::command(async)]
fn choose_vault(app: AppHandle, library: State<'_, Library>) -> Answer<bool> {
    let Some(folder) = app.dialog().file().blocking_pick_folder() else { return Ok(false) };
    let folder = folder.into_path().map_err(|e| e.to_string())?;
    library.set_folder(Some(folder)).map_err(message)?;
    Ok(true)
}

#[tauri::command(async)]
fn use_built_in(library: State<'_, Library>) -> Answer<bool> {
    library.set_folder(None).map_err(message)?;
    Ok(true)
}

fn message(error: anyhow::Error) -> String {
    format!("{error:#}")
}
