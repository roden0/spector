//! Creates and changes the files of a game, for tools that help to write one.
//!
//! Each change reads the file again, touches only what it is about, and is not saved unless
//! the engine still understands the result.

mod json;
mod rules;
mod yaml;

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use crate::game::{Direction, Game, Object, Scene, Text};
use crate::loader::{self, OBJECT_TEXTS, Problem, SETTINGS, START, split_front_matter};
use crate::rules::{Section, split_sections};
use crate::vocabulary::{Vocabulary, keys};
pub use rules::{Changes, FactUse};
use yaml::{Yaml, quote};

const VOCABULARY: &str = "config/vocabulary.json";

/// Why a change was not saved.
#[derive(Debug)]
pub enum EditError {
    Io(io::Error),
    /// The file has something that only its author can change.
    ByHand {
        file: String,
    },
    /// A scene still has a section about the object.
    HasSection {
        file: String,
        title: String,
    },
    /// There is already a game in the folder.
    GameExists,
}

impl fmt::Display for EditError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            EditError::Io(error) => error.fmt(f),
            EditError::ByHand { file } => write!(f, "{file} has to be changed by hand"),
            EditError::HasSection { file, title } => {
                write!(f, "{file} still has the section `{title}`")
            }
            EditError::GameExists => f.write_str("there is already a game in this folder"),
        }
    }
}

impl std::error::Error for EditError {}

impl From<io::Error> for EditError {
    fn from(error: io::Error) -> Self {
        EditError::Io(error)
    }
}

type Edited<T = ()> = Result<T, EditError>;

/// Whether the player can take an object.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Carry {
    No,
    Yes,
    /// It is clothing, so it can also be put on.
    Wear,
}

/// What an object says when a verb is used with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reply {
    /// The object has nothing for the verb.
    Nothing,
    Says(String),
    /// Several actions, or one that needs a second object. They are changed by hand.
    ByHand,
}

/// Everything in a game folder, even while the game is unfinished or has mistakes.
pub struct Project {
    folder: PathBuf,
    pub title: String,
    /// Code of the language, such as `es`.
    pub language: String,
    /// By id.
    pub scenes: BTreeMap<String, Scene>,
    /// By id. Their texts are complete, wherever they are written.
    pub objects: BTreeMap<String, Object>,
    /// The game, if it can be played.
    pub game: Option<Game>,
    pub errors: Vec<Problem>,
    pub warnings: Vec<Problem>,
    vocabulary: Vocabulary,
    /// The file of each scene and object, by id.
    scene_files: BTreeMap<String, String>,
    object_files: BTreeMap<String, String>,
}

/// Creates the folder of a game with nothing but its settings.
pub fn create_game(folder: &Path, title: &str, author: &str, language: &str) -> Edited {
    if folder.join(SETTINGS).exists() {
        return Err(EditError::GameExists);
    }
    for inside in ["scenes", "objects", "images"] {
        fs::create_dir_all(folder.join(inside))?;
    }
    let mut settings = Map::new();
    settings.insert("title".to_owned(), title.into());
    if !author.is_empty() {
        settings.insert("author".to_owned(), author.into());
    }
    settings.insert("version".to_owned(), "0.1".into());
    settings.insert("language".to_owned(), language.into());
    write(folder, SETTINGS, &json::format(&Value::Object(settings)))
}

