//! The desktop app: a window over the interface in `ui/`, and the few commands it needs.

// No console next to the window on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod pdf;

use anyhow::{Context, Result, ensure};
use pdf::Pdf;
use serde_json::Value;
use tauri::{AppHandle, Manager, State, WebviewWindow, WebviewWindowBuilder};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;
use vaultbook_core::{library::Library, source::Files};

static BUILT_IN: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/book.tar.gz"));

type Answer<T> = Result<T, String>;

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            // The books first: the page asks for them as soon as the window exists.
            app.manage(Library::open(app.path().app_data_dir()?, || Files::from_archive(BUILT_IN))?);
            app.manage(Pdf::default());
            WebviewWindowBuilder::from_config(app.handle(), &app.config().app.windows[0])?.build()?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![call, choose_folder, open_link, choose_pdf, save_pdf, open_pdf])
        .run(tauri::generate_context!())
        .expect("the window cannot be opened");
}

/// Everything about the books goes through here.
#[tauri::command(async)]
fn call(library: State<'_, Library>, request: Value) -> Answer<Value> {
    library.call(request).map_err(message)
}

/// Asks for a folder of notes. None if the reader changes their mind.
#[tauri::command(async)]
fn choose_folder(app: AppHandle) -> Answer<Option<String>> {
    let Some(folder) = app.dialog().file().blocking_pick_folder() else { return Ok(None) };
    let folder = folder.into_path().map_err(|e| e.to_string())?;
    Ok(Some(folder.display().to_string()))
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

/// Asks where to save a PDF. False if the reader changes their mind.
#[tauri::command(async)]
fn choose_pdf(app: AppHandle, pdf: State<'_, Pdf>, name: &str) -> Answer<bool> {
    pdf.choose(&app, name).map_err(message)
}

/// Saves what the page prints. Returns the file, or none if the print window of the system took over.
#[tauri::command(async)]
fn save_pdf(window: WebviewWindow, pdf: State<'_, Pdf>, volume: &str) -> Answer<Option<String>> {
    pdf.save(&window, volume).map_err(message)
}

/// Opens the PDF that was just saved.
#[tauri::command(async)]
fn open_pdf(app: AppHandle, pdf: State<'_, Pdf>, folder: bool) -> Answer<()> {
    pdf.open(&app, folder).map_err(message)
}

fn message(error: anyhow::Error) -> String {
    format!("{error:#}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_built_in_book_opens() {
        let data = std::env::temp_dir().join(format!("vaultbook-app-{}", std::process::id()));
        let library = Library::open(data.clone(), || Files::from_archive(BUILT_IN)).unwrap();
        let shelf = library.call(serde_json::json!({ "cmd": "shelf", "today": 0 })).unwrap();
        // Readers of the first versions have their progress in this file.
        assert_eq!(shelf["books"][0]["id"], "bioinformatics-the-book");
        assert!(shelf["books"][0]["chapters"].as_u64() > Some(100));
        // The book may still be building its index, and Windows does not delete open files.
        let _ = std::fs::remove_dir_all(data);
    }
}
