# Creating games

The studio asks for one thing at a time and writes the files of the game, so you
can think about the story and not about the format. It works in the terminal, in
Spanish or English depending on the language of the game.

```sh
spector new my-game      # create a game and write its first scene
spector studio my-game   # go on with it
```

From the source code, write `cargo run -- new my-game` instead.

## Steps

`spector new` asks for the language, the title and the author, and then goes
through the first scene:

1. **Title** (required)
2. **Description** (required): what the player reads on arriving
3. **Image**: there is nothing to type. Save it in the `images` folder with the
   name of the scene file, such as `start.jpg`, and you see how it will look
4. **Objects**, and for each one:
   1. its name
   2. other names the player can type
   3. its description
   4. what the player reads on using other verbs with it
   5. whether it can be taken, and whether it is clothing
   6. if it can be taken, the sentence that mentions it in the scene until then
5. **Exits**: a direction, and the scene it leads to

An exit can lead to a new scene. You only write its title, and it waits in the
list as "to be written".

After the last step you can try the game from that scene, write the next one or
change anything. Trying a scene starts with an empty inventory, and with nothing
done yet in the rest of the game.

## Keys

| Key | What it does |
| --- | --- |
| Up, Down | Move through a menu |
| Enter | Save and continue |
| Tab | Begin a new paragraph |
| Esc | Save and go back |
| Ctrl+C | Save and leave |

Every answer is saved as you leave its question, except the first name of
something new: until you press Enter, it does not exist.

## Editing the files by hand

You can use the studio and a text editor on the same game. The studio changes
only the key or the text you are editing, and keeps your comments, conditions
and sections. If the same text changed in the file while you were writing, it
asks which one to keep.

Some details to know:

- Object files are written again in a standard layout: same keys and order, but
  the spacing may change.
- Texts of objects with several paragraphs go to `objects/OBJECTS.md`.
- File names come from the title or name, without articles or accents: "La cocina
  vieja" is `cocina-vieja.md`. They do not change if you change the title later.
- A verb that the engine does not know is added to `config/vocabulary.json`.
- The studio does not delete files. Removing an object from a scene keeps its
  `.json`.

## What the studio does not do yet

These are written by hand, as explained in [file formats](file-formats.md), or
[with the help of a language model](writing-with-a-model.md):

- Conditions and consequences, such as a door that needs a key (`when`, `set`,
  `give`, `goto`...).
- Actions with two objects, such as "use key on door". The studio marks them as
  "rule written by hand" and leaves them as they are.
- Endings (`ending: true`).
- The words of the engine and the way pictures are converted (only by hand).

The studio lists mistakes in the files with the same messages as `spector play`,
which are in English.
