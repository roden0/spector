//! One screen of the studio: a question, with a menu or a place to write the answer.

use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use ratatui::layout::{Constraint, Layout, Position, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::{Block, Paragraph};

use super::field::Field;
use crate::play::screen::{ACCENT, BASE, TEXT_WIDTH, TITLE, TYPED, centered};

const QUESTION: Style = BASE.add_modifier(Modifier::BOLD);
const NOTICE: Style = Style::new().fg(Color::LightRed).bg(Color::Black);
/// Rows of a menu that leaves room for a picture.
const SHORT_MENU: u16 = 7;

pub struct Page<A> {
    /// What is being written, and the step of the assistant.
    pub heading: String,
    pub step: String,
    pub question: String,
    pub hint: String,
    pub body: Body<A>,
    pub keys: String,
    /// Something that went wrong with the last key.
    pub notice: String,
}

pub enum Body<A> {
    Field(Field),
    Menu(Menu<A>),
}

pub struct Menu<A> {
    pub items: Vec<Item<A>>,
    pub selected: usize,
    /// Leaves room below for a picture.
    pub is_short: bool,
}

pub struct Item<A> {
    pub label: String,
    pub note: String,
    /// What choosing it does. Without it, it is only there to be read.
    pub act: Option<A>,
}

impl<A> Item<A> {
    pub fn new(label: impl Into<String>, act: A) -> Self {
        Item {
            label: label.into(),
            note: String::new(),
            act: Some(act),
        }
    }

    pub fn with_note(self, note: impl Into<String>) -> Self {
        Item {
            note: note.into(),
            ..self
        }
    }

    pub fn heading(label: impl Into<String>) -> Self {
        Item {
            label: label.into(),
            note: String::new(),
            act: None,
        }
    }
}

impl<A> Menu<A> {
    pub fn new(items: Vec<Item<A>>) -> Self {
        let selected = items.iter().position(|item| item.act.is_some());
        Menu {
            items,
            selected: selected.unwrap_or(0),
            is_short: false,
        }
    }

    /// Selects the item with this label, if there is one.
    pub fn select(&mut self, label: &str) {
        let mut items = self.items.iter();
        if let Some(index) = items.position(|item| item.act.is_some() && item.label == label) {
            self.selected = index;
        }
    }

    pub fn selected(&self) -> Option<&Item<A>> {
        self.items.get(self.selected)
    }

    fn key(&mut self, code: KeyCode) {
        let can_be_chosen = |index: &usize| self.items[*index].act.is_some();
        let (before, after) = (0..self.selected, self.selected + 1..self.items.len());
        let next = match code {
            KeyCode::Up => before.rev().find(can_be_chosen),
            KeyCode::Down => after.clone().find(can_be_chosen),
            KeyCode::Home => before.clone().find(can_be_chosen),
            KeyCode::End => after.clone().rev().find(can_be_chosen),
            KeyCode::PageUp => before.rev().filter(can_be_chosen).take(10).last(),
            KeyCode::PageDown => after.clone().filter(can_be_chosen).take(10).last(),
            _ => None,
        };
        self.selected = next.unwrap_or(self.selected);
    }

    fn draw(&self, frame: &mut Frame, area: Rect) {
        let height = usize::from(area.height);
        let first = self.items.iter().position(|item| item.act.is_some());
        // What is above the first choice is seen again on returning to it.
        let start = if Some(self.selected) == first && self.selected < height {
            0
        } else {
            // Keeps a line in view after the selected one.
            let last = (self.selected + 2).min(self.items.len());
            last.saturating_sub(height).min(self.selected)
        };
        let lines = self.items.iter().enumerate().skip(start).take(height);
        let lines = lines.map(|(index, item)| {
            if item.act.is_none() {
                return Line::styled(item.label.clone(), ACCENT);
            }
            let is_selected = index == self.selected;
            let mark = if is_selected { ">" } else { " " };
            let note = if item.note.is_empty() {
                String::new()
            } else {
                format!("  ({})", item.note)
            };
            let style = if is_selected { TYPED } else { BASE };
            Line::styled(format!("{mark} {}{note}", item.label), style)
        });
        frame.render_widget(Paragraph::new(lines.collect::<Vec<_>>()), area);
    }
}

impl<A> Page<A> {
    /// Moves in the menu or writes in the field.
    pub fn key(&mut self, key: KeyEvent) {
        match &mut self.body {
            Body::Field(field) => field.key(key),
            Body::Menu(menu) => menu.key(key.code),
        }
    }

    pub fn paste(&mut self, text: &str) {
        if let Body::Field(field) = &mut self.body {
            field.paste(text);
        }
    }

    /// Draws the page and returns the room left for a picture.
    pub fn draw(&mut self, frame: &mut Frame) -> Rect {
        let screen = frame.area();
        frame.render_widget(Block::new().style(BASE), screen);
        let area = centered(screen, TEXT_WIDTH.min(screen.width.saturating_sub(2)));
        let width = usize::from(area.width.max(1));

        let wrap = |text: &str, style: Style| -> Vec<Line<'static>> {
            if text.is_empty() {
                return Vec::new();
            }
            let lines = textwrap::wrap(text, width).into_iter();
            lines
                .map(|line| Line::styled(line.into_owned(), style))
                .collect()
        };
        let heading = if self.step.is_empty() {
            self.heading.clone()
        } else {
            format!("{} · {}", self.heading, self.step)
        };
        let mut top = wrap(&heading, TITLE);
        top.push(Line::default());
        top.extend(wrap(&self.question, QUESTION));
        // Without room for everything, the advice is the first to go.
        if screen.height >= 16 {
            top.extend(wrap(&self.hint, ACCENT));
        }
        top.push(Line::default());
        let mut bottom = vec![Line::default()];
        bottom.extend(wrap(&self.notice, NOTICE));
        bottom.extend(wrap(&self.keys, ACCENT));

        let [top_area, body, bottom_area] = Layout::vertical([
            Constraint::Max(top.len() as u16),
            Constraint::Min(1),
            Constraint::Max(bottom.len() as u16),
        ])
        .areas(area);
        frame.render_widget(Paragraph::new(top), top_area);
        frame.render_widget(Paragraph::new(bottom), bottom_area);
        match &mut self.body {
            Body::Field(field) => {
                let (lines, (column, row)) = field.draw(body.width, body.height);
                let lines: Vec<Line> = lines.into_iter().map(|l| Line::styled(l, TYPED)).collect();
                frame.render_widget(Paragraph::new(lines), body);
                if !body.is_empty() {
                    frame.set_cursor_position(Position::new(body.x + column, body.y + row));
                }
                Rect::default()
            }
            Body::Menu(menu) if menu.is_short => {
                let rows = (menu.items.len() as u16).min(SHORT_MENU);
                let [list, _, rest] = Layout::vertical([
                    Constraint::Max(rows),
                    Constraint::Max(1),
                    Constraint::Min(0),
                ])
                .areas(body);
                menu.draw(frame, list);
                Rect {
                    x: screen.x,
                    width: screen.width,
                    ..rest
                }
            }
            Body::Menu(menu) => {
                menu.draw(frame, body);
                Rect::default()
            }
        }
    }
}
