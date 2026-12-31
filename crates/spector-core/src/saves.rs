//! Saved games, one JSON file each.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::session::State;

const PREFIX: &str = "save-";

#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct SavedGame {
    /// Version of the game it was saved with.
    pub version: String,
    pub state: State,
}

/// Names hold only lowercase letters, digits and single spaces, so they are safe in a path.
fn path(folder: &Path, name: &str) -> PathBuf {
    // The prefix avoids names that Windows reserves, such as "aux".
    folder.join(format!("{PREFIX}{}.json", name.replace(' ', "-")))
}

pub(crate) fn save(folder: &Path, name: &str, game: &SavedGame) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    let path = path(folder, name);
    // Renaming at the end keeps the previous save if writing fails halfway.
    let partial = path.with_extension("partial");
    fs::write(&partial, serde_json::to_vec_pretty(game)?)?;
    fs::rename(&partial, &path)
}

pub(crate) fn load(folder: &Path, name: &str) -> io::Result<SavedGame> {
    let source = fs::read(path(folder, name))?;
    Ok(serde_json::from_slice(&source)?)
}

pub(crate) fn names(folder: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter_map(|entry| {
            let file = entry.file_name().into_string().ok()?;
            let name = file.strip_prefix(PREFIX)?.strip_suffix(".json")?;
            Some(name.replace('-', " "))
        })
        .collect();
    names.sort();
    names
}
