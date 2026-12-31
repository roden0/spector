//! Plays a list of commands and writes down what a player would read.

use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use spector_core::{Facts, Game, Output, Session, Value};

/// The point of the story where a trial begins.
#[derive(Default)]
pub struct Beginning {
    pub scene: String,
    pub facts: Facts,
    pub carried: Vec<String>,
    pub worn: Vec<String>,
}

/// A folder for the games saved during a trial, away from those of the player.
struct Saves(PathBuf);

impl Saves {
    fn new() -> Self {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let number = COUNT.fetch_add(1, Ordering::Relaxed);
        let name = format!("spector-trial-{}-{number}", std::process::id());
        Saves(std::env::temp_dir().join(name))
    }
}

impl Drop for Saves {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub fn play(game: Game, beginning: Beginning, commands: &[String]) -> String {
    let saves = Saves::new();
    let mut session = Session::new(game, saves.0.clone());
    session.prepare(
        &beginning.scene,
        beginning.facts,
        &beginning.carried,
        &beginning.worn,
    );
    let mut transcript = String::new();
    let news = session.start();
    write_news(&mut transcript, &session, &news);
    for (index, command) in commands.iter().enumerate() {
        if session.is_over() {
            let left = commands.len() - index;
            let _ = writeln!(
                transcript,
                "\n(The game is over: {left} commands were not used.)"
            );
            break;
        }
        let _ = writeln!(transcript, "\n> {command}");
        let news = session.input(command);
        write_news(&mut transcript, &session, &news);
    }
    write_state(&mut transcript, &session);
    transcript
}

fn write_news(transcript: &mut String, session: &Session, news: &[Output]) {
    for item in news {
        let _ = match item {
            Output::Scene { title, text } => writeln!(transcript, "== {title} ==\n{text}"),
            Output::Text(text) => writeln!(transcript, "{text}"),
            Output::TheEnd => writeln!(transcript, "{}", session.messages().the_end),
        };
    }
}

fn write_state(transcript: &mut String, session: &Session) {
    let state = session.state();
    let or_nothing = |list: Vec<String>| {
        if list.is_empty() {
            "nothing".to_owned()
        } else {
            list.join(", ")
        }
    };
    let facts = state.facts.iter().map(|(fact, value)| {
        let value = match value {
            Value::Bool(value) => value.to_string(),
            Value::Int(value) => value.to_string(),
            Value::Text(value) => value.clone(),
        };
        format!("{fact} = {value}")
    });
    let _ = write!(
        transcript,
        "\n--- At the end\nScene: {}\nCarried: {}\nWorn: {}\nFacts: {}\n",
        state.scene,
        or_nothing(state.inventory.clone()),
        or_nothing(state.worn.clone()),
        or_nothing(facts.collect()),
    );
}
