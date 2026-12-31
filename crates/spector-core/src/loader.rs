//! Reads a game folder and reports everything wrong with it at once.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use crate::condition::Condition;
use crate::display::{Display, DisplayChanges};
use crate::game::{Game, Object, Scene, Settings, Text};
use crate::messages::{Messages, customize};
use crate::rules::{Section, split_sections};
use crate::vocabulary::{LanguageSource, Vocabulary, VocabularySource, built_in_language};

pub(crate) const SETTINGS: &str = "game.json";
pub(crate) const START: &str = "scenes/start.md";
/// Long texts of the objects.
pub(crate) const OBJECT_TEXTS: &str = "objects/OBJECTS.md";

/// The first ones are preferred.
const IMAGE_EXTENSIONS: [&str; 3] = ["png", "jpg", "jpeg"];

/// A mistake in a game folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    /// Path inside the game folder.
    pub file: String,
    pub message: String,
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.file, self.message)
    }
}

#[derive(Debug)]
pub struct Loaded {
    pub game: Game,
    /// Mistakes that do not prevent playing.
    pub warnings: Vec<Problem>,
}

/// Loads the game in `folder`, or returns every error found.
pub fn load(folder: &Path) -> Result<Loaded, Vec<Problem>> {
    let mut loader = Loader {
        folder,
        errors: Vec::new(),
        warnings: Vec::new(),
    };
    match loader.game() {
        Some(game) if loader.errors.is_empty() => Ok(Loaded {
            game,
            warnings: loader.warnings,
        }),
        _ => Err(loader.errors),
    }
}

/// The parts of a game that can be read, although others may be missing or wrong.
pub(crate) struct Draft {
    pub settings: Settings,
    pub vocabulary: Vocabulary,
    pub scenes: Documents<Scene>,
    pub objects: Documents<Object>,
}

/// Reads what it can of the game in `folder`. Fails only without its settings or language.
pub(crate) fn draft(folder: &Path) -> Result<Draft, Vec<Problem>> {
    let mut loader = Loader {
        folder,
        errors: Vec::new(),
        warnings: Vec::new(),
    };
    let settings: Option<Settings> = loader.json(SETTINGS);
    let language = settings.as_ref().and_then(|s| loader.language(&s.language));
    let (Some(settings), Some(language)) = (settings, language) else {
        return Err(loader.errors);
    };
    let words: VocabularySource = loader.optional_json("config/vocabulary.json");
    let mut objects = loader.documents();
    loader.fill_object_texts(&mut objects);
    Ok(Draft {
        settings,
        vocabulary: Vocabulary::new(&language, &words),
        scenes: loader.documents(),
        objects,
    })
}

pub(crate) fn parse_scene(source: &str) -> Result<Scene, String> {
    Scene::parse(source)
}

pub(crate) fn parse_object(source: &str) -> Result<Object, String> {
    Object::parse(source)
}

/// Something with a file of its own.
trait Document: Clone {
    const FOLDER: &str;
    const EXTENSION: &str;

    fn parse(source: &str) -> Result<Self, String>;
    fn id(&mut self) -> &mut String;
}

impl Document for Scene {
    const FOLDER: &str = "scenes";
    const EXTENSION: &str = "md";

    fn parse(source: &str) -> Result<Self, String> {
        let (front_matter, text) = split_front_matter(source)?;
        let mut scene: Scene =
            serde_yaml_ng::from_str(front_matter).map_err(|error| error.to_string())?;
        (scene.text, scene.rules.sections) = split_sections(text);
        Ok(scene)
    }

    fn id(&mut self) -> &mut String {
        &mut self.id
    }
}

impl Document for Object {
    const FOLDER: &str = "objects";
    const EXTENSION: &str = "json";

    fn parse(source: &str) -> Result<Self, String> {
        let mut object: Object = serde_json::from_str(source).map_err(|error| error.to_string())?;
        object.portable |= object.wearable;
        Ok(object)
    }

    fn id(&mut self) -> &mut String {
        &mut self.id
    }
}

/// Documents by id, each with the file it came from.
pub(crate) type Documents<T> = BTreeMap<String, (String, T)>;

fn contents<T: Clone>(documents: &Documents<T>) -> BTreeMap<String, T> {
    documents
        .iter()
        .map(|(id, (_, document))| (id.clone(), document.clone()))
        .collect()
}

