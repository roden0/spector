//! Changes one key of a front matter at a time, leaving every other line as its author
//! wrote it, comments included.

use std::ops::Range;

use serde_yaml_ng::{Mapping, Value};

pub(super) struct Yaml {
    lines: Vec<String>,
}

impl Yaml {
    pub fn new(source: &str) -> Self {
        Yaml {
            lines: source.lines().map(str::to_owned).collect(),
        }
    }

    pub fn into_source(self) -> String {
        self.lines.iter().map(|line| format!("{line}\n")).collect()
    }

    /// Writes `value`, already in YAML, in the key at the end of `path`.
    pub fn set(&mut self, path: &[&str], value: &str) {
        let (mut range, mut indent) = (0..self.lines.len(), 0);
        for (depth, key) in path.iter().enumerate() {
            let is_last = depth + 1 == path.len();
            let Some(block) = self.find(&range, indent, key) else {
                let end = self.end_of_content(&range);
                let value = if is_last { value } else { "" };
                self.lines.insert(end, entry(indent, key, value));
                range = end + 1..end + 1;
                indent += 2;
                continue;
            };
            if is_last {
                let comment = trailing_comment(&self.lines[block.start]);
                let line = entry(indent, key, value) + &comment;
                self.lines.splice(block, [line]);
                return;
            }
            let block = self.expand(block, indent, key);
            range = block.start + 1..block.end;
            indent = self.indent_of_children(&range).unwrap_or(indent + 2);
        }
    }

    /// Removes the key at the end of `path`, and the ones above it that become empty.
    pub fn remove(&mut self, path: &[&str]) {
        let (mut range, mut indent) = (0..self.lines.len(), 0);
        for (depth, key) in path.iter().enumerate() {
            let Some(block) = self.find(&range, indent, key) else {
                return;
            };
            if depth + 1 == path.len() {
                self.lines.drain(block);
                break;
            }
            let block = self.expand(block, indent, key);
            range = block.start + 1..block.end;
            indent = self.indent_of_children(&range).unwrap_or(indent + 2);
        }
        if let [parents @ .., _] = path
            && !parents.is_empty()
            && self.value(parents).is_none_or(|value| value.is_null())
        {
            self.remove(parents);
        }
    }

    pub fn value(&self, path: &[&str]) -> Option<Value> {
        let source = self.lines.join("\n");
        let mut value: Value = serde_yaml_ng::from_str(&source).ok()?;
        for key in path {
            value = value.get(*key)?.clone();
        }
        Some(value)
    }

    /// Whether there are comments among the lines that belong to a top-level key.
    pub fn has_comments_inside(&self, key: &str) -> bool {
        let block = self.find(&(0..self.lines.len()), 0, key);
        let mut lines = block
            .into_iter()
            .flat_map(|block| &self.lines[block])
            .skip(1);
        lines.any(|line| line.contains('#'))
    }

    /// Adds `item` to the list or map in the top-level `key`.
    pub fn add(&mut self, key: &str, item: &str) {
        match self.value(&[key]) {
            Some(Value::Mapping(map)) => {
                // Its value would be lost.
                if !map.contains_key(item) {
                    self.set(&[key, item], "");
                }
            }
            Some(Value::Sequence(mut items)) => {
                if let Some((rows, indent)) = self.rows(key) {
                    let line = format!("{:indent$}- {}", "", quote(item));
                    self.lines.insert(rows.end, line);
                } else {
                    items.push(item.into());
                    self.set(&[key], &flow(&Value::Sequence(items)));
                }
            }
            _ => self.set(&[key], &format!("[{}]", quote(item))),
        }
    }

    /// Takes `item` out of the list or map in the top-level `key`.
    pub fn take_out(&mut self, key: &str, item: &str) {
        match self.value(&[key]) {
            Some(Value::Mapping(_)) => self.remove(&[key, item]),
            Some(Value::Sequence(mut items)) => {
                items.retain(|other| other.as_str() != Some(item));
                if items.is_empty() {
                    self.remove(&[key]);
                } else if let Some((rows, _)) = self.rows(key) {
                    let is_item = |line: &String| {
                        let value = line.trim_start().strip_prefix("- ").unwrap_or_default();
                        serde_yaml_ng::from_str::<String>(value).is_ok_and(|v| v == item)
                    };
                    if let Some(row) = self.lines[rows.clone()].iter().position(is_item) {
                        self.lines.remove(rows.start + row);
                    }
                } else {
                    self.set(&[key], &flow(&Value::Sequence(items)));
                }
            }
            _ => {}
        }
    }

