//! What a scene says about its objects: the verbs that work with each one, and the sections
//! with the text of each action.
//!
//! Both are written with the keys of the verbs and the ids of the objects, never with the
//! words of a language, so that translating a game does not change them.

use std::collections::{BTreeMap, BTreeSet};

use crate::game::{Object, SceneObjects};
use crate::vocabulary::{PROGRAM_VERBS, Vocabulary};

/// A `## title` in a markdown file, and what follows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Section {
    pub title: String,
    pub text: String,
}

/// What a section is about.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Deed {
    pub object: String,
    pub verb: String,
    /// The second object, as in "use key on door".
    pub with: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct SceneRules {
    /// Sections as written, until they are understood.
    pub sections: Vec<Section>,
    /// The only verbs that work with an object. Any does with one that is not here.
    allowed: BTreeMap<String, BTreeSet<String>>,
    texts: BTreeMap<Deed, String>,
}

/// Separates the text at the start of a markdown file from its sections.
pub(crate) fn split_sections(source: &str) -> (String, Vec<Section>) {
    let mut text = String::new();
    let mut sections: Vec<Section> = Vec::new();
    for line in source.lines() {
        if let Some(title) = line.strip_prefix("## ") {
            sections.push(Section {
                title: title.trim().to_owned(),
                text: String::new(),
            });
            continue;
        }
        let part = sections.last_mut().map_or(&mut text, |s| &mut s.text);
        part.push_str(line);
        part.push('\n');
    }
    for section in &mut sections {
        section.text = section.text.trim().to_owned();
    }
    (text.trim().to_owned(), sections)
}

impl SceneRules {
    pub fn allows(&self, object: &str, verb: &str) -> bool {
        let allowed = self.allowed.get(object);
        allowed.is_none_or(|verbs| verbs.contains(verb))
    }

    pub fn text(&self, object: &str, verb: &str, with: Option<&str>) -> Option<&str> {
        let deed = Deed {
            object: object.to_owned(),
            verb: verb.to_owned(),
            with: with.map(str::to_owned),
        };
        self.texts.get(&deed).map(String::as_str)
    }

    /// Understands the verbs and sections of a scene, and returns what is wrong with them.
    pub fn resolve(
        &mut self,
        scene: &SceneObjects,
        objects: &BTreeMap<String, Object>,
        vocabulary: &Vocabulary,
    ) -> Vec<String> {
        let mut problems = Vec::new();
        let mut listed = Vec::new();
        for (id, verbs) in &scene.verbs {
            // Objects that do not exist are reported with the rest of the references.
            let Some(object) = objects.get(id) else {
                continue;
            };
            let mut allowed = BTreeSet::new();
            for written in verbs {
                if is_about_objects(vocabulary, written) {
                    let verb = object.meaning(written);
                    allowed.insert(verb.to_owned());
                    listed.push((id, object, written, verb));
                } else {
                    problems.push(format!("unknown verb `{written}` in the object `{id}`"));
                }
            }
            self.allowed.insert(id.clone(), allowed);
        }

        for Section { title, text } in std::mem::take(&mut self.sections) {
            let understood = self.understand(&title, scene, objects, vocabulary);
            let problem = match understood {
                Err(problem) => problem,
                Ok(_) if text.is_empty() => "has no text".to_owned(),
                Ok(deed) if self.texts.contains_key(&deed) => "is repeated".to_owned(),
                Ok(deed) => {
                    self.texts.insert(deed, text);
                    continue;
                }
            };
            problems.push(format!("the section `{title}` {problem}"));
        }

        for (id, object, written, verb) in listed {
            let has_text = |deed: &Deed| deed.object == *id && deed.verb == verb;
            if !object.answers(verb) && !self.texts.keys().any(has_text) {
                problems.push(format!(
                    "`{written}` does nothing with `{id}`: add a section with its text, or an \
                     action to the object"
                ));
            }
        }
        problems
    }

    fn understand(
        &self,
        title: &str,
        scene: &SceneObjects,
        objects: &BTreeMap<String, Object>,
        vocabulary: &Vocabulary,
    ) -> Result<Deed, String> {
        let (verb, rest) = title.split_once(' ').unwrap_or((title, ""));
        if !is_about_objects(vocabulary, verb) {
            return Err("does not begin with a known verb".to_owned());
        }
        let deed = match find_objects(rest.trim(), objects)? {
            (id, None) => Deed {
                object: id.to_owned(),
                verb: objects[id].meaning(verb).to_owned(),
                with: None,
            },
            (first, Some(second)) => {
                let (object, verb, with) = [(second, first), (first, second)]
                    .into_iter()
                    .map(|(object, with)| (object, objects[object].meaning(verb), with))
                    .find(|(object, verb, with)| {
                        let mut actions = objects[*object].actions.iter();
                        actions.any(|a| a.verb == *verb && a.with.as_deref() == Some(*with))
                    })
                    .ok_or("matches no action of its objects")?;
                Deed {
                    object: object.to_owned(),
                    verb: verb.to_owned(),
                    with: Some(with.to_owned()),
                }
            }
        };
        if !scene.ids.contains(&deed.object) {
            return Err(format!(
                "is about `{}`, which is not in this scene",
                deed.object
            ));
        }
        if !self.allows(&deed.object, &deed.verb) {
            return Err(format!(
                "uses a verb that is not in the list of `{}`",
                deed.object
            ));
        }
        Ok(deed)
    }
}

/// Whether `verb` is the key of a verb that can be used with an object.
fn is_about_objects(vocabulary: &Vocabulary, verb: &str) -> bool {
    vocabulary.knows_verb(verb)
        && !PROGRAM_VERBS.contains(&verb)
        && !matches!(verb, "go" | "inventory")
}

/// The one or two objects whose ids make up `written`. An id may have spaces.
fn find_objects<'a>(
    written: &'a str,
    objects: &BTreeMap<String, Object>,
) -> Result<(&'a str, Option<&'a str>), String> {
    let exists = |id: &str| objects.contains_key(id);
    if exists(written) {
        return Ok((written, None));
    }
    let pair = written
        .match_indices(' ')
        .map(|(position, _)| (&written[..position], written[position..].trim_start()))
        .find(|(first, second)| exists(first) && exists(second));
    if let Some((first, second)) = pair {
        return Ok((first, Some(second)));
    }
    Err(match written.split(' ').find(|word| !exists(word)) {
        Some(unknown) if !unknown.is_empty() => format!("names an unknown object: `{unknown}`"),
        _ => "must name one or two objects".to_owned(),
    })
}
