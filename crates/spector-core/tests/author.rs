//! Writes games with `Project`, and checks both their files and that they can be played.

use std::fs;
use std::path::{Path, PathBuf};

use spector_core::{Carry, Direction, EditError, Output, Project, Reply, Session, create_game};

/// A folder that is deleted at the end of the test.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("spector-author-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Folder(path)
    }

    fn write(&self, file: &str, text: &str) {
        let path = self.0.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn read(&self, file: &str) -> String {
        fs::read_to_string(self.0.join(file)).unwrap()
    }

    fn project(&self) -> Project {
        open(&self.0)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn open(folder: &Path) -> Project {
    Project::open(folder).unwrap_or_else(|problems| panic!("{problems:?}"))
}

#[test]
fn a_game_written_from_nothing_can_be_played() {
    let folder = Folder::new("new");
    create_game(&folder.0, "Prueba", "", "es").unwrap();
    let project = folder.project();
    assert_eq!(project.start(), None);
    assert!(project.game.is_none());

    project.add_start("La cocina").unwrap();
    let project = folder.project();
    project
        .set_scene_text("start", "Hace frío.\n\nMucho.")
        .unwrap();
    let cellar = project.add_scene("El sótano: año 12").unwrap();
    assert_eq!(cellar, "sotano-ano-12");
    folder
        .project()
        .set_exit("start", Direction::Down, &cellar)
        .unwrap();
    let door = folder
        .project()
        .add_object("start", "puerta del sótano")
        .unwrap();
    assert_eq!(door, "puerta-sotano");
    let project = folder.project();
    project
        .set_object_description(&door, "Está hinchada.")
        .unwrap();
    project
        .set_reply("start", &door, "open", "Cruje.\n\nY se abre.")
        .unwrap();
    let hat = folder.project().add_object("start", "gorro").unwrap();
    folder.project().set_carry(&hat, Carry::Wear).unwrap();
    let verb = folder.project().add_verb("dar cuerda").unwrap().unwrap();
    folder
        .project()
        .set_reply("start", &hat, &verb, "No es un reloj.")
        .unwrap();

    let game = folder.project().game.expect("the game has no errors");
    let mut session = Session::new(game, folder.0.join("saves"));
    let Output::Scene { text, .. } = &session.start()[0] else {
        panic!("begins with a scene");
    };
    assert!(text.starts_with("Hace frío.\n\nMucho."), "{text}");
    let mut says = |line: &str| format!("{:?}", session.input(line));
    assert!(says("abrir puerta").contains("Y se abre."));
    assert!(says("mirar puerta").contains("Está hinchada."));
    assert!(says("dar cuerda al gorro").contains("No es un reloj."));
    assert!(says("usar gorro").contains("Te pones"));
    assert!(says("bajar").contains("El sótano: año 12"));
}

#[test]
fn a_scene_shows_the_image_with_its_name() {
    let folder = by_hand("images");
    folder.write("scenes/yard.md", "---\ntitle: A\nimage: Other.png\n---\n");
    folder.write("scenes/Attic.md", "---\ntitle: B\n---\n");
    let image_of = |scene: &str| {
        let project = folder.project();
        let image = project.image(scene);
        let game = project.game.expect("the game has no errors");
        assert_eq!(game.scenes[scene].image, image);
        image
    };
    assert_eq!(image_of("start"), None);

    folder.write("images/Start.JPG", "");
    folder.write("images/start.txt", "");
    folder.write("images/attic.jpeg", "");
    folder.write("images/yard.png", "");
    assert_eq!(image_of("start").as_deref(), Some("Start.JPG"));
    assert_eq!(image_of("Attic").as_deref(), Some("attic.jpeg"));
    // The one its author chose, even if it is missing.
    assert_eq!(image_of("yard").as_deref(), Some("Other.png"));
    folder.write("images/OTHER.png", "");
    let expected = if folder.0.join("images/Other.png").exists() {
        // This system does not tell capital letters apart.
        "Other.png"
    } else {
        "OTHER.png"
    };
    assert_eq!(image_of("yard").as_deref(), Some(expected));

    let is_repeated = || {
        let warnings = folder.project().warnings;
        let mut warnings = warnings.iter().map(|warning| &warning.message);
        warnings.any(|message| message.contains("have the name of this scene"))
    };
    assert!(!is_repeated());
    folder.write("images/start.png", "");
    assert_eq!(image_of("start").as_deref(), Some("start.png"));
    assert!(is_repeated());
}

#[test]
fn does_not_create_a_game_over_another() {
    let folder = Folder::new("exists");
    create_game(&folder.0, "Uno", "", "es").unwrap();
    let again = create_game(&folder.0, "Otro", "", "es");
    assert!(matches!(again, Err(EditError::GameExists)));
    assert!(folder.read("game.json").contains("Uno"));
}

const SCENE: &str = "\
---
# Primera escena
title: Pasillo   # provisional
exits:
  north:
    to: street
    when: open
    otherwise: Está cerrada.
objects:
  clock: [look]
---

Un pasillo
muy largo.

## look clock

Parado.
";

const CLOCK: &str = r#"{
  "name": "reloj",
  "when": "not gone",
  "actions": [
    { "verb": "open", "when": "ready", "otherwise": "Aún no.", "say": "Ya.", "set": { "open": true } },
    { "verb": "use", "with": "clock", "say": "Uno." }
  ]
}
"#;

fn by_hand(name: &str) -> Folder {
    let folder = Folder::new(name);
    folder.write("game.json", r#"{ "title": "A", "language": "es" }"#);
    folder.write("scenes/start.md", SCENE);
    folder.write("scenes/street.md", "---\ntitle: Calle\n---\n");
    folder.write("objects/clock.json", CLOCK);
    folder
}

#[test]
fn respects_what_was_written_by_hand() {
    let folder = by_hand("by-hand");
    let project = folder.project();
    project.set_scene_title("start", "Recibidor").unwrap();
    project.set_scene_text("start", "Huele a cera.").unwrap();
    project
        .set_exit("start", Direction::North, "start")
        .unwrap();
    project
        .set_exit("start", Direction::East, "street")
        .unwrap();
    project.place_object("start", "clock").unwrap();
    let expected = SCENE
        .replace("title: Pasillo   #", "title: Recibidor   #")
        .replace("Un pasillo\nmuy largo.", "Huele a cera.")
        .replace("to: street", "to: start")
        .replace("cerrada.\n", "cerrada.\n  east: street\n");
    assert_eq!(folder.read("scenes/start.md"), expected);

    let project = folder.project();
    project.set_reply("start", "clock", "open", "Tic.").unwrap();
    let written = folder.read("objects/clock.json");
    assert!(
        written.contains(r#""otherwise": "Aún no.""#)
            && written.contains(r#""set": { "open": true }"#)
            && written.contains(r#""say": "Tic.""#),
        "{written}"
    );
    // The scene limits the verbs of the clock, so it must allow the new one.
    assert!(
        folder
            .read("scenes/start.md")
            .contains("clock: [look, open]")
    );
    // Removing the text does not remove the consequences.
    folder
        .project()
        .set_reply("start", "clock", "open", "")
        .unwrap();
    assert!(folder.read("objects/clock.json").contains(r#""set""#));
}

#[test]
fn refuses_what_it_would_spoil() {
    let folder = by_hand("refuses");
    let before = folder.read("scenes/start.md");
    let project = folder.project();
    assert_eq!(project.reply("clock", "use"), Reply::ByHand);
    let refused = project.set_reply("start", "clock", "use", "Dos.");
    assert!(matches!(refused, Err(EditError::ByHand { .. })));
    // Without the object, the section about it would be a mistake.
    let refused = project.remove_object("start", "clock");
    assert!(matches!(refused, Err(EditError::HasSection { .. })));
    // It would become a section.
    let refused = project.set_scene_text("start", "Hola\n\n## adiós");
    assert!(matches!(refused, Err(EditError::ByHand { .. })));
    assert_eq!(folder.read("scenes/start.md"), before);
    assert_eq!(folder.read("objects/clock.json"), CLOCK);
}

#[test]
fn keeps_windows_line_ends() {
    let folder = by_hand("crlf");
    folder.write("scenes/start.md", &SCENE.replace('\n', "\r\n"));
    let project = folder.project();
    project.set_scene_title("start", "Recibidor").unwrap();
    let expected = SCENE.replace("Pasillo", "Recibidor").replace('\n', "\r\n");
    assert_eq!(folder.read("scenes/start.md"), expected);
}

#[test]
fn long_texts_stay_in_their_section() {
    let folder = by_hand("sections");
    let note =
        r#"{ "name": "nota", "actions": [{ "verb": "read", "say": { "section": "note" } }] }"#;
    folder.write("objects/note.json", note);
    folder.write(
        "objects/OBJECTS.md",
        "Apuntes.\n\n## note\n\nUno.\n\n## other\n\nDos.\n",
    );
    let project = folder.project();
    assert_eq!(
        project.reply("note", "read"),
        Reply::Says("Uno.".to_owned())
    );
    project
        .set_reply("street", "note", "read", "Tres.")
        .unwrap();
    assert_eq!(
        folder.read("objects/OBJECTS.md"),
        "Apuntes.\n\n## note\n\nTres.\n\n## other\n\nDos.\n"
    );
}

#[test]
fn opens_games_with_mistakes() {
    let folder = by_hand("mistakes");
    folder.write("scenes/broken.md", "no front matter");
    folder.write(
        "scenes/lost.md",
        "---\ntitle: X\nexits: { up: nowhere }\n---\n",
    );
    let project = folder.project();
    assert!(project.game.is_none());
    assert!(!project.errors.is_empty());
    assert!(project.scenes.contains_key("lost") && !project.scenes.contains_key("broken"));
    // The broken file is not overwritten by a new scene.
    assert_eq!(project.add_scene("Broken").unwrap(), "broken-2");
    project.set_exit("lost", Direction::Up, "street").unwrap();
    assert!(folder.read("scenes/lost.md").contains("  up: street\n"));
}

#[test]
fn recognizes_verbs_and_directions_already_known() {
    let folder = by_hand("verbs");
    let project = folder.project();
    assert_eq!(
        project.add_verb("Tira de").unwrap().as_deref(),
        Some("pull")
    );
    for not_for_objects in ["norte", "grabar", "coger", " "] {
        assert_eq!(project.add_verb(not_for_objects).unwrap(), None);
    }
    assert!(!folder.0.join("config").exists());
    let verbs = project.verbs();
    assert!(verbs.contains(&("pull", "estirar")) && verbs.contains(&("use", "usar")));
}
