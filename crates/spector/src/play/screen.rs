//! Full screen interface, as in the adventures of the 80s: the picture of the scene on
//! top, its text below, and the command line right after it.

use std::path::PathBuf;

use anyhow::Result;
use image::DynamicImage;
use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::layout::{Constraint, Layout, Position, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph};
use spector_core::{Output, Session};
use spector_picture::{Picture, Rgb, convert};

use super::paragraphs;

pub const BASE: Style = Style::new().fg(Color::White).bg(Color::Black);
pub const TITLE: Style = Style::new()
    .fg(Color::Yellow)
    .bg(Color::Black)
    .add_modifier(Modifier::BOLD);
pub const TYPED: Style = Style::new().fg(Color::Green).bg(Color::Black);
pub const ACCENT: Style = Style::new().fg(Color::Cyan).bg(Color::Black);

/// Longer lines are hard to read.
pub const TEXT_WIDTH: u16 = 72;
/// With less room than this for the text, the picture is not shown.
const MIN_TEXT_HEIGHT: u16 = 7;
/// Room for the text of a scene and a few answers. In tall windows, the picture can have
/// everything else.
const TEXT_HEIGHT: u16 = 12;
const MIN_PICTURE_HEIGHT: u16 = 4;

pub fn run(session: Session, images: PathBuf) -> Result<()> {
    let mut screen = Screen::new(session, images, has_true_color());
    ratatui::run(|terminal| {
        while !screen.closed {
            terminal.draw(|frame| screen.draw(frame))?;
            // Windows also reports key releases, which must not count twice.
            if let Event::Key(key) = event::read()?
                && key.kind != KeyEventKind::Release
            {
                screen.key(key);
            }
        }
        Ok(())
    })
}

/// Whether the terminal can show any colour, and not only its 256 fixed ones.
pub fn has_true_color() -> bool {
    // Every console since Windows 10 can.
    cfg!(windows)
        || std::env::var("COLORTERM").is_ok_and(|value| value == "truecolor" || value == "24bit")
}

pub struct Screen {
    session: Session,
    images: PathBuf,
    true_color: bool,
    /// The last image read, or `None` in its place if it could not be.
    image: Option<(String, Option<DynamicImage>)>,
    /// The last picture converted, and the space it was made for.
    picture: Option<(String, (u16, u16), Picture)>,
    /// Paragraphs shown so far, with their style.
    story: Vec<(String, Style)>,
    /// The paragraph at which the text of the current scene begins.
    scene_start: usize,
    typed: String,
    /// Lines scrolled up from the end of the story.
    scroll: usize,
    page: usize,
    pub closed: bool,
}

impl Screen {
    pub fn new(mut session: Session, images: PathBuf, true_color: bool) -> Self {
        let news = session.start();
        let mut screen = Screen {
            session,
            images,
            true_color,
            image: None,
            picture: None,
            story: Vec::new(),
            scene_start: 0,
            typed: String::new(),
            scroll: 0,
            page: 1,
            closed: false,
        };
        screen.tell(news);
        screen
    }

    fn tell(&mut self, news: Vec<Output>) {
        // What is told on the way to a scene stays on screen with it.
        let mut on_the_way = None;
        for item in news {
            let position = self.story.len();
            match item {
                Output::Scene { title, text } => {
                    self.scene_start = on_the_way.take().unwrap_or(position);
                    self.story.push((title, TITLE));
                    self.tell_text(&text);
                }
                Output::Text(text) => {
                    on_the_way.get_or_insert(position);
                    self.tell_text(&text);
                }
                Output::TheEnd => {
                    let messages = self.session.messages();
                    let the_end = [
                        (messages.the_end.clone(), TITLE),
                        (messages.press_enter.clone(), ACCENT),
                    ];
                    self.story.extend(the_end);
                }
            }
        }
        self.scroll = 0;
    }

    fn tell_text(&mut self, text: &str) {
        self.story
            .extend(paragraphs(text).into_iter().map(|p| (p, BASE)));
    }

