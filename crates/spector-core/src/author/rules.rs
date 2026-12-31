//! Changes how a game behaves: conditions, consequences and the text of each action.

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value, json};

use super::json::format;
use super::yaml::{Yaml, flow, quote};
use super::{EditError, Edited, File, Project};
use super::{first_free, key_of, sections_start, set_or_remove, set_section};
use crate::condition::Condition;
use crate::game::{Direction, Game, Scene, Text};
use crate::loader::{self, OBJECT_TEXTS, Problem, SETTINGS, split_front_matter};
use crate::rules::{Section, split_sections};

/// New values for some keys. An empty value removes its key, and the rest stay as they are.
pub type Changes = Map<String, Value>;

/// The places where a fact gets a value, and those that depend on it.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FactUse {
    pub set_in: BTreeSet<String>,
    pub used_in: BTreeSet<String>,
}

impl Project {
    /// Changes an exit, or adds it if `changes` says where it leads to.
    pub fn change_exit(&self, scene: &str, direction: Direction, changes: &Changes) -> Edited {
        let key = key_of(direction);
        let change = |yaml: &mut Yaml| {
            let path = ["exits", key.as_str()];
            let short = yaml.value(&path);
            if let Some(to) = short.as_ref().and_then(|value| value.as_str()) {
                yaml.set(&path, "");
                yaml.set(&["exits", &key, "to"], &quote(to));
            }
            for (name, value) in changes {
                let path = ["exits", key.as_str(), name.as_str()];
                match serde_yaml_ng::to_value(value) {
                    Ok(written) if !is_empty(value) => yaml.set(&path, &flow(&written)),
                    _ => yaml.remove(&path),
                }
            }
        };
        self.edit_front_matter(scene, change, |scene| {
            let Some(exit) = scene.exits.get(&direction) else {
                return false;
            };
            let has = |name: &str, found: Option<&str>| {
                let wanted = changes.get(name).and_then(Value::as_str);
                wanted.is_none_or(|wanted| found.unwrap_or_default() == wanted)
            };
            has("to", Some(&exit.to)) && has("otherwise", exit.otherwise.as_deref())
        })
    }

    /// Whether the game ends on reaching a scene.
    pub fn set_ending(&self, scene: &str, ending: bool) -> Edited {
        self.edit_front_matter(
            scene,
            |yaml| {
                if ending {
                    yaml.set(&["ending"], "true");
                } else {
                    yaml.remove(&["ending"]);
                }
            },
            |scene| scene.ending == ending,
        )
    }

    /// Sets the only verbs that work with an object in a scene. With none, all of its own do.
    pub fn set_verbs(&self, scene: &str, object: &str, verbs: &[String]) -> Edited {
        let list: Vec<String> = verbs.iter().map(|verb| quote(verb)).collect();
        let list = if list.is_empty() {
            String::new()
        } else {
            format!("[{}]", list.join(", "))
        };
        let loses_comments = Cell::new(false);
        let change = |yaml: &mut Yaml| {
            // A plain list has no place for verbs, so it becomes a map.
            if let Some(objects) = yaml.value(&["objects"])
                && let Some(ids) = objects.as_sequence()
            {
                loses_comments.set(yaml.has_comments_inside("objects"));
                yaml.set(&["objects"], "");
                for id in ids.iter().filter_map(|id| id.as_str()) {
                    yaml.set(&["objects", id], "");
                }
            }
            yaml.set(&["objects", object], &list);
        };
        self.edit_front_matter(scene, change, |scene| {
            let found = scene.objects.verbs.get(object);
            !loses_comments.get() && found.map_or(&[][..], Vec::as_slice) == verbs
        })
    }

    /// Sets the text of a section of a scene, such as `look clock`. With no text, it is
    /// removed.
    pub fn set_scene_section(&self, scene: &str, title: &str, text: &str) -> Edited {
        let name = self.scene_file(scene);
        let by_hand = || EditError::ByHand {
            file: name.to_owned(),
        };
        let mut file = File::read(&self.folder, name)?;
        let before = loader::parse_scene(&file.text).map_err(|_| by_hand())?;
        let (front_matter, body) = split_front_matter(&file.text).map_err(|_| by_hand())?;
        let mut expected = before.rules.sections;
        let current = expected.iter_mut().find(|section| section.title == title);
        let body = if text.is_empty() {
            expected.retain(|section| section.title != title);
            without_section(body, title)
        } else {
            match current {
                Some(section) => text.clone_into(&mut section.text),
                None => expected.push(Section {
                    title: title.to_owned(),
                    text: text.to_owned(),
                }),
            }
            set_section(body, title, text)
        };
        let space = if sections_start(&body) == 0 && !body.is_empty() {
            "\n"
        } else {
            ""
        };
        file.text = format!("---\n{front_matter}---\n{space}{body}");
        let after = loader::parse_scene(&file.text).map_err(|_| by_hand())?;
        if after.rules.sections != expected || after.text != before.text {
            return Err(by_hand());
        }
        file.write(&self.folder, name)
    }

