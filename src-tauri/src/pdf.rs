//! Saving the pages as a PDF. The interface lays them out in a view that only shows when printing
//! (`ui/js/export.js`), and the web view does the rest.
//!
//! On Windows the web view writes the file itself. Elsewhere the print window of the system opens:
//! it can save as PDF too.

use std::{path::PathBuf, sync::Mutex};

use anyhow::{Context, Result};
use tauri::{AppHandle, WebviewWindow};
use tauri_plugin_opener::OpenerExt;

/// The file the reader chose. The interface never names a path itself.
#[derive(Default)]
pub struct Pdf(Mutex<Option<PathBuf>>);

impl Pdf {
    #[cfg(windows)]
    pub fn choose(&self, app: &AppHandle, name: &str) -> Result<bool> {
        use tauri_plugin_dialog::DialogExt;

        // The tests cannot answer a window of the system.
        let file = match std::env::var_os("VAULTBOOK_PDF") {
            Some(file) => Some(file.into()),
            None => {
                let dialog = app.dialog().file().add_filter("PDF", &["pdf"]).set_file_name(clean(name));
                dialog.blocking_save_file().map(tauri_plugin_dialog::FilePath::into_path).transpose()?
            }
        };
        *self.file() = file;
        Ok(self.file().is_some())
    }

    #[cfg(not(windows))]
    pub fn choose(&self, _: &AppHandle, _: &str) -> Result<bool> {
        Ok(true)
    }

    /// Writes the file, or one of several when `volume` is not empty.
    #[cfg(windows)]
    pub fn save(&self, window: &WebviewWindow, volume: &str) -> Result<Option<String>> {
        let file = named(&self.file().clone().context("no file was chosen")?, volume);
        windows::print(window, &file)?;
        Ok(Some(file.display().to_string()))
    }

    #[cfg(not(windows))]
    pub fn save(&self, window: &WebviewWindow, _: &str) -> Result<Option<String>> {
        window.print()?;
        Ok(None)
    }

    pub fn open(&self, app: &AppHandle, folder: bool) -> Result<()> {
        let mut file = self.file().clone().context("no file was saved")?;
        if folder {
            file.pop();
        }
        app.opener().open_path(file.to_string_lossy(), None::<&str>).context("cannot open the PDF")
    }

    fn file(&self) -> std::sync::MutexGuard<'_, Option<PathBuf>> {
        self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

/// Name of a file made from a title.
#[cfg(any(windows, test))]
fn clean(title: &str) -> String {
    let allowed = |c: char| if c.is_control() || r#"\/:*?"<>|"#.contains(c) { ' ' } else { c };
    title.chars().map(allowed).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ")
}

/// `book.pdf` and `1 Biology` make `book 1 Biology.pdf`.
#[cfg(any(windows, test))]
fn named(file: &std::path::Path, volume: &str) -> PathBuf {
    let stem = file.file_stem().unwrap_or_default().to_string_lossy();
    if volume.is_empty() { file.into() } else { file.with_file_name(format!("{stem} {}.pdf", clean(volume))) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_are_named_after_the_book_and_the_part() {
        let file = PathBuf::from("books/The book.pdf");
        assert_eq!(named(&file, ""), file);
        assert_eq!(
            named(&file, "2 Physics: \"waves\" / heat"),
            PathBuf::from("books/The book 2 Physics waves heat.pdf")
        );
    }
}

#[cfg(windows)]
mod windows {
    use std::{fs::File, io::Write, path::Path, sync::mpsc};

    use anyhow::{Context, Result};
    use base64::{Engine, prelude::BASE64_STANDARD};
    use serde_json::{Value, json};
    use tauri::WebviewWindow;
    use webview2_com::CallDevToolsProtocolMethodCompletedHandler;
    use windows::core::HSTRING;

    /// Bytes asked at once: a whole book makes a file of more than 100 MB.
    const CHUNK: u32 = 4 << 20;

    pub fn print(window: &WebviewWindow, path: &Path) -> Result<()> {
        // First, so that a file open in another program is known before the long work.
        let mut file = File::create(path).with_context(|| format!("cannot write {}", path.display()))?;
        let options = json!({
            "preferCSSPageSize": true,
            "printBackground": true,
            "generateDocumentOutline": true,
            "transferMode": "ReturnAsStream",
        });
        let answer = devtools(window, "Page.printToPDF", &options).context("cannot make the PDF")?;
        let stream = &answer["stream"];
        loop {
            let part = devtools(window, "IO.read", &json!({ "handle": stream, "size": CHUNK }))?;
            let data = part["data"].as_str().unwrap_or_default();
            if part["base64Encoded"] == true {
                file.write_all(&BASE64_STANDARD.decode(data)?)?;
            } else {
                file.write_all(data.as_bytes())?;
            }
            if part["eof"] != false {
                break;
            }
        }
        devtools(window, "IO.close", &json!({ "handle": stream }))?;
        Ok(())
    }

    /// Calls a method of the DevTools protocol of the web view and waits for its answer.
    #[allow(unsafe_code)]
    fn devtools(window: &WebviewWindow, method: &'static str, options: &Value) -> Result<Value> {
        let options = HSTRING::from(options.to_string());
        let (send, receive) = mpsc::channel();
        window.with_webview(move |webview| {
            let failed = send.clone();
            let done = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |status, answer| {
                let _ = send.send(status.map(|()| answer));
                Ok(())
            }));
            // SAFETY: `with_webview` runs this on the thread of the window, where these objects live,
            // and the strings outlive the calls, which copy them.
            let call = unsafe {
                let view = webview.controller().CoreWebView2();
                view.and_then(|v| v.CallDevToolsProtocolMethod(&HSTRING::from(method), &options, &done))
            };
            if let Err(error) = call {
                let _ = failed.send(Err(error));
            }
        })?;
        let answer = receive.recv().context("the window was closed")??;
        Ok(serde_json::from_str(&answer)?)
    }
}