struct Loader<'a> {
    folder: &'a Path,
    errors: Vec<Problem>,
    warnings: Vec<Problem>,
}

impl Loader<'_> {
    fn game(&mut self) -> Option<Game> {
        let settings: Option<Settings> = self.json(SETTINGS);
        let vocabulary: VocabularySource = self.optional_json("config/vocabulary.json");
        let display: DisplayChanges = self.optional_json("config/display.json");
        let custom_messages: Map<String, Value> = self.optional_json("config/messages.json");
        let mut scenes: Documents<Scene> = self.documents();
        self.fill_images(&mut scenes);
        let mut objects: Documents<Object> = self.documents();
        let settings = settings?;
        let language = self.language(&settings.language)?;
        let messages = self.messages(&settings.language, &language, custom_messages)?;
        // Broken files would make every reference to them look wrong too.
        if !self.errors.is_empty() {
            return None;
        }
        let Some((start, _)) = scenes.iter().find(|(_, (file, _))| file == START) else {
            self.error(
                START,
                "this file is missing; it is the first scene of the game",
            );
            return None;
        };
        self.fill_object_texts(&mut objects);
        let mut game = Game {
            vocabulary: Vocabulary::new(&language, &vocabulary),
            messages: Arc::new(messages),
            settings,
            start: start.clone(),
            display: Display::default().with(&display),
            scenes: contents(&scenes),
            objects: contents(&objects),
        };
        for (id, scene) in &mut game.scenes {
            let rules = &mut scene.rules;
            for problem in rules.resolve(&scene.objects, &game.objects, &game.vocabulary) {
                self.error(&scenes[id].0, problem);
            }
        }
        self.check(&game, &scenes, &objects);
        Some(game)
    }

    fn error(&mut self, file: &str, message: impl Into<String>) {
        self.errors.push(Problem {
            file: file.to_owned(),
            message: message.into(),
        });
    }

    fn warn(&mut self, file: &str, message: impl Into<String>) {
        self.warnings.push(Problem {
            file: file.to_owned(),
            message: message.into(),
        });
    }

    fn read(&mut self, file: &str) -> Option<String> {
        match fs::read_to_string(self.folder.join(file)) {
            // Editors on Windows may add a byte order mark and CRLF line ends.
            Ok(text) => Some(text.trim_start_matches('\u{feff}').replace("\r\n", "\n")),
            Err(error) => {
                self.error(file, format!("cannot be read: {error}"));
                None
            }
        }
    }

    fn json<T: DeserializeOwned>(&mut self, file: &str) -> Option<T> {
        let source = self.read(file)?;
        serde_json::from_str(&source)
            .map_err(|error| self.error(file, error.to_string()))
            .ok()
    }

    fn optional_json<T: DeserializeOwned + Default>(&mut self, file: &str) -> T {
        if self.folder.join(file).exists() {
            self.json(file).unwrap_or_default()
        } else {
            T::default()
        }
    }

    /// A language of the game itself, or else one that comes with the engine.
    fn language(&mut self, code: &str) -> Option<LanguageSource> {
        let file = format!("config/languages/{code}.json");
        if !code.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
            self.error(SETTINGS, format!("`{code}` is not a language code"));
            return None;
        }
        if self.folder.join(&file).exists() {
            let language: LanguageSource = self.json(&file)?;
            for problem in language.problems() {
                self.error(&file, problem);
            }
            return Some(language);
        }
        let Some(source) = built_in_language(code) else {
            let message = format!("there is no language `{code}`; add it in {file}");
            self.error(SETTINGS, message);
            return None;
        };
        Some(serde_json::from_str(source).expect("built-in languages are valid"))
    }

    fn messages(
        &mut self,
        code: &str,
        language: &LanguageSource,
        custom: Map<String, Value>,
    ) -> Option<Messages> {
        let mut messages = language.messages.clone();
        for problem in customize(&mut messages, custom) {
            self.error("config/messages.json", problem);
        }
        serde_json::from_value(Value::Object(messages))
            .map_err(|error| {
                self.error(&format!("config/languages/{code}.json"), error.to_string());
            })
            .ok()
    }

    /// Replaces the references to sections of `objects/OBJECTS.md` with their texts.
    fn fill_object_texts(&mut self, objects: &mut Documents<Object>) {
        let source = if self.folder.join(OBJECT_TEXTS).exists() {
            self.read(OBJECT_TEXTS).unwrap_or_default()
        } else {
            String::new()
        };
        // Each text by its title, and whether an object uses it.
        let mut texts: BTreeMap<String, (String, bool)> = BTreeMap::new();
        for Section { title, text } in split_sections(&source).1 {
            if text.is_empty() {
                self.error(OBJECT_TEXTS, format!("the section `{title}` has no text"));
            }
            if texts.contains_key(&title) {
                self.error(OBJECT_TEXTS, format!("the section `{title}` is repeated"));
            }
            texts.insert(title, (text, false));
        }
        for (file, object) in objects.values_mut() {
            for text in object.texts_mut() {
                let Text::Section { section } = text else {
                    continue;
                };
                if let Some((found, used)) = texts.get_mut(section) {
                    *used = true;
                    *text = Text::Written(found.clone());
                } else {
                    let message = format!("there is no section `{section}` in {OBJECT_TEXTS}");
                    self.error(file, message);
                }
            }
        }
        for (title, (_, used)) in texts {
            if !used {
                let message = format!("no object uses the section `{title}`");
                self.warn(OBJECT_TEXTS, message);
            }
        }
    }

    /// Gives each scene the image with its name, unless its author chose another.
    fn fill_images(&mut self, scenes: &mut Documents<Scene>) {
        for (file, scene) in scenes.values_mut() {
            let mut images = images_of(self.folder, file, scene);
            if let [first, second, ..] = &images[..] {
                let message = format!(
                    "both `images/{first}` and `images/{second}` have the name of this scene; \
                     the first one is used"
                );
                self.warn(file, message);
            }
            if !images.is_empty() {
                scene.image = Some(images.swap_remove(0));
            }
        }
    }

    fn documents<T: Document>(&mut self) -> Documents<T> {
        let mut documents: Documents<T> = BTreeMap::new();
        for path in self.files(T::FOLDER, T::EXTENSION) {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let file = format!("{}/{name}", T::FOLDER);
            let Some(source) = self.read(&file) else {
                continue;
            };
            let mut document = match T::parse(&source) {
                Ok(document) => document,
                Err(message) => {
                    self.error(&file, message);
                    continue;
                }
            };
            if document.id().is_empty() {
                let stem = path.file_stem().unwrap_or_default();
                *document.id() = stem.to_string_lossy().into_owned();
            }
            let id = document.id().clone();
            if let Some((other, _)) = documents.get(&id) {
                let message = format!("id `{id}` is already used in {other}");
                self.error(&file, message);
            } else {
                documents.insert(id, (file, document));
            }
        }
        documents
    }

    fn files(&mut self, folder: &str, extension: &str) -> Vec<PathBuf> {
        let path = self.folder.join(folder);
        // A game without objects needs no `objects` folder.
        if !path.exists() {
            return Vec::new();
        }
        match fs::read_dir(path) {
            Ok(entries) => {
                let mut files: Vec<PathBuf> = entries
                    .flatten()
                    .map(|entry| entry.path())
                    .filter(|path| path.extension().is_some_and(|e| e == extension))
                    .collect();
                files.sort();
                files
            }
            Err(error) => {
                self.error(folder, format!("cannot be read: {error}"));
                Vec::new()
            }
        }
    }

    fn check(&mut self, game: &Game, scenes: &Documents<Scene>, objects: &Documents<Object>) {
        for id in &game.settings.inventory {
            self.check_object(game, SETTINGS, id);
        }
        if !game.settings.input.commands && !game.settings.input.options {
            self.error(SETTINGS, "`input` turns off both commands and options");
        }
        for (file, scene) in scenes.values() {
            for exit in scene.exits.values() {
                self.check_scene(game, file, &exit.to);
                self.check_condition(game, file, exit.when.as_ref());
            }
            for id in &scene.objects.ids {
                self.check_object(game, file, id);
            }
            if let Some(image) = &scene.image {
                self.check_image(file, image);
            }
        }
        for (file, object) in objects.values() {
            self.check_condition(game, file, object.when.as_ref());
            for action in &object.actions {
                if !game.vocabulary.knows_verb(&action.verb) {
                    let message = format!(
                        "unknown verb `{}`; add it to config/vocabulary.json",
                        action.verb
                    );
                    self.error(file, message);
                }
                self.check_condition(game, file, action.when.as_ref());
                for id in action.with.iter().chain(&action.give).chain(&action.remove) {
                    self.check_object(game, file, id);
                }
                if let Some(scene) = &action.goto {
                    self.check_scene(game, file, scene);
                }
            }
        }
        if self.errors.is_empty() {
            self.check_reachable(game, scenes);
        }
    }

    fn check_scene(&mut self, game: &Game, file: &str, id: &str) {
        if !game.scenes.contains_key(id) {
            self.error(file, missing("scene", id));
        }
    }

    fn check_object(&mut self, game: &Game, file: &str, id: &str) {
        if !game.objects.contains_key(id) {
            self.error(file, missing("object", id));
        }
    }

    fn check_image(&mut self, file: &str, image: &str) {
        let inside = Path::new(image)
            .components()
            .all(|part| matches!(part, Component::Normal(_)));
        if !inside {
            self.error(
                file,
                format!("the image `{image}` must be inside `images/`"),
            );
        } else if !self.folder.join("images").join(image).is_file() {
            self.warn(file, format!("image `images/{image}` does not exist"));
        }
    }

    fn check_condition(&mut self, game: &Game, file: &str, condition: Option<&Condition>) {
        let Some(condition) = condition else { return };
        let mut facts = Vec::new();
        let mut objects = Vec::new();
        condition.visit(&mut |fact| facts.push(fact), &mut |object| {
            objects.push(object);
        });
        for id in objects {
            self.check_object(game, file, id);
        }
        for fact in facts {
            let is_set = game
                .objects
                .values()
                .flat_map(|object| &object.actions)
                .any(|action| action.set.contains_key(fact));
            if !is_set {
                self.warn(file, format!("no action ever sets the fact `{fact}`"));
            }
        }
    }

    /// Conditions are ignored: this finds scenes that nothing leads to.
    fn check_reachable(&mut self, game: &Game, scenes: &Documents<Scene>) {
        let mut pending: Vec<&str> = vec![&game.start];
        let actions = game.objects.values().flat_map(|object| &object.actions);
        pending.extend(actions.filter_map(|action| action.goto.as_deref()));
        let mut reached = BTreeSet::new();
        while let Some(id) = pending.pop() {
            if reached.insert(id) {
                pending.extend(game.scenes[id].exits.values().map(|exit| exit.to.as_str()));
            }
        }
        for (id, (file, _)) in scenes {
            if !reached.contains(id.as_str()) {
                self.warn(file, format!("nothing leads to the scene `{id}`"));
            }
        }
    }
}

