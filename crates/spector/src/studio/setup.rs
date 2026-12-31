//! The questions of `spector new`, before there is a game.

use std::path::{Path, PathBuf};

use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use spector_core::create_game;

use super::field::Field;
use super::page::{Body, Item, Menu, Page};
use super::texts::{Texts, fill};
use super::{App, is_quit};

const LANGUAGES: [(&str, &str); 2] = [("es", "Español"), ("en", "English")];

#[derive(Clone, Copy, PartialEq)]
enum Step {
    Language,
    Title,
    Author,
}

pub struct Setup {
    folder: PathBuf,
    language: &'static str,
    title: String,
    step: Step,
    page: Page<&'static str>,
    /// The game has been created.
    pub is_done: bool,
    is_closed: bool,
}

impl Setup {
    pub fn new(folder: &Path) -> Self {
        Setup {
            folder: folder.to_owned(),
            language: LANGUAGES[0].0,
            title: String::new(),
            step: Step::Language,
            page: language_page(LANGUAGES[0].0),
            is_done: false,
            is_closed: false,
        }
    }

    fn go(&mut self, step: Step) {
        let texts = Texts::new(self.language);
        self.step = step;
        let (question, hint, value) = match step {
            Step::Language => {
                self.page = language_page(self.language);
                return;
            }
            Step::Title => (texts.game_title, String::new(), self.title.as_str()),
            Step::Author => (texts.game_author, texts.game_author_hint, ""),
        };
        self.page = Page {
            heading: "Spector".to_owned(),
            step: String::new(),
            question,
            hint,
            body: Body::Field(Field::short(value)),
            keys: texts.keys_short,
            notice: String::new(),
        };
    }

    fn accept(&mut self) {
        let value = match &self.page.body {
            Body::Menu(menu) => {
                let chosen = menu.selected().and_then(|item| item.act);
                self.language = chosen.unwrap_or(self.language);
                return self.go(Step::Title);
            }
            Body::Field(field) => field.value(),
        };
        let texts = Texts::new(self.language);
        if self.step == Step::Title {
            if value.is_empty() {
                self.page.notice = texts.is_required;
            } else {
                self.title = value;
                self.go(Step::Author);
            }
            return;
        }
        match create_game(&self.folder, &self.title, &value, self.language) {
            Ok(()) => {
                self.is_done = true;
                self.is_closed = true;
            }
            Err(error) => {
                let reason = error.to_string();
                self.page.notice = fill(&texts.cannot_save, &[("reason", &reason)]);
            }
        }
    }
}

fn language_page(selected: &str) -> Page<&'static str> {
    let items = LANGUAGES.map(|(code, name)| Item::new(name, code));
    let mut menu = Menu::new(items.into());
    let name = LANGUAGES.iter().find(|(code, _)| *code == selected);
    menu.select(name.map_or("", |(_, name)| name));
    Page {
        heading: "Spector".to_owned(),
        step: String::new(),
        question: "¿En qué idioma estará el juego? / Which language is the game in?".to_owned(),
        hint: String::new(),
        body: Body::Menu(menu),
        keys: "↑↓   Intro / Enter   Esc".to_owned(),
        notice: String::new(),
    }
}

impl App for Setup {
    fn key(&mut self, key: KeyEvent) {
        self.page.notice.clear();
        match (key.code, self.step) {
            _ if is_quit(key) => self.is_closed = true,
            (KeyCode::Enter, _) => self.accept(),
            (KeyCode::Esc, Step::Language) => self.is_closed = true,
            (KeyCode::Esc, Step::Title) => self.go(Step::Language),
            (KeyCode::Esc, Step::Author) => self.go(Step::Title),
            _ => self.page.key(key),
        }
    }

    fn paste(&mut self, text: &str) {
        self.page.paste(text);
    }

    fn draw(&mut self, frame: &mut Frame) {
        self.page.draw(frame);
    }

    fn is_closed(&self) -> bool {
        self.is_closed
    }
}
