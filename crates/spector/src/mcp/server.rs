//! The tools that a model can use.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::sync::{Mutex, MutexGuard, PoisonError};

use rmcp::handler::server::wrapper::Parameters;
use rmcp::{ServerHandler, tool, tool_handler, tool_router};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;
use spector_core::{Carry, Changes, Condition, Direction, EditError, Facts, Project};

use super::trial::{self, Beginning};
use super::workshop::{Workshop, list, notes};

const GUIDE: &str = include_str!("../../../../docs/file-formats.md");
const MOST_COMMANDS: usize = 200;

/// What a tool answers, or why it did nothing.
type Answer = Result<String, String>;

pub struct Server {
    workshop: Mutex<Workshop>,
}

#[derive(Deserialize, JsonSchema)]
pub struct SceneId {
    /// Id of the scene
    pub scene: String,
}

#[derive(Deserialize, JsonSchema)]
pub struct ObjectId {
    /// Id of the object
    pub object: String,
}

#[derive(Default, Deserialize, JsonSchema)]
pub struct NewScene {
    /// Shown above the text, in the language of the game
    pub title: String,
    /// What the player reads on arriving
    pub text: Option<String>,
    /// Whether the game ends on reaching this scene
    pub ending: Option<bool>,
}

#[derive(Default, Deserialize, JsonSchema)]
pub struct SceneChanges {
    /// Id of the scene
    pub scene: String,
    pub title: Option<String>,
    /// What the player reads on arriving. It replaces the whole text, but not the sections
    pub text: Option<String>,
    /// Whether the game ends on reaching this scene
    pub ending: Option<bool>,
}

#[derive(Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExitChanges {
    /// Id of the scene that has the exit
    pub scene: String,
    /// north, south, east, west, northeast, northwest, southeast, southwest, up, down, in or out
    pub direction: String,
    /// Id of the scene it leads to. Required for a new exit
    pub to: Option<String>,
    /// Condition to go through, such as `cellar_open and has lamp`
    pub when: Option<String>,
    /// What the player reads when the condition does not hold
    pub otherwise: Option<String>,
    /// Other names for the place, as in "go to the stairs"
    pub aliases: Option<Vec<String>>,
    /// Keeps the exit out of the directions that the player is told about
    pub hidden: Option<bool>,
}

#[derive(Deserialize, JsonSchema)]
pub struct ExitId {
    /// Id of the scene that has the exit
    pub scene: String,
    /// The direction of the exit, such as `north`
    pub direction: String,
}

#[derive(Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Taken {
    /// It stays where it is
    No,
    /// The player can take it
    Yes,
    /// It is clothing: the player can take it and put it on
    Wear,
}

impl From<Taken> for Carry {
    fn from(taken: Taken) -> Self {
        match taken {
            Taken::No => Carry::No,
            Taken::Yes => Carry::Yes,
            Taken::Wear => Carry::Wear,
        }
    }
}

/// What can be told about an object, besides its name.
#[derive(Default, Deserialize, JsonSchema)]
pub struct Qualities {
    /// Other names the player can type
    pub aliases: Option<Vec<String>>,
    /// What the player reads on looking at it
    pub description: Option<String>,
    /// Sentence added to the text of the scene while the object is in its original place. Use it
    /// for anything the player can take
    pub in_scene: Option<String>,
    /// Whether the player can take it
    pub carry: Option<Taken>,
    /// Condition for the object to be seen
    pub when: Option<String>,
    /// Keeps the object out of the numbered options
    pub hidden: Option<bool>,
}

#[derive(Default, Deserialize, JsonSchema)]
pub struct NewObject {
    /// Name of the object, without an article, in the language of the game
    pub name: String,
    /// Id of the scene where it is
    pub scene: String,
    #[serde(flatten)]
    pub qualities: Qualities,
}

#[derive(Default, Deserialize, JsonSchema)]
pub struct ObjectChanges {
    /// Id of the object
    pub object: String,
    pub name: Option<String>,
    #[serde(flatten)]
    pub qualities: Qualities,
}

