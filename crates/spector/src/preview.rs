//! Saves the pictures of a game as they will look while playing.

use std::fs;
use std::path::Path;

use anyhow::{Context, Result};

use crate::load_game;

/// Width of the usual terminal.
const COLUMNS: u16 = 80;

pub fn run(folder: &Path) -> Result<()> {
    let game = load_game(folder)?;
    let previews = folder.join("previews");
    let mut count = 0;
    for scene in game.scenes.values() {
        let Some(image) = &scene.image else { continue };
        let path = folder.join("images").join(image);
        if !path.is_file() {
            // Already reported as a warning.
            continue;
        }
        let source = image::open(&path).with_context(|| format!("cannot open images/{image}"))?;
        let display = game.display.with(&scene.display);
        let picture = spector_picture::convert(&source, display, COLUMNS, display.rows);
        fs::create_dir_all(&previews)?;
        let file = format!("{}.png", scene.id);
        picture.to_image().save(previews.join(&file))?;
        println!("previews/{file}: {} x {}", picture.columns, picture.rows);
        count += 1;
    }
    if count == 0 {
        println!("No scene has an image.");
    }
    Ok(())
}
