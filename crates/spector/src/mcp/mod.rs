//! Lets a language model read, change and try a game, through the Model Context Protocol.
//!
//! The model runs in another program, which starts this one and talks to it through the
//! standard input and output. Nothing else can be printed there.

mod server;
#[cfg(test)]
mod tests;
mod trial;
mod workshop;

use std::path::Path;

use anyhow::{Context, Result};
use rmcp::ServiceExt;
use rmcp::transport::stdio;

use server::Server;
use workshop::{Workshop, history_file};

pub fn run(folder: &Path) -> Result<()> {
    let folder = folder
        .canonicalize()
        .with_context(|| format!("cannot open {}", folder.display()))?;
    let data = dirs::data_dir().context("this system has no folder for user data")?;
    let workshop = Workshop::new(&folder, history_file(&data, &folder));
    // Better to say it now than on the first question of the model.
    workshop.project().map_err(|problems| {
        eprint!("{problems}");
        anyhow::anyhow!("cannot open the game in {}", folder.display())
    })?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    runtime.block_on(async {
        let service = Server::new(workshop).serve(stdio()).await?;
        service.waiting().await?;
        Ok(())
    })
}