#[derive(Default, Deserialize, JsonSchema)]
pub struct Place {
    /// Id of the scene
    pub scene: String,
    /// Id of the object
    pub object: String,
    /// Keys of the only verbs that work with the object in this scene. An empty list allows all
    /// of its own. Leave it out to keep what there is
    pub verbs: Option<Vec<String>>,
}

#[derive(Deserialize, JsonSchema)]
pub struct Placed {
    /// Id of the scene
    pub scene: String,
    /// Id of the object
    pub object: String,
}

#[derive(Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ActionChanges {
    /// Id of the object that has the action
    pub object: String,
    /// Number of the action to change, counting from 1 in the file of the object. Leave it out
    /// to add a new one
    pub number: Option<usize>,
    /// Only for a new action: the number it will have. The order matters, because the first
    /// action whose condition holds is run. Without it, the action goes last
    pub position: Option<usize>,
    /// Key of the verb, in English, such as `open`. Required for a new action
    pub verb: Option<String>,
    /// Id of a second object that has to be used, as in "open the door with the key"
    pub with: Option<String>,
    /// Condition for the action to work, such as `wears robe and not drawer_open`
    pub when: Option<String>,
    /// What the player reads when the condition does not hold
    pub otherwise: Option<String>,
    /// What the player reads when the action works
    pub say: Option<String>,
    /// Facts to remember, with `true`, `false`, a whole number or a word. It replaces all those
    /// that the action had
    pub set: Option<BTreeMap<String, Value>>,
    /// Ids of the objects the player receives
    pub give: Option<Vec<String>>,
    /// Ids of the objects that disappear from the game
    pub remove: Option<Vec<String>>,
    /// Id of the scene the player is taken to
    pub goto: Option<String>,
    /// Label in the numbered options, for games that show them
    pub option: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
pub struct ActionId {
    /// Id of the object that has the action
    pub object: String,
    /// Number of the action, counting from 1 in the file of the object
    pub number: usize,
}

#[derive(Default, Deserialize, JsonSchema)]
pub struct SceneReply {
    /// Id of the scene
    pub scene: String,
    /// Key of the verb, in English, such as `look`
    pub verb: String,
    /// Id of the object
    pub object: String,
    /// Id of the second object, if the action has one
    pub with: Option<String>,
    /// What the player reads. An empty text removes the section
    pub text: String,
}

#[derive(Deserialize, JsonSchema)]
pub struct NewVerb {
    /// What the player types, without the object, in the language of the game: `dar cuerda`
    pub words: String,
}

#[derive(Deserialize, JsonSchema)]
pub struct Inventory {
    /// Ids of all the objects that the player carries at the start
    pub objects: Vec<String>,
}

#[derive(Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Trial {
    /// What the player types, in the language of the game, one command in each
    pub commands: Vec<String>,
    /// Id of the scene to begin in. The first one of the game if it is left out
    pub scene: Option<String>,
    /// Ids of objects the player already carries, besides those of the start of the game
    pub carried: Option<Vec<String>>,
    /// Ids of clothes the player already has on
    pub worn: Option<Vec<String>>,
    /// Facts that already happened
    pub facts: Option<BTreeMap<String, Value>>,
}

#[tool_router]
impl Server {
    pub fn new(workshop: Workshop) -> Self {
        Server {
            workshop: Mutex::new(workshop),
        }
    }

    fn workshop(&self) -> MutexGuard<'_, Workshop> {
        // Changes are kept or taken back as a whole, so a panic leaves nothing half done here.
        self.workshop.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Summary of the game: its scenes, exits, objects, facts, verbs and mistakes. Begin here.
    #[tool(annotations(read_only_hint = true, open_world_hint = false))]
    pub fn read_game(&self) -> Answer {
        let mut workshop = self.workshop();
        let project = workshop.project()?;
        let settings = workshop.show("game.json")?;
        Ok(summary(&project, &settings))
    }

