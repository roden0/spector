mod mcp;
mod play;
mod preview;
mod studio;

use std::path::{Path, PathBuf};

use anyhow::{Result, bail};
use clap::{Parser, Subcommand};
use spector_core::{Game, load};

/// Text adventure engine for the terminal
#[derive(Parser)]
#[command(version, about)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Create a game and start writing it, step by step
    New {
        /// Folder for the game. It is created if it does not exist
        folder: PathBuf,
    },
    /// Go on writing a game, and try its scenes one by one
    Studio {
        /// Folder that contains game.json
        folder: PathBuf,
    },
    /// Play a game from its folder
    Play {
        /// Folder that contains game.json
        folder: PathBuf,
        /// Print plain text instead of using the full screen
        #[arg(long)]
        plain: bool,
    },
    /// Let a language model help to write a game, through the Model Context Protocol
    ///
    /// It is not meant to be run by hand: see `docs/writing-with-a-model.md`
    Mcp {
        /// Folder that contains game.json
        folder: PathBuf,
    },
    /// Save the converted pictures of a game in its `previews` folder
    Preview {
        /// Folder that contains game.json
        folder: PathBuf,
    },
}

fn main() -> Result<()> {
    match Cli::parse().command {
        Command::New { folder } => studio::create(&folder),
        Command::Studio { folder } => studio::open(&folder),
        Command::Play { folder, plain } => play::run(&folder, plain),
        Command::Mcp { folder } => mcp::run(&folder),
        Command::Preview { folder } => preview::run(&folder),
    }
}

/// Loads a game and prints everything that is wrong with it.
fn load_game(folder: &Path) -> Result<Game> {
    match load(folder) {
        Ok(loaded) => {
            for warning in &loaded.warnings {
                eprintln!("warning: {warning}");
            }
            Ok(loaded.game)
        }
        Err(errors) => {
            for error in &errors {
                eprintln!("error: {error}");
            }
            bail!("the game in {} has errors", folder.display())
        }
    }
}
