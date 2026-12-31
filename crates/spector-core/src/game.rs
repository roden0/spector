//! The contents of a game folder, as its author wrote them.

use std::collections::BTreeMap;
use std::fmt;
use std::ops::Deref;
use std::sync::Arc;

use serde::de::{Error, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};

use crate::condition::{Condition, Facts};
use crate::display::{Display, DisplayChanges};
use crate::messages::Messages;
use crate::rules::SceneRules;
use crate::vocabulary::Vocabulary;

#[derive(Debug, Clone)]
pub struct Game {
    pub settings: Settings,
    /// Id of the first scene.
    pub start: String,
    pub scenes: BTreeMap<String, Scene>,
    pub objects: BTreeMap<String, Object>,
    /// How pictures are converted, unless a scene changes it.
    pub display: Display,
    pub(crate) messages: Arc<Messages>,
    pub(crate) vocabulary: Vocabulary,
}

/// `game.json`
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    pub title: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub version: String,
    /// Code of the language, such as `es`.
    pub language: String,
    /// Ids of the objects the player carries at the start.
    #[serde(default)]
    pub inventory: Vec<String>,
    #[serde(default)]
    pub input: InputModes,
}

/// How the player can give orders. At least one must be on.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct InputModes {
    pub commands: bool,
    pub options: bool,
}

impl Default for InputModes {
    fn default() -> Self {
        InputModes {
            commands: true,
            options: false,
        }
    }
}

/// A file in `scenes/`
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scene {
    /// The name of the file, unless it is written in it.
    #[serde(default)]
    pub id: String,
    pub title: String,
    /// A file in `images/`. On loading the game, the one with the name of the scene if the
    /// author chose none.
    pub image: Option<String>,
    /// Changes how the picture of this scene is converted.
    #[serde(default)]
    pub display: DisplayChanges,
    #[serde(default)]
    pub exits: BTreeMap<Direction, Exit>,
    #[serde(default)]
    pub objects: SceneObjects,
    /// The game ends on reaching this scene.
    #[serde(default)]
    pub ending: bool,
    #[serde(skip)]
    pub text: String,
    /// What this scene says about its objects.
    #[serde(skip)]
    pub(crate) rules: SceneRules,
}

/// The objects of a scene, in order.
#[derive(Debug, Clone, Default)]
pub struct SceneObjects {
    pub ids: Vec<String>,
    /// The keys of the only verbs that work with an object. An object that is not here allows
    /// all of its own.
    pub verbs: BTreeMap<String, Vec<String>>,
}

impl<'de> Deserialize<'de> for SceneObjects {
    /// Reads either a list of ids or a map from ids to verbs.
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct ObjectsVisitor;

        impl<'de> Visitor<'de> for ObjectsVisitor {
            type Value = SceneObjects;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a list of objects, or each object with its verbs")
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut list: A) -> Result<SceneObjects, A::Error> {
                let mut objects = SceneObjects::default();
                while let Some(id) = list.next_element()? {
                    objects.ids.push(id);
                }
                Ok(objects)
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<SceneObjects, A::Error> {
                let mut objects = SceneObjects::default();
                while let Some((id, verbs)) = map.next_entry::<String, Option<Vec<String>>>()? {
                    if objects.ids.contains(&id) {
                        return Err(A::Error::custom(format!("the object `{id}` is repeated")));
                    }
                    if let Some(verbs) = verbs {
                        objects.verbs.insert(id.clone(), verbs);
                    }
                    objects.ids.push(id);
                }
                Ok(objects)
            }
        }

        deserializer.deserialize_any(ObjectsVisitor)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Direction {
    North,
    South,
    East,
    West,
    Northeast,
    Northwest,
    Southeast,
    Southwest,
    Up,
    Down,
    In,
    Out,
}

impl Direction {
    pub const ALL: [Direction; 12] = [
        Direction::North,
        Direction::South,
        Direction::East,
        Direction::West,
        Direction::Northeast,
        Direction::Northwest,
        Direction::Southeast,
        Direction::Southwest,
        Direction::Up,
        Direction::Down,
        Direction::In,
        Direction::Out,
    ];

