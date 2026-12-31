//! The assistant itself: which question comes after each answer, and what it saves.
//!
//! Nothing is kept in memory but the question on screen. Every page is made from the files,
//! so they can be changed by hand at the same time.

use std::fs;
use std::path::PathBuf;

use image::DynamicImage;
use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use ratatui::layout::Rect;
use spector_core::{Carry, Direction, EditError, Object, Project, Reply, Scene, Session};
use spector_picture::{Picture, convert};

use super::field::Field;
use super::page::{Body, Item, Menu, Page};
use super::texts::{Texts, fill};
use super::{App, is_quit};
use crate::play::screen::{Screen, centered, has_true_color, paint};

/// With more errors than these, the rest wait until some are fixed.
const SHOWN_PROBLEMS: usize = 5;

/// A question of the assistant or one of its menus. Scenes and objects go by their ids; an
/// object reached from the list of all of them has an empty scene.
#[derive(Debug, Clone, PartialEq)]
enum Place {
    Home,
    NewStart,
    NewScene,
    Scene(String),
    SceneTitle(String),
    SceneText(String),
    SceneImage(String),
    SceneObjects(String),
    SceneExits(String),
    ExitDirection(String),
    ExitTarget(String, Direction),
    ExitNewScene(String, Direction),
    WayBack(String, Direction, String),
    NewObject(String),
    KnownObject(String),
    Object(Thing),
    ObjectName(Thing),
    ObjectAliases(Thing),
    ObjectText(Thing),
    ObjectVerbs(Thing),
    OtherVerb(Thing),
    VerbText(Thing, String),
    ObjectCarry(Thing),
    ObjectInScene(Thing),
}

/// An object and the scene it is being written from.
#[derive(Debug, Clone, PartialEq)]
struct Thing {
    scene: String,
    id: String,
}

/// What a menu does.
#[derive(Debug, Clone, PartialEq)]
enum Act {
    /// Opens a page and returns to the menu after it.
    Open(Place),
    /// Opens the first of several questions, and returns to the menu after the last.
    Begin(Place),
    /// Opens another question of the same series.
    Continue(Place),
    /// Goes on to the next question.
    Next,
    Back,
    Home,
    Refresh,
    Say(String),
    Test(String),
    PlaceObject(String),
    RemoveObject,
    Lead(String),
    RemoveExit,
    ComeBack(bool),
    Carry(Carry),
}

struct Entry {
    place: Place,
    /// In a series of questions, how many entries there were before it.
    base: Option<usize>,
    /// The label that was selected, to return to it.
    selected: String,
}

/// What a field had when it was opened.
struct Before {
    /// As it is in the file.
    stored: String,
    /// As the field shows it.
    shown: String,
}

pub struct Editor {
    project: Project,
    texts: Texts,
    entries: Vec<Entry>,
    page: Page<Act>,
    before: Before,
    /// The writer has been told that the file changed, or that the text cannot be saved.
    is_warned: bool,
    /// A scene being tried.
    trial: Option<Screen>,
    /// The image of the page, if it has been read and could be, and the picture made from it
    /// with its size.
    image: Option<Option<DynamicImage>>,
    picture: Option<(Rect, Picture)>,
    true_color: bool,
    is_closed: bool,
}

impl Editor {
    pub fn new(project: Project) -> Self {
        let texts = Texts::new(&project.language);
        let mut editor = Editor {
            page: home(&project, &texts),
            texts,
            project,
            entries: vec![Entry {
                place: Place::Home,
                base: None,
                selected: String::new(),
            }],
            before: Before {
                stored: String::new(),
                shown: String::new(),
            },
            is_warned: false,
            trial: None,
            image: None,
            picture: None,
            true_color: has_true_color(),
            is_closed: false,
        };
        editor.refresh();
        editor
    }

    pub fn language(&self) -> &str {
        &self.project.language
    }

    /// Goes straight to the first scene of a new game.
    pub fn write_start(&mut self) {
        self.act(Act::Begin(Place::NewStart));
    }

    fn entry(&self) -> &Entry {
        self.entries.last().expect("the list of scenes stays")
    }

    fn place(&self) -> Place {
        self.entry().place.clone()
    }

    /// Reads the files again and makes the page from them.
    fn refresh(&mut self) {
        let mut problem = None;
        self.image = None;
        self.picture = None;
        match Project::open(self.project.folder()) {
            Ok(project) => self.project = project,
            Err(errors) => problem = errors.first().map(ToString::to_string),
        }
        // Something could have been deleted or renamed meanwhile.
        while self.entries.len() > 1 && !is_there(&self.project, &self.entry().place) {
            self.entries.pop();
        }
        let entry = self.entry();
        let (place, selected) = (entry.place.clone(), entry.selected.clone());
        let is_guided = entry.base.is_some();
        self.page = make_page(&self.project, &self.texts, &place, is_guided);
        self.is_warned = false;
        match &mut self.page.body {
            Body::Menu(menu) => menu.select(&selected),
            Body::Field(field) => {
                self.before = Before {
                    stored: stored(&self.project, &place),
                    shown: field.value(),
                };
            }
        }
        if let Some(reason) = problem {
            self.page.notice = fill(&self.texts.cannot_save, &[("reason", &reason)]);
        }
    }