    /// How the files of a game work: every key, the conditions and the verbs. Read it before
    /// writing rules.
    #[tool(annotations(read_only_hint = true, open_world_hint = false))]
    pub fn read_guide(&self) -> String {
        GUIDE.to_owned()
    }

    /// The file of a scene. It has to be read before changing the scene.
    #[tool(annotations(read_only_hint = true, open_world_hint = false))]
    pub fn read_scene(&self, Parameters(SceneId { scene }): Parameters<SceneId>) -> Answer {
        let mut workshop = self.workshop();
        let project = workshop.project()?;
        let file = scene_file(&project, &scene)?;
        let source = workshop.show(&file)?;
        let image = project.image(&scene);
        let image = image.map_or("none".to_owned(), |image| format!("images/{image}"));
        Ok(format!("--- {file}\n{source}\n--- Image\n{image}\n"))
    }

    /// The file of an object, with its long texts and the scenes where it is. It has to be read
    /// before changing the object.
    #[tool(annotations(read_only_hint = true, open_world_hint = false))]
    pub fn read_object(&self, Parameters(ObjectId { object }): Parameters<ObjectId>) -> Answer {
        let mut workshop = self.workshop();
        let project = workshop.project()?;
        let file = object_file(&project, &object)?;
        let mut answer = format!("--- {file}\n{}", workshop.show(&file)?);
        for title in project.sections_of(&object) {
            if let Some(text) = workshop.show_section(&title) {
                let _ = write!(answer, "\n--- objects/OBJECTS.md ## {title}\n{text}\n");
            }
        }
        let scenes = project.scenes.iter();
        let scenes: Vec<&str> = scenes
            .filter(|(_, scene)| scene.objects.ids.contains(&object))
            .map(|(id, _)| id.as_str())
            .collect();
        let _ = write!(answer, "\n--- Scenes\n{}\n", scenes.join(", "));
        Ok(answer)
    }

    /// Looks for mistakes, scenes that cannot be reached or left, facts that nothing sets or
    /// uses, and objects that cannot be found.
    #[tool(annotations(read_only_hint = true, open_world_hint = false))]
    pub fn check_game(&self) -> Answer {
        let project = self.workshop().project()?;
        if !project.errors.is_empty() {
            return Ok(format!(
                "The game cannot be played until these mistakes are solved:\n{}",
                list(&project.errors)
            ));
        }
        let notes = notes(&project);
        Ok(if notes.is_empty() {
            "The game has no mistakes.".to_owned()
        } else {
            format!("The game can be played. Worth a look:\n{}", list(&notes))
        })
    }

    /// Plays a list of commands and returns what the player would read, and how the game is at
    /// the end. It does not touch the files or the saved games. Use it to test each rule, both
    /// when its condition holds and when it does not.
    #[tool(annotations(read_only_hint = true, open_world_hint = false))]
    pub fn play(&self, Parameters(trial): Parameters<Trial>) -> Answer {
        let project = self.workshop().project()?;
        let Some(game) = &project.game else {
            let errors = list(&project.errors);
            return Err(format!("The game has mistakes:\n{errors}"));
        };
        if trial.commands.len() > MOST_COMMANDS {
            return Err(format!("Send {MOST_COMMANDS} commands at most."));
        }
        let scene = trial.scene.unwrap_or_else(|| game.start.clone());
        scene_file(&project, &scene)?;
        let carried = trial.carried.unwrap_or_default();
        let worn = trial.worn.unwrap_or_default();
        for object in carried.iter().chain(&worn) {
            object_file(&project, object)?;
        }
        let beginning = Beginning {
            scene,
            facts: facts(trial.facts.unwrap_or_default())?,
            carried,
            worn,
        };
        Ok(trial::play(game.clone(), beginning, &trial.commands))
    }