    /// The lines of a list written with one item in each, and their indentation.
    fn rows(&self, key: &str) -> Option<(Range<usize>, usize)> {
        let block = self.find(&(0..self.lines.len()), 0, key)?;
        let rows = block.start + 1..block.end;
        let first = self.lines[rows.clone()]
            .iter()
            .find(|line| is_content(line))?;
        first
            .trim_start()
            .starts_with("- ")
            .then(|| (rows, indentation(first)))
    }

    /// The line of a key and those that belong to it.
    fn find(&self, range: &Range<usize>, indent: usize, key: &str) -> Option<Range<usize>> {
        let is_key = |line: &str| {
            indentation(line) == indent
                && [key.to_owned(), format!("\"{key}\""), format!("'{key}'")]
                    .iter()
                    .filter_map(|key| line.trim_start().strip_prefix(key.as_str()))
                    .filter_map(|rest| rest.strip_prefix(':'))
                    .any(|rest| rest.is_empty() || rest.starts_with(' '))
        };
        let start = range.clone().find(|&index| is_key(&self.lines[index]))?;
        let mut end = start + 1;
        let lines = self.lines[..range.end].iter().enumerate();
        for (index, line) in lines.skip(start + 1) {
            if line.trim().is_empty() {
                continue;
            }
            let is_item = indentation(line) == indent && line.trim_start().starts_with("- ");
            if indentation(line) <= indent && !is_item {
                break;
            }
            end = index + 1;
        }
        Some(start..end)
    }

    /// Rewrites a value that is on the line of its key, so that keys can be added to it.
    fn expand(&mut self, block: Range<usize>, indent: usize, key: &str) -> Range<usize> {
        let source = self.lines[block.clone()].join("\n");
        let inline = self.lines[block.start]
            .split_once(':')
            .map_or("", |(_, value)| value.trim());
        if inline.is_empty() || inline.starts_with('#') {
            return block;
        }
        let parsed: Option<Mapping> = serde_yaml_ng::from_str(&source).ok();
        let Some(Value::Mapping(children)) = parsed.and_then(|map| map.get(key).cloned()) else {
            return block;
        };
        let mut lines = vec![entry(indent, key, "")];
        for (key, value) in &children {
            lines.push(entry(indent + 2, &flow(key), &flow(value)));
        }
        let end = block.start + lines.len();
        let start = block.start;
        self.lines.splice(block, lines);
        start..end
    }

    fn indent_of_children(&self, range: &Range<usize>) -> Option<usize> {
        let mut lines = self.lines[range.clone()].iter();
        lines
            .find(|line| is_content(line))
            .map(|line| indentation(line))
    }

    fn end_of_content(&self, range: &Range<usize>) -> usize {
        let last = self.lines[range.clone()]
            .iter()
            .rposition(|line| !line.trim().is_empty());
        range.start + last.map_or(0, |last| last + 1)
    }
}

fn is_content(line: &str) -> bool {
    !line.trim().is_empty() && !line.trim_start().starts_with('#')
}

fn indentation(line: &str) -> usize {
    line.len() - line.trim_start_matches(' ').len()
}

fn entry(indent: usize, key: &str, value: &str) -> String {
    let space = if value.is_empty() { "" } else { " " };
    format!("{:indent$}{key}:{space}{value}", "")
}

/// The comment after the value of a key, with the space before it.
fn trailing_comment(line: &str) -> String {
    let value = line.split_once(':').map_or("", |(_, value)| value);
    // A `#` inside quotes is not a comment.
    let quoted = value
        .trim_start()
        .chars()
        .next()
        .filter(|c| matches!(c, '"' | '\''));
    let from = quoted.and_then(|quote| value.rfind(quote)).unwrap_or(0);
    value[from..].find(" #").map_or(String::new(), |start| {
        let before = value[..from + start].trim_end().len();
        value[before..].to_owned()
    })
}