    fn push(&mut self, place: Place, base: Option<usize>) {
        if let Body::Menu(menu) = &self.page.body
            && let Some(item) = menu.selected()
        {
            let label = item.label.clone();
            if let Some(entry) = self.entries.last_mut() {
                entry.selected = label;
            }
        }
        self.entries.push(Entry {
            place,
            base,
            selected: String::new(),
        });
        self.refresh();
    }

    /// Changes the page for another that Esc will not return from.
    fn replace(&mut self, place: Place) {
        if let Some(entry) = self.entries.last_mut() {
            entry.place = place;
            entry.selected.clear();
        }
    }

    fn back(&mut self) {
        if self.entries.len() > 1 {
            self.entries.pop();
            self.refresh();
        } else {
            self.is_closed = true;
        }
    }

    /// After an answer: the next question, or where the series began.
    fn next(&mut self) {
        // The next question can depend on this answer.
        if let Ok(project) = Project::open(self.project.folder()) {
            self.project = project;
        }
        let Some(base) = self.entry().base else {
            return self.back();
        };
        let place = self.place();
        if let Some(next) = next_place(&self.project, &place) {
            return self.push(next, Some(base));
        }
        self.entries.truncate(base);
        // After writing a scene come the things that can be done with it.
        if let Place::SceneExits(scene) = place {
            let summary = Place::Scene(scene);
            if self.entry().place != summary {
                return self.push(summary, None);
            }
        }
        self.refresh();
    }

    fn act(&mut self, act: Act) {
        let place = self.place();
        let result = match (act, &place) {
            (Act::Open(place), _) => return self.push(place, None),
            (Act::Begin(place), _) => return self.push(place, Some(self.entries.len())),
            (Act::Continue(place), _) => return self.push(place, self.entry().base),
            (Act::Next, _) => Ok(()),
            (Act::Back, _) => return self.back(),
            (Act::Home, _) => {
                self.entries.truncate(1);
                return self.refresh();
            }
            (Act::Refresh, _) => return self.refresh(),
            (Act::Say(text), _) => {
                self.page.notice = text;
                return;
            }
            (Act::Test(scene), _) => return self.test(&scene),
            (Act::PlaceObject(object), Place::KnownObject(scene)) => {
                self.project.place_object(scene, &object)
            }
            (Act::RemoveObject, Place::Object(object)) => {
                self.project.remove_object(&object.scene, &object.id)
            }
            (Act::Lead(target), Place::ExitTarget(scene, direction)) => {
                match self.project.set_exit(scene, *direction, &target) {
                    Ok(()) => return self.ask_way_back(scene, *direction, target),
                    error => error,
                }
            }
            (Act::RemoveExit, Place::ExitTarget(scene, direction)) => {
                self.project.remove_exit(scene, *direction)
            }
            (Act::ComeBack(true), Place::WayBack(scene, direction, target)) => {
                let back = direction.opposite();
                self.project.set_exit(target, back, scene)
            }
            (Act::Carry(carry), Place::ObjectCarry(object)) => {
                self.project.set_carry(&object.id, carry)
            }
            _ => Ok(()),
        };
        match result {
            Ok(()) => self.next(),
            Err(error) => self.page.notice = self.explain(&error),
        }
    }

    /// Offers the exit in the other direction, unless there is already one.
    fn ask_way_back(&mut self, scene: &str, direction: Direction, target: String) {
        let exits = self.project.scenes.get(&target).map(|scene| &scene.exits);
        let is_free = exits.is_some_and(|exits| !exits.contains_key(&direction.opposite()));
        if target != scene && is_free {
            self.replace(Place::WayBack(scene.to_owned(), direction, target));
            self.refresh();
        } else {
            self.next();
        }
    }

    fn test(&mut self, scene: &str) {
        self.refresh();
        let Some(game) = &self.project.game else {
            let reason = self.project.errors.first().map(ToString::to_string);
            let reason = reason.unwrap_or_default();
            self.page.notice = fill(&self.texts.cannot_test, &[("reason", &reason)]);
            return;
        };
        let mut game = game.clone();
        game.start = scene.to_owned();
        let images = self.project.folder().join("images");
        let session = Session::new(game, trial_saves());
        self.trial = Some(Screen::new(session, images, self.true_color));
    }