    /// The way back.
    #[must_use]
    pub fn opposite(self) -> Direction {
        match self {
            Direction::North => Direction::South,
            Direction::South => Direction::North,
            Direction::East => Direction::West,
            Direction::West => Direction::East,
            Direction::Northeast => Direction::Southwest,
            Direction::Northwest => Direction::Southeast,
            Direction::Southeast => Direction::Northwest,
            Direction::Southwest => Direction::Northeast,
            Direction::Up => Direction::Down,
            Direction::Down => Direction::Up,
            Direction::In => Direction::Out,
            Direction::Out => Direction::In,
        }
    }
}

/// Written either as a scene id or with its conditions.
#[derive(Debug, Clone, Deserialize)]
#[serde(from = "ExitSource")]
pub struct Exit {
    pub to: String,
    /// Names for "go to", besides the title of the scene it leads to.
    pub aliases: Vec<String>,
    pub when: Option<Condition>,
    /// Shown when `when` does not hold.
    pub otherwise: Option<String>,
    /// Keeps the exit out of the numbered options.
    pub hidden: bool,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum ExitSource {
    To(String),
    Full(ExitFields),
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct ExitFields {
    to: String,
    #[serde(default)]
    aliases: Vec<String>,
    when: Option<Condition>,
    otherwise: Option<String>,
    #[serde(default)]
    hidden: bool,
}

impl From<ExitSource> for Exit {
    fn from(source: ExitSource) -> Self {
        let fields = match source {
            ExitSource::To(to) => ExitFields {
                to,
                ..ExitFields::default()
            },
            ExitSource::Full(fields) => fields,
        };
        Exit {
            to: fields.to,
            aliases: fields.aliases,
            when: fields.when,
            otherwise: fields.otherwise,
            hidden: fields.hidden,
        }
    }
}

/// A text of an object, written either in its file or in a section of `objects/OBJECTS.md`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(
    untagged,
    expecting = "expected a text, or the title of a section as in { \"section\": \"read letter\" }"
)]
pub enum Text {
    Written(String),
    /// Replaced with the text of the section on loading the game.
    Section {
        section: String,
    },
}

impl Default for Text {
    fn default() -> Self {
        Text::Written(String::new())
    }
}

impl Deref for Text {
    type Target = str;

    fn deref(&self) -> &str {
        match self {
            Text::Written(text) => text,
            Text::Section { section } => section,
        }
    }
}

/// A `.json` file in `objects/`
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Object {
    /// The name of the file, unless it is written in it.
    #[serde(default)]
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub aliases: Vec<String>,
    #[serde(default)]
    pub portable: bool,
    /// Using it puts it on or takes it off. Everything wearable is portable too.
    #[serde(default)]
    pub wearable: bool,
    /// The object can only be seen while this holds.
    pub when: Option<Condition>,
    /// Added to the scene text while the object is where the author put it.
    pub in_scene: Option<Text>,
    /// Keeps the object out of the numbered options.
    #[serde(default)]
    pub hidden: bool,
    #[serde(default)]
    pub actions: Vec<Action>,
    /// Shown on examining the object.
    #[serde(default)]
    pub description: Text,
}

impl Object {
    pub(crate) fn texts_mut(&mut self) -> impl Iterator<Item = &mut Text> {
        let actions = self.actions.iter_mut();
        std::iter::once(&mut self.description)
            .chain(&mut self.in_scene)
            .chain(actions.flat_map(|action| action.say.iter_mut().chain(&mut action.otherwise)))
    }

    /// The names the player can type, the main one first.
    pub(crate) fn names(&self) -> impl Iterator<Item = &String> {
        std::iter::once(&self.name).chain(&self.aliases)
    }

    /// The verb that `verb` stands for with this object: "look door" is "examine door", and
    /// "use letter" is "read letter" if reading is all that can be done with it.
    pub(crate) fn meaning<'a>(&'a self, verb: &'a str) -> &'a str {
        match verb {
            "look" => "examine",
            "use" if !self.answers("use") => self.only_verb().unwrap_or(verb),
            _ => verb,
        }
    }

    /// The verb of all the actions, if they share it. Those that work with any object do not
    /// count.
    fn only_verb(&self) -> Option<&str> {
        let mut verbs = self
            .actions
            .iter()
            .map(|action| action.verb.as_str())
            .filter(|verb| !matches!(*verb, "examine" | "take" | "drop"));
        let first = verbs.next()?;
        verbs.all(|verb| verb == first).then_some(first)
    }

    pub(crate) fn has_action(&self, verb: &str) -> bool {
        self.actions.iter().any(|action| action.verb == verb)
    }

    /// Whether the engine or the object itself has an answer to a verb.
    pub(crate) fn answers(&self, verb: &str) -> bool {
        self.has_action(verb)
            || match verb {
                "examine" => true,
                "take" | "drop" => self.portable,
                "use" => self.wearable,
                _ => false,
            }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Action {
    pub verb: String,
    /// A second object, as in "use key on door".
    pub with: Option<String>,
    /// Label in the numbered options. Without it the action is not listed.
    pub option: Option<String>,
    pub when: Option<Condition>,
    /// Shown when `when` does not hold.
    pub otherwise: Option<Text>,
    pub say: Option<Text>,
    #[serde(default)]
    pub set: Facts,
    /// Objects the player receives.
    #[serde(default)]
    pub give: Vec<String>,
    /// Objects that disappear from the game.
    #[serde(default)]
    pub remove: Vec<String>,
    /// Scene the player is taken to.
    pub goto: Option<String>,
}