    /// Creates a scene and returns its id. The first one of a game is always `start`. Then join
    /// it to the others with `set_exit`.
    #[tool(annotations(destructive_hint = false, open_world_hint = false))]
    pub fn create_scene(&self, Parameters(new): Parameters<NewScene>) -> Answer {
        let title = one_line("title", &new.title)?;
        let summary = format!("create the scene \"{title}\"");
        self.workshop().change(&summary, |workshop| {
            let project = workshop.project()?;
            let id = if project.start().is_none() {
                project.add_start(title).map_err(explain)?;
                "start".to_owned()
            } else {
                project.add_scene(title).map_err(explain)?
            };
            let project = workshop.project()?;
            if let Some(text) = &new.text {
                let text = prose(text)?;
                project.set_scene_text(&id, text).map_err(explain)?;
            }
            if new.ending == Some(true) {
                project.set_ending(&id, true).map_err(explain)?;
            }
            Ok(format!("Created the scene `{id}`."))
        })
    }

    /// Changes the title or the text of a scene, or whether it is an ending. What is left out
    /// stays as it is.
    #[tool(annotations(destructive_hint = true, open_world_hint = false))]
    pub fn edit_scene(&self, Parameters(changes): Parameters<SceneChanges>) -> Answer {
        let id = changes.scene.as_str();
        let summary = format!("edit the scene `{id}`");
        self.workshop().change(&summary, |workshop| {
            let project = workshop.project()?;
            scene_file(&project, id)?;
            if let Some(title) = &changes.title {
                let title = one_line("title", title)?;
                project.set_scene_title(id, title).map_err(explain)?;
            }
            if let Some(text) = &changes.text {
                let text = prose(text)?;
                project.set_scene_text(id, text).map_err(explain)?;
            }
            if let Some(ending) = changes.ending {
                project.set_ending(id, ending).map_err(explain)?;
            }
            Ok("Saved.".to_owned())
        })
    }

    /// Adds an exit to a scene, or changes the one in that direction. What is left out stays as
    /// it is, and an empty value removes it. The way back is another exit, in the other scene.
    #[tool(annotations(destructive_hint = true, open_world_hint = false))]
    pub fn set_exit(&self, Parameters(exit): Parameters<ExitChanges>) -> Answer {
        let direction = direction(&exit.direction)?;
        let mut changes = Changes::new();
        if let Some(to) = exit.to {
            changes.insert("to".to_owned(), one_line("to", &to)?.into());
        }
        add_list(&mut changes, "aliases", exit.aliases);
        add_condition(&mut changes, exit.when)?;
        if let Some(otherwise) = exit.otherwise {
            changes.insert("otherwise".to_owned(), prose(&otherwise)?.into());
        }
        if let Some(hidden) = exit.hidden {
            changes.insert("hidden".to_owned(), hidden.into());
        }
        let id = exit.scene.as_str();
        let summary = format!("set the exit {} of the scene `{id}`", exit.direction);
        self.workshop().change(&summary, |workshop| {
            let project = workshop.project()?;
            scene_file(&project, id)?;
            let exists = project.scenes[id].exits.contains_key(&direction);
            match changes.get("to").and_then(Value::as_str) {
                Some(to) => {
                    scene_file(&project, to)?;
                }
                None if !exists => return Err("Say where the new exit leads `to`.".to_owned()),
                None => {}
            }
            let is_plain = !exists && changes.len() == 1;
            if is_plain && let Some(to) = changes["to"].as_str() {
                project.set_exit(id, direction, to).map_err(explain)?;
            } else {
                let changed = project.change_exit(id, direction, &changes);
                changed.map_err(explain)?;
            }
            Ok("Saved.".to_owned())
        })
    }

    /// Removes an exit from a scene.
    #[tool(annotations(destructive_hint = true, open_world_hint = false))]
    pub fn remove_exit(&self, Parameters(exit): Parameters<ExitId>) -> Answer {
        let direction = direction(&exit.direction)?;
        let id = exit.scene.as_str();
        let summary = format!("remove the exit {} of the scene `{id}`", exit.direction);
        self.workshop().change(&summary, |workshop| {
            let project = workshop.project()?;
            scene_file(&project, id)?;
            project.remove_exit(id, direction).map_err(explain)?;
            Ok("Removed.".to_owned())
        })
    }

