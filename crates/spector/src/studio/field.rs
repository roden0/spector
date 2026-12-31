//! A place to write in, with the lines wrapped to the width of the screen.

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use textwrap::core::display_width;

use crate::play::paragraphs;

pub struct Field {
    /// In long texts, each line end separates two paragraphs.
    chars: Vec<char>,
    cursor: usize,
    is_long: bool,
    /// Width of the last drawing, to move between lines.
    width: usize,
}

impl Field {
    pub fn short(text: &str) -> Self {
        Field::new(text.chars().collect(), false)
    }

    pub fn long(text: &str) -> Self {
        Field::new(paragraphs(text).join("\n").chars().collect(), true)
    }

    fn new(chars: Vec<char>, is_long: bool) -> Self {
        Field {
            cursor: chars.len(),
            chars,
            is_long,
            width: 80,
        }
    }

    pub fn is_long(&self) -> bool {
        self.is_long
    }

    /// What is written, with an empty line between paragraphs.
    pub fn value(&self) -> String {
        let text: String = self.chars.iter().collect();
        let lines: Vec<&str> = text.split('\n').map(str::trim).collect();
        let lines = lines.into_iter().filter(|line| !line.is_empty());
        lines.collect::<Vec<_>>().join("\n\n")
    }

    pub fn key(&mut self, key: KeyEvent) {
        let control = key.modifiers.contains(KeyModifiers::CONTROL);
        let alt = key.modifiers.contains(KeyModifiers::ALT);
        match key.code {
            // On Windows, AltGr arrives as Ctrl+Alt with the character it types.
            KeyCode::Char(c) if control == alt => self.insert(c),
            KeyCode::Tab if self.is_long => self.insert('\n'),
            KeyCode::Backspace if self.cursor > 0 => {
                self.cursor -= 1;
                self.chars.remove(self.cursor);
            }
            KeyCode::Delete if self.cursor < self.chars.len() => {
                self.chars.remove(self.cursor);
            }
            KeyCode::Left => self.cursor = self.cursor.saturating_sub(1),
            KeyCode::Right => self.cursor = (self.cursor + 1).min(self.chars.len()),
            KeyCode::Up => self.move_rows(-1),
            KeyCode::Down => self.move_rows(1),
            KeyCode::Home => {
                let (row, _) = self.place(&self.rows());
                self.cursor = self.rows()[row].0;
            }
            KeyCode::End => {
                let rows = self.rows();
                let (row, _) = self.place(&rows);
                self.cursor = self.end_of(&rows, row);
            }
            _ => {}
        }
    }

    pub fn paste(&mut self, text: &str) {
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        let separator = if self.is_long { "\n" } else { " " };
        for c in paragraphs(&text).join(separator).chars() {
            self.insert(c);
        }
    }

    fn insert(&mut self, c: char) {
        self.chars.insert(self.cursor, c);
        self.cursor += 1;
    }

    fn move_rows(&mut self, by: isize) {
        let rows = self.rows();
        let (row, column) = self.place(&rows);
        let Some(row) = row.checked_add_signed(by).filter(|row| *row < rows.len()) else {
            return;
        };
        self.cursor = (rows[row].0 + column).min(self.end_of(&rows, row));
    }

    /// The last place for the cursor in a row that is not already in the next one.
    fn end_of(&self, rows: &[(usize, usize)], row: usize) -> usize {
        let (start, end) = rows[row];
        match rows.get(row + 1) {
            Some((next, _)) if *next == end => end.saturating_sub(1).max(start),
            _ => end,
        }
    }

    /// The row of the cursor, and how many characters are before it there.
    fn place(&self, rows: &[(usize, usize)]) -> (usize, usize) {
        let row = rows.iter().rposition(|(start, _)| *start <= self.cursor);
        let row = row.unwrap_or(0);
        (row, self.cursor - rows[row].0)
    }

