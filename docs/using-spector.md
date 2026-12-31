# Using Spector

A guide for people: how to install Spector, play a game and make your own. If a
language model is going to work with your game, give it the
[guide for models](guide-for-models.md).

## Install

There is no installer yet, so you build Spector from its source code:

1. Install [Rust](https://www.rust-lang.org/tools/install).
2. Open a terminal in the folder with the source code.
3. Run `cargo build --release`.

The program is `target/release/spector`, or `target\release\spector.exe` on
Windows. The examples below write just `spector`. To try it without building
first, write `cargo run --` instead: `cargo run -- play examples/demo`.

## Commands

| Command | What it does |
| --- | --- |
| `spector play my-game` | Plays a game |
| `spector play my-game --plain` | Plays it as plain text, for screen readers and simple terminals |
| `spector new my-game` | Creates a game and asks for its first scene |
| `spector studio my-game` | Goes on writing a game, and tries any scene |
| `spector preview my-game` | Saves in `previews/` how the images will look |
| `spector mcp my-game` | Connects a language model. The program with the model runs it, not you |
| `spector help` | Lists the commands. `spector help play` explains one |

`my-game` is the folder of the game, the one that has `game.json`.

## Play

Type what you want to do and press Enter. Most commands are a verb and a thing.
Use the language of the game:

| To | In Spanish | In English |
| --- | --- | --- |
| Move | `norte`, `n`, `ir al norte`, `ir al pasillo` | `north`, `n`, `go north`, `go to the hallway` |
| Read the scene again | `mirar` | `look` |
| Look at something | `mirar reloj` | `look clock` |
| Take and drop | `coger llave`, `dejar llave` | `take key`, `drop key` |
| Use something | `usar bata` | `use robe` |
| Use two things together | `usar llave en puerta` | `use key on door` |
| See what you carry | `inventario`, `i` | `inventory`, `i` |
| Do several things | `coge la llave y abre la puerta` | `take the key and open the door` |
| See the verbs | `ayuda` | `help` |

- If you do not know which verb to try, `usar` often works. With clothes, it puts
  them on, and takes them off if you have them on.
- Capital letters, accents and articles do not matter.
- When a direction leads nowhere, the game tells you which ones do.

### Save, load and leave

| To | In Spanish | In English |
| --- | --- | --- |
| Save | `grabar`, or `grabar sótano` to give it a name | `save`, `save cellar` |
| Load | `cargar`, `cargar sótano` | `load`, `load cellar` |
| Hide or show the pictures | `modo texto`, `modo gráfico` | `text mode`, `picture mode` |
| Begin again | `acabar` | `restart` |
| Leave | `fin` | `quit` |

Saving with the same name replaces the game you had saved. Nothing is saved on
its own, so save before leaving.

| Key | What it does |
| --- | --- |
| Page Up, Page Down | Read what is above |
| Esc | Leave. It asks first; press it again to say yes |
| Ctrl+C | Leave at once, without asking |

## Make a game

You can work in three ways, and mix them in the same game:

| Way | Good for |
| --- | --- |
| [The assistant](creating-games.md): `spector new`, then `spector studio` | Scenes, objects, simple replies and exits, without learning the format |
| [A language model](writing-with-a-model.md) | Doors with keys, conditions and consequences, described in your own words |
| A text editor, with the [file formats](file-formats.md) | Everything, including the messages of the engine and the pictures |

A good order to begin:

1. Run `spector new my-game` and write the first scene.
2. Add the scenes it leads to, even if they only have a title.
3. Save an image for each scene in `images/`, with the name of the scene file.
   [Not every image looks good](file-formats.md#choosing-images), so check it with
   `spector preview`.
4. Add the rules: what is closed, what opens it and what changes.
5. Write an ending: a scene with `ending: true`.
6. Play it from beginning to end, and ask someone else to do the same.

[Project structure](project-structure.md) shows where each file goes. The game in
[`examples/demo`](../examples/demo) is complete and small enough to read whole.

## If something goes wrong

| What you see | What to do |
| --- | --- |
| `error: scenes/...` and the game does not start | The line says the file and the reason. Correct it, or open the game with `spector studio`, which lists the same mistakes |
| `warning: ...` | The game works, but something is probably not as you wanted, such as a scene that nothing leads to |
| No picture | The window may be too low: try with 36 lines. Check also the name of the image and that `modo texto` is not on |
| A picture with poor colours | See [choosing images](file-formats.md#choosing-images) |
| Your saved games are gone | They go with the `title` of the game. If you changed it, put the old one back |
| A saved game cannot be loaded | The game changed too much, such as a scene that no longer exists. Begin again |

If it looks like a fault of Spector, [tell us](../CONTRIBUTING.md).

## What is missing

Spector cannot pack a game to share it yet. For now, the other person needs
Spector and the folder of your game.
