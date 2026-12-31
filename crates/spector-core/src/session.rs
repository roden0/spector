//! A game being played.

use std::collections::BTreeMap;
use std::io::ErrorKind;
use std::path::PathBuf;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::condition::{Condition, Facts};
use crate::display::Display;
use crate::game::{Action, Direction, Game, Scene, Text};
use crate::messages::{Messages, fill};
use crate::saves::{self, SavedGame};
use crate::vocabulary::{PROGRAM_VERBS, Word, keys, words};

/// After this many misunderstandings in a row, the player is offered help.
const PATIENCE: usize = 3;

/// Something to show to the player.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Output {
    Scene {
        title: String,
        text: String,
    },
    Text(String),
    /// The story reached one of its endings.
    TheEnd,
}

/// A numbered option.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    pub label: String,
    command: Command,
}

/// Everything that changes while playing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct State {
    pub scene: String,
    pub inventory: Vec<String>,
    /// Which of the objects in the inventory the player is wearing.
    pub worn: Vec<String>,
    pub facts: Facts,
    /// Objects in each scene.
    pub placed: BTreeMap<String, Vec<String>>,
}

impl State {
    fn new(game: &Game) -> Self {
        State {
            scene: game.start.clone(),
            inventory: game.settings.inventory.clone(),
            worn: Vec::new(),
            facts: Facts::new(),
            placed: game
                .scenes
                .values()
                .map(|scene| (scene.id.clone(), scene.objects.ids.clone()))
                .collect(),
        }
    }

