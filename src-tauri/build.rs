//! Packs the built-in book into the program: `VAULTBOOK_VAULT` says where its notes are.

use std::{
    env,
    fs::File,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, ensure};

/// Next to this repository, unless told otherwise.
const VAULT: &str = "../../bioinformatics-knowledge";
const SETTINGS: &str = "../books/bioinformatics.toml";

fn main() -> Result<()> {
    println!("cargo:rerun-if-env-changed=VAULTBOOK_VAULT");
    let vault = env::var_os("VAULTBOOK_VAULT").map_or_else(|| VAULT.into(), PathBuf::from);
    ensure!(
        vault.is_dir(),
        "no notes in {}: clone the vault there, or set VAULTBOOK_VAULT to its folder",
        vault.display()
    );
    for entry in vault.read_dir()? {
        let entry = entry?;
        // Hidden folders, such as `.git`, are not part of the book.
        if !entry.file_name().to_string_lossy().starts_with('.') {
            println!("cargo:rerun-if-changed={}", entry.path().display());
        }
    }
    println!("cargo:rerun-if-changed={SETTINGS}");
    let out = Path::new(&env::var("OUT_DIR")?).join("book.tar.gz");
    vaultbook_core::source::pack(&vault, Some(Path::new(SETTINGS)), File::create(out)?)
        .context("cannot pack the book")?;
    tauri_build::build();
    Ok(())
}
