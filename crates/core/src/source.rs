//! Where the files of a vault come from: a folder on disk, or an archive embedded in the program.

use std::{
    collections::HashMap,
    fs,
    io::{Read, Write},
    path::Path,
};

use anyhow::{Context, Result, bail};
use flate2::{Compression, read::GzDecoder, write::GzEncoder};

/// Optional book settings, at the root of a vault or of an archive.
pub const CONFIG_FILE: &str = "vaultbook.toml";

/// Raw content of a vault. Paths are relative to its root and use `/`.
#[derive(Debug, Default)]
pub struct Files {
    /// Name of the folder, the title of a book whose settings give none.
    pub name: String,
    pub config: Option<String>,
    pub notes: Vec<(String, String)>,
    /// Attachments by file name, the way Obsidian links to them.
    pub assets: HashMap<String, Vec<u8>>,
}

impl Files {
    pub fn from_dir(root: &Path) -> Result<Self> {
        if !root.is_dir() {
            bail!("{} is not a folder", root.display());
        }
        let name = root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let mut files = Self { name, ..Self::default() };
        visit(root, "", &mut |path, full| {
            let bytes = fs::read(full).with_context(|| format!("cannot read {}", full.display()))?;
            files.add(path, bytes);
            Ok(())
        })?;
        files.finish()
    }

    /// Reads an archive written by [`pack`].
    pub fn from_archive(archive: &[u8]) -> Result<Self> {
        let mut files = Self::default();
        for entry in tar::Archive::new(GzDecoder::new(archive)).entries()? {
            let mut entry = entry?;
            let path = entry.path()?.to_string_lossy().replace('\\', "/");
            let mut bytes = Vec::with_capacity(usize::try_from(entry.size()).unwrap_or(0));
            entry.read_to_end(&mut bytes)?;
            files.add(&path, bytes);
        }
        files.finish()
    }

    fn add(&mut self, path: &str, bytes: Vec<u8>) {
        let name = path.rsplit('/').next().unwrap_or(path);
        if path == CONFIG_FILE {
            self.config = Some(String::from_utf8_lossy(&bytes).into_owned());
        } else if name.ends_with(".md") {
            self.notes.push((path.to_owned(), String::from_utf8_lossy(&bytes).into_owned()));
        } else if image_type(name).is_some() {
            self.assets.insert(name.to_owned(), bytes);
        }
    }

    fn finish(mut self) -> Result<Self> {
        if self.notes.is_empty() {
            bail!("no Markdown note found");
        }
        self.notes.sort();
        Ok(self)
    }
}

/// Packs a vault and its book settings into one compressed archive.
pub fn pack(root: &Path, config: Option<&Path>, out: impl Write) -> Result<()> {
    let mut tar = tar::Builder::new(GzEncoder::new(out, Compression::best()));
    let mut append = |path: &str, bytes: &[u8]| -> Result<()> {
        let mut header = tar::Header::new_gnu();
        header.set_size(bytes.len() as u64);
        header.set_mode(0o644);
        header.set_cksum();
        Ok(tar.append_data(&mut header, path, bytes)?)
    };
    if let Some(config) = config {
        append(CONFIG_FILE, &fs::read(config)?)?;
    }
    visit(root, "", &mut |path, full| {
        let wanted = path.ends_with(".md") || image_type(path).is_some() || (config.is_none() && path == CONFIG_FILE);
        if wanted { append(path, &fs::read(full)?) } else { Ok(()) }
    })?;
    tar.into_inner()?.finish()?;
    Ok(())
}

/// MIME type of the images a note can embed.
pub fn image_type(name: &str) -> Option<&'static str> {
    match name.rsplit_once('.')?.1.to_ascii_lowercase().as_str() {
        "svg" => Some("image/svg+xml"),
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "webp" => Some("image/webp"),
        "gif" => Some("image/gif"),
        _ => None,
    }
}

/// Calls `f(relative path, full path)` for every file, in name order, skipping hidden entries.
fn visit(dir: &Path, prefix: &str, f: &mut dyn FnMut(&str, &Path) -> Result<()>) -> Result<()> {
    let mut entries = fs::read_dir(dir)
        .with_context(|| format!("cannot open {}", dir.display()))?
        .collect::<std::io::Result<Vec<_>>>()?;
    entries.sort_by_key(fs::DirEntry::file_name);
    for entry in entries {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        let path = if prefix.is_empty() { name } else { format!("{prefix}/{name}") };
        let kind = entry.file_type()?;
        if kind.is_dir() {
            visit(&entry.path(), &path, f)?;
        } else if kind.is_file() {
            f(&path, &entry.path())?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_archive_gives_back_the_folder() {
        let dir = std::env::temp_dir().join(format!("vaultbook-pack-{}", std::process::id()));
        fs::create_dir_all(dir.join("01-Part/.hidden")).unwrap();
        fs::write(dir.join("01-Part/Été.md"), "# Été").unwrap();
        fs::write(dir.join("01-Part/.hidden/x.md"), "no").unwrap();
        fs::write(dir.join("fig.svg"), "<svg/>").unwrap();
        fs::write(dir.join("script.py"), "no").unwrap();

        let mut archive = vec![];
        pack(&dir, None, &mut archive).unwrap();
        let (a, b) = (Files::from_dir(&dir).unwrap(), Files::from_archive(&archive).unwrap());
        fs::remove_dir_all(&dir).unwrap();

        assert_eq!(a.notes, vec![("01-Part/Été.md".to_owned(), "# Été".to_owned())]);
        assert_eq!(a.notes, b.notes);
        assert_eq!(a.assets, b.assets);
        assert_eq!(a.assets.len(), 1);
    }

    #[test]
    fn a_folder_without_notes_is_refused() {
        let dir = std::env::temp_dir().join(format!("vaultbook-empty-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let result = Files::from_dir(&dir);
        fs::remove_dir_all(&dir).unwrap();
        assert!(result.is_err());
    }
}
