//! Book settings: `vaultbook.toml`. Every key is optional, so any vault opens without one.

use std::collections::HashMap;

use anyhow::{Context, Result};
use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub title: String,
    /// Reading speed, in words per minute.
    pub words_per_minute: u32,
    /// Top-level folders that are not part of the book.
    pub exclude: Vec<String>,
    pub parts: Vec<PartStyle>,
    pub depth: Depths,
    /// Section titles as printed in the book, by title in the notes.
    pub headings: HashMap<String, String>,
    pub goals: Vec<Goal>,
}

/// How a top-level folder looks in the book.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PartStyle {
    pub folder: String,
    /// Short name, for the tabs on the page edge.
    pub tab: Option<String>,
    pub color: Option<String>,
}

/// Which sections each reading depth shows. A section named in neither list is shown from "Full".
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Depths {
    pub essentials: Vec<String>,
    pub deep: Vec<String>,
}

/// A suggested goal: a sentence, and the chapter that fulfils it.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Goal {
    pub label: String,
    pub chapter: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            title: "Vaultbook".to_owned(),
            words_per_minute: 200,
            exclude: vec![],
            parts: vec![],
            depth: Depths::default(),
            headings: HashMap::new(),
            goals: vec![],
        }
    }
}

impl Config {
    pub fn parse(text: &str) -> Result<Self> {
        let mut config: Self = toml::from_str(text).context("vaultbook.toml is not valid")?;
        config.words_per_minute = config.words_per_minute.max(1);
        Ok(config)
    }
}