    /// Creates an object in a scene and returns its id. Then use `set_action` for what can be
    /// done with it.
    #[tool(annotations(destructive_hint = false, open_world_hint = false))]
    pub fn create_object(&self, Parameters(new): Parameters<NewObject>) -> Answer {
        let name = one_line("name", &new.name)?;
        let summary = format!("create the object \"{name}\"");
        self.workshop().change(&summary, |workshop| {
            let project = workshop.project()?;
            scene_file(&project, &new.scene)?;
            let id = project.add_object(&new.scene, name).map_err(explain)?;
            set_qualities(&workshop.project()?, &id, new.qualities)?;
            Ok(format!("Created the object `{id}`."))
        })
    }

    /// Changes what an object is like. What is left out stays as it is, and an empty value
    /// removes it. For what can be done with it, use `set_action`.
    #[tool(annotations(destructive_hint = true, open_world_hint = false))]
    pub fn edit_object(&self, Parameters(changes): Parameters<ObjectChanges>) -> Answer {
        let id = changes.object.as_str();
        let summary = format!("edit the object `{id}`");
        self.workshop().change(&summary, |workshop| {
            let project = workshop.project()?;
            object_file(&project, id)?;
            if let Some(name) = &changes.name {
                let name = one_line("name", name)?;
                project.set_object_name(id, name).map_err(explain)?;
            }
            set_qualities(&project, id, changes.qualities)?;
            Ok("Saved.".to_owned())
        })
    }

    /// Puts an object that already exists in a scene, or sets which verbs work with it there.
    #[tool(annotations(destructive_hint = true, open_world_hint = false))]
    pub fn place_object(&self, Parameters(place): Parameters<Place>) -> Answer {
        let Place {
            scene,
            object,
            verbs,
        } = place;
        let summary = format!("place `{object}` in the scene `{scene}`");
        self.workshop().change(&summary, |workshop| {
            let project = workshop.project()?;
            scene_file(&project, &scene)?;
            object_file(&project, &object)?;
            if !project.scenes[&scene].objects.ids.contains(&object) {
                project.place_object(&scene, &object).map_err(explain)?;
            }
            if let Some(verbs) = &verbs {
                let project = workshop.project()?;
                project.set_verbs(&scene, &object, verbs).map_err(explain)?;
            }
            Ok("Saved.".to_owned())
        })
    }

    /// Takes an object out of a scene. The object still exists, with its actions.
    #[tool(annotations(destructive_hint = true, open_world_hint = false))]
    pub fn take_object_out(&self, Parameters(placed): Parameters<Placed>) -> Answer {
        let Placed { scene, object } = placed;
        let summary = format!("take `{object}` out of the scene `{scene}`");
        self.workshop().change(&summary, |workshop| {
            let project = workshop.project()?;
            scene_file(&project, &scene)?;
            object_file(&project, &object)?;
            project.remove_object(&scene, &object).map_err(explain)?;
            Ok("Saved.".to_owned())
        })
    }

    /// Adds an action to an object, or changes the one with that `number`: the verb, its
    /// condition, what the player reads and the consequences. What is left out stays as it is,
    /// and an empty value removes it.
    #[tool(annotations(destructive_hint = true, open_world_hint = false))]
    pub fn set_action(&self, Parameters(action): Parameters<ActionChanges>) -> Answer {
        let id = action.object.clone();
        let (number, position) = (action.number, action.position);
        let changes = action_changes(action)?;
        let summary = match number {
            Some(number) => format!("change the action {number} of `{id}`"),
            None => format!("add an action to `{id}`"),
        };
        self.workshop().change(&summary, |workshop| {
            let project = workshop.project()?;
            object_file(&project, &id)?;
            if let Some(number) = number {
                let index = action_index(&project, &id, number)?;
                project
                    .change_action(&id, index, &changes)
                    .map_err(explain)?;
            } else {
                if !changes.contains_key("verb") {
                    return Err("A new action needs a `verb`.".to_owned());
                }
                let index = position.map(|position| position.saturating_sub(1));
                project
                    .insert_action(&id, index, &changes)
                    .map_err(explain)?;
            }
            Ok("Saved.".to_owned())
        })
    }