    pub fn key(&mut self, key: KeyEvent) {
        let control = key.modifiers.contains(KeyModifiers::CONTROL);
        let alt = key.modifiers.contains(KeyModifiers::ALT);
        match key.code {
            KeyCode::Char('c') if control && !alt => self.closed = true,
            KeyCode::Esc if self.session.is_over() || self.session.is_quitting() => {
                self.closed = true;
            }
            KeyCode::Esc => {
                let question = self.session.ask_to_quit();
                self.tell(question);
            }
            // On Windows, AltGr arrives as Ctrl+Alt with the character it types.
            KeyCode::Char(c) if control == alt => self.typed.push(c),
            KeyCode::Backspace => {
                self.typed.pop();
            }
            KeyCode::PageUp => self.scroll += self.page,
            KeyCode::PageDown => self.scroll = self.scroll.saturating_sub(self.page),
            KeyCode::Enter => self.send(),
            _ => {}
        }
    }

    fn send(&mut self) {
        if self.session.is_over() {
            self.closed = true;
            return;
        }
        let line = std::mem::take(&mut self.typed);
        if line.trim().is_empty() {
            return;
        }
        self.story.push((format!("> {}", line.trim()), TYPED));
        let news = self.session.input(&line);
        // Leaving has nothing to tell; an ending does, and waits for Enter.
        self.closed = self.session.is_over() && news.is_empty();
        self.tell(news);
    }

    pub fn draw(&mut self, frame: &mut Frame) {
        let screen = frame.area();
        frame.render_widget(Block::new().style(BASE), screen);
        let area = centered(screen, TEXT_WIDTH.min(screen.width.saturating_sub(2)));

        let choices = self.choice_lines(area.width);
        let choices_height = if choices.is_empty() {
            0
        } else {
            // One more row for the title.
            (choices.len() as u16 + 1).min(screen.height / 3)
        };
        let free = screen.height.saturating_sub(choices_height);
        let room = (screen.height / 2)
            .min(free.saturating_sub(MIN_TEXT_HEIGHT))
            .max(free.saturating_sub(TEXT_HEIGHT));
        let picture_height = if room >= MIN_PICTURE_HEIGHT {
            // One row is left empty on each side.
            self.draw_picture(
                frame,
                Rect {
                    y: screen.y + 1,
                    height: room - 2,
                    ..screen
                },
            )
        } else {
            0
        };
        let [_, story, options] = Layout::vertical([
            Constraint::Length(if picture_height > 0 {
                picture_height + 2
            } else {
                0
            }),
            Constraint::Min(1),
            Constraint::Length(choices_height),
        ])
        .areas(area);

        self.draw_story(frame, story);
        if choices_height > 0 {
            let title = format!(" {} ", self.session.messages().options_title);
            let block = Block::new()
                .borders(Borders::TOP)
                .border_style(ACCENT)
                .title(title);
            frame.render_widget(Paragraph::new(choices).style(BASE).block(block), options);
        }
    }

    /// Draws the picture of the scene, if it has one, and returns its height.
    fn draw_picture(&mut self, frame: &mut Frame, area: Rect) -> u16 {
        let Some((name, display)) = self.session.picture() else {
            return 0;
        };
        let key = format!("{} {name}", self.session.state().scene);
        let size = (area.width, area.height);
        let is_ready = |(k, s, _): &(String, (u16, u16), Picture)| *k == key && *s == size;
        if !self.picture.as_ref().is_some_and(is_ready) {
            if self.image.as_ref().is_none_or(|(known, _)| known != name) {
                // The game goes on without a picture that cannot be read.
                let image = image::open(self.images.join(name)).ok();
                self.image = Some((name.to_owned(), image));
            }
            let Some((_, Some(image))) = &self.image else {
                return 0;
            };
            let picture = convert(image, display, area.width, area.height);
            self.picture = Some((key, size, picture));
        }
        let Some((_, _, picture)) = &self.picture else {
            return 0;
        };
        let area = Rect {
            height: picture.rows,
            ..centered(area, picture.columns)
        };
        paint(picture, area, frame.buffer_mut(), self.true_color);
        picture.rows
    }

