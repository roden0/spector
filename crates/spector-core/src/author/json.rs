//! Writes JSON the way people do: short lists and objects in a single line.

use serde_json::Value;

const WIDTH: usize = 90;

pub(super) fn format(value: &Value) -> String {
    let mut text = String::new();
    write(value, 0, 0, &mut text);
    text.push('\n');
    text
}

/// `used` is how much of the line is taken before the value.
fn write(value: &Value, indent: usize, used: usize, out: &mut String) {
    if indent > 0 {
        let line = in_one_line(value);
        // Texts cannot be split.
        if used + line.chars().count() < WIDTH || !(value.is_array() || value.is_object()) {
            out.push_str(&line);
            return;
        }
    }
    let inside = indent + 2;
    let (open, close, items): (char, char, Vec<(String, &Value)>) = match value {
        Value::Array(items) => (
            '[',
            ']',
            items.iter().map(|item| (String::new(), item)).collect(),
        ),
        Value::Object(map) => (
            '{',
            '}',
            map.iter()
                .map(|(key, item)| (format!("{}: ", Value::from(key.as_str())), item))
                .collect(),
        ),
        _ => return out.push_str(&value.to_string()),
    };
    out.push(open);
    for (index, (key, item)) in items.iter().enumerate() {
        out.push_str(if index == 0 { "\n" } else { ",\n" });
        out.push_str(&" ".repeat(inside));
        out.push_str(key);
        write(item, inside, inside + key.chars().count(), out);
    }
    out.push('\n');
    out.push_str(&" ".repeat(indent));
    out.push(close);
}

fn in_one_line(value: &Value) -> String {
    match value {
        Value::Array(items) => {
            let items: Vec<String> = items.iter().map(in_one_line).collect();
            format!("[{}]", items.join(", "))
        }
        Value::Object(map) if !map.is_empty() => {
            let entries: Vec<String> = map
                .iter()
                .map(|(key, item)| format!("{}: {}", Value::from(key.as_str()), in_one_line(item)))
                .collect();
            format!("{{ {} }}", entries.join(", "))
        }
        _ => value.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_order_and_splits_only_what_is_long() {
        let long = "x".repeat(90);
        let source = format!(
            r#"{{
  "name": "carta",
  "aliases": ["sobre", "papel"],
  "actions": [
    {{
      "verb": "read",
      "say": "{long}"
    }}
  ]
}}
"#
        );
        let value: Value = serde_json::from_str(&source).unwrap();
        assert_eq!(format(&value), source);
    }
}