    /// Saves what is in the field, if it is something new, and tells whether it could.
    fn save(&mut self) -> bool {
        let Body::Field(field) = &self.page.body else {
            return true;
        };
        let (value, is_long) = (field.value(), field.is_long());
        let place = self.place();
        if value.is_empty() && is_required(&place) {
            self.page.notice.clone_from(&self.texts.is_required);
            return false;
        }
        if value == self.before.shown && !is_new(&place) {
            return true;
        }
        let is_section = |paragraph: &str| paragraph.starts_with("## ");
        if is_long && value.split("\n\n").any(is_section) {
            self.page.notice.clone_from(&self.texts.no_sections);
            return false;
        }
        // Someone may have changed the file by hand.
        if let Ok(project) = Project::open(self.project.folder()) {
            self.project = project;
        }
        if stored(&self.project, &place) != self.before.stored && !self.is_warned {
            self.is_warned = true;
            self.page.notice.clone_from(&self.texts.changed_outside);
            return false;
        }
        match self.store(&place, &value) {
            Ok(true) => true,
            Ok(false) => {
                self.page.notice.clone_from(&self.texts.not_a_verb);
                false
            }
            Err(error) => {
                self.page.notice = self.explain(&error);
                false
            }
        }
    }

    /// Returns `false` if the answer is not a verb where one is expected.
    fn store(&mut self, place: &Place, value: &str) -> Result<bool, EditError> {
        let project = &self.project;
        match place {
            Place::NewStart => {
                project.add_start(value)?;
                self.replace(Place::SceneTitle("start".to_owned()));
            }
            Place::NewScene => {
                let id = project.add_scene(value)?;
                self.replace(Place::SceneTitle(id));
            }
            Place::ExitNewScene(scene, direction) => {
                let id = project.add_scene(value)?;
                project.set_exit(scene, *direction, &id)?;
                self.replace(Place::WayBack(scene.clone(), *direction, id));
            }
            Place::NewObject(scene) => {
                let id = project.add_object(scene, value)?;
                let scene = scene.clone();
                self.replace(Place::ObjectName(Thing { scene, id }));
            }
            Place::OtherVerb(object) => {
                let Some(verb) = project.add_verb(value)? else {
                    return Ok(false);
                };
                self.replace(Place::VerbText(object.clone(), verb));
            }
            Place::SceneTitle(scene) => project.set_scene_title(scene, value)?,
            Place::SceneText(scene) => project.set_scene_text(scene, value)?,
            Place::ObjectName(object) => project.set_object_name(&object.id, value)?,
            Place::ObjectAliases(object) => {
                let aliases = value.split(',').map(|alias| alias.trim().to_owned());
                let aliases: Vec<String> = aliases.filter(|alias| !alias.is_empty()).collect();
                project.set_object_aliases(&object.id, &aliases)?;
            }
            Place::ObjectText(object) => project.set_object_description(&object.id, value)?,
            Place::ObjectInScene(object) => project.set_in_scene(&object.id, value)?,
            Place::VerbText(object, verb) => {
                project.set_reply(&object.scene, &object.id, verb, value)?;
            }
            _ => {}
        }
        Ok(true)
    }

    fn accept(&mut self) {
        if let Body::Menu(menu) = &self.page.body {
            let act = menu.selected().and_then(|item| item.act.clone());
            if let Some(act) = act {
                self.act(act);
            }
            return;
        }
        let place = self.place();
        if !self.save() {
            return;
        }
        // These become another question that has not been answered yet.
        if matches!(place, Place::ExitNewScene(..) | Place::OtherVerb(_)) {
            self.refresh();
        } else {
            self.next();
        }
    }

    /// Before leaving a page. What cannot be saved is lost only on asking twice.
    fn can_leave(&mut self) -> bool {
        // Nothing has been created yet, so there is nothing to change.
        if self.is_warned || is_new(&self.entry().place) {
            return true;
        }
        if let Body::Field(field) = &self.page.body
            && field.value().is_empty()
            && is_required(&self.entry().place)
        {
            return true;
        }
        if self.save() {
            return true;
        }
        if !self.is_warned {
            self.is_warned = true;
            let notice = &mut self.page.notice;
            notice.push(' ');
            notice.push_str(&self.texts.press_again);
        }
        false
    }

    fn explain(&self, error: &EditError) -> String {
        match error {
            EditError::ByHand { file } => fill(&self.texts.cannot_edit, &[("file", file)]),
            EditError::HasSection { file, title } => fill(
                &self.texts.has_section,
                &[("file", file.as_str()), ("title", title.as_str())],
            ),
            _ => fill(&self.texts.cannot_save, &[("reason", &error.to_string())]),
        }
    }

