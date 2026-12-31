//! Plays whole games through the public interface.

use std::fs;
use std::path::{Path, PathBuf};

use spector_core::{Output, Palette, Problem, Session, load};

/// A folder that is deleted at the end of the test.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str, files: &[(&str, &str)]) -> Self {
        let root = std::env::temp_dir().join(format!("spector-{name}-{}", std::process::id()));
        for (file, content) in files {
            let path = root.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, content).unwrap();
        }
        Folder(root)
    }

    fn game(&self) -> Session {
        Session::new(load(&self.0).unwrap().game, self.0.join("saves"))
    }

    fn errors(&self) -> Vec<String> {
        let errors = load(&self.0).expect_err("the game has errors");
        errors.iter().map(Problem::to_string).collect()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The demo, just started. The folder is for its saved games.
fn demo(saves: &Folder) -> Session {
    demo_with_options(saves, false)
}

fn demo_with_options(saves: &Folder, options: bool) -> Session {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/demo");
    let mut loaded = load(&folder).expect("the demo loads");
    assert_eq!(loaded.warnings, []);
    loaded.game.settings.input.options = options;
    let mut game = Session::new(loaded.game, saves.0.clone());
    game.start();
    game
}

fn say(session: &mut Session, line: &str) -> String {
    let texts: Vec<String> = session
        .input(line)
        .into_iter()
        .map(|output| match output {
            Output::Scene { title, text } => format!("[{title}] {text}"),
            Output::Text(text) => text,
            Output::TheEnd => "[the end]".to_owned(),
        })
        .collect();
    texts.join("\n")
}

/// Types a line and checks that the answer contains a text.
#[track_caller]
fn expect(session: &mut Session, line: &str, expected: &str) {
    let answer = say(session, line);
    assert!(answer.contains(expected), "`{line}` was answered: {answer}");
}

#[test]
fn the_demo_can_be_finished_by_typing() {
    let saves = Folder::new("typing", &[]);
    let mut game = demo(&saves);
    for (line, expected) in [
        ("lee la carta", "Abrígate"),
        ("usar carta", "Abrígate"),
        ("dormir", "tictac"),
        ("usar cama", "tictac"),
        ("coger la bata", "Ahora llevas"),
        ("bajar la escalera", "[La cocina]"),
        ("ir al este", "cerrada con llave"),
        ("usar llave en puerta", "Primero tendrías que llevarlo"),
        ("¡Coge la llave!", "llave oxidada"),
        ("usar la llave en la puerta del sótano", "cede"),
        ("usar llave en puerta", "ya está abierta"),
        ("ir al sótano", "[El sótano]"),
        ("coger manivela", "No ves nada."),
        ("abrir cajon", "manos tan heladas"),
        ("usar la bata", "Te pones"),
        ("usar la bata", "Te quitas"),
        ("usar cajón", "manos tan heladas"),
        ("usar la bata", "Te pones"),
        ("inventario", "bata de lana (en uso)"),
        ("usar cajon rápidamente", "manivela"),
        ("abrir cajon", "ya está abierto"),
        ("coge manivela", "Ahora llevas"),
        ("oeste. norte", "[El pasillo]"),
        ("norte", "no se mueve"),
        ("ir a la puerta", "no se mueve"),
        ("abrir puerta", "No se mueve"),
        ("usar puerta", "No se mueve"),
        ("dar cuerda al reloj", "Falta una pieza"),
        ("usar manivela con reloj", "arranca"),
        ("grabar", "Partida grabada"),
    ] {
        expect(&mut game, line, expected);
    }
    for line in ["norte", "ir a la puerta", "abrir puerta", "usar puerta"] {
        let mut game = demo(&saves);
        say(&mut game, "cargar");
        expect(&mut game, line, "[La calle]");
        assert!(game.is_over());
    }
}

#[test]
fn the_demo_can_be_finished_with_options() {
    let saves = Folder::new("choosing", &[]);
    let mut game = demo_with_options(&saves, true);
    for label in [
        "Leer la carta",
        "Coger: bata de lana",
        "Ir: abajo",
        "Coger: llave oxidada",
        "Abrir la puerta con la llave",
        "Ir: este",
    ] {
        choose(&mut game, label);
    }
    expect(&mut game, "usa la bata", "Te pones");
    for label in [
        "Abrir el cajón del banco",
        "Coger: manivela de latón",
        "Ir: oeste",
        "Ir: norte",
        "Dar cuerda al reloj con la manivela",
        "Ir: norte",
    ] {
        choose(&mut game, label);
    }
    assert!(game.is_over());
    assert!(game.choices().is_empty());
}

#[track_caller]
fn choose(session: &mut Session, label: &str) {
    let choices = session.choices();
    let index = choices.iter().position(|choice| choice.label == label);
    let index = index.unwrap_or_else(|| panic!("no option `{label}` in {choices:?}"));
    say(session, &(index + 1).to_string());
}

#[test]
fn several_commands_fit_in_a_line() {
    let saves = Folder::new("several", &[]);
    let mut game = demo(&saves);
    expect(&mut game, "coge la bata y la carta, baja", "Ya lo llevas");
    // The mistake about the letter stops the rest.
    assert_eq!(game.state().scene, "start");
    expect(
        &mut game,
        "baja; coge la llave y usa la llave en la puerta",
        "cede",
    );
    expect(&mut game, "deja la bata y la llave, inventario", "carta");
    assert_eq!(game.state().inventory, ["letter"]);
    // Clothes need not be taken first.
    expect(&mut game, "usa la bata", "Te pones");
    expect(&mut game, "dejar bata", "Dejas aquí");
    assert!(game.state().worn.is_empty());
}

#[test]
fn mistakes_get_friendly_answers() {
    let saves = Folder::new("mistakes", &[]);
    let mut game = demo(&saves);
    let before = game.state().clone();
    for (line, expected) in [
        ("examinra cama", "No reconozco ese comando."),
        ("examinar cam", "No ves nada."),
        ("examinar lámpara", "No ves nada."),
        ("examinar ventana", "nada especial en «ventana»"),
        ("programar", "No reconozco ese comando."),
        ("coger", "«coger …»"),
        ("cama", "¿Qué quieres hacer con esto: cama?"),
        ("ir", "¿Hacia dónde?"),
        ("ir a la playa", "llegar a «playa»"),
        ("ir a la cama", "a tu alcance"),
        ("???", "Escribe un verbo"),
        ("ponerse la bata", "No reconozco ese comando."),
        // The demo words this one in its own way.
        ("comer cama", "en esta casa"),
    ] {
        expect(&mut game, line, expected);
    }
    assert_eq!(game.state(), &before);
}

#[test]
fn help_is_offered_after_several_mistakes_in_a_row() {
    let saves = Folder::new("stuck", &[]);
    let mut game = demo(&saves);
    let stuck = game.messages().stuck.clone();
    let mut offered = |line: &str| say(&mut game, line).contains(&stuck);
    assert!(!offered("blablabla"));
    assert!(!offered("blablabla"));
    assert!(!offered("mirar"));
    assert!(!offered("blablabla"));
    assert!(!offered("blablabla"));
    assert!(offered("blablabla"));
}

#[test]
fn hidden_objects_are_not_revealed() {
    let folder = Folder::new(
        "hidden",
        &[
            ("game.json", ENGLISH_GAME),
            (
                "scenes/start.md",
                "---\ntitle: Room\nobjects: [lever]\n---\nA room.",
            ),
            ("objects/lever.json", r#"{"name": "lever", "hidden": true}"#),
        ],
    );
    let mut game = folder.game();
    assert_eq!(say(&mut game, "examine levr"), "You see nothing.");
    assert_eq!(say(&mut game, "examine lever"), "You see nothing special.");
}

#[test]
fn games_can_be_saved_loaded_and_restarted() {
    let saves = Folder::new("saves", &[]);
    let mut game = demo(&saves);
    expect(&mut game, "cargar", "Todavía no has grabado");
    say(&mut game, "coger bata. usar bata. bajar");
    expect(&mut game, "grabar", "Partida grabada: partida");
    expect(&mut game, "grabar Antes del Sótano", "antes del sotano");
    let saved = game.state().clone();

    say(&mut game, "acabar");
    expect(&mut game, "no", "seguimos");
    assert_eq!(game.state(), &saved);
    say(&mut game, "acabar");
    expect(&mut game, "sí", "[El dormitorio]");
    assert!(game.state().worn.is_empty());

    // Saved games outlive the session.
    let mut game = demo(&saves);
    expect(
        &mut game,
        "cargar otra",
        "Tienes: antes del sotano, partida",
    );
    expect(&mut game, "cargar antes del sótano", "[La cocina]");
    assert_eq!(game.state(), &saved);
}

#[test]
fn saved_games_that_no_longer_fit_are_refused() {
    let saves = Folder::new("unusable", &[("save-broken.json", "{}")]);
    let mut game = demo(&saves);
    expect(&mut game, "cargar broken", "no sirve");
    say(&mut game, "grabar");
    let path = saves.0.join("save-partida.json");
    let saved = fs::read_to_string(&path).unwrap();
    fs::write(&path, saved.replace("\"bed\"", "\"sofa\"")).unwrap();
    expect(&mut game, "cargar", "no sirve");
    fs::write(&path, saved.replace("2.0", "1.0")).unwrap();
    expect(&mut game, "cargar", "otra versión");
}

#[test]
fn leaving_asks_for_confirmation() {
    let saves = Folder::new("leaving", &[]);
    let mut game = demo(&saves);
    expect(&mut game, "fin", "¿Quieres salir?");
    // Anything but an answer is a normal command.
    expect(&mut game, "bajar", "[La cocina]");
    say(&mut game, "fin");
    assert_eq!(say(&mut game, "s"), "");
    assert!(game.is_over());
}

#[test]
fn dropped_objects_stay_where_they_were_left() {
    let saves = Folder::new("dropped", &[]);
    let mut game = demo(&saves);
    say(&mut game, "bajar. coger llave");
    assert!(!say(&mut game, "mirar").contains("Algo brilla"));
    say(&mut game, "norte. dejar llave. sur");
    expect(&mut game, "coger llave", "No ves nada.");
    expect(&mut game, "n", "También hay aquí: llave oxidada.");
    expect(&mut game, "coger llave", "Ahora llevas");
}

#[test]
fn scenes_choose_their_picture() {
    let folder = Folder::new(
        "pictures",
        &[
            ("game.json", ENGLISH_GAME),
            ("config/display.json", r#"{"palette": "cpc", "rows": 10}"#),
            (
                "scenes/start.md",
                "---\ntitle: Room\nimage: a.png\ndisplay: { palette: spectrum }\n---\n",
            ),
            ("images/a.png", ""),
        ],
    );
    let mut game = folder.game();
    let (image, display) = game.picture().unwrap();
    assert_eq!((image, display.rows), ("a.png", 10));
    assert_eq!(display.palette, Palette::Spectrum);
    say(&mut game, "text mode");
    assert!(game.picture().is_none());
}

const ENGLISH_GAME: &str = r#"{"title": "Test", "language": "en"}"#;

#[test]
fn plays_in_english_and_asks_which_object() {
    let folder = Folder::new(
        "english",
        &[
            ("game.json", ENGLISH_GAME),
            // Saved by a Windows editor: byte order mark and CRLF.
            (
                "scenes/start.md",
                "\u{feff}---\r\ntitle: Room\r\nobjects: [red, azure]\r\n---\r\nA room.\r\n",
            ),
            (
                "objects/red.json",
                "\u{feff}{\r\n\"name\": \"red key\", \"portable\": true}\r\n",
            ),
            // An id of its own instead of the file name.
            (
                "objects/blue.json",
                r#"{"id": "azure", "name": "blue key", "portable": true}"#,
            ),
        ],
    );
    let mut game = folder.game();
    for (line, answer) in [
        ("take key", "Which one do you mean: red key, blue key?"),
        ("pick up the red key", "You now have: red key."),
        ("look at blue key", "You see nothing special."),
        ("go north", "You can't go that way."),
    ] {
        assert_eq!(say(&mut game, line), answer);
    }
}

#[test]
fn scenes_say_what_can_be_done_with_their_objects() {
    let saves = Folder::new("scene-verbs", &[]);
    let mut game = demo(&saves);
    // The sections are not part of the text of the scene.
    let hallway = say(&mut game, "bajar. norte");
    assert!(!hallway.contains("péndulo") && !hallway.contains('#'));
    for (line, expected) in [
        ("mirar reloj", "junto al péndulo"),
        ("examina el reloj", "junto al péndulo"),
        ("mirar puerta", "sale un cable"),
        ("comer reloj", "Eso no se puede hacer con: reloj de pared."),
        (
            "coger puerta",
            "Eso no se puede hacer con: puerta de la calle.",
        ),
        ("usar reloj", "di también con qué"),
        ("dar cuerda", "Falta una pieza"),
    ] {
        expect(&mut game, line, expected);
    }
}

const CHEST: &str = r#"{"name": "chest", "description": "An old chest.", "actions": [
    {"verb": "open", "say": "From the object.", "set": {"opened": true}},
    {"verb": "open", "with": "key", "say": "Click."}
]}"#;
const HAT: &str = r#"{"name": "hat", "wearable": true, "description": "A red hat."}"#;
const KEY: &str = r#"{"name": "key", "portable": true}"#;

#[test]
fn sections_give_texts_and_objects_give_consequences() {
    let scene = "---\ntitle: Room\nexits: { north: other }\nobjects:\n  \
        chest: [look, open, push]\n  hat: [take, use]\n  key:\n---\nA room.\n\n\
        ## push chest\n\nToo heavy.\n\nReally.\n\n## open chest\nFrom the scene.\n\
        ## open chest key\nIt turns.\n## take hat\nIt is light.\n## use hat\nIt suits you.\n";
    let folder = Folder::new(
        "sections",
        &[
            ("game.json", ENGLISH_GAME),
            ("scenes/start.md", scene),
            ("scenes/other.md", "---\ntitle: Other\n---"),
            ("objects/chest.json", CHEST),
            ("objects/hat.json", HAT),
            ("objects/key.json", KEY),
        ],
    );
    let mut game = folder.game();
    for (line, answer) in [
        ("look", "[Room] A room."),
        ("push chest", "Too heavy.\n\nReally."),
        ("look at chest", "An old chest."),
        ("open chest", "From the scene."),
        ("pull chest", "You can't do that with: chest."),
        ("examine hat", "You can't do that with: hat."),
        ("take key", "You now have: key."),
        // Opening is all the chest can do, so using it is opening it.
        ("open chest with key", "It turns."),
        ("use key on chest", "It turns."),
        ("take hat", "It is light."),
        // The list is about the object in the scene, not in the hands of the player.
        ("examine hat", "A red hat."),
        ("use hat", "It suits you."),
        ("use hat", "You take off: hat."),
        ("go north", "[Other] "),
    ] {
        assert_eq!(say(&mut game, line), answer, "{line}");
    }
    assert!(game.state().facts.contains_key("opened"));
}

#[test]
fn reports_verbs_and_sections_that_do_not_fit() {
    let scene = "---\ntitle: Room\nobjects:\n  chest: [look, juggle, eat, open]\n---\nA room.\n\
        ## Notes\nHello.\n## look chest\n## open chest\nOne.\n## open chest\nTwo.\n\
        ## push chest\nNo.\n## look ghost\nBoo.\n## look hat\nFar away.\n## go chest\nNo.\n\
        ## look\nNo.\n## open the chest\nNo.\n";
    let folder = Folder::new(
        "bad-sections",
        &[
            ("game.json", ENGLISH_GAME),
            ("scenes/start.md", scene),
            ("objects/chest.json", CHEST),
            ("objects/hat.json", HAT),
            ("objects/key.json", KEY),
        ],
    );
    let expected = [
        "unknown verb `juggle` in the object `chest`",
        "the section `Notes` does not begin with a known verb",
        "the section `look chest` has no text",
        "the section `open chest` is repeated",
        "the section `push chest` uses a verb that is not in the list of `chest`",
        "the section `look ghost` names an unknown object: `ghost`",
        "the section `look hat` is about `hat`, which is not in this scene",
        "the section `go chest` does not begin with a known verb",
        "the section `look` must name one or two objects",
        "the section `open the chest` names an unknown object: `the`",
        "`eat` does nothing with `chest`: add a section with its text, or an action to the object",
    ];
    assert_eq!(
        folder.errors(),
        expected.map(|message| format!("scenes/start.md: {message}"))
    );
}

#[test]
fn wrong_ways_tell_the_right_ones() {
    let saves = Folder::new("ways", &[]);
    let mut game = demo(&saves);
    say(&mut game, "bajar. norte");
    for line in ["salir", "oeste"] {
        expect(
            &mut game,
            line,
            "No puedes ir por ahí. Puedes ir: norte, sur.",
        );
    }
    expect(&mut game, "ir a la playa", "«playa» desde aquí. Puedes ir");

    let scene = "---\ntitle: Room\nexits:\n  north: start\n  south: { to: start, hidden: true }\n  \
        east: { to: start, when: never }\n---\n";
    let folder = Folder::new(
        "secret-ways",
        &[("game.json", ENGLISH_GAME), ("scenes/start.md", scene)],
    );
    let mut game = folder.game();
    for line in ["west", "east"] {
        assert_eq!(
            say(&mut game, line),
            "You can't go that way. You can go: north."
        );
    }
}

#[test]
fn input_modes_can_be_changed() {
    let room = "---\ntitle: Room\nexits: { north: start }\n---\n";
    let settings = |input: &str| ENGLISH_GAME.replace('}', &format!(", \"input\": {input}}}"));

    let options = settings(r#"{"commands": false, "options": true}"#);
    let folder = Folder::new(
        "options",
        &[("game.json", &options), ("scenes/start.md", room)],
    );
    let mut game = folder.game();
    assert_eq!(say(&mut game, "north"), "Type the number of an option.");
    expect(&mut game, "1", "[Room]");
    expect(&mut game, "save", "Game saved");

    let folder = Folder::new(
        "commands",
        &[("game.json", ENGLISH_GAME), ("scenes/start.md", room)],
    );
    let mut game = folder.game();
    assert!(game.choices().is_empty());
    expect(&mut game, "north", "[Room]");
}

#[test]
fn games_can_bring_their_own_language() {
    let french = include_str!("../locales/en.json")
        .replace("\"take\", \"get\"", "\"prendre\", \"prends\"")
        .replace("You now have", "Vous avez");
    let folder = Folder::new(
        "french",
        &[
            ("game.json", r#"{"title": "Test", "language": "fr"}"#),
            ("config/languages/fr.json", &french),
            ("scenes/start.md", "---\ntitle: Salle\nobjects: [clef]\n---"),
            ("objects/clef.json", r#"{"name": "clef", "portable": true}"#),
        ],
    );
    assert_eq!(say(&mut folder.game(), "prends clef"), "Vous avez: clef.");
}

#[test]
fn reports_every_broken_reference() {
    let folder = Folder::new(
        "references",
        &[
            ("game.json", ENGLISH_GAME),
            (
                "scenes/start.md",
                "---\ntitle: Room\nimage: ../a.png\nexits: { north: nowhere }\nobjects: [ghost]\n---\n",
            ),
            (
                "objects/box.json",
                r#"{"name": "box", "actions": [{"verb": "juggle", "with": "ball"}]}"#,
            ),
        ],
    );
    assert_eq!(
        folder.errors(),
        [
            "scenes/start.md: the scene `nowhere` does not exist",
            "scenes/start.md: the object `ghost` does not exist",
            "scenes/start.md: the image `../a.png` must be inside `images/`",
            "objects/box.json: unknown verb `juggle`; add it to config/vocabulary.json",
            "objects/box.json: the object `ball` does not exist",
        ]
    );
}

const NOTE: &str = r#"{
    "name": "note",
    "description": {"section": "look note"},
    "in_scene": {"section": "note in scene"},
    "actions": [
        {"verb": "read", "when": "lit", "otherwise": {"section": "dark"}},
        {"verb": "light", "set": {"lit": true}, "say": {"section": "light note"}}
    ]
}"#;

#[test]
fn objects_can_keep_their_texts_in_sections() {
    let texts = "# Notes for the author\n\n## look note\nTwo\nlines.\n\nAnd more.\n\
        ## note in scene\nA note.\n## dark\nToo dark.\n## light note\nBetter.\n";
    let scene = "---\ntitle: Room\nobjects: [note]\n---\n";
    let files = [
        ("game.json", ENGLISH_GAME),
        ("scenes/start.md", scene),
        ("objects/note.json", NOTE),
        ("objects/OBJECTS.md", texts),
    ];
    let folder = Folder::new("object-texts", &files);
    assert_eq!(load(&folder.0).unwrap().warnings, []);
    let mut game = folder.game();
    for (line, answer) in [
        ("look", "[Room] A note."),
        ("look at note", "Two\nlines.\n\nAnd more."),
        ("read note", "Too dark."),
        ("light note", "Better."),
    ] {
        assert_eq!(say(&mut game, line), answer);
    }

    let unused = format!("{texts}## spare\nNobody reads this.\n");
    fs::write(folder.0.join("objects/OBJECTS.md"), unused).unwrap();
    let warnings = load(&folder.0).unwrap().warnings;
    let expected = "objects/OBJECTS.md: no object uses the section `spare`";
    assert_eq!(warnings.len(), 1);
    assert_eq!(warnings[0].to_string(), expected);

    let broken = "## look note\n## note in scene\nA note.\n## dark\nOne.\n## dark\nTwo.\n";
    fs::write(folder.0.join("objects/OBJECTS.md"), broken).unwrap();
    assert_eq!(
        folder.errors(),
        [
            "objects/OBJECTS.md: the section `look note` has no text",
            "objects/OBJECTS.md: the section `dark` is repeated",
            "objects/note.json: there is no section `light note` in objects/OBJECTS.md",
        ]
    );
}

#[test]
fn reports_a_missing_first_scene_and_an_unknown_language() {
    let room = ("scenes/room.md", "---\ntitle: Room\n---\n");
    let folder = Folder::new("no-start", &[("game.json", ENGLISH_GAME), room]);
    let errors = folder.errors();
    assert_eq!(errors.len(), 1);
    assert!(errors[0].starts_with("scenes/start.md: "), "{errors:?}");

    let unknown = r#"{"title": "Test", "language": "xx"}"#;
    let folder = Folder::new("no-language", &[("game.json", unknown), room]);
    assert!(folder.errors()[0].contains("no language `xx`"));
}

#[test]
fn games_can_repeat_the_word_that_was_not_understood() {
    let messages = r#"{"unknown_verb": "What is {word}?", "unknown_object": "No {word} here."}"#;
    let folder = Folder::new(
        "unknown-words",
        &[
            ("game.json", ENGLISH_GAME),
            ("config/messages.json", messages),
            ("scenes/start.md", "---\ntitle: Room\n---\n"),
        ],
    );
    let mut game = folder.game();
    assert_eq!(say(&mut game, "Juggle balls"), "What is Juggle?");
    assert_eq!(say(&mut game, "take balls"), "No balls here.");
}

#[test]
fn reports_messages_that_cannot_work() {
    let messages = r#"{"taken": "Got {nam}!", "tken": "Got it", "done": 3}"#;
    let folder = Folder::new(
        "messages",
        &[
            ("game.json", ENGLISH_GAME),
            ("config/messages.json", messages),
            ("scenes/start.md", "---\ntitle: Room\n---\n"),
        ],
    );
    assert_eq!(
        folder.errors(),
        [
            "config/messages.json: the message `taken` cannot use `{nam}`",
            "config/messages.json: there is no message called `tken`",
            "config/messages.json: the message `done` must be a text",
        ]
    );
}

#[test]
fn reports_mistyped_keys_and_missing_front_matter() {
    let folder = Folder::new(
        "syntax",
        &[
            ("game.json", ENGLISH_GAME),
            ("scenes/a.md", "---\ntitel: Room\n---\n"),
            ("scenes/b.md", "Just text"),
            ("scenes/c.md", "---\ntitle: Room\n"),
            ("objects/a.json", "{\n\"name\": \"a\",\n\"portble\": true}"),
            (
                "objects/b.json",
                "{\n\"name\": \"b\",\n\"description\": {\"title\": \"b\"}}",
            ),
        ],
    );
    let errors = folder.errors();
    assert_eq!(errors.len(), 5);
    assert!(errors[0].contains("titel"), "{}", errors[0]);
    for (error, expected) in [(&errors[3], "`portble`"), (&errors[4], "\"section\"")] {
        assert!(
            error.contains(expected) && error.contains("line 3"),
            "{error}"
        );
    }
}

#[test]
fn warns_about_suspicious_content() {
    let folder = Folder::new(
        "warnings",
        &[
            ("game.json", ENGLISH_GAME),
            (
                "scenes/start.md",
                "---\ntitle: Room\nimage: room.png\nexits:\n  north: { to: start, when: typo }\n---\n",
            ),
            ("scenes/lost.md", "---\ntitle: Lost\n---\n"),
        ],
    );
    let warnings = load(&folder.0).unwrap().warnings;
    assert_eq!(warnings.len(), 3, "{warnings:?}");
}