    /// Changes `when`, `hidden` and other keys of an object that are not texts.
    pub fn change_object(&self, object: &str, changes: &Changes) -> Edited {
        self.edit_object(object, |fields| merge(fields, changes))
    }

    /// Adds an action to an object, in the place `index` or at the end. The order matters: the
    /// first one whose condition holds is run.
    pub fn insert_action(&self, object: &str, index: Option<usize>, action: &Changes) -> Edited {
        let action = self.store_action_texts(object, &Map::new(), action)?;
        self.edit_object(object, |fields| {
            let mut new = Map::new();
            merge(&mut new, &action);
            let actions = fields.entry("actions").or_insert_with(|| json!([]));
            if let Some(actions) = actions.as_array_mut() {
                let index = index.unwrap_or(actions.len()).min(actions.len());
                actions.insert(index, Value::Object(new));
            }
        })
    }

    pub fn change_action(&self, object: &str, index: usize, changes: &Changes) -> Edited {
        let fields = self.object_fields(object)?;
        let current = fields["actions"][index].as_object().cloned();
        let current = current.ok_or_else(|| EditError::ByHand {
            file: self.object_file(object).to_owned(),
        })?;
        let changes = self.store_action_texts(object, &current, changes)?;
        self.edit_object(object, |fields| {
            let action = fields
                .get_mut("actions")
                .and_then(|actions| actions.get_mut(index))
                .and_then(Value::as_object_mut);
            if let Some(action) = action {
                merge(action, &changes);
            }
        })
    }

    pub fn remove_action(&self, object: &str, index: usize) -> Edited {
        self.edit_object(object, |fields| {
            let Some(actions) = fields.get_mut("actions").and_then(Value::as_array_mut) else {
                return;
            };
            if index < actions.len() {
                actions.remove(index);
            }
            if actions.is_empty() {
                fields.shift_remove("actions");
            }
        })
    }

    /// Puts the long texts among `changes` in `objects/OBJECTS.md`.
    fn store_action_texts(
        &self,
        object: &str,
        current: &Changes,
        changes: &Changes,
    ) -> Edited<Changes> {
        let mut stored = changes.clone();
        let field = |key: &str| changes.get(key).or_else(|| current.get(key));
        let verb = field("verb").and_then(Value::as_str).unwrap_or_default();
        let with = field("with").and_then(Value::as_str).unwrap_or_default();
        for (key, prefix) in [("say", ""), ("otherwise", "cannot ")] {
            let Some(text) = changes.get(key).and_then(Value::as_str) else {
                continue;
            };
            let title = format!("{prefix}{verb} {with} {object}");
            let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
            // Another action with the same verb may have that title already.
            let title = self.free_section(&title)?;
            let new = self.store_text(current.get(key).cloned(), &title, text)?;
            stored.insert(key.to_owned(), new);
        }
        Ok(stored)
    }

    fn free_section(&self, title: &str) -> Edited<String> {
        if !self.folder.join(OBJECT_TEXTS).exists() {
            return Ok(title.to_owned());
        }
        let (_, sections) = split_sections(&File::read(&self.folder, OBJECT_TEXTS)?.text);
        let is_used = |title: &str| sections.iter().any(|section| section.title == title);
        Ok(first_free(title, is_used))
    }

    /// Sets the objects that the player carries at the start.
    pub fn set_inventory(&self, objects: &[String]) -> Edited {
        let mut file = File::read(&self.folder, SETTINGS)?;
        let mut settings: Changes =
            serde_json::from_str(&file.text).map_err(|_| EditError::ByHand {
                file: SETTINGS.to_owned(),
            })?;
        set_or_remove(
            &mut settings,
            "inventory",
            objects.into(),
            objects.is_empty(),
        );
        file.text = format(&Value::Object(settings));
        file.write(&self.folder, SETTINGS)
    }