/// The name of the image that a scene has by default, without its ending.
pub(crate) fn image_stem(scene_file: &str) -> String {
    let stem = Path::new(scene_file).file_stem().unwrap_or_default();
    stem.to_string_lossy().to_lowercase()
}

/// The images that a scene could show, the one to use first. If its author chose one, there
/// is no other. Capital letters do not matter, not even where the system tells them apart.
pub(crate) fn images_of(folder: &Path, scene_file: &str, scene: &Scene) -> Vec<String> {
    let folder = folder.join("images");
    if let Some(image) = &scene.image
        && folder.join(image).is_file()
    {
        return vec![image.clone()];
    }
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    let files = entries.filter(|entry| entry.path().is_file());
    let mut names: Vec<String> = files
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect();
    names.sort();
    if let Some(image) = &scene.image {
        let found = names
            .into_iter()
            .find(|name| name.to_lowercase() == image.to_lowercase());
        return vec![found.unwrap_or_else(|| image.clone())];
    }
    let stem = image_stem(scene_file);
    let mut images = Vec::new();
    for extension in IMAGE_EXTENSIONS {
        let wanted = format!("{stem}.{extension}");
        let found = names.iter().filter(|name| name.to_lowercase() == wanted);
        images.extend(found.cloned());
    }
    images
}

fn missing(kind: &str, id: &str) -> String {
    format!("the {kind} `{id}` does not exist")
}

/// Separates the front matter of a markdown file from the text after it.
pub(crate) fn split_front_matter(source: &str) -> Result<(&str, &str), String> {
    let rest = source
        .strip_prefix("---\n")
        .ok_or("must start with a `---` line and its front matter")?;
    // The closing line may be the last one, without a line end.
    let mut offset = 0;
    for line in rest.split_inclusive('\n') {
        if line.trim_end() == "---" {
            return Ok((&rest[..offset], &rest[offset + line.len()..]));
        }
        offset += line.len();
    }
    Err("the front matter has no closing `---` line".to_owned())
}
