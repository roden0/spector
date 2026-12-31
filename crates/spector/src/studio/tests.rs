//! Writes games by pressing keys, as people do.

use std::fs;
use std::path::PathBuf;

use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::style::Color;
use spector_core::load;

use super::editor::Editor;
use super::setup::Setup;
use super::{App, open_project};

/// A folder that is deleted at the end of the test.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let name = format!("spector-studio-test-{}-{name}", std::process::id());
        let path = std::env::temp_dir().join(name);
        let _ = fs::remove_dir_all(&path);
        Folder(path)
    }

    /// A game with a scene and nothing else.
    fn with_game(name: &str) -> Self {
        let folder = Folder::new(name);
        fs::create_dir_all(folder.0.join("scenes")).unwrap();
        fs::create_dir_all(folder.0.join("images")).unwrap();
        folder.write("game.json", r#"{ "title": "Prueba", "language": "es" }"#);
        folder.write("scenes/start.md", "---\ntitle: Cocina\n---\n\nHace frío.\n");
        folder
    }

    fn write(&self, file: &str, text: &str) {
        fs::write(self.0.join(file), text).unwrap();
    }

    fn read(&self, file: &str) -> String {
        fs::read_to_string(self.0.join(file)).unwrap()
    }

    fn editor(&self) -> Editor {
        Editor::new(open_project(&self.0).unwrap())
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn press(app: &mut impl App, code: KeyCode) {
    app.key(code.into());
}

fn type_text(app: &mut impl App, text: &str) {
    for c in text.chars() {
        press(app, KeyCode::Char(c));
    }
}

/// Writes an answer and accepts it.
fn answer(app: &mut impl App, text: &str) {
    type_text(app, text);
    press(app, KeyCode::Enter);
}

fn draw(app: &mut impl App, width: u16, height: u16) -> Terminal<TestBackend> {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|frame| app.draw(frame)).unwrap();
    terminal
}

fn text(app: &mut impl App) -> String {
    draw(app, 100, 60).backend().to_string()
}

#[track_caller]
fn sees(app: &mut impl App, expected: &str) {
    let text = text(app);
    assert!(text.contains(expected), "`{expected}` is not in:\n{text}");
}

/// Goes down a menu to the choice that begins with `label`, and accepts it.
#[track_caller]
fn choose(app: &mut impl App, label: &str) {
    press(app, KeyCode::Home);
    for _ in 0..100 {
        if text(app).contains(&format!("> {label}")) {
            return press(app, KeyCode::Enter);
        }
        press(app, KeyCode::Down);
    }
    panic!("`{label}` is not in:\n{}", text(app));
}

#[test]
fn writes_a_game_from_the_first_question_to_the_last() {
    let folder = Folder::new("whole");
    let mut setup = Setup::new(&folder.0);
    choose(&mut setup, "Español");
    press(&mut setup, KeyCode::Enter);
    sees(&mut setup, "Aquí hace falta escribir algo.");
    answer(&mut setup, "La casa");
    answer(&mut setup, "");
    assert!(setup.is_done && setup.is_closed());

    let mut editor = folder.editor();
    editor.write_start();
    sees(&mut editor, "paso 1 de 5");
    answer(&mut editor, "La cocina");
    sees(&mut editor, "¿Qué lee el jugador al llegar?");
    type_text(&mut editor, "Hace frío.");
    press(&mut editor, KeyCode::Tab);
    answer(&mut editor, "Huele a humo.");
    sees(&mut editor, "llámala «start.jpg» o «start.png»");
    choose(&mut editor, "Seguir");

    choose(&mut editor, "+ Objeto nuevo");
    answer(&mut editor, "llave oxidada");
    answer(&mut editor, "llavín, hierro");
    answer(&mut editor, "Tiene óxido.");
    choose(&mut editor, "[ ] leer");
    sees(&mut editor, "«leer llave oxidada»");
    answer(&mut editor, "Pone «sótano».");
    sees(&mut editor, "[x] leer");
    choose(&mut editor, "+ Otro verbo");
    answer(&mut editor, "lamer");
    answer(&mut editor, "Sabe a hierro.");
    choose(&mut editor, "Seguir");
    choose(&mut editor, "Sí, va al inventario");
    sees(&mut editor, "paso 6 de 6");
    answer(&mut editor, "En el suelo brilla una llave.");
    sees(&mut editor, "¿Qué hay en la escena?");
    choose(&mut editor, "Seguir");

    choose(&mut editor, "+ Salida nueva");
    choose(&mut editor, "abajo");
    choose(&mut editor, "+ A una escena nueva");
    answer(&mut editor, "El sótano");
    sees(&mut editor, "desde «El sótano» por esta dirección: arriba");
    choose(&mut editor, "Sí");
    sees(&mut editor, "abajo: El sótano");
    choose(&mut editor, "Seguir");
    choose(&mut editor, "Escribir la siguiente: El sótano");
    answer(&mut editor, "Está oscuro.");
    sees(&mut editor, "llámala «sotano.jpg»");
    choose(&mut editor, "Seguir");
    choose(&mut editor, "Seguir");
    sees(&mut editor, "arriba: La cocina");
    choose(&mut editor, "Seguir");
    sees(&mut editor, "Escena: El sótano");
    choose(&mut editor, "Ir al listado");
    assert!(!text(&mut editor).contains("por escribir"));

    let loaded = load(&folder.0).unwrap_or_else(|errors| panic!("{errors:?}"));
    assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
    assert_eq!(
        loaded.game.scenes["start"].text,
        "Hace frío.\n\nHuele a humo."
    );
    let key = &loaded.game.objects["llave-oxidada"];
    assert_eq!(key.aliases, ["llavín", "hierro"]);
    assert!(key.portable && key.in_scene.is_some());
    assert!(folder.read("config/vocabulary.json").contains("lamer"));
}

#[test]
fn escape_saves_and_returns_to_the_question_before() {
    let folder = Folder::with_game("escape");
    let mut editor = folder.editor();
    choose(&mut editor, "+ Escena nueva");
    answer(&mut editor, "Patio");
    type_text(&mut editor, "Hay un pozo.");
    press(&mut editor, KeyCode::Esc);
    sees(&mut editor, "¿Cómo se titula la escena?");
    assert!(folder.read("scenes/patio.md").contains("Hay un pozo."));
    // It is the same scene, not another new one.
    answer(&mut editor, " trasero");
    assert!(
        folder
            .read("scenes/patio.md")
            .contains("title: Patio trasero")
    );
    assert!(!folder.0.join("scenes/patio-trasero.md").exists());
}

#[test]
fn ctrl_c_saves_before_leaving() {
    let folder = Folder::with_game("quit");
    let mut editor = folder.editor();
    choose(&mut editor, "Cocina");
    choose(&mut editor, "Descripción");
    type_text(&mut editor, " Mucho.");
    editor.key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL));
    assert!(editor.is_closed());
    assert!(folder.read("scenes/start.md").contains("Hace frío. Mucho."));
}

