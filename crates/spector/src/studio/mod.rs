//! Creation mode: an assistant that asks for one thing at a time and writes the files.

mod editor;
mod field;
mod page;
mod setup;
#[cfg(test)]
mod tests;
mod texts;

use std::io::{self, IsTerminal};
use std::path::Path;

use anyhow::{Result, bail};
use ratatui::Frame;
use ratatui::crossterm::event::{
    self, DisableBracketedPaste, EnableBracketedPaste, Event, KeyCode, KeyEvent, KeyEventKind,
    KeyModifiers,
};
use ratatui::crossterm::execute;
use spector_core::Project;

use editor::Editor;
use setup::Setup;
use texts::{Texts, fill};

/// Creates a game and begins with its first scene.
pub fn create(folder: &Path) -> Result<()> {
    if folder.join("game.json").exists() {
        bail!(
            "there is already a game in {0}; go on with it with `spector studio {0}`",
            folder.display()
        );
    }
    needs_terminal()?;
    let mut setup = Setup::new(folder);
    run(&mut setup)?;
    if !setup.is_done {
        return Ok(());
    }
    let mut editor = Editor::new(open_project(folder)?);
    editor.write_start();
    run(&mut editor)?;
    say_goodbye(&editor, folder);
    Ok(())
}

/// Goes on with a game.
pub fn open(folder: &Path) -> Result<()> {
    needs_terminal()?;
    run(&mut Editor::new(open_project(folder)?))
}

fn say_goodbye(editor: &Editor, folder: &Path) {
    let texts = Texts::new(editor.language());
    let folder = folder.display().to_string();
    println!("{}", fill(&texts.bye, &[("folder", &folder)]));
}

fn open_project(folder: &Path) -> Result<Project> {
    Project::open(folder).map_err(|errors| {
        for error in &errors {
            eprintln!("error: {error}");
        }
        anyhow::anyhow!("cannot open the game in {}", folder.display())
    })
}

fn needs_terminal() -> Result<()> {
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        bail!("this command needs a terminal to ask questions in");
    }
    Ok(())
}

/// Something that takes the whole screen.
trait App {
    fn key(&mut self, key: KeyEvent);
    fn paste(&mut self, text: &str);
    fn draw(&mut self, frame: &mut Frame);
    fn is_closed(&self) -> bool;
}

fn run(app: &mut impl App) -> Result<()> {
    ratatui::run(|terminal| {
        // Without it, each line end of a pasted text would count as Enter.
        execute!(io::stdout(), EnableBracketedPaste)?;
        let result = (|| -> Result<()> {
            while !app.is_closed() {
                terminal.draw(|frame| app.draw(frame))?;
                match event::read()? {
                    // Windows also reports key releases, which must not count twice.
                    Event::Key(key) if key.kind != KeyEventKind::Release => app.key(key),
                    Event::Paste(text) => app.paste(&text),
                    _ => {}
                }
            }
            Ok(())
        })();
        execute!(io::stdout(), DisableBracketedPaste)?;
        result
    })
}

fn is_quit(key: KeyEvent) -> bool {
    key.code == KeyCode::Char('c')
        && key.modifiers.contains(KeyModifiers::CONTROL)
        && !key.modifiers.contains(KeyModifiers::ALT)
}
