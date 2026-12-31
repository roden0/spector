//! Play mode: runs a game as its players will see it.

mod plain;
pub mod screen;

use std::io::{self, IsTerminal};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use spector_core::Session;

use crate::load_game;

pub fn run(folder: &Path, plain: bool) -> Result<()> {
    let game = load_game(folder)?;
    let saves = saves_folder(&game.settings.title)?;
    let session = Session::new(game, saves);
    if plain || !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        plain::run(session, io::stdin().lock(), io::stdout().lock())
    } else {
        screen::run(session, folder.join("images"))
    }
}

/// Where the player keeps the saved games of the game with this title.
fn saves_folder(title: &str) -> Result<PathBuf> {
    let data = dirs::data_dir().context("this system has no folder for user data")?;
    let name: String = title
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '-' })
        .collect();
    // The prefix avoids names that Windows reserves, such as "aux".
    Ok(data
        .join("spector")
        .join("saves")
        .join(format!("game-{name}")))
}

/// Splits text into paragraphs, joining the lines the author wrapped by hand.
pub fn paragraphs(text: &str) -> Vec<String> {
    text.split("\n\n")
        .map(|paragraph| paragraph.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|paragraph| !paragraph.is_empty())
        .collect()
}