    /// Shows how the image of the scene will look.
    fn draw_picture(&mut self, frame: &mut Frame, area: Rect) {
        let Place::SceneImage(scene) = self.place() else {
            return;
        };
        if area.height < 3 {
            return;
        }
        if self.picture.as_ref().is_none_or(|(a, _)| *a != area) {
            let project = &self.project;
            let image = self.image.get_or_insert_with(|| {
                let path = project.folder().join("images").join(project.image(&scene)?);
                image::open(path).ok()
            });
            let Some(image) = image else {
                return;
            };
            let display = self.project.game.as_ref().map(|game| game.display);
            let display = display.unwrap_or_default();
            let display = display.with(&self.project.scenes[&scene].display);
            let picture = convert(image, display, area.width, area.height);
            self.picture = Some((area, picture));
        }
        if let Some((_, picture)) = &self.picture {
            let area = Rect {
                height: picture.rows,
                ..centered(area, picture.columns)
            };
            paint(picture, area, frame.buffer_mut(), self.true_color);
        }
    }
}

impl App for Editor {
    fn key(&mut self, key: KeyEvent) {
        if let Some(trial) = &mut self.trial {
            trial.key(key);
            if trial.closed {
                self.trial = None;
                self.refresh();
            }
            return;
        }
        self.page.notice.clear();
        match key.code {
            _ if is_quit(key) => self.is_closed = self.can_leave(),
            KeyCode::Enter => self.accept(),
            KeyCode::Esc => {
                if self.can_leave() {
                    self.back();
                }
            }
            _ => {
                self.is_warned = false;
                self.page.key(key);
            }
        }
    }

    fn paste(&mut self, text: &str) {
        if let Some(trial) = &mut self.trial {
            for c in text.chars().filter(|c| !c.is_control()) {
                trial.key(KeyCode::Char(c).into());
            }
        } else {
            self.is_warned = false;
            self.page.paste(text);
        }
    }

    fn draw(&mut self, frame: &mut Frame) {
        if let Some(trial) = &mut self.trial {
            trial.draw(frame);
        } else {
            let area = self.page.draw(frame);
            self.draw_picture(frame, area);
        }
    }

    fn is_closed(&self) -> bool {
        self.is_closed
    }
}

impl Drop for Editor {
    fn drop(&mut self) {
        // There are none if nothing was saved while trying a scene.
        let _ = fs::remove_dir_all(trial_saves());
    }
}

/// Games saved while trying a scene do not mix with those of the player.
fn trial_saves() -> PathBuf {
    std::env::temp_dir().join(format!("spector-studio-{}", std::process::id()))
}

/// The question after another, in a series.
fn next_place(project: &Project, place: &Place) -> Option<Place> {
    Some(match place.clone() {
        Place::SceneTitle(scene) => Place::SceneText(scene),
        Place::SceneText(scene) => Place::SceneImage(scene),
        Place::SceneImage(scene) => Place::SceneObjects(scene),
        Place::SceneObjects(scene) => Place::SceneExits(scene),
        Place::ObjectName(object) => Place::ObjectAliases(object),
        Place::ObjectAliases(object) => Place::ObjectText(object),
        Place::ObjectText(object) => Place::ObjectVerbs(object),
        Place::ObjectVerbs(object) => Place::ObjectCarry(object),
        Place::ObjectCarry(object) if is_portable(project, &object) => Place::ObjectInScene(object),
        _ => return None,
    })
}

fn is_portable(project: &Project, object: &Thing) -> bool {
    let object = project.objects.get(&object.id);
    object.is_some_and(|object| object.portable || object.wearable)
}

/// Whether the scene and the object of a page still exist.
fn is_there(project: &Project, place: &Place) -> bool {
    match place {
        Place::Home | Place::NewStart | Place::NewScene => true,
        Place::Scene(scene)
        | Place::SceneTitle(scene)
        | Place::SceneText(scene)
        | Place::SceneImage(scene)
        | Place::SceneObjects(scene)
        | Place::SceneExits(scene)
        | Place::ExitDirection(scene)
        | Place::ExitTarget(scene, _)
        | Place::ExitNewScene(scene, _)
        | Place::NewObject(scene)
        | Place::KnownObject(scene) => project.scenes.contains_key(scene),
        Place::WayBack(scene, _, target) => {
            project.scenes.contains_key(scene) && project.scenes.contains_key(target)
        }
        Place::Object(object)
        | Place::ObjectName(object)
        | Place::ObjectAliases(object)
        | Place::ObjectText(object)
        | Place::ObjectVerbs(object)
        | Place::OtherVerb(object)
        | Place::VerbText(object, _)
        | Place::ObjectCarry(object)
        | Place::ObjectInScene(object) => project.objects.contains_key(&object.id),
    }
}

/// Questions whose answer creates something.
fn is_new(place: &Place) -> bool {
    matches!(
        place,
        Place::NewStart
            | Place::NewScene
            | Place::NewObject(_)
            | Place::ExitNewScene(..)
            | Place::OtherVerb(_)
    )
}

fn is_required(place: &Place) -> bool {
    is_new(place)
        || matches!(
            place,
            Place::SceneTitle(_) | Place::SceneText(_) | Place::ObjectName(_)
        )
}