#[test]
fn does_not_overwrite_what_changed_meanwhile_without_asking() {
    let folder = Folder::with_game("conflict");
    let mut editor = folder.editor();
    choose(&mut editor, "Cocina");
    choose(&mut editor, "Descripción");
    let other = "---\ntitle: Cocina\n---\n\nHace calor.\n";
    folder.write("scenes/start.md", other);
    answer(&mut editor, " Mucho.");
    sees(&mut editor, "ha cambiado en el archivo");
    assert_eq!(folder.read("scenes/start.md"), other);
    press(&mut editor, KeyCode::Esc);
    sees(&mut editor, "Hace calor.");
    assert_eq!(folder.read("scenes/start.md"), other);

    choose(&mut editor, "Descripción");
    folder.write("scenes/start.md", &other.replace("calor", "viento"));
    answer(&mut editor, " Mucho.");
    press(&mut editor, KeyCode::Enter);
    assert!(
        folder
            .read("scenes/start.md")
            .contains("Hace calor. Mucho.")
    );
}

#[test]
fn explains_what_cannot_be_saved() {
    let folder = Folder::with_game("explains");
    let mut editor = folder.editor();
    choose(&mut editor, "Cocina");
    choose(&mut editor, "Descripción");
    press(&mut editor, KeyCode::Tab);
    answer(&mut editor, "## look clock");
    sees(&mut editor, "no puede empezar por");
    press(&mut editor, KeyCode::Esc);
    sees(&mut editor, "Pulsa Esc otra vez");
    press(&mut editor, KeyCode::Esc);
    sees(&mut editor, "¿Qué quieres hacer?");
    assert!(!folder.read("scenes/start.md").contains("look"));
}