    /// Removes an action from an object. The numbers of those after it change.
    #[tool(annotations(destructive_hint = true, open_world_hint = false))]
    pub fn remove_action(&self, Parameters(action): Parameters<ActionId>) -> Answer {
        let ActionId { object, number } = action;
        let summary = format!("remove the action {number} of `{object}`");
        self.workshop().change(&summary, |workshop| {
            let project = workshop.project()?;
            object_file(&project, &object)?;
            let index = action_index(&project, &object, number)?;
            project.remove_action(&object, index).map_err(explain)?;
            Ok("Removed.".to_owned())
        })
    }

    /// Sets what the player reads on using a verb with an object in one scene only, instead of
    /// the text of the object. The condition and the consequences of the action still apply.
    #[tool(annotations(destructive_hint = true, open_world_hint = false))]
    pub fn set_scene_reply(&self, Parameters(reply): Parameters<SceneReply>) -> Answer {
        let words = [Some(&reply.verb), reply.with.as_ref(), Some(&reply.object)];
        let words: Vec<&str> = words.into_iter().flatten().map(String::as_str).collect();
        let title = words.join(" ");
        let title = one_line("verb", &title)?;
        let text = prose(&reply.text)?;
        let summary = format!("set the section `{title}` of the scene `{}`", reply.scene);
        self.workshop().change(&summary, |workshop| {
            let project = workshop.project()?;
            scene_file(&project, &reply.scene)?;
            let changed = project.set_scene_section(&reply.scene, title, text);
            changed.map_err(explain)?;
            Ok("Saved.".to_owned())
        })
    }

    /// Finds the key of a verb from what the player types, and adds it to the game if no verb
    /// has those words.
    #[tool(annotations(destructive_hint = false, open_world_hint = false))]
    pub fn add_verb(&self, Parameters(NewVerb { words }): Parameters<NewVerb>) -> Answer {
        let words = one_line("words", &words)?;
        let mut key = None;
        let summary = format!("add the verb \"{words}\"");
        let report = self.workshop().change(&summary, |workshop| {
            key = workshop.project()?.add_verb(words).map_err(explain)?;
            Ok("Added.".to_owned())
        })?;
        key.map(|key| format!("Its key is `{key}`. {report}"))
            .ok_or_else(|| format!("\"{words}\" cannot be a verb for objects."))
    }

    /// Sets everything the player carries at the start of the game.
    #[tool(annotations(destructive_hint = true, open_world_hint = false))]
    pub fn set_inventory(&self, Parameters(inventory): Parameters<Inventory>) -> Answer {
        self.workshop()
            .change("set the inventory at the start", |workshop| {
                let project = workshop.project()?;
                project.set_inventory(&inventory.objects).map_err(explain)?;
                Ok("Saved.".to_owned())
            })
    }

    /// Takes back the last change made with these tools. Use it again for the one before.
    #[tool(annotations(destructive_hint = true, open_world_hint = false))]
    pub fn undo(&self) -> Answer {
        self.workshop().undo()
    }
}

#[tool_handler(
    name = "spector",
    instructions = "Tools to help the author of a text adventure for the Spector engine. The \
        author describes what should happen and you turn it into scenes, objects and rules.\n\
        - Begin with read_game, and read_guide before writing rules. Read each scene or object \
        before changing it.\n\
        - The story belongs to the author. Do not rewrite their texts unless they ask. If a rule \
        needs a text they did not give, write a short one in the language and tone of the game, \
        and tell them.\n\
        - Players type in the language of the game, but verbs, ids and facts are keys, the same in \
        all languages.\n\
        - After each rule, use play to test it both when its condition holds and when it does \
        not.\n\
        - Changes are saved at once. A change that would break the game is refused with the \
        reason. When you finish, tell the author what changed, and that undo takes it back."
)]
impl ServerHandler for Server {}