    /// Every fact of the game, by name, with the files where it appears.
    pub fn facts(&self) -> BTreeMap<String, FactUse> {
        let mut facts: BTreeMap<String, FactUse> = BTreeMap::new();
        let mut uses = |file: &str, condition: Option<&Condition>| {
            let mut on_fact = |fact: &str| {
                let fact = facts.entry(fact.to_owned()).or_default();
                fact.used_in.insert(file.to_owned());
            };
            if let Some(condition) = condition {
                condition.visit(&mut on_fact, &mut |_| {});
            }
        };
        for (id, scene) in &self.scenes {
            for exit in scene.exits.values() {
                uses(self.scene_file(id), exit.when.as_ref());
            }
        }
        for (id, object) in &self.objects {
            uses(self.object_file(id), object.when.as_ref());
            for action in &object.actions {
                uses(self.object_file(id), action.when.as_ref());
            }
        }
        for (id, object) in &self.objects {
            for fact in object.actions.iter().flat_map(|action| action.set.keys()) {
                let fact = facts.entry(fact.clone()).or_default();
                fact.set_in.insert(self.object_file(id).to_owned());
            }
        }
        facts
    }

    /// Things that are not mistakes, but that the author may have overlooked. There are none
    /// until the game can be played.
    pub fn advice(&self) -> Vec<Problem> {
        let Some(game) = &self.game else {
            return Vec::new();
        };
        let mut advice = Vec::new();
        let mut tell = |file: &str, message: String| {
            advice.push(Problem {
                file: file.to_owned(),
                message,
            });
        };
        for (id, scene) in &game.scenes {
            let file = self.scene_file(id);
            if !scene.ending && scene.exits.is_empty() && !can_leave(game, scene) {
                tell(
                    file,
                    "the player cannot leave this scene, and it is not an ending".to_owned(),
                );
            }
            for object in &scene.objects.ids {
                let actions = game.objects[object].actions.iter();
                let verbs: BTreeSet<&str> = actions.map(|action| action.verb.as_str()).collect();
                for verb in verbs {
                    if !scene.rules.allows(object, verb) {
                        tell(
                            file,
                            format!(
                                "`{object}` has an action for `{verb}`, but this scene does not \
                                 list that verb"
                            ),
                        );
                    }
                }
            }
        }
        for id in game.objects.keys() {
            let mut placed = game.scenes.values().flat_map(|scene| &scene.objects.ids);
            let actions = game.objects.values().flat_map(|object| &object.actions);
            let mut given = actions.flat_map(|action| &action.give);
            let is_found = placed.any(|other| other == id)
                || given.any(|other| other == id)
                || game.settings.inventory.contains(id);
            if !is_found {
                let message = "the player can never find this object".to_owned();
                tell(self.object_file(id), message);
            }
        }
        for (fact, places) in self.facts() {
            if places.used_in.is_empty() {
                for file in &places.set_in {
                    tell(file, format!("nothing depends on the fact `{fact}`"));
                }
            }
        }
        advice
    }

    /// The sections of `objects/OBJECTS.md` that the file of an object mentions.
    pub fn sections_of(&self, object: &str) -> Vec<String> {
        let mut sections = Vec::new();
        let Ok(fields) = self.object_fields(object) else {
            return sections;
        };
        let actions = fields.get("actions").and_then(Value::as_array);
        let actions = actions.into_iter().flatten();
        let texts = actions
            .flat_map(|action| [action.get("say"), action.get("otherwise")])
            .chain([fields.get("description"), fields.get("in_scene")]);
        for text in texts.flatten() {
            if let Ok(Text::Section { section }) = serde_json::from_value(text.clone()) {
                sections.push(section);
            }
        }
        sections
    }
}

/// Whether some action could take the player out of a scene.
fn can_leave(game: &Game, scene: &Scene) -> bool {
    game.objects.iter().any(|(id, object)| {
        (object.portable || scene.objects.ids.contains(id))
            && object.actions.iter().any(|action| action.goto.is_some())
    })
}

fn is_empty(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::Bool(value) => !value,
        Value::String(text) => text.is_empty(),
        Value::Array(items) => items.is_empty(),
        Value::Object(fields) => fields.is_empty(),
        Value::Number(_) => false,
    }
}

fn merge(fields: &mut Changes, changes: &Changes) {
    for (key, value) in changes {
        set_or_remove(fields, key, value.clone(), is_empty(value));
    }
}

fn without_section(source: &str, title: &str) -> String {
    let mut new = String::new();
    let mut is_inside = false;
    for line in source.split_inclusive('\n') {
        if let Some(other) = line.strip_prefix("## ") {
            is_inside = other.trim() == title;
        }
        if !is_inside {
            new += line;
        }
    }
    let kept = new.trim_end();
    if kept.is_empty() {
        String::new()
    } else {
        kept.to_owned() + "\n"
    }
}