#[test]
fn tries_the_game_from_any_scene() {
    let folder = Folder::with_game("trial");
    folder.write("scenes/yard.md", "---\ntitle: Patio\n---\n\nHay un pozo.\n");
    let mut editor = folder.editor();
    choose(&mut editor, "Patio");
    choose(&mut editor, "Probar desde esta escena");
    sees(&mut editor, "Hay un pozo.");
    answer(&mut editor, "norte");
    sees(&mut editor, "> norte");
    press(&mut editor, KeyCode::Esc);
    press(&mut editor, KeyCode::Esc);
    sees(&mut editor, "Escena: Patio");

    folder.write(
        "scenes/yard.md",
        "---\ntitle: Patio\nexits: { up: x }\n---\n",
    );
    choose(&mut editor, "Probar desde esta escena");
    sees(&mut editor, "hay que corregir antes");
}

#[test]
fn shows_how_an_image_will_look() {
    let folder = Folder::with_game("image");
    let mut editor = folder.editor();
    choose(&mut editor, "Cocina");
    choose(&mut editor, "Imagen");
    let has_picture = |editor: &mut Editor| {
        let terminal = draw(editor, 80, 30);
        let mut cells = terminal.backend().buffer().content.iter();
        cells.any(|cell| matches!(cell.bg, Color::Rgb(..) | Color::Indexed(_)))
    };
    assert!(!has_picture(&mut editor));
    sees(&mut editor, "Todavía no hay imagen");

    let image = image::RgbImage::from_pixel(32, 18, image::Rgb([200, 40, 40]));
    image.save(folder.0.join("images/Start.PNG")).unwrap();
    choose(&mut editor, "Volver a mirar la carpeta");
    sees(&mut editor, "Imagen encontrada: Start.PNG");
    assert!(has_picture(&mut editor));

    folder.write("scenes/start.md", "---\ntitle: Cocina\nimage: x.png\n---\n");
    choose(&mut editor, "Volver a mirar la carpeta");
    sees(&mut editor, "elegida a mano la imagen «x.png»");
    assert!(!has_picture(&mut editor));
}

#[test]
fn lists_what_is_wrong() {
    let folder = Folder::with_game("wrong");
    folder.write(
        "scenes/start.md",
        "---\ntitle: Cocina\nexits: { up: x }\n---\n",
    );
    let mut editor = folder.editor();
    sees(&mut editor, "Hay que corregir");
    sees(&mut editor, "scenes/start.md");
    sees(&mut editor, "Cocina  (por escribir)");
}

#[test]
fn survives_tiny_terminals() {
    let folder = Folder::with_game("tiny");
    let mut editor = folder.editor();
    let sizes = [(1, 1), (2, 30), (5, 3), (20, 5), (80, 11), (200, 12)];
    for keys in [&[][..], &[KeyCode::Enter], &[KeyCode::Down, KeyCode::Enter]] {
        for key in keys {
            press(&mut editor, *key);
        }
        for (width, height) in sizes {
            draw(&mut editor, width, height);
        }
    }
}
