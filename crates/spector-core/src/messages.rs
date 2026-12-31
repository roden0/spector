//! Texts the engine itself says.

use std::collections::BTreeSet;

use serde::Deserialize;
use serde_json::{Map, Value};

/// The `messages` of a language file. Names in braces are filled in by [`fill`].
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Messages {
    pub unknown_verb: String,
    pub empty_command: String,
    pub stuck: String,
    pub what_to_do: String,
    pub unknown_object: String,
    pub scenery: String,
    pub which_object: String,
    pub which_one: String,
    pub which_way: String,
    pub unknown_place: String,
    pub already_near: String,
    pub no_way: String,
    pub ways: String,
    pub needs_something: String,
    pub cannot: String,
    pub not_with_this: String,
    pub nothing_special: String,
    pub not_carried: String,
    pub already_carried: String,
    pub cannot_take: String,
    pub taken: String,
    pub dropped: String,
    pub put_on: String,
    pub taken_off: String,
    pub worn: String,
    pub done: String,
    pub also_here: String,
    pub carrying: String,
    pub carrying_nothing: String,
    pub pick_a_number: String,
    pub no_such_option: String,
    pub option_go: String,
    pub option_examine: String,
    pub option_take: String,
    pub help: String,
    pub game_saved: String,
    pub game_loaded: String,
    pub no_saves: String,
    pub save_not_found: String,
    pub save_failed: String,
    pub save_unusable: String,
    pub save_other_version: String,
    pub default_save: String,
    pub pictures_on: String,
    pub pictures_off: String,
    pub confirm_restart: String,
    pub confirm_quit: String,
    pub carry_on: String,
    pub the_end: String,
    pub options_title: String,
    pub press_enter: String,
}

/// Messages that can use `{word}` although the built-in languages do not.
const NAME_THE_WORD: &[&str] = &["unknown_verb", "unknown_object"];

/// Replaces `{key}` with its value.
pub(crate) fn fill(template: &str, values: &[(&str, &str)]) -> String {
    let mut text = template.to_owned();
    for (key, value) in values {
        text = text.replace(&format!("{{{key}}}"), value);
    }
    text
}

/// Replaces the messages a game words in its own way, and returns what is wrong with them.
pub(crate) fn customize(
    messages: &mut Map<String, Value>,
    custom: Map<String, Value>,
) -> Vec<String> {
    let mut problems = Vec::new();
    for (key, value) in custom {
        let Some(original) = messages.get(&key) else {
            problems.push(format!("there is no message called `{key}`"));
            continue;
        };
        let Some(text) = value.as_str() else {
            problems.push(format!("the message `{key}` must be a text"));
            continue;
        };
        let mut known = placeholders(original.as_str().unwrap_or_default());
        if NAME_THE_WORD.contains(&key.as_str()) {
            known.insert("word".to_owned());
        }
        for name in placeholders(text).difference(&known) {
            problems.push(format!("the message `{key}` cannot use `{{{name}}}`"));
        }
        messages.insert(key, value);
    }
    problems
}

fn placeholders(text: &str) -> BTreeSet<String> {
    text.split('{')
        .skip(1)
        .filter_map(|rest| rest.split_once('}'))
        .map(|(name, _)| name.to_owned())
        .collect()
}