    /// Adapts a saved state to the game as it is now, if it still makes sense.
    fn fit(mut self, game: &Game) -> Option<Self> {
        let mut objects = self.placed.values().flatten().chain(&self.inventory);
        let fits = game.scenes.contains_key(&self.scene)
            && self.placed.keys().all(|id| game.scenes.contains_key(id))
            && objects.all(|id| game.objects.contains_key(id))
            && self.worn.iter().all(|id| self.inventory.contains(id));
        for scene in game.scenes.values() {
            if !self.placed.contains_key(&scene.id) {
                let objects = scene.objects.ids.clone();
                self.placed.insert(scene.id.clone(), objects);
            }
        }
        fits.then_some(self)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Command {
    Look,
    Inventory,
    Go(Direction),
    Examine(String),
    Take(String),
    Drop(String),
    Wear(String),
    TakeOff(String),
    Act {
        object: String,
        action: usize,
    },
    /// Something that only has a text in the scene.
    Tell {
        object: String,
        verb: String,
    },
    Help,
    Save(String),
    Load(String),
    /// Shows or hides pictures, or switches between both.
    Pictures(Option<bool>),
    Restart,
    Quit,
}

/// Why a command cannot be carried out.
struct Refusal {
    text: String,
    /// The player may be having trouble with the words, not with the story.
    lost: bool,
}

fn lost(text: impl Into<String>) -> Refusal {
    Refusal {
        text: text.into(),
        lost: true,
    }
}

fn story(text: impl Into<String>) -> Refusal {
    Refusal {
        text: text.into(),
        lost: false,
    }
}

pub struct Session {
    game: Game,
    state: State,
    /// Folder for saved games.
    saves: PathBuf,
    /// A command that waits for the player to say yes.
    unconfirmed: Option<Command>,
    misunderstandings: usize,
    pictures: bool,
    over: bool,
}

impl Session {
    /// `saves` is the folder for the saved games of this game. It is created when needed.
    pub fn new(game: Game, saves: PathBuf) -> Self {
        Session {
            state: State::new(&game),
            game,
            saves,
            unconfirmed: None,
            misunderstandings: 0,
            pictures: true,
            over: false,
        }
    }

    /// Goes to a point of the story as if the player had reached it, to try what comes next.
    /// The objects that are carried or worn leave the place where they were.
    pub fn prepare(&mut self, scene: &str, facts: Facts, carried: &[String], worn: &[String]) {
        scene.clone_into(&mut self.state.scene);
        self.state.facts.extend(facts);
        for id in carried.iter().chain(worn) {
            self.give(id);
        }
        self.state.worn = worn.to_vec();
    }

    pub fn game(&self) -> &Game {
        &self.game
    }

    pub fn state(&self) -> &State {
        &self.state
    }

    pub fn messages(&self) -> &Messages {
        &self.game.messages
    }

    /// Whether the game finished or the player left it.
    pub fn is_over(&self) -> bool {
        self.over
    }

    /// The picture to show now: its file inside `images/`, and how to convert it.
    pub fn picture(&self) -> Option<(&str, Display)> {
        let scene = self.scene();
        let image = scene.image.as_deref().filter(|_| self.pictures)?;
        Some((image, self.game.display.with(&scene.display)))
    }

    /// The first scene, to show before asking for any input.
    pub fn start(&mut self) -> Vec<Output> {
        self.enter()
    }

    /// Asks the player to confirm that they want to leave.
    pub fn ask_to_quit(&mut self) -> Vec<Output> {
        self.run(Command::Quit)
    }

    /// Whether the player was asked to confirm that they want to leave.
    pub fn is_quitting(&self) -> bool {
        self.unconfirmed == Some(Command::Quit)
    }

    /// Runs what the player typed: an option number, or one or more commands.
    pub fn input(&mut self, line: &str) -> Vec<Output> {
        if self.over || line.trim().is_empty() {
            return Vec::new();
        }
        if let Some(command) = self.unconfirmed.take() {
            let answer = keys(line);
            if self.game.vocabulary.is_yes(&answer) {
                return self.run_confirmed(command);
            }
            if self.game.vocabulary.is_no(&answer) {
                return vec![Output::Text(self.messages().carry_on.clone())];
            }
        }
        let mut output = Vec::new();
        let mut previous_verb: Vec<Word> = Vec::new();
        for mut command in self.split(line) {
            // In "take key and lamp", the second command shares the verb of the first.
            if !previous_verb.is_empty() && self.starts_with_object(&command) {
                command.splice(0..0, previous_verb.iter().cloned());
            }
            match self.understand(&command) {
                Ok(understood) => {
                    self.misunderstandings = 0;
                    output.extend(self.run(understood));
                }
                Err(refusal) => {
                    output.push(Output::Text(refusal.text));
                    if refusal.lost {
                        self.misunderstandings += 1;
                        if self.misunderstandings.is_multiple_of(PATIENCE) {
                            output.push(Output::Text(self.messages().stuck.clone()));
                        }
                    }
                    // The rest may only make sense if this had worked.
                    break;
                }
            }
            if self.over || self.unconfirmed.is_some() {
                break;
            }
            let typed: Vec<String> = command.iter().map(|word| word.key.clone()).collect();
            let length = self.game.vocabulary.verb(&typed).map_or(0, |(_, n)| n);
            command.truncate(length);
            previous_verb = command;
        }
        output
    }

    /// The numbered options, in the order they are shown. The first is number 1.
    pub fn choices(&self) -> Vec<Choice> {
        if self.over || !self.game.settings.input.options {
            return Vec::new();
        }
        let messages = self.messages();
        let mut choices = Vec::new();
        for id in self.reachable() {
            for (index, action) in self.game.objects[id].actions.iter().enumerate() {
                if let Some(label) = &action.option
                    && self.allows(id, &action.verb)
                    && self.holds(action.when.as_ref())
                    && self.has_companion(action)
                {
                    choices.push(Choice {
                        label: label.clone(),
                        command: Command::Act {
                            object: id.to_owned(),
                            action: index,
                        },
                    });
                }
            }
        }
        for direction in self.known_ways() {
            let name = self.game.vocabulary.direction_name(direction);
            choices.push(Choice {
                label: fill(&messages.option_go, &[("name", name)]),
                command: Command::Go(direction),
            });
        }
        for id in self.visible() {
            let object = &self.game.objects[id];
            if object.hidden {
                continue;
            }
            if self.allows(id, "examine") {
                choices.push(Choice {
                    label: self.named(&messages.option_examine, id),
                    command: Command::Examine(id.to_owned()),
                });
            }
            if object.portable && self.allows(id, "take") {
                choices.push(Choice {
                    label: self.named(&messages.option_take, id),
                    command: Command::Take(id.to_owned()),
                });
            }
        }
        choices
    }

    // What the player can see and reach

    fn scene(&self) -> &Scene {
        &self.game.scenes[&self.state.scene]
    }

    /// The directions that can be told to the player without giving secrets away.
    fn known_ways(&self) -> impl Iterator<Item = Direction> {
        let exits = self.scene().exits.iter().filter(|(_, exit)| {
            !exit.hidden && (self.holds(exit.when.as_ref()) || exit.otherwise.is_some())
        });
        exits.map(|(direction, _)| *direction)
    }

    /// Adds the directions the player can take to a message.
    fn with_ways(&self, message: &str) -> String {
        let vocabulary = &self.game.vocabulary;
        let names: Vec<&str> = self
            .known_ways()
            .map(|direction| vocabulary.direction_name(direction))
            .collect();
        if names.is_empty() {
            return message.to_owned();
        }
        let ways = fill(&self.messages().ways, &[("names", &names.join(", "))]);
        format!("{message} {ways}")
    }

    /// Whether the scene lets the player use a verb with an object. It has no say in what
    /// the player does with their own things.
    fn allows(&self, id: &str, verb: &str) -> bool {
        self.carries(id) || self.scene().rules.allows(id, verb)
    }

    fn holds(&self, condition: Option<&Condition>) -> bool {
        let State {
            facts,
            inventory,
            worn,
            ..
        } = &self.state;
        condition.is_none_or(|c| c.holds(facts, inventory, worn))
    }

    fn carries(&self, id: &str) -> bool {
        self.state.inventory.iter().any(|carried| carried == id)
    }

    fn wears(&self, id: &str) -> bool {
        self.state.worn.iter().any(|worn| worn == id)
    }

    /// Objects in the scene, without those the player carries.
    fn visible(&self) -> impl Iterator<Item = &str> {
        self.state.placed[&self.state.scene]
            .iter()
            .map(String::as_str)
            .filter(|id| self.holds(self.game.objects[*id].when.as_ref()))
    }

    fn reachable(&self) -> impl Iterator<Item = &str> {
        self.visible()
            .chain(self.state.inventory.iter().map(String::as_str))
    }

    /// Whether the second object of an action is at hand. Portable ones must be carried.
    fn has_companion(&self, action: &Action) -> bool {
        action.with.as_deref().is_none_or(|id| {
            self.carries(id)
                || (!self.game.objects[id].portable && self.visible().any(|seen| seen == id))
        })
    }

    /// Fills in the name of an object.
    fn named(&self, message: &str, id: &str) -> String {
        fill(message, &[("name", &self.game.objects[id].name)])
    }

    /// Fills in the names of several objects.
    fn listed<'a>(&self, message: &str, ids: impl IntoIterator<Item = &'a str>) -> String {
        let names: Vec<String> = ids
            .into_iter()
            .map(|id| {
                if self.wears(id) {
                    self.named(&self.messages().worn, id)
                } else {
                    self.game.objects[id].name.clone()
                }
            })
            .collect();
        fill(message, &[("names", &names.join(", "))])
    }

    // From words to commands

    /// Splits a line into commands, at punctuation and at words such as "and".
    fn split(&self, line: &str) -> Vec<Vec<Word>> {
        let vocabulary = &self.game.vocabulary;
        let mut commands: Vec<Vec<Word>> = Vec::new();
        for part in line.split([',', '.', ';']) {
            let mut command: Vec<Word> = Vec::new();
            for word in words(part) {
                if vocabulary.is_connector(&word.key) && !command.is_empty() {
                    commands.push(std::mem::take(&mut command));
                } else {
                    command.push(word);
                }
            }
            commands.push(command);
        }
        commands.retain(|command| !command.is_empty());
        if commands.is_empty() {
            // Only punctuation: let it be answered like any other odd command.
            commands.push(Vec::new());
        }
        commands
    }

    fn starts_with_object(&self, command: &[Word]) -> bool {
        let vocabulary = &self.game.vocabulary;
        let typed: Vec<String> = command.iter().map(|word| word.key.clone()).collect();
        let named = vocabulary.significant(&typed);
        vocabulary.verb(&typed).is_none() && self.match_objects(&named).0 > 0
    }

    fn understand(&self, command: &[Word]) -> Result<Command, Refusal> {
        let messages = self.messages();
        let vocabulary = &self.game.vocabulary;
        let input = self.game.settings.input;
        let typed: Vec<String> = command.iter().map(|word| word.key.clone()).collect();
        let Some(first) = command.first() else {
            return Err(lost(&messages.empty_command));
        };
        if input.options
            && command.len() == 1
            && let Ok(number) = first.key.parse::<usize>()
        {
            return number
                .checked_sub(1)
                .and_then(|index| self.choices().into_iter().nth(index))
                .map(|choice| choice.command)
                .ok_or_else(|| lost(&messages.no_such_option));
        }
        let verb = vocabulary.verb(&typed);
        if let Some((verb, length)) = verb
            && PROGRAM_VERBS.contains(&verb)
        {
            return Ok(self.program_command(verb, &typed[length..]));
        }
        if !input.commands {
            return Err(lost(&messages.pick_a_number));
        }
        if let Some(direction) = vocabulary.direction(&typed) {
            return Ok(Command::Go(direction));
        }
        let Some((verb, length)) = verb else {
            return self.understand_without_verb(first, &typed);
        };
        let rest = &command[length..];
        if verb == "go" {
            return self.understand_go(rest);
        }
        let named: Vec<Word> = rest
            .iter()
            .filter(|word| !vocabulary.is_ignored(&word.key))
            .cloned()
            .collect();
        let objects = self.find_objects(&named)?;
        match objects.as_slice() {
            [] if verb == "look" => Ok(Command::Look),
            [] if verb == "inventory" => Ok(Command::Inventory),
            [] => self.understand_alone(verb, &command[..length]),
            [object] => self.understand_single(verb, object),
            [first, second] => self.understand_pair(verb, first, second),
            _ => Err(lost(&messages.cannot)),
        }
    }

    fn program_command(&self, verb: &str, rest: &[String]) -> Command {
        let name = || {
            let name: String = rest.join(" ").chars().take(60).collect();
            if name.is_empty() {
                keys(&self.messages().default_save).join(" ")
            } else {
                name
            }
        };
        match verb {
            "save" => Command::Save(name()),
            "load" => Command::Load(name()),
            "mode" => Command::Pictures(None),
            "text_mode" => Command::Pictures(Some(false)),
            "picture_mode" => Command::Pictures(Some(true)),
            "restart" => Command::Restart,
            "quit" => Command::Quit,
            _ => Command::Help,
        }
    }

    fn understand_without_verb(&self, first: &Word, typed: &[String]) -> Result<Command, Refusal> {
        let messages = self.messages();
        let vocabulary = &self.game.vocabulary;
        // "Climb the stairs": what follows the direction adds nothing.
        if let Some(direction) = vocabulary.leading_direction(typed) {
            return Ok(Command::Go(direction));
        }
        if let (1.., objects) = self.match_objects(&vocabulary.significant(typed)) {
            return Err(lost(self.named(&messages.what_to_do, objects[0])));
        }
        let message = fill(&messages.unknown_verb, &[("word", &first.typed)]);
        Err(lost(message))
    }

    /// Understands what follows "go": a direction or the name of a place.
    fn understand_go(&self, rest: &[Word]) -> Result<Command, Refusal> {
        let messages = self.messages();
        let vocabulary = &self.game.vocabulary;
        let typed: Vec<String> = rest.iter().map(|word| word.key.clone()).collect();
        if let Some(direction) = vocabulary.direction(&typed) {
            return Ok(Command::Go(direction));
        }
        let place = vocabulary.significant(&typed);
        let Some(first) = rest.iter().find(|word| !vocabulary.is_ignored(&word.key)) else {
            return Err(lost(&messages.which_way));
        };
        let matches = self.scene().exits.iter().map(|(direction, exit)| {
            let title = &self.game.scenes[&exit.to].title;
            let names = std::iter::once(title).chain(&exit.aliases);
            (vocabulary.match_name(names, &place), *direction)
        });
        let best = matches
            .filter(|(score, _)| score.0 > 0)
            .max_by_key(|(score, _)| *score);
        if let Some((_, direction)) = best {
            return Ok(Command::Go(direction));
        }
        if let (1.., objects) = self.match_objects(&place) {
            return Err(story(self.named(&messages.already_near, objects[0])));
        }
        let message = fill(&messages.unknown_place, &[("word", &first.typed)]);
        Err(lost(self.with_ways(&message)))
    }

    /// A verb with nothing else. It is enough when only one object allows it.
    fn understand_alone(&self, verb: &str, typed: &[Word]) -> Result<Command, Refusal> {
        let mut possible = self.reachable().filter(|id| {
            let object = &self.game.objects[*id];
            let mut actions = object.actions.iter();
            let answers = actions.any(|a| a.verb == verb && a.with.is_none())
                || self.scene().rules.text(id, verb, None).is_some();
            !object.hidden && answers && self.allows(id, verb)
        });
        if let (Some(object), None) = (possible.next(), possible.next()) {
            return self.understand_single(verb, object);
        }
        let typed: Vec<&str> = typed.iter().map(|word| word.typed.as_str()).collect();
        let message = &self.messages().which_object;
        Err(lost(fill(message, &[("verb", &typed.join(" "))])))
    }

    fn understand_single(&self, verb: &str, id: &str) -> Result<Command, Refusal> {
        let messages = self.messages();
        let object = &self.game.objects[id];
        let verb = object.meaning(verb);
        if verb == "take" && self.carries(id) {
            return Err(story(self.named(&messages.already_carried, id)));
        }
        if !self.allows(id, verb) {
            return Err(lost(if self.needs_another(verb, id) {
                messages.needs_something.clone()
            } else {
                self.named(&messages.not_with_this, id)
            }));
        }
        let matches = |action: &Action| action.verb == verb && action.with.is_none();
        if let Some(result) = self.pick_action(id, matches) {
            return result;
        }
        match verb {
            "examine" => return Ok(Command::Examine(id.to_owned())),
            "take" if object.portable => return Ok(Command::Take(id.to_owned())),
            "take" => return Err(story(&messages.cannot_take)),
            "drop" if self.carries(id) => return Ok(Command::Drop(id.to_owned())),
            "drop" => return Err(story(self.named(&messages.not_carried, id))),
            "use" if self.wears(id) => return Ok(Command::TakeOff(id.to_owned())),
            "use" if object.wearable && !object.has_action("use") => {
                return Ok(Command::Wear(id.to_owned()));
            }
            _ if self.scene().rules.text(id, verb, None).is_some() => {
                return Ok(Command::Tell {
                    object: id.to_owned(),
                    verb: verb.to_owned(),
                });
            }
            _ => {}
        }
        Err(lost(if self.needs_another(verb, id) {
            &messages.needs_something
        } else {
            &messages.cannot
        }))
    }

    /// Whether the action exists, but the player named only one of its two objects.
    fn needs_another(&self, verb: &str, id: &str) -> bool {
        self.reachable().any(|other| {
            self.allows(other, verb)
                && self.game.objects[other].actions.iter().any(|action| {
                    action.verb == verb
                        && action
                            .with
                            .as_deref()
                            .is_some_and(|with| other == id || with == id)
                })
        })
    }

    fn understand_pair(&self, verb: &str, first: &str, second: &str) -> Result<Command, Refusal> {
        for (object, with) in [(second, first), (first, second)] {
            let verb = self.game.objects[object].meaning(verb);
            let matches =
                |action: &Action| action.verb == verb && action.with.as_deref() == Some(with);
            if let Some(result) = self.pick_action(object, matches) {
                if !self.allows(object, verb) {
                    let message = &self.messages().not_with_this;
                    return Err(lost(self.named(message, object)));
                }
                return result;
            }
        }
        Err(lost(&self.messages().cannot))
    }

    /// The first matching action that can run now, or the reason why none can.
    fn pick_action(
        &self,
        id: &str,
        matches: impl Fn(&Action) -> bool,
    ) -> Option<Result<Command, Refusal>> {
        let mut refusal = None;
        for (index, action) in self.game.objects[id].actions.iter().enumerate() {
            if !matches(action) {
                continue;
            }
            if let Some(with) = &action.with
                && !self.has_companion(action)
            {
                refusal.get_or_insert_with(|| self.named(&self.messages().not_carried, with));
            } else if self.holds(action.when.as_ref()) {
                return Some(Ok(Command::Act {
                    object: id.to_owned(),
                    action: index,
                }));
            } else if let Some(otherwise) = &action.otherwise {
                refusal.get_or_insert_with(|| otherwise.to_string());
            }
        }
        refusal.map(|text| Err(story(text)))
    }

    /// The objects named in `words`, in order.
    fn find_objects(&self, words: &[Word]) -> Result<Vec<String>, Refusal> {
        let typed: Vec<String> = words.iter().map(|word| word.key.clone()).collect();
        let mut found = Vec::new();
        let mut position = 0;
        while position < typed.len() {
            let (length, objects) = self.match_objects(&typed[position..]);
            match objects.as_slice() {
                [] => return Err(self.unknown_object(&words[position])),
                [id] => found.push((*id).to_owned()),
                _ => {
                    let message = &self.messages().which_one;
                    return Err(story(self.listed(message, objects)));
                }
            }
            position += length;
        }
        Ok(found)
    }

    /// The objects that the first words name best, and how many words that takes.
    fn match_objects(&self, typed: &[String]) -> (usize, Vec<&str>) {
        let objects = self.reachable().map(|id| (id, &self.game.objects[id]));
        self.game.vocabulary.match_objects(objects, typed)
    }

    /// The answer to a word that names nothing at hand.
    fn unknown_object(&self, word: &Word) -> Refusal {
        let messages = self.messages();
        // Something the text mentions exists, even if it plays no part in the game.
        if keys(&self.scene_text()).contains(&word.key) {
            return story(fill(&messages.scenery, &[("word", &word.typed)]));
        }
        lost(fill(&messages.unknown_object, &[("word", &word.typed)]))
    }

    // Running commands

    fn run(&mut self, command: Command) -> Vec<Output> {
        let messages = Arc::clone(&self.game.messages);
        // The scene can word in its own way what happens to its objects.
        let scene_text = match &command {
            Command::Examine(id) => Some((id, "examine")),
            Command::Take(id) => Some((id, "take")),
            Command::Drop(id) => Some((id, "drop")),
            Command::Wear(id) => Some((id, "use")),
            Command::Tell { object, verb } => Some((object, verb.as_str())),
            _ => None,
        }
        .and_then(|(id, verb)| self.scene().rules.text(id, verb, None))
        .map(str::to_owned);
        let text = match command {
            Command::Look => return vec![self.describe()],
            Command::Go(direction) => return self.go(direction),
            Command::Act { object, action } => return self.act(&object, action),
            Command::Tell { .. } => messages.done.clone(),
            Command::Load(name) => return self.load(&name),
            Command::Save(name) => self.save(&name),
            Command::Restart => {
                self.unconfirmed = Some(command);
                messages.confirm_restart.clone()
            }
            Command::Quit => {
                self.unconfirmed = Some(command);
                messages.confirm_quit.clone()
            }
            Command::Pictures(wanted) => {
                self.pictures = wanted.unwrap_or(!self.pictures);
                if self.pictures {
                    messages.pictures_on.clone()
                } else {
                    messages.pictures_off.clone()
                }
            }
            Command::Help => {
                let verbs = self.game.vocabulary.listed_verbs();
                fill(&messages.help, &[("verbs", &verbs)])
            }
            Command::Inventory if self.state.inventory.is_empty() => {
                messages.carrying_nothing.clone()
            }
            Command::Inventory => {
                let ids = self.state.inventory.iter().map(String::as_str);
                self.listed(&messages.carrying, ids)
            }
            Command::Examine(id) => match &*self.game.objects[&id].description {
                "" => messages.nothing_special.clone(),
                text => text.to_owned(),
            },
            Command::Take(id) => {
                self.give(&id);
                self.named(&messages.taken, &id)
            }
            Command::Drop(id) => {
                self.remove(&id);
                let scene = self.state.scene.clone();
                self.state.placed.entry(scene).or_default().push(id.clone());
                self.named(&messages.dropped, &id)
            }
            Command::Wear(id) => {
                if !self.carries(&id) {
                    self.give(&id);
                }
                self.state.worn.push(id.clone());
                self.named(&messages.put_on, &id)
            }
            Command::TakeOff(id) => {
                self.state.worn.retain(|worn| *worn != id);
                self.named(&messages.taken_off, &id)
            }
        };
        vec![Output::Text(scene_text.unwrap_or(text))]
    }

    fn run_confirmed(&mut self, command: Command) -> Vec<Output> {
        if command == Command::Restart {
            self.state = State::new(&self.game);
            return self.enter();
        }
        self.over = true;
        Vec::new()
    }

    fn save(&self, name: &str) -> String {
        let messages = self.messages();
        let game = SavedGame {
            version: self.game.settings.version.clone(),
            state: self.state.clone(),
        };
        match saves::save(&self.saves, name, &game) {
            Ok(()) => fill(&messages.game_saved, &[("name", name)]),
            Err(error) => fill(&messages.save_failed, &[("reason", &error.to_string())]),
        }
    }

    fn load(&mut self, name: &str) -> Vec<Output> {
        let messages = Arc::clone(&self.game.messages);
        let named = |message: &str| vec![Output::Text(fill(message, &[("name", name)]))];
        let saved = match saves::load(&self.saves, name) {
            Ok(saved) => saved,
            Err(error) if error.kind() == ErrorKind::NotFound => {
                let names = saves::names(&self.saves);
                let text = if names.is_empty() {
                    messages.no_saves.clone()
                } else {
                    let names = names.join(", ");
                    fill(
                        &messages.save_not_found,
                        &[("name", name), ("names", &names)],
                    )
                };
                return vec![Output::Text(text)];
            }
            Err(_) => return named(&messages.save_unusable),
        };
        let Some(state) = saved.state.fit(&self.game) else {
            return named(&messages.save_unusable);
        };
        self.state = state;
        let mut output = named(&messages.game_loaded);
        if saved.version != self.game.settings.version {
            output.push(Output::Text(messages.save_other_version.clone()));
        }
        output.push(self.describe());
        output
    }

    fn go(&mut self, direction: Direction) -> Vec<Output> {
        let refusal = match self.scene().exits.get(&direction) {
            Some(exit) if self.holds(exit.when.as_ref()) => {
                self.state.scene = exit.to.clone();
                return self.enter();
            }
            Some(exit) => exit.otherwise.clone(),
            None => None,
        };
        let refusal = refusal.unwrap_or_else(|| self.with_ways(&self.messages().no_way));
        vec![Output::Text(refusal)]
    }

    fn act(&mut self, object: &str, index: usize) -> Vec<Output> {
        let mut action = self.game.objects[object].actions[index].clone();
        let rules = &self.scene().rules;
        if let Some(text) = rules.text(object, &action.verb, action.with.as_deref()) {
            action.say = Some(Text::Written(text.to_owned()));
        }
        self.state.facts.extend(action.set);
        for id in &action.remove {
            self.remove(id);
        }
        for id in &action.give {
            self.give(id);
        }
        let mut output = Vec::new();
        match (action.say, &action.goto) {
            (Some(say), _) => output.push(Output::Text(say.trim().to_owned())),
            (None, None) => output.push(Output::Text(self.messages().done.clone())),
            (None, Some(_)) => {}
        }
        if let Some(scene) = action.goto {
            self.state.scene = scene;
            output.extend(self.enter());
        }
        output
    }

    fn give(&mut self, id: &str) {
        self.remove(id);
        self.state.inventory.push(id.to_owned());
    }

    fn remove(&mut self, id: &str) {
        self.state.inventory.retain(|other| other != id);
        self.state.worn.retain(|other| other != id);
        for objects in self.state.placed.values_mut() {
            objects.retain(|other| other != id);
        }
    }

    fn enter(&mut self) -> Vec<Output> {
        let mut output = vec![self.describe()];
        if self.scene().ending {
            self.over = true;
            output.push(Output::TheEnd);
        }
        output
    }

    fn describe(&self) -> Output {
        Output::Scene {
            title: self.scene().title.clone(),
            text: self.scene_text(),
        }
    }

    fn scene_text(&self) -> String {
        let scene = self.scene();
        let mut paragraphs = vec![scene.text.clone()];
        let (original, dropped): (Vec<&str>, Vec<&str>) = self
            .visible()
            .partition(|id| scene.objects.ids.iter().any(|original| original == id));
        let in_scene = original
            .iter()
            .filter_map(|id| self.game.objects[*id].in_scene.as_deref());
        paragraphs.extend(in_scene.map(|text| text.trim().to_owned()));
        if !dropped.is_empty() {
            paragraphs.push(self.listed(&self.messages().also_here, dropped));
        }
        paragraphs.retain(|paragraph| !paragraph.is_empty());
        paragraphs.join("\n\n")
    }
}
