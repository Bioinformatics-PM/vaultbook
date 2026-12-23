//! Turns an Obsidian vault into a paginated book.
//!
//! The crate knows nothing about windows or browsers: it loads notes, orders them into parts and
//! chapters, renders them to HTML, and keeps the reader's progress. `library` is the single entry
//! point that the desktop app and the development server share.

pub mod api;
pub mod book;
mod code;
pub mod config;
pub mod library;
pub mod math;
pub mod note;
pub mod path;
pub mod render;
pub mod search;
pub mod source;
pub mod store;