    /// The options, in two columns when they fit.
    fn choice_lines(&self, width: u16) -> Vec<Line<'static>> {
        let labels: Vec<String> = self
            .session
            .choices()
            .iter()
            .enumerate()
            .map(|(index, choice)| format!("{:>2}. {}", index + 1, choice.label))
            .collect();
        let column = labels.iter().map(|l| l.chars().count()).max().unwrap_or(0) + 3;
        let columns = if column * 2 <= width as usize { 2 } else { 1 };
        let rows = labels.len().div_ceil(columns);
        (0..rows)
            .map(|row| {
                let cells = labels.iter().skip(row).step_by(rows);
                Line::from_iter(cells.map(|label| Span::raw(format!("{label:column$}"))))
            })
            .collect()
    }

    /// Draws the story, with the command line after its end.
    fn draw_story(&mut self, frame: &mut Frame, area: Rect) {
        let width = area.width.max(1) as usize;
        let height = area.height as usize;
        let mut lines: Vec<Line> = Vec::new();
        let mut scene_line = 0;
        for (index, (paragraph, style)) in self.story.iter().enumerate() {
            if index == self.scene_start {
                scene_line = lines.len();
            }
            let wrapped = textwrap::wrap(paragraph, width);
            lines.extend(wrapped.into_iter().map(|line| Line::styled(line, *style)));
            // The title of a scene stands right above its text.
            if *style != TITLE {
                lines.push(Line::default());
            }
        }
        if !self.session.is_over() {
            // Long commands show their end, where the player is typing.
            let room = width.saturating_sub(3);
            let length = self.typed.chars().count();
            let hidden = length.saturating_sub(room);
            let shown: String = self.typed.chars().skip(hidden).collect();
            lines.push(Line::styled(format!("> {shown}"), TYPED));
        }

        self.page = height.saturating_sub(1).max(1);
        self.scroll = self.scroll.min(lines.len().saturating_sub(height));
        let end = lines.len() - self.scroll;
        let mut start = end.saturating_sub(height);
        if self.scroll == 0 {
            // Each scene begins on a clean screen, unless the player looks back.
            start = start.max(scene_line);
            if !self.session.is_over() && height > 0 {
                let typed = lines[end - 1].width() as u16;
                let row = (end - 1 - start) as u16;
                let column = typed.min(area.width.saturating_sub(1));
                frame.set_cursor_position(Position::new(area.x + column, area.y + row));
            }
        }
        frame.render_widget(Paragraph::new(lines[start..end].to_vec()), area);
    }
}

pub fn centered(area: Rect, width: u16) -> Rect {
    let width = width.min(area.width);
    Rect {
        x: area.x + (area.width - width) / 2,
        width,
        ..area
    }
}

pub fn paint(picture: &Picture, area: Rect, buffer: &mut Buffer, true_color: bool) {
    let color = |rgb: Rgb| {
        if true_color {
            Color::Rgb(rgb[0], rgb[1], rgb[2])
        } else {
            Color::Indexed(nearest_indexed(rgb))
        }
    };
    let area = area.intersection(buffer.area);
    for row in 0..area.height {
        for column in 0..area.width {
            let cell = picture.cell(column, row);
            buffer[(area.x + column, area.y + row)]
                .set_char(cell.symbol)
                .set_fg(color(cell.foreground))
                .set_bg(color(cell.background));
        }
    }
}