fn explain(error: EditError) -> String {
    match error {
        EditError::ByHand { file } => format!(
            "{file} is written in a way that this tool cannot change safely. Ask the author to \
             do it by hand."
        ),
        EditError::HasSection { file, title } => format!(
            "{file} still has the section `{title}`. Remove it first with set_scene_reply and an \
             empty text."
        ),
        other => other.to_string(),
    }
}

fn scene_file(project: &Project, id: &str) -> Answer {
    if project.scenes.contains_key(id) {
        return Ok(project.scene_file(id).to_owned());
    }
    let ids: Vec<&str> = project.scenes.keys().map(String::as_str).collect();
    let ids = ids.join(", ");
    Err(format!("There is no scene `{id}`. The scenes are: {ids}."))
}

fn object_file(project: &Project, id: &str) -> Answer {
    if project.objects.contains_key(id) {
        return Ok(project.object_file(id).to_owned());
    }
    let ids: Vec<&str> = project.objects.keys().map(String::as_str).collect();
    let ids = ids.join(", ");
    Err(format!(
        "There is no object `{id}`. The objects are: {ids}."
    ))
}

fn action_index(project: &Project, object: &str, number: usize) -> Result<usize, String> {
    let count = project.objects[object].actions.len();
    if (1..=count).contains(&number) {
        return Ok(number - 1);
    }
    Err(format!(
        "`{object}` has {count} actions, so there is no number {number}."
    ))
}

fn direction(name: &str) -> Result<Direction, String> {
    serde_json::from_value(name.into()).map_err(|_| format!("`{name}` is not a direction."))
}

/// A text for a single line, which cannot be missing.
fn one_line<'a>(what: &str, text: &'a str) -> Result<&'a str, String> {
    let text = text.trim();
    if text.is_empty() || text.contains(['\n', '\r']) {
        return Err(format!("`{what}` must be a text in a single line."));
    }
    Ok(text)
}

/// A text for the player, of any length.
fn prose(text: &str) -> Result<&str, String> {
    if text.contains('\r') {
        return Err("Use plain line ends in texts.".to_owned());
    }
    if text.lines().any(|line| line.starts_with("## ")) {
        return Err(
            "A text cannot have lines that begin with `## `: that starts a section.".to_owned(),
        );
    }
    Ok(text.trim())
}

fn facts(facts: BTreeMap<String, Value>) -> Result<Facts, String> {
    let facts = facts.into_iter().map(|(fact, value)| {
        let is_word = !fact.is_empty()
            && fact
                .chars()
                .all(|c| c.is_alphanumeric() || c == '_' || c == '-');
        if !is_word || matches!(fact.as_str(), "and" | "or" | "not" | "has" | "wears") {
            return Err(format!("`{fact}` cannot be the name of a fact."));
        }
        let understood = serde_json::from_value(value);
        let value = understood
            .map_err(|_| format!("`{fact}` must be true, false, a whole number or a word."))?;
        Ok((fact, value))
    });
    facts.collect()
}

fn add_list(changes: &mut Changes, key: &str, list: Option<Vec<String>>) {
    if let Some(list) = list {
        changes.insert(key.to_owned(), list.into());
    }
}

fn add_condition(changes: &mut Changes, when: Option<String>) -> Result<(), String> {
    let Some(when) = when else { return Ok(()) };
    let when = when.trim();
    if !when.is_empty() {
        Condition::parse(when)?;
    }
    changes.insert("when".to_owned(), when.into());
    Ok(())
}