/// A text as YAML, with quotes only if it needs them.
pub(super) fn quote(text: &str) -> String {
    let reads_the_same = |source: String| {
        let value: Result<Value, _> = serde_yaml_ng::from_str(&source);
        value.is_ok_and(|value| value["key"][0].as_str() == Some(text))
    };
    // Inside a list, which has more special characters than the rest of places.
    if !text.contains('\n') && reads_the_same(format!("key: [{text}]")) {
        text.to_owned()
    } else {
        // JSON strings are valid YAML.
        serde_json::Value::from(text).to_string()
    }
}

/// A value in a single line.
pub(super) fn flow(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::Bool(value) => value.to_string(),
        Value::Number(value) => value.to_string(),
        Value::String(value) => quote(value),
        Value::Sequence(items) => {
            let items: Vec<String> = items.iter().map(flow).collect();
            format!("[{}]", items.join(", "))
        }
        Value::Mapping(map) => {
            let entries: Vec<String> = map
                .iter()
                .map(|(key, value)| entry(0, &flow(key), &flow(value)))
                .collect();
            format!("{{ {} }}", entries.join(", "))
        }
        Value::Tagged(tagged) => flow(&tagged.value),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edit(source: &str, change: impl FnOnce(&mut Yaml)) -> String {
        let mut yaml = Yaml::new(source);
        change(&mut yaml);
        yaml.into_source()
    }

    #[test]
    fn changes_only_the_lines_of_a_key() {
        let source = "# My scene\ntitle: Old # keep\nexits:\n  # the way back\n  north: hall\n\nobjects: [a]\n";
        assert_eq!(
            edit(source, |yaml| yaml.set(&["title"], "New")),
            source.replace("Old", "New")
        );
        assert_eq!(
            edit(source, |yaml| yaml.set(&["exits", "south"], "yard")),
            source.replace("hall\n", "hall\n  south: yard\n")
        );
        assert_eq!(
            edit(source, |yaml| yaml.set(&["image"], "a.png")),
            source.to_owned() + "image: a.png\n"
        );
    }

    #[test]
    fn keeps_the_conditions_of_an_exit() {
        let source = "exits:\n  east:\n    to: cellar\n    when: open\n  up: attic\n";
        assert_eq!(
            edit(source, |yaml| yaml.set(&["exits", "east", "to"], "cave")),
            source.replace("cellar", "cave")
        );
        assert_eq!(
            edit(source, |yaml| yaml.remove(&["exits", "east"])),
            "exits:\n  up: attic\n"
        );
    }

    #[test]
    fn removes_what_becomes_empty() {
        let source = "title: A\nexits:\n  up: attic\n";
        assert_eq!(
            edit(source, |yaml| yaml.remove(&["exits", "up"])),
            "title: A\n"
        );
    }

    #[test]
    fn adds_to_maps_in_one_line() {
        assert_eq!(
            edit("exits: { up: attic }\n", |yaml| yaml
                .set(&["exits", "down"], "cave")),
            "exits:\n  up: attic\n  down: cave\n"
        );
    }

    #[test]
    fn adds_and_takes_out_objects_in_every_way_to_write_them() {
        for (without, with) in [
            ("title: A\n", "title: A\nobjects: [key]\n"),
            ("objects: [a, b]\n", "objects: [a, b, key]\n"),
            ("objects:\n  - a # x\n", "objects:\n  - a # x\n  - key\n"),
            ("objects:\n- a\n", "objects:\n- a\n- key\n"),
            (
                "objects:\n  a: [look]\ntitle: A\n",
                "objects:\n  a: [look]\n  key:\ntitle: A\n",
            ),
        ] {
            assert_eq!(edit(without, |yaml| yaml.add("objects", "key")), with);
            assert_eq!(edit(with, |yaml| yaml.take_out("objects", "key")), without);
        }
    }

    #[test]
    fn quotes_only_what_needs_it() {
        assert_eq!(quote("La cocina"), "La cocina");
        for text in ["a: b", "12", "true", "¿Y, ahora?", "x #1", "\"hola\"", ""] {
            let source = format!("title: {}\n", quote(text));
            assert_eq!(Yaml::new(&source).value(&["title"]).unwrap(), text);
        }
    }
}