/// The closest of the 256 colours that do not depend on the theme of the terminal.
fn nearest_indexed(rgb: Rgb) -> u8 {
    const LEVELS: [u8; 6] = [0, 95, 135, 175, 215, 255];
    let distance = |other: Rgb| -> u32 {
        let channels = rgb.iter().zip(other);
        channels.map(|(a, b)| u32::from(a.abs_diff(b)).pow(2)).sum()
    };
    let colors = (16..=255_u8).map(|index| {
        let color = if index < 232 {
            let index = usize::from(index - 16);
            [LEVELS[index / 36], LEVELS[index / 6 % 6], LEVELS[index % 6]]
        } else {
            [8 + 10 * (index - 232); 3]
        };
        (distance(color), index)
    });
    colors.min().map_or(0, |(_, index)| index)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use spector_core::load;

    use super::*;

    fn demo() -> Screen {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/demo");
        let game = load(&folder).expect("the demo loads").game;
        let saves = std::env::temp_dir().join("spector-no-saves");
        Screen::new(Session::new(game, saves), folder.join("images"), true)
    }

    fn type_line(screen: &mut Screen, line: &str) {
        for c in line.chars() {
            screen.key(KeyCode::Char(c).into());
        }
        screen.key(KeyCode::Enter.into());
    }

    fn draw(screen: &mut Screen, width: u16, height: u16) -> Terminal<TestBackend> {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| screen.draw(frame)).unwrap();
        terminal
    }

    fn text(screen: &mut Screen, width: u16, height: u16) -> String {
        draw(screen, width, height).backend().to_string()
    }

    fn has_picture(screen: &mut Screen, width: u16, height: u16) -> bool {
        let terminal = draw(screen, width, height);
        let cells = &terminal.backend().buffer().content;
        cells.iter().any(|cell| matches!(cell.bg, Color::Rgb(..)))
    }

    #[test]
    fn shows_picture_text_and_command_line_without_options() {
        let mut screen = demo();
        screen.key(KeyCode::Char('ñ').into());
        assert!(has_picture(&mut screen, 80, 30));
        let text = text(&mut screen, 80, 30);
        assert!(
            text.contains("El dormitorio") && text.contains("> ñ"),
            "{text}"
        );
        assert!(!text.contains("Opciones"), "{text}");
    }

    #[test]
    fn the_picture_grows_with_the_window() {
        let mut screen = demo();
        for (height, rows) in [(24, 10), (32, 18), (36, 22), (60, 22)] {
            draw(&mut screen, 100, height);
            let (_, _, picture) = screen.picture.as_ref().unwrap();
            assert_eq!(picture.rows, rows, "in {height} lines");
        }
    }

    #[test]
    fn the_cursor_follows_what_is_typed() {
        let mut screen = demo();
        let before = draw(&mut screen, 80, 30).get_cursor_position().unwrap();
        screen.key(KeyCode::Char('a').into());
        let after = draw(&mut screen, 80, 30).get_cursor_position().unwrap();
        assert_eq!((after.x, after.y), (before.x + 1, before.y));
    }

    #[test]
    fn a_new_scene_clears_the_screen_but_keeps_what_led_to_it() {
        let mut screen = demo();
        type_line(&mut screen, "ayuda");
        type_line(&mut screen, "examinar cama. bajar");
        let text = text(&mut screen, 80, 40);
        assert!(
            text.contains("La cocina") && text.contains("sin hacer"),
            "{text}"
        );
        assert!(!text.contains("Verbos:"), "{text}");
    }

    #[test]
    fn text_mode_hides_the_picture() {
        let mut screen = demo();
        type_line(&mut screen, "modo texto");
        assert!(!has_picture(&mut screen, 80, 30));
        type_line(&mut screen, "modo gráfico");
        assert!(has_picture(&mut screen, 80, 30));
    }

    #[test]
    fn scrolls_within_the_story_and_returns_to_the_end() {
        let mut screen = demo();
        for _ in 0..10 {
            type_line(&mut screen, "ayuda");
        }
        let end = text(&mut screen, 60, 20);
        for _ in 0..100 {
            screen.key(KeyCode::PageUp.into());
        }
        assert!(text(&mut screen, 60, 20).contains("El dormitorio"));
        for _ in 0..100 {
            screen.key(KeyCode::PageDown.into());
        }
        assert_eq!(text(&mut screen, 60, 20), end);
    }

    #[test]
    fn survives_tiny_terminals() {
        let mut screen = demo();
        type_line(&mut screen, "mirar");
        for (width, height) in [(1, 1), (2, 30), (5, 3), (20, 5), (80, 11), (200, 12)] {
            draw(&mut screen, width, height);
        }
    }

    #[test]
    fn escape_asks_before_leaving() {
        let mut screen = demo();
        screen.key(KeyCode::Esc.into());
        assert!(!screen.closed);
        type_line(&mut screen, "no");
        assert!(!screen.closed);
        screen.key(KeyCode::Esc.into());
        type_line(&mut screen, "sí");
        assert!(screen.closed);

        let mut screen = demo();
        screen.key(KeyCode::Esc.into());
        screen.key(KeyCode::Esc.into());
        assert!(screen.closed);
    }

    #[test]
    fn finds_the_nearest_fixed_color() {
        assert_eq!(nearest_indexed([0, 0, 0]), 16);
        assert_eq!(nearest_indexed([255, 255, 255]), 231);
        assert_eq!(nearest_indexed([170, 0, 0]), 124);
    }
}
