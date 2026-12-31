//! Uses the tools as a model would, on small games.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use rmcp::handler::server::wrapper::Parameters;

use super::server::*;
use super::workshop::Workshop;

/// A game that is deleted at the end of the test.
struct Desk {
    folder: PathBuf,
    server: Server,
}

impl Desk {
    fn new(name: &str) -> Self {
        let name = format!("spector-mcp-{}-{name}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        let _ = fs::remove_dir_all(&folder);
        let desk = Desk {
            server: Self::connect(&folder),
            folder,
        };
        desk.write("game.json", r#"{ "title": "A", "language": "es" }"#);
        desk.write("scenes/start.md", START);
        desk.write("scenes/street.md", "---\ntitle: Calle\nending: true\n---\n");
        desk.write("objects/bench.json", BENCH);
        desk.write(
            "objects/robe.json",
            r#"{ "name": "bata", "wearable": true }"#,
        );
        desk
    }

    fn connect(folder: &std::path::Path) -> Server {
        Server::new(Workshop::new(folder, folder.join("history/changes.json")))
    }

    fn write(&self, file: &str, text: &str) {
        let path = self.folder.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn read(&self, file: &str) -> String {
        fs::read_to_string(self.folder.join(file)).unwrap()
    }

    fn see_object(&self, object: &str) -> String {
        let object = object.to_owned();
        let seen = self.server.read_object(Parameters(ObjectId { object }));
        seen.unwrap()
    }

    fn see_scene(&self, scene: &str) -> String {
        let scene = scene.to_owned();
        let seen = self.server.read_scene(Parameters(SceneId { scene }));
        seen.unwrap()
    }

    fn play(&self, commands: &[&str]) -> String {
        let commands = commands.iter().map(ToString::to_string).collect();
        let trial = Trial {
            commands,
            ..Trial::default()
        };
        self.server.play(Parameters(trial)).unwrap()
    }
}

impl Drop for Desk {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

const START: &str = "\
---
# La primera
title: Taller
exits:
  north: street # de momento
objects: [bench, robe]
---

Hace frío.
";

const BENCH: &str = r#"{
  "name": "banco de trabajo",
  "aliases": ["cajón"],
  "description": "Uno de los cajones no cierra bien."
}
"#;

fn drawer() -> ActionChanges {
    ActionChanges {
        object: "bench".to_owned(),
        verb: Some("open".to_owned()),
        when: Some("wears robe".to_owned()),
        otherwise: Some("Tienes las manos heladas.".to_owned()),
        say: Some("El cajón cede.".to_owned()),
        set: Some(BTreeMap::from([("drawer_open".to_owned(), true.into())])),
        ..ActionChanges::default()
    }
}

#[test]
fn a_rule_can_be_written_tried_and_undone() {
    let desk = Desk::new("rule");
    let before = desk.read("objects/bench.json");
    desk.see_object("bench");
    let report = desk.server.set_action(Parameters(drawer())).unwrap();
    assert!(report.contains(r#""when": "wears robe""#), "{report}");
    assert!(
        report.contains("nothing depends on the fact `drawer_open`"),
        "{report}"
    );

    let transcript = desk.play(&["abrir cajón", "usar bata", "abrir cajón"]);
    let positions: Vec<usize> = ["manos heladas", "Te pones", "El cajón cede", "drawer_open"]
        .iter()
        .map(|text| transcript.find(text).expect(text))
        .collect();
    assert!(positions.is_sorted(), "{transcript}");

    // Another server, as after closing the program.
    let server = Desk::connect(&desk.folder);
    assert!(server.undo().unwrap().contains("add an action to `bench`"));
    assert_eq!(desk.read("objects/bench.json"), before);
    assert!(server.undo().is_err());
}

#[test]
fn what_would_break_the_game_is_not_saved() {
    let desk = Desk::new("breaks");
    desk.see_object("bench");
    let before = desk.read("objects/bench.json");
    let wrong: [(&str, ActionChanges); 4] = [
        (
            "unknown verb `wibble`",
            ActionChanges {
                verb: Some("wibble".to_owned()),
                ..drawer()
            },
        ),
        (
            "the scene `nowhere` does not exist",
            ActionChanges {
                goto: Some("nowhere".to_owned()),
                ..drawer()
            },
        ),
        (
            "unexpected `>`",
            ActionChanges {
                when: Some("coins > 3".to_owned()),
                ..drawer()
            },
        ),
        (
            "there is no number 1",
            ActionChanges {
                number: Some(1),
                ..drawer()
            },
        ),
    ];
    for (reason, action) in wrong {
        let error = desk.server.set_action(Parameters(action)).unwrap_err();
        assert!(error.contains(reason), "{error}");
        assert_eq!(desk.read("objects/bench.json"), before);
    }
    assert!(desk.server.undo().is_err());
}

#[test]
fn does_not_write_over_what_it_has_not_read() {
    let desk = Desk::new("unread");
    let error = desk.server.set_action(Parameters(drawer())).unwrap_err();
    assert!(error.contains("Read objects/bench.json"), "{error}");
    assert_eq!(desk.read("objects/bench.json"), BENCH);

    desk.see_object("bench");
    let edited = BENCH.replace("no cierra bien", "está atascado");
    desk.write("objects/bench.json", &edited);
    let error = desk.server.set_action(Parameters(drawer())).unwrap_err();
    assert!(error.contains("changed since you read it"), "{error}");
    assert_eq!(desk.read("objects/bench.json"), edited);

    desk.see_object("bench");
    desk.server.set_action(Parameters(drawer())).unwrap();
    // Nor does it undo over a change made by hand.
    let by_hand = desk.read("objects/bench.json").replace("cede", "cruje");
    desk.write("objects/bench.json", &by_hand);
    assert!(desk.server.undo().unwrap_err().contains("would lose"));
    assert_eq!(desk.read("objects/bench.json"), by_hand);
}

#[test]
fn exits_get_conditions_and_keep_comments() {
    let desk = Desk::new("exits");
    desk.see_scene("start");
    let exit = |when: &str, otherwise: &str| ExitChanges {
        scene: "start".to_owned(),
        direction: "north".to_owned(),
        when: Some(when.to_owned()),
        otherwise: Some(otherwise.to_owned()),
        ..ExitChanges::default()
    };
    let set = |exit| desk.server.set_exit(Parameters(exit)).unwrap();
    set(exit("wears robe", "Fuera: hiela.\n\nMucho."));
    let written = desk.read("scenes/start.md");
    let expected = "  north: # de momento\n    to: street\n    when: wears robe\n    \
                    otherwise: \"Fuera: hiela.\\n\\nMucho.\"\n";
    assert!(
        written.contains(expected) && written.contains("# La primera"),
        "{written}"
    );
    let transcript = desk.play(&["norte", "usar bata", "norte"]);
    assert!(transcript.contains("Fuera: hiela."), "{transcript}");
    assert!(transcript.contains("== Calle =="), "{transcript}");

    set(exit("", ""));
    assert!(!desk.read("scenes/start.md").contains("when"));
}

#[test]
fn scenes_limit_verbs_and_have_their_own_texts() {
    let desk = Desk::new("replies");
    desk.see_scene("start");
    desk.see_object("bench");
    desk.server.set_action(Parameters(drawer())).unwrap();
    let place = Place {
        scene: "start".to_owned(),
        object: "bench".to_owned(),
        verbs: Some(vec!["look".to_owned()]),
    };
    let report = desk.server.place_object(Parameters(place)).unwrap();
    assert!(report.contains("does not list that verb"), "{report}");
    let reply = |text: &str| SceneReply {
        scene: "start".to_owned(),
        verb: "look".to_owned(),
        object: "bench".to_owned(),
        text: text.to_owned(),
        ..SceneReply::default()
    };
    let set = |text| desk.server.set_scene_reply(Parameters(reply(text)));
    set("Lleno de serrín.").unwrap();
    let written = desk.read("scenes/start.md");
    assert!(
        written.contains("objects:\n  bench: [look]\n  robe:\n")
            && written.ends_with("\nHace frío.\n\n## look bench\n\nLleno de serrín.\n"),
        "{written}"
    );
    assert!(desk.play(&["mirar banco"]).contains("Lleno de serrín."));
    assert!(set("Uno\n## dos").is_err());
    set("").unwrap();
    assert!(desk.read("scenes/start.md").ends_with("\nHace frío.\n"));
}

#[test]
fn a_game_can_grow_from_its_first_scene() {
    let desk = Desk::new("grow");
    let new = NewScene {
        title: "El sótano".to_owned(),
        text: Some("Huele a humedad.".to_owned()),
        ..NewScene::default()
    };
    let report = desk.server.create_scene(Parameters(new)).unwrap();
    assert!(report.contains("Created the scene `sotano`"), "{report}");
    assert!(
        report.contains("nothing leads to the scene `sotano`"),
        "{report}"
    );
    let new = NewObject {
        name: "llave".to_owned(),
        scene: "sotano".to_owned(),
        qualities: Qualities {
            description: Some("Pesa.\n\nEstá oxidada.".to_owned()),
            carry: Some(Taken::Yes),
            ..Qualities::default()
        },
    };
    let report = desk.server.create_object(Parameters(new)).unwrap();
    assert!(report.contains("Created the object `llave`"), "{report}");
    // Two long texts for the same verb do not end in the same section.
    for (when, say) in [("not has llave", "Uno.\n\nDos."), ("", "Tres.\n\nCuatro.")] {
        let action = ActionChanges {
            object: "llave".to_owned(),
            verb: Some("read".to_owned()),
            when: Some(when.to_owned()),
            say: Some(say.to_owned()),
            ..ActionChanges::default()
        };
        desk.server.set_action(Parameters(action)).unwrap();
    }
    let seen = desk.see_object("llave");
    assert!(
        seen.contains("Está oxidada.") && seen.contains("Dos.") && seen.contains("Cuatro."),
        "{seen}"
    );
    let verb = NewVerb {
        words: "dar cuerda".to_owned(),
    };
    let report = desk.server.add_verb(Parameters(verb)).unwrap();
    assert!(report.contains("`dar-cuerda`"), "{report}");

    // Each change is undone on its own, and what it created disappears.
    for _ in 0..5 {
        desk.server.undo().unwrap();
    }
    for file in [
        "scenes/sotano.md",
        "objects/llave.json",
        "objects/OBJECTS.md",
        "config/vocabulary.json",
    ] {
        assert!(!desk.folder.join(file).exists(), "{file}");
    }
}

#[test]
fn helps_with_a_game_that_has_mistakes() {
    let desk = Desk::new("mistakes");
    desk.write("objects/lamp.json", r#"{ "name": "farol", "wat": 1 }"#);
    let summary = desk.server.read_game().unwrap();
    assert!(summary.contains("objects/lamp.json"), "{summary}");
    assert!(desk.server.check_game().unwrap().contains("unknown field"));
    desk.see_object("bench");
    let report = desk.server.set_action(Parameters(drawer())).unwrap();
    assert!(report.contains("still has these mistakes"), "{report}");
}