impl Project {
    /// Reads the folder. Fails only if the settings of the game cannot be used.
    pub fn open(folder: &Path) -> Result<Self, Vec<Problem>> {
        let draft = loader::draft(folder)?;
        let (game, errors, warnings) = match loader::load(folder) {
            Ok(loaded) => (Some(loaded.game), Vec::new(), loaded.warnings),
            Err(errors) => (None, errors, Vec::new()),
        };
        let mut project = Project {
            folder: folder.to_owned(),
            title: draft.settings.title,
            language: draft.settings.language,
            scenes: BTreeMap::new(),
            objects: BTreeMap::new(),
            game,
            errors,
            warnings,
            vocabulary: draft.vocabulary,
            scene_files: BTreeMap::new(),
            object_files: BTreeMap::new(),
        };
        for (id, (file, scene)) in draft.scenes {
            project.scene_files.insert(id.clone(), file);
            project.scenes.insert(id, scene);
        }
        for (id, (file, object)) in draft.objects {
            project.object_files.insert(id.clone(), file);
            project.objects.insert(id, object);
        }
        Ok(project)
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// Id of the first scene, once it exists.
    pub fn start(&self) -> Option<&str> {
        let mut files = self.scene_files.iter();
        files
            .find(|(_, file)| *file == START)
            .map(|(id, _)| id.as_str())
    }

    pub fn scene_file(&self, id: &str) -> &str {
        self.scene_files.get(id).map_or("", String::as_str)
    }

    pub fn object_file(&self, id: &str) -> &str {
        self.object_files.get(id).map_or("", String::as_str)
    }

    pub fn direction_name(&self, direction: Direction) -> &str {
        self.vocabulary.direction_name(direction)
    }

    /// The verbs an object can answer to, by their words: each key with the word to show.
    /// Those that the engine carries out by itself are left out.
    pub fn verbs(&self) -> Vec<(&str, &str)> {
        self.vocabulary.verbs_for_objects()
    }

    /// Whether a scene has a text of its own for looking at an object.
    pub fn is_described_in_a_scene(&self, object: &str) -> bool {
        let is_look = |section: &Section| {
            let verb = section.title.strip_suffix(object).map(str::trim_end);
            matches!(verb, Some("look" | "examine"))
        };
        let mut scenes = self.scenes.values();
        scenes.any(|scene| scene.rules.sections.iter().any(is_look))
    }

    pub fn reply(&self, object: &str, verb: &str) -> Reply {
        let Some(object) = self.objects.get(object) else {
            return Reply::Nothing;
        };
        let mut actions = object.actions.iter().filter(|action| action.verb == verb);
        match (actions.next(), actions.next()) {
            (None, _) => Reply::Nothing,
            (Some(action), None) if action.with.is_none() => {
                let say = action.say.as_deref().unwrap_or_default();
                Reply::Says(say.to_owned())
            }
            _ => Reply::ByHand,
        }
    }

    /// Creates the first scene of the game.
    pub fn add_start(&self, title: &str) -> Edited {
        self.write_new_scene(START, title)
    }

    /// Creates a scene without text yet, and returns its id.
    pub fn add_scene(&self, title: &str) -> Edited<String> {
        let id = self.free_id(title, "scenes", "md", |id| self.scenes.contains_key(id));
        self.write_new_scene(&format!("scenes/{id}.md"), title)?;
        Ok(id)
    }

    fn write_new_scene(&self, file: &str, title: &str) -> Edited {
        // It may be there with mistakes that do not let the engine read it.
        if self.folder.join(file).exists() {
            return Err(EditError::ByHand {
                file: file.to_owned(),
            });
        }
        let source = format!("---\ntitle: {}\n---\n", quote(title));
        write(&self.folder, file, &source)
    }

    pub fn set_scene_title(&self, scene: &str, title: &str) -> Edited {
        self.edit_front_matter(
            scene,
            |yaml| yaml.set(&["title"], &quote(title)),
            |scene| scene.title == title,
        )
    }

    /// Replaces the text of the scene, not its sections.
    pub fn set_scene_text(&self, scene: &str, text: &str) -> Edited {
        let text = text.trim();
        self.edit_scene(
            scene,
            |front_matter, body| {
                let sections = sections_start(body);
                let mut new = format!("---\n{front_matter}---\n");
                if !text.is_empty() {
                    new += &format!("\n{text}\n");
                }
                if sections < body.len() {
                    new += "\n";
                    new += &body[sections..];
                }
                new
            },
            |scene| scene.text == text,
        )
    }

    /// The file inside `images/` that a scene shows: the one its author chose, which may not
    /// exist, or else the one with its name.
    pub fn image(&self, scene: &str) -> Option<String> {
        let found = self.scenes.get(scene)?;
        let images = loader::images_of(&self.folder, self.scene_file(scene), found);
        images.into_iter().next()
    }

    /// The name of the image that a scene has by default, without its ending.
    pub fn image_stem(&self, scene: &str) -> String {
        loader::image_stem(self.scene_file(scene))
    }

    /// Makes an exit lead to `to`. If it was there, it keeps its conditions.
    pub fn set_exit(&self, scene: &str, direction: Direction, to: &str) -> Edited {
        let key = key_of(direction);
        self.edit_front_matter(
            scene,
            |yaml| {
                let is_full = yaml
                    .value(&["exits", &key])
                    .is_some_and(|value| value.is_mapping());
                if is_full {
                    yaml.set(&["exits", &key, "to"], &quote(to));
                } else {
                    yaml.set(&["exits", &key], &quote(to));
                }
            },
            |scene| {
                let exit = scene.exits.get(&direction);
                exit.is_some_and(|exit| exit.to == to)
            },
        )
    }

    pub fn remove_exit(&self, scene: &str, direction: Direction) -> Edited {
        self.edit_front_matter(
            scene,
            |yaml| yaml.remove(&["exits", &key_of(direction)]),
            |scene| !scene.exits.contains_key(&direction),
        )
    }

    /// Creates an object, puts it in a scene and returns its id.
    pub fn add_object(&self, scene: &str, name: &str) -> Edited<String> {
        let id = self.free_id(name, "objects", "json", |id| self.objects.contains_key(id));
        let object = json!({ "name": name });
        write(
            &self.folder,
            &format!("objects/{id}.json"),
            &json::format(&object),
        )?;
        self.place_object(scene, &id)?;
        Ok(id)
    }

    /// Puts an object that already exists in a scene.
    pub fn place_object(&self, scene: &str, object: &str) -> Edited {
        self.edit_front_matter(
            scene,
            |yaml| yaml.add("objects", object),
            |scene| scene.objects.ids.iter().any(|id| id == object),
        )
    }

    /// Takes an object out of a scene. Its file stays.
    pub fn remove_object(&self, scene: &str, object: &str) -> Edited {
        let sections = self.scenes.get(scene).map(|scene| &scene.rules.sections);
        let is_about = |section: &&Section| {
            let mut words = section.title.split(' ').skip(1);
            words.any(|word| word == object)
        };
        if let Some(section) = sections.into_iter().flatten().find(is_about) {
            return Err(EditError::HasSection {
                file: self.scene_file(scene).to_owned(),
                title: section.title.clone(),
            });
        }
        self.edit_front_matter(
            scene,
            |yaml| yaml.take_out("objects", object),
            |scene| !scene.objects.ids.iter().any(|id| id == object),
        )
    }

    pub fn set_object_name(&self, object: &str, name: &str) -> Edited {
        self.edit_object(object, |fields| {
            fields.insert("name".to_owned(), name.into());
        })
    }

    pub fn set_object_aliases(&self, object: &str, aliases: &[String]) -> Edited {
        self.edit_object(object, |fields| {
            set_or_remove(fields, "aliases", aliases.into(), aliases.is_empty());
        })
    }

    pub fn set_carry(&self, object: &str, carry: Carry) -> Edited {
        self.edit_object(object, |fields| {
            // Whatever is wearable is portable too, so one key is enough.
            set_or_remove(fields, "portable", true.into(), carry != Carry::Yes);
            set_or_remove(fields, "wearable", true.into(), carry != Carry::Wear);
        })
    }

    pub fn set_object_description(&self, object: &str, text: &str) -> Edited {
        self.set_object_text(object, "description", "look", text)
    }

    /// The text that is added to the scene while the object is in its place.
    pub fn set_in_scene(&self, object: &str, text: &str) -> Edited {
        self.set_object_text(object, "in_scene", "find", text)
    }

    fn set_object_text(&self, object: &str, key: &str, title: &str, text: &str) -> Edited {
        let title = format!("{title} {object}");
        let current = self.object_fields(object)?.remove(key);
        let new = self.store_text(current, &title, text)?;
        self.edit_object(object, |fields| {
            set_or_remove(fields, key, new, text.is_empty());
        })
    }

    /// Sets what an object says when a verb is used with it. With no text, the action is
    /// removed unless it also does something else.
    pub fn set_reply(&self, scene: &str, object: &str, verb: &str, text: &str) -> Edited {
        let reply = self.reply(object, verb);
        if reply == Reply::ByHand {
            return Err(EditError::ByHand {
                file: self.object_file(object).to_owned(),
            });
        }
        if reply == Reply::Nothing && text.is_empty() {
            return Ok(());
        }
        let is_it = |action: &Value| action["verb"] == verb;
        let fields = self.object_fields(object)?;
        let action = fields
            .get("actions")
            .and_then(Value::as_array)
            .and_then(|actions| actions.iter().find(|action| is_it(action)));
        let current = action.and_then(|action| action.get("say")).cloned();
        let new = self.store_text(current, &format!("{verb} {object}"), text)?;
        self.edit_object(object, |fields| {
            let actions = fields.entry("actions").or_insert_with(|| json!([]));
            let Some(actions) = actions.as_array_mut() else {
                return;
            };
            if let Some(index) = actions.iter().position(is_it) {
                if let Some(action) = actions[index].as_object_mut() {
                    set_or_remove(action, "say", new, text.is_empty());
                    if action.len() == 1 {
                        actions.remove(index);
                    }
                }
            } else {
                actions.push(json!({ "verb": verb, "say": new }));
            }
            if actions.is_empty() {
                fields.shift_remove("actions");
            }
        })?;
        self.allow_verb(scene, object, verb, !text.is_empty())
    }

    /// Keeps the list of verbs that a scene may have for an object up to date.
    fn allow_verb(&self, scene: &str, object: &str, verb: &str, is_allowed: bool) -> Edited {
        let listed = self
            .scenes
            .get(scene)
            .and_then(|scene| scene.objects.verbs.get(object));
        let Some(listed) = listed else { return Ok(()) };
        if !is_allowed || listed.iter().any(|other| other == verb) {
            return Ok(());
        }
        let mut verbs: Vec<String> = listed.iter().map(|verb| quote(verb)).collect();
        verbs.push(quote(verb));
        self.edit_front_matter(
            scene,
            |yaml| yaml.set(&["objects", object], &format!("[{}]", verbs.join(", "))),
            |scene| scene.objects.verbs.contains_key(object),
        )
    }

    /// Finds the verb that the player would type as `phrase`, or adds it to the game.
    /// Returns its key, or `None` if the words cannot be a verb with an object.
    pub fn add_verb(&self, phrase: &str) -> Edited<Option<String>> {
        let typed = keys(phrase);
        if typed.is_empty() || self.vocabulary.direction(&typed).is_some() {
            return Ok(None);
        }
        if let Some((verb, length)) = self.vocabulary.verb(&typed)
            && length == typed.len()
        {
            let is_for_objects = self.verbs().iter().any(|(key, _)| *key == verb);
            return Ok(is_for_objects.then(|| verb.to_owned()));
        }
        let base = typed.join("-");
        let key = first_free(&base, |key| self.vocabulary.knows_verb(key));
        let by_hand = || EditError::ByHand {
            file: VOCABULARY.to_owned(),
        };
        let mut vocabulary = if self.folder.join(VOCABULARY).exists() {
            let source = File::read(&self.folder, VOCABULARY)?.text;
            serde_json::from_str(&source).map_err(|_| by_hand())?
        } else {
            fs::create_dir_all(self.folder.join("config"))?;
            json!({})
        };
        let verbs = vocabulary
            .as_object_mut()
            .map(|fields| fields.entry("verbs").or_insert_with(|| json!({})))
            .and_then(Value::as_object_mut)
            .ok_or_else(by_hand)?;
        verbs.insert(key.clone(), json!([phrase.trim()]));
        write(&self.folder, VOCABULARY, &json::format(&vocabulary))?;
        Ok(Some(key))
    }

    /// Prepares a text to be a value of an object. Long ones go to `objects/OBJECTS.md`,
    /// and so do those that were there already.
    fn store_text(&self, current: Option<Value>, title: &str, text: &str) -> Edited<Value> {
        let current = current.and_then(|value| serde_json::from_value(value).ok());
        let title = match current {
            _ if text.is_empty() => return Ok(Value::Null),
            Some(Text::Section { section }) => section,
            _ if !text.contains('\n') => return Ok(text.into()),
            _ => title.to_owned(),
        };
        let mut file = if self.folder.join(OBJECT_TEXTS).exists() {
            File::read(&self.folder, OBJECT_TEXTS)?
        } else {
            File::default()
        };
        file.text = set_section(&file.text, &title, text);
        let (_, sections) = split_sections(&file.text);
        if !sections.iter().any(|s| s.title == title && s.text == text) {
            return Err(EditError::ByHand {
                file: OBJECT_TEXTS.to_owned(),
            });
        }
        file.write(&self.folder, OBJECT_TEXTS)?;
        Ok(json!({ "section": title }))
    }

    fn object_fields(&self, object: &str) -> Edited<Map<String, Value>> {
        let file = self.object_file(object);
        let source = File::read(&self.folder, file)?.text;
        serde_json::from_str(&source).map_err(|_| EditError::ByHand {
            file: file.to_owned(),
        })
    }

    fn edit_object(&self, object: &str, change: impl FnOnce(&mut Map<String, Value>)) -> Edited {
        let mut fields = self.object_fields(object)?;
        change(&mut fields);
        let name = self.object_file(object);
        let mut file = File::read(&self.folder, name)?;
        file.text = json::format(&Value::Object(fields));
        if loader::parse_object(&file.text).is_err() {
            return Err(EditError::ByHand {
                file: name.to_owned(),
            });
        }
        file.write(&self.folder, name)
    }

    fn edit_front_matter(
        &self,
        scene: &str,
        change: impl FnOnce(&mut Yaml),
        is_done: impl Fn(&Scene) -> bool,
    ) -> Edited {
        self.edit_scene(
            scene,
            |front_matter, body| {
                let mut yaml = Yaml::new(front_matter);
                change(&mut yaml);
                format!("---\n{}---\n{body}", yaml.into_source())
            },
            is_done,
        )
    }

    /// `change` takes the front matter and the rest of the file, and returns all of it.
    fn edit_scene(
        &self,
        scene: &str,
        change: impl FnOnce(&str, &str) -> String,
        is_done: impl Fn(&Scene) -> bool,
    ) -> Edited {
        let name = self.scene_file(scene);
        let by_hand = || EditError::ByHand {
            file: name.to_owned(),
        };
        let mut file = File::read(&self.folder, name)?;
        let before = loader::parse_scene(&file.text).map_err(|_| by_hand())?;
        let (front_matter, body) = split_front_matter(&file.text).map_err(|_| by_hand())?;
        file.text = change(front_matter, body);
        let after = loader::parse_scene(&file.text).map_err(|_| by_hand())?;
        if !is_done(&after) || after.rules.sections != before.rules.sections {
            return Err(by_hand());
        }
        file.write(&self.folder, name)
    }

    /// An id made with the words that matter in `name`, that no file uses yet.
    fn free_id(
        &self,
        name: &str,
        folder: &str,
        extension: &str,
        is_used: impl Fn(&str) -> bool,
    ) -> String {
        let all = keys(name);
        let mut words = self.vocabulary.significant(&all);
        if words.is_empty() {
            words = all;
        }
        let ascii = |word: &String| -> String {
            word.chars().filter(char::is_ascii_alphanumeric).collect()
        };
        let words: Vec<String> = words.iter().map(ascii).filter(|w| !w.is_empty()).collect();
        let base = if words.is_empty() {
            folder.trim_end_matches('s').to_owned()
        } else {
            words.join("-")
        };
        first_free(&base, |id| {
            let file = format!("{folder}/{id}.{extension}");
            is_used(id)
                || is_reserved(id)
                // Some systems do not tell capital letters apart.
                || file.eq_ignore_ascii_case(OBJECT_TEXTS)
                || self.folder.join(file).exists()
        })
    }
}

/// `base`, or else `base-2`, `base-3`...
fn first_free(base: &str, is_used: impl Fn(&str) -> bool) -> String {
    let numbered = (2..).map(|number| format!("{base}-{number}"));
    std::iter::once(base.to_owned())
        .chain(numbered)
        .find(|id| !is_used(id))
        .expect("there are endless numbers")
}

/// Names that Windows does not allow for files.
fn is_reserved(id: &str) -> bool {
    let is_port = |name: &str| {
        let number = id.strip_prefix(name).unwrap_or_default();
        number.len() == 1 && number.chars().all(|c| c.is_ascii_digit())
    };
    matches!(id, "con" | "prn" | "aux" | "nul") || is_port("com") || is_port("lpt")
}

fn key_of(direction: Direction) -> String {
    format!("{direction:?}").to_lowercase()
}

fn set_or_remove(fields: &mut Map<String, Value>, key: &str, value: Value, is_empty: bool) {
    if is_empty {
        fields.shift_remove(key);
    } else {
        fields.insert(key.to_owned(), value);
    }
}

/// Where the first section of a markdown text begins, or its end if it has none.
fn sections_start(body: &str) -> usize {
    let mut offset = 0;
    for line in body.split_inclusive('\n') {
        if line.starts_with("## ") {
            return offset;
        }
        offset += line.len();
    }
    body.len()
}

/// Replaces the text of a section, or adds it at the end.
fn set_section(source: &str, title: &str, text: &str) -> String {
    let mut new = String::new();
    let mut is_inside = false;
    let mut is_found = false;
    for line in source.split_inclusive('\n') {
        if let Some(other) = line.strip_prefix("## ") {
            is_inside = other.trim() == title;
            if is_inside {
                is_found = true;
                new += &format!("## {title}\n\n{text}\n\n");
            }
        }
        if !is_inside {
            new += line;
        }
    }
    if !is_found {
        let before = new.trim_end();
        let space = if before.is_empty() { "" } else { "\n\n" };
        new = format!("{before}{space}## {title}\n\n{text}\n");
    }
    new.trim_end().to_owned() + "\n"
}

/// A text file that is written back with the line ends it had.
#[derive(Default)]
struct File {
    text: String,
    has_mark: bool,
    has_crlf: bool,
}

impl File {
    fn read(folder: &Path, name: &str) -> io::Result<File> {
        let source = fs::read_to_string(folder.join(name))?;
        let text = source.trim_start_matches('\u{feff}');
        Ok(File {
            has_mark: text.len() < source.len(),
            has_crlf: text.contains("\r\n"),
            text: text.replace("\r\n", "\n"),
        })
    }

    fn write(&self, folder: &Path, name: &str) -> Edited {
        let mut text = self.text.clone();
        if self.has_crlf {
            text = text.replace('\n', "\r\n");
        }
        if self.has_mark {
            text.insert(0, '\u{feff}');
        }
        write(folder, name, &text)
    }
}

/// Saves a file in one step, so that it is never left half written.
fn write(folder: &Path, name: &str, text: &str) -> Edited {
    let path = folder.join(name);
    let temporary = path.with_extension("tmp");
    fs::write(&temporary, text)?;
    fs::rename(&temporary, &path)?;
    Ok(())
}