/// What the files have for the question of a field.
fn stored(project: &Project, place: &Place) -> String {
    let scene = |id: &String| project.scenes.get(id);
    let object = |object: &Thing| project.objects.get(&object.id);
    let found = match place {
        Place::SceneTitle(id) => scene(id).map(|scene| scene.title.clone()),
        Place::SceneText(id) => scene(id).map(|scene| scene.text.clone()),
        Place::ObjectName(id) => object(id).map(|object| object.name.clone()),
        Place::ObjectAliases(id) => object(id).map(|object| object.aliases.join(", ")),
        Place::ObjectText(id) => object(id).map(|object| object.description.to_string()),
        Place::ObjectInScene(id) => {
            let text = object(id).and_then(|object| object.in_scene.as_deref());
            text.map(str::to_owned)
        }
        Place::VerbText(id, verb) => match project.reply(&id.id, verb) {
            Reply::Says(text) => Some(text),
            _ => None,
        },
        _ => None,
    };
    found.unwrap_or_default()
}

fn home(project: &Project, texts: &Texts) -> Page<Act> {
    let mut items = Vec::new();
    // Without the first scene there is always an error, and it is what comes next.
    let has_start = project.folder().join("scenes/start.md").exists();
    let problems = [
        (&texts.errors, &project.errors),
        (&texts.warnings, &project.warnings),
    ];
    for (title, problems) in problems {
        if !has_start || problems.is_empty() {
            continue;
        }
        items.push(Item::heading(format!("{title}:")));
        for problem in problems.iter().take(SHOWN_PROBLEMS) {
            items.push(Item::heading(format!("  {problem}")));
        }
        if problems.len() > SHOWN_PROBLEMS {
            let more = problems.len() - SHOWN_PROBLEMS;
            items.push(Item::heading(format!("  + {more}")));
        }
        items.push(Item::heading(""));
    }
    items.push(Item::heading(texts.scenes.as_str()));
    if !has_start {
        let start = Item::new(&texts.first_scene, Act::Begin(Place::NewStart));
        items.push(start.with_note(&texts.to_create));
    }
    // The first scene goes first.
    let start = project.start();
    let mut scenes: Vec<(&String, &Scene)> = project.scenes.iter().collect();
    scenes.sort_by_key(|(id, _)| Some(id.as_str()) != start);
    for (id, scene) in scenes {
        items.push(if scene.text.is_empty() {
            let act = Act::Begin(Place::SceneText(id.clone()));
            Item::new(&scene.title, act).with_note(&texts.to_write)
        } else {
            Item::new(&scene.title, Act::Open(Place::Scene(id.clone())))
        });
    }
    if has_start {
        items.push(Item::new(&texts.new_scene, Act::Begin(Place::NewScene)));
    }
    if !project.objects.is_empty() {
        items.push(Item::heading(""));
        items.push(Item::heading(texts.objects.as_str()));
    }
    for (id, object) in &project.objects {
        let place = Place::Object(Thing {
            scene: String::new(),
            id: id.clone(),
        });
        let item = Item::new(&object.name, Act::Open(place));
        items.push(item.with_note(status(project, texts, id, object)));
    }
    Page {
        heading: project.title.clone(),
        step: String::new(),
        question: texts.summary.clone(),
        hint: String::new(),
        body: Body::Menu(Menu::new(items)),
        keys: texts.keys_home.clone(),
        notice: String::new(),
    }
}

/// What an object lacks.
fn status<'a>(project: &Project, texts: &'a Texts, id: &str, object: &Object) -> &'a str {
    if object.description.is_empty() && !project.is_described_in_a_scene(id) {
        &texts.no_description
    } else {
        ""
    }
}

/// Position of a question in its series, and how many there are.
fn step(place: &Place, project: &Project) -> Option<(usize, usize)> {
    let of_object = |number, object| (number, if is_portable(project, object) { 6 } else { 5 });
    Some(match place {
        Place::NewStart | Place::NewScene | Place::SceneTitle(_) => (1, 5),
        Place::SceneText(_) => (2, 5),
        Place::SceneImage(_) => (3, 5),
        Place::SceneObjects(_) => (4, 5),
        Place::SceneExits(_) => (5, 5),
        Place::NewObject(_) => (1, 5),
        Place::ObjectName(object) => of_object(1, object),
        Place::ObjectAliases(object) => of_object(2, object),
        Place::ObjectText(object) => of_object(3, object),
        Place::ObjectVerbs(object) => of_object(4, object),
        Place::ObjectCarry(object) => of_object(5, object),
        Place::ObjectInScene(object) => of_object(6, object),
        _ => return None,
    })
}