fn action_changes(action: ActionChanges) -> Result<Changes, String> {
    let mut changes = Changes::new();
    if let Some(verb) = action.verb {
        // With an object, both mean the same, and actions use the second.
        let verb = match one_line("verb", &verb)? {
            "look" => "examine",
            verb => verb,
        };
        changes.insert("verb".to_owned(), verb.into());
    }
    let mut add_word = |key: &str, word: Option<String>| {
        if let Some(word) = word {
            changes.insert(key.to_owned(), word.trim().into());
        }
    };
    add_word("with", action.with);
    add_word("option", action.option);
    add_condition(&mut changes, action.when)?;
    for (key, text) in [("otherwise", action.otherwise), ("say", action.say)] {
        if let Some(text) = text {
            changes.insert(key.to_owned(), prose(&text)?.into());
        }
    }
    if let Some(set) = action.set {
        let set = serde_json::to_value(facts(set)?).map_err(|error| error.to_string())?;
        changes.insert("set".to_owned(), set);
    }
    add_list(&mut changes, "give", action.give);
    add_list(&mut changes, "remove", action.remove);
    if let Some(scene) = action.goto {
        changes.insert("goto".to_owned(), scene.trim().into());
    }
    Ok(changes)
}

fn set_qualities(project: &Project, id: &str, qualities: Qualities) -> Result<(), String> {
    if let Some(aliases) = &qualities.aliases {
        project.set_object_aliases(id, aliases).map_err(explain)?;
    }
    if let Some(text) = &qualities.description {
        let text = prose(text)?;
        project.set_object_description(id, text).map_err(explain)?;
    }
    if let Some(text) = &qualities.in_scene {
        let text = prose(text)?;
        project.set_in_scene(id, text).map_err(explain)?;
    }
    if let Some(taken) = qualities.carry {
        project.set_carry(id, taken.into()).map_err(explain)?;
    }
    let mut changes = Changes::new();
    add_condition(&mut changes, qualities.when)?;
    if let Some(hidden) = qualities.hidden {
        changes.insert("hidden".to_owned(), hidden.into());
    }
    if !changes.is_empty() {
        project.change_object(id, &changes).map_err(explain)?;
    }
    Ok(())
}

fn summary(project: &Project, settings: &str) -> String {
    let mut text = format!("--- game.json\n{}\n", settings.trim_end());
    text += "\n--- Scenes, by id\n";
    for (id, scene) in &project.scenes {
        let _ = write!(text, "- {id}: {}", scene.title);
        if scene.ending {
            text += " [ending]";
        }
        if scene.text.is_empty() {
            text += " [without text yet]";
        }
        text += "\n";
        for (direction, exit) in &scene.exits {
            let name = format!("{direction:?}").to_lowercase();
            let condition = if exit.when.is_some() {
                ", with a condition"
            } else {
                ""
            };
            let _ = writeln!(text, "  - {name} leads to {}{condition}", exit.to);
        }
        if !scene.objects.ids.is_empty() {
            let _ = writeln!(text, "  - objects: {}", scene.objects.ids.join(", "));
        }
    }
    text += "\n--- Objects, by id\n";
    for (id, object) in &project.objects {
        let mut verbs: Vec<&str> = Vec::new();
        for action in &object.actions {
            if !verbs.contains(&action.verb.as_str()) {
                verbs.push(&action.verb);
            }
        }
        let _ = write!(text, "- {id}: {}", object.name);
        if object.wearable {
            text += " [clothing]";
        } else if object.portable {
            text += " [can be taken]";
        }
        if !verbs.is_empty() {
            let _ = write!(text, ", with actions for {}", verbs.join(", "));
        }
        text += "\n";
    }
    text += "\n--- Facts\n";
    for (fact, places) in project.facts() {
        let join = |files: std::collections::BTreeSet<String>| {
            let files: Vec<String> = files.into_iter().collect();
            if files.is_empty() {
                "nothing".to_owned()
            } else {
                files.join(", ")
            }
        };
        let (set, used) = (join(places.set_in), join(places.used_in));
        let _ = writeln!(text, "- {fact}: set by {set}; used by {used}");
    }
    text += "\n--- Verbs for actions: key, and what the player types\n";
    for (key, word) in project.verbs() {
        let _ = writeln!(text, "- {key}: {word}");
    }
    if !project.errors.is_empty() {
        let _ = write!(text, "\n--- Mistakes\n{}", list(&project.errors));
    }
    let notes = notes(project);
    if !notes.is_empty() {
        let _ = write!(text, "\n--- Worth a look\n{}", list(&notes));
    }
    text
}
