# Project structure

`spector new` creates these files for you, as explained in
[creating games](creating-games.md). A game is a folder with this layout:

```text
my-game/
├── game.json              required: title, language...
├── config/                optional settings
│   ├── display.json       how pictures are converted
│   ├── messages.json      engine messages in your own words
│   ├── vocabulary.json    extra verbs
│   └── languages/         languages the engine does not include
├── scenes/                one .md file per scene
│   └── start.md           required: the first scene
├── objects/               one .json file per object
│   └── OBJECTS.md         optional: long texts of the objects
├── images/                PNG or JPEG, with the names of the scenes
└── previews/              written by `spector preview`
```

- The game always begins in `scenes/start.md`.
- Files are linked by their name without the ending: `scenes/kitchen.md` is the
  scene `kitchen`, and `objects/letter.json` is the object `letter`. An `id` key
  in the file replaces that name.
- Only files ending in `.md` directly inside `scenes/`, and in `.json` directly
  inside `objects/`, are read. Other files and subfolders are ignored.
- Save files as UTF-8.

## Previews

`spector preview my-game` converts the image of every scene and saves the result
in `previews/`, as one PNG per scene. The game does not use these files, so you
can delete them.

## Saved games

Saved games belong to the player and are not kept in the game folder. They are
in the user data folder of each system, under `spector/saves/`:
`~/.local/share` on Linux, `~/Library/Application Support` on macOS and
`%APPDATA%` on Windows.

They are grouped by the `title` of the game. Changing the title hides the games
saved until then.

## Errors

`spector play` checks the whole game before starting. If something is wrong it
lists every error with its file and does not start:

```text
error: scenes/kitchen.md: the scene `celar` does not exist
error: objects/lamp.json: unknown verb `rub`; add it to config/vocabulary.json
```

Mistakes that do not prevent playing, such as a scene that nothing leads to, are
listed as warnings. In full screen you see them after leaving the game.

See [file formats](file-formats.md) for the contents of each file.