fn make_page(project: &Project, texts: &Texts, place: &Place, is_guided: bool) -> Page<Act> {
    if *place == Place::Home {
        return home(project, texts);
    }
    let title_of = |id: &str| project.scenes.get(id).map_or("", |s| s.title.as_str());
    let name_of = |id: &str| project.objects.get(id).map_or("", |o| o.name.as_str());
    let shown_verb = |verb: &str| {
        let verbs = project.verbs();
        let shown = verbs.iter().find(|(key, _)| *key == verb);
        shown.map_or(verb, |(_, shown)| shown).to_owned()
    };

    let heading = match place {
        Place::Home | Place::NewStart | Place::NewScene => project.title.clone(),
        Place::Scene(id)
        | Place::SceneTitle(id)
        | Place::SceneText(id)
        | Place::SceneImage(id)
        | Place::SceneObjects(id)
        | Place::SceneExits(id)
        | Place::ExitDirection(id)
        | Place::ExitTarget(id, _)
        | Place::ExitNewScene(id, _)
        | Place::WayBack(id, ..)
        | Place::NewObject(id)
        | Place::KnownObject(id) => fill(&texts.scene, &[("name", title_of(id))]),
        Place::Object(object)
        | Place::ObjectName(object)
        | Place::ObjectAliases(object)
        | Place::ObjectText(object)
        | Place::ObjectVerbs(object)
        | Place::OtherVerb(object)
        | Place::VerbText(object, _)
        | Place::ObjectCarry(object)
        | Place::ObjectInScene(object) => fill(&texts.object, &[("name", name_of(&object.id))]),
    };

    let none = String::new();
    let (question, hint) = match place {
        Place::Home | Place::Scene(_) | Place::Object(_) => (texts.summary.clone(), none),
        Place::NewStart | Place::NewScene | Place::SceneTitle(_) => {
            (texts.scene_title.clone(), texts.scene_title_hint.clone())
        }
        Place::SceneText(_) => (texts.scene_text.clone(), texts.scene_text_hint.clone()),
        Place::SceneImage(id) => {
            let folder = project.folder().join("images").display().to_string();
            let question = match &project.scenes[id].image {
                Some(image) => fill(&texts.own_image, &[("image", image)]),
                None => fill(&texts.scene_image, &[("name", &project.image_stem(id))]),
            };
            let hint = fill(&texts.scene_image_hint, &[("folder", &folder)]);
            (question, hint)
        }
        Place::SceneObjects(_) => (
            texts.scene_objects.clone(),
            texts.scene_objects_hint.clone(),
        ),
        Place::SceneExits(_) => (texts.scene_exits.clone(), texts.scene_exits_hint.clone()),
        Place::ExitDirection(_) => (texts.which_direction.clone(), none),
        Place::ExitTarget(_, direction) => {
            let name = project.direction_name(*direction);
            (fill(&texts.which_target, &[("name", name)]), none)
        }
        Place::ExitNewScene(..) => (texts.new_scene_title.clone(), none),
        Place::WayBack(_, direction, target) => {
            let direction = project.direction_name(direction.opposite());
            let values = [("name", title_of(target)), ("direction", direction)];
            (fill(&texts.way_back, &values), none)
        }
        Place::NewObject(_) | Place::ObjectName(_) => {
            (texts.object_name.clone(), texts.object_name_hint.clone())
        }
        Place::KnownObject(_) => (texts.which_object.clone(), none),
        Place::ObjectAliases(_) => (
            texts.object_aliases.clone(),
            texts.object_aliases_hint.clone(),
        ),
        Place::ObjectText(_) => (texts.object_text.clone(), texts.object_text_hint.clone()),
        Place::ObjectVerbs(_) => (texts.object_verbs.clone(), texts.object_verbs_hint.clone()),
        Place::OtherVerb(_) => (texts.which_verb.clone(), texts.which_verb_hint.clone()),
        Place::VerbText(object, verb) => {
            let verb = shown_verb(verb);
            let values = [("verb", verb.as_str()), ("name", name_of(&object.id))];
            (
                fill(&texts.verb_text, &values),
                texts.verb_text_hint.clone(),
            )
        }
        Place::ObjectCarry(_) => (texts.object_carry.clone(), none),
        Place::ObjectInScene(_) => (
            texts.object_in_scene.clone(),
            texts.object_in_scene_hint.clone(),
        ),
    };

    let body = match menu(project, texts, place, is_guided) {
        Some(menu) => Body::Menu(menu),
        None => {
            let text = stored(project, place);
            let is_long = matches!(
                place,
                Place::SceneText(_) | Place::ObjectText(_) | Place::VerbText(..)
            );
            Body::Field(if is_long {
                Field::long(&text)
            } else {
                Field::short(&text)
            })
        }
    };
    let keys = match &body {
        Body::Menu(_) => &texts.keys_menu,
        Body::Field(field) if field.is_long() => &texts.keys_long,
        Body::Field(_) => &texts.keys_short,
    };
    let step = step(place, project).filter(|_| is_guided);
    let step = step.map_or(String::new(), |(number, total)| {
        let (number, total) = (number.to_string(), total.to_string());
        fill(&texts.step, &[("number", &number), ("total", &total)])
    });
    Page {
        heading,
        step,
        question,
        hint,
        keys: keys.clone(),
        body,
        notice: String::new(),
    }
}