    /// Where each row begins and ends. There is always at least one.
    fn rows(&self) -> Vec<(usize, usize)> {
        let mut rows = Vec::new();
        let mut start = 0;
        let mut used = 0;
        let mut index = 0;
        while index < self.chars.len() {
            let c = self.chars[index];
            if c == '\n' {
                rows.push((start, index));
                start = index + 1;
                used = 0;
            } else {
                let width = display_width(c.encode_utf8(&mut [0; 4]));
                if used + width > self.width && index > start {
                    // Goes back to the last space, unless there is only one word.
                    let row = &self.chars[start..index];
                    let space = row.iter().rposition(|c| *c == ' ');
                    let end = if c == ' ' {
                        // It stays out of sight, at the end of the row.
                        index + 1
                    } else {
                        space.map_or(index, |space| start + space + 1)
                    };
                    rows.push((start, end));
                    start = end;
                    index = end;
                    used = 0;
                    continue;
                }
                used += width;
            }
            index += 1;
        }
        rows.push((start, self.chars.len()));
        rows
    }

    /// The lines that fit in `height`, and the column and row of the cursor among them.
    pub fn draw(&mut self, width: u16, height: u16) -> (Vec<String>, (u16, u16)) {
        // One column is kept for the cursor.
        self.width = usize::from(width).saturating_sub(1).max(1);
        let height = usize::from(height).max(1);
        let rows = self.rows();
        let (row, column) = self.place(&rows);
        let first = (row + 1).saturating_sub(height);
        let text = |range: (usize, usize)| self.chars[range.0..range.1].iter().collect::<String>();
        let shown = rows.iter().skip(first).take(height);
        let start = rows[row].0;
        let before = display_width(&text((start, start + column)));
        let column = before.min(self.width) as u16;
        (
            shown.map(|row| text(*row)).collect(),
            (column, (row - first) as u16),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(field: &mut Field, codes: &[KeyCode]) {
        for code in codes {
            field.key((*code).into());
        }
    }

    #[test]
    fn writes_paragraphs_and_reads_wrapped_ones() {
        let mut field = Field::long("Uno\ndos.\n\nTres.");
        assert_eq!(field.value(), "Uno dos.\n\nTres.");
        press(&mut field, &[KeyCode::Tab, KeyCode::Char('ñ')]);
        assert_eq!(field.value(), "Uno dos.\n\nTres.\n\nñ");
        field.paste("a\r\nb\r\n\r\nc");
        assert_eq!(field.value(), "Uno dos.\n\nTres.\n\nña b\n\nc");
    }

    #[test]
    fn short_texts_have_one_line() {
        let mut field = Field::short("La ");
        press(&mut field, &[KeyCode::Tab]);
        field.paste("casa\nazul");
        assert_eq!(field.value(), "La casa azul");
    }

    #[test]
    fn wraps_at_spaces_and_moves_between_rows() {
        let mut field = Field::long("uno dos tres larguísimo");
        let (lines, cursor) = field.draw(9, 10);
        assert_eq!(lines, ["uno dos ", "tres ", "larguísi", "mo"]);
        assert_eq!(cursor, (2, 3));
        press(&mut field, &[KeyCode::Up, KeyCode::Up, KeyCode::Char('X')]);
        assert_eq!(field.value(), "uno dos trXes larguísimo");
        press(&mut field, &[KeyCode::Home, KeyCode::Delete]);
        press(&mut field, &[KeyCode::End, KeyCode::Backspace]);
        assert_eq!(field.value(), "uno dos rXe larguísimo");
    }

    #[test]
    fn the_cursor_is_always_among_the_lines() {
        let mut field = Field::long(&"palabra ".repeat(50));
        for (width, height) in [(1, 1), (2, 3), (10, 2), (80, 1)] {
            let (lines, (_, row)) = field.draw(width, height);
            assert!(usize::from(row) < lines.len() && lines.len() <= usize::from(height));
        }
    }
}