/// The choices of a page, or `None` if it is a field.
fn menu(project: &Project, texts: &Texts, place: &Place, is_guided: bool) -> Option<Menu<Act>> {
    let go_on = Item::new(
        if is_guided { &texts.go_on } else { &texts.back },
        Act::Next,
    );
    Some(match place {
        Place::Scene(id) => Menu::new(scene_menu(project, texts, id)),
        Place::Object(object) => Menu::new(object_menu(project, texts, object)),
        Place::SceneImage(id) => {
            let images = project.folder().join("images");
            let image = project.image(id);
            let found = match image.filter(|image| images.join(image).is_file()) {
                Some(image) => fill(&texts.image_found, &[("image", &image)]),
                None => texts.image_missing.clone(),
            };
            let mut menu = Menu::new(vec![
                Item::heading(found),
                go_on,
                Item::new(&texts.look_again, Act::Refresh),
            ]);
            menu.is_short = true;
            menu
        }
        Place::SceneObjects(id) => {
            let placed = &project.scenes[id].objects.ids;
            let mut items = Vec::new();
            for object in placed {
                let Some(found) = project.objects.get(object) else {
                    continue;
                };
                let place = Place::Object(Thing {
                    scene: id.clone(),
                    id: object.clone(),
                });
                let item = Item::new(&found.name, Act::Open(place));
                items.push(item.with_note(status(project, texts, object, found)));
            }
            let new = Act::Begin(Place::NewObject(id.clone()));
            items.push(Item::new(&texts.new_object, new));
            if project
                .objects
                .keys()
                .any(|object| !placed.contains(object))
            {
                let known = Act::Open(Place::KnownObject(id.clone()));
                items.push(Item::new(&texts.known_object, known));
            }
            items.push(go_on);
            Menu::new(items)
        }
        Place::KnownObject(id) => {
            let placed = &project.scenes[id].objects.ids;
            let others = project.objects.iter();
            let others = others.filter(|(object, _)| !placed.contains(object));
            let items = others
                .map(|(id, object)| Item::new(&object.name, Act::PlaceObject(id.clone())))
                .collect();
            Menu::new(items)
        }
        Place::SceneExits(id) => {
            let exits = &project.scenes[id].exits;
            let mut items = Vec::new();
            for (direction, exit) in exits {
                let target = project.scenes.get(&exit.to);
                let target = target.map_or(exit.to.as_str(), |scene| scene.title.as_str());
                let label = format!("{}: {target}", project.direction_name(*direction));
                let act = Act::Begin(Place::ExitTarget(id.clone(), *direction));
                let note = if exit.when.is_some() {
                    texts.conditional.as_str()
                } else {
                    ""
                };
                items.push(Item::new(label, act).with_note(note));
            }
            if exits.len() < Direction::ALL.len() {
                let new = Act::Begin(Place::ExitDirection(id.clone()));
                items.push(Item::new(&texts.new_exit, new));
            }
            items.push(go_on);
            Menu::new(items)
        }
        Place::ExitDirection(id) => {
            let exits = &project.scenes[id].exits;
            let free = Direction::ALL.into_iter();
            let free = free.filter(|direction| !exits.contains_key(direction));
            let items = free
                .map(|direction| {
                    let act = Act::Continue(Place::ExitTarget(id.clone(), direction));
                    Item::new(project.direction_name(direction), act)
                })
                .collect();
            Menu::new(items)
        }
        Place::ExitTarget(id, direction) => {
            let exit = project.scenes[id].exits.get(direction);
            let new = Act::Continue(Place::ExitNewScene(id.clone(), *direction));
            let mut items = vec![Item::new(&texts.to_new_scene, new)];
            for (target, scene) in project.scenes.iter().filter(|(target, _)| *target != id) {
                items.push(Item::new(&scene.title, Act::Lead(target.clone())));
            }
            if exit.is_some() {
                items.push(Item::new(&texts.remove_exit, Act::RemoveExit));
            }
            let mut menu = Menu::new(items);
            let current = exit.and_then(|exit| project.scenes.get(&exit.to));
            menu.select(current.map_or("", |scene| scene.title.as_str()));
            menu
        }
        Place::WayBack(..) => Menu::new(vec![
            Item::new(&texts.yes, Act::ComeBack(true)),
            Item::new(&texts.no, Act::ComeBack(false)),
        ]),
        Place::ObjectVerbs(object) => {
            let mut items = Vec::new();
            for (verb, shown) in project.verbs() {
                let open = Act::Open(Place::VerbText(object.clone(), verb.to_owned()));
                items.push(match project.reply(&object.id, verb) {
                    Reply::Nothing => Item::new(format!("[ ] {shown}"), open),
                    Reply::Says(_) => Item::new(format!("[x] {shown}"), open),
                    Reply::ByHand => {
                        let file = project.object_file(&object.id);
                        let why = Act::Say(fill(&texts.cannot_edit, &[("file", file)]));
                        Item::new(format!("[x] {shown}"), why).with_note(&texts.by_hand)
                    }
                });
            }
            let other = Act::Open(Place::OtherVerb(object.clone()));
            // At the top, where a long list does not hide them.
            items.insert(0, Item::new(&texts.other_verb, other));
            items.insert(0, go_on);
            Menu::new(items)
        }
        Place::ObjectCarry(object) => {
            let found = &project.objects[&object.id];
            let mut menu = Menu::new(vec![
                Item::new(&texts.carry_no, Act::Carry(Carry::No)),
                Item::new(&texts.carry_yes, Act::Carry(Carry::Yes)),
                Item::new(&texts.carry_wear, Act::Carry(Carry::Wear)),
            ]);
            menu.select(carry_text(texts, found));
            menu
        }
        _ => return None,
    })
}

fn carry_text<'a>(texts: &'a Texts, object: &Object) -> &'a str {
    if object.wearable {
        &texts.carry_wear
    } else if object.portable {
        &texts.carry_yes
    } else {
        &texts.carry_no
    }
}

fn scene_menu(project: &Project, texts: &Texts, id: &str) -> Vec<Item<Act>> {
    let scene = &project.scenes[id];
    let open = |label: &str, place: Place, value: &str| {
        let note = if value.is_empty() {
            &texts.empty
        } else {
            value
        };
        Item::new(label, Act::Open(place)).with_note(shorten(note))
    };
    let names = scene.objects.ids.iter();
    let names: Vec<&str> = names
        .filter_map(|id| project.objects.get(id))
        .map(|object| object.name.as_str())
        .collect();
    let exits = scene.exits.keys();
    let exits: Vec<&str> = exits.map(|d| project.direction_name(*d)).collect();
    let image = project.image(id).unwrap_or_default();
    let id = || id.to_owned();
    let mut items = vec![Item::new(&texts.test_scene, Act::Test(id()))];
    let mut others = project.scenes.iter();
    if let Some((next, scene)) = others.find(|(_, scene)| scene.text.is_empty()) {
        let label = fill(&texts.next_to_write, &[("name", &scene.title)]);
        items.push(Item::new(label, Act::Begin(Place::SceneText(next.clone()))));
    }
    items.extend([
        open(&texts.title, Place::SceneTitle(id()), &scene.title),
        open(&texts.text, Place::SceneText(id()), &scene.text),
        open(&texts.image, Place::SceneImage(id()), &image),
        open(&texts.objects, Place::SceneObjects(id()), &names.join(", ")),
        open(&texts.exits, Place::SceneExits(id()), &exits.join(", ")),
        Item::new(&texts.go_home, Act::Home),
    ]);
    items
}

fn object_menu(project: &Project, texts: &Texts, id: &Thing) -> Vec<Item<Act>> {
    let object = &project.objects[&id.id];
    let open = |label: &str, place: Place, value: &str| {
        let note = if value.is_empty() {
            &texts.empty
        } else {
            value
        };
        Item::new(label, Act::Open(place)).with_note(shorten(note))
    };
    let verbs = project.verbs().into_iter();
    let verbs: Vec<&str> = verbs
        .filter(|(verb, _)| project.reply(&id.id, verb) != Reply::Nothing)
        .map(|(_, shown)| shown)
        .collect();
    let aliases = object.aliases.join(", ");
    let carry = carry_text(texts, object);
    let mut items = vec![
        open(&texts.name, Place::ObjectName(id.clone()), &object.name),
        open(&texts.aliases, Place::ObjectAliases(id.clone()), &aliases),
        open(
            &texts.text,
            Place::ObjectText(id.clone()),
            &object.description,
        ),
        open(
            &texts.verbs,
            Place::ObjectVerbs(id.clone()),
            &verbs.join(", "),
        ),
        open(&texts.carry, Place::ObjectCarry(id.clone()), carry),
    ];
    if is_portable(project, id) {
        let text = object.in_scene.as_deref().unwrap_or_default();
        let place = Place::ObjectInScene(id.clone());
        items.push(open(&texts.in_scene, place, text));
    }
    if !id.scene.is_empty() {
        items.push(Item::new(&texts.remove_object, Act::RemoveObject));
    }
    items.push(Item::new(&texts.back, Act::Back));
    items
}

/// The beginning of a text, to recognize it in a menu.
fn shorten(text: &str) -> String {
    const LENGTH: usize = 40;
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= LENGTH {
        return line;
    }
    let start: String = line.chars().take(LENGTH - 1).collect();
    format!("{}…", start.trim_end())
}
