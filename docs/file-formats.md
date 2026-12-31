# File formats

Keys are always in English. The text shown to the player is in the language of
the game. Unknown keys are reported as errors, so typing mistakes do not go
unnoticed.

## game.json

```json
{
  "title": "La casa del relojero",
  "author": "Spector",
  "version": "2.0",
  "language": "es",
  "inventory": ["letter"]
}
```

| Key | Required | Meaning |
| --- | --- | --- |
| `title` | yes | Name of the game |
| `language` | yes | `es`, `en` or [one you add](#languages) |
| `author`, `version` | no | Free text |
| `inventory` | no | Ids of the objects the player carries at the start |
| `input` | no | How the player gives orders. See below |

By default the player types commands and sees no list of options, as in the
classics. To show numbered options as well:

```json
"input": { "commands": true, "options": true }
```

With `"commands": false` the player can only choose options.

## Scenes

A scene is a markdown file. The part between the `---` lines is the front
matter, written in [YAML](https://yaml.org); the rest is the text of the scene.

```text
---
title: La cocina
image: kitchen.png
exits:
  up:
    to: start
    aliases: [escalera, escaleras]
  north: hallway
  east:
    to: cellar
    when: cellar_open
    otherwise: La puerta del sótano está cerrada con llave.
objects: [cellar-door, rusty-key]
---

Hace frío. Al este hay una puerta de madera hinchada.
```

| Key | Required | Meaning |
| --- | --- | --- |
| `title` | yes | Shown above the text |
| `id` | no | Replaces the name of the file as the id of the scene |
| `image` | no | PNG or JPEG file inside `images/`, if it does not have [the name of the scene](#the-image-of-a-scene) |
| `display` | no | [Picture settings](#pictures) for this scene only |
| `exits` | no | Where the player can go |
| `objects` | no | Ids of the objects in the scene, with [their verbs](#verbs-and-sections) if you want to limit them |
| `ending` | no | `true` ends the game on reaching the scene |

Blank lines separate paragraphs. Other markdown formatting is shown as written.

### The image of a scene

Give the image the name of the scene file and there is nothing to write:
`scenes/kitchen.md` shows `images/kitchen.png`, `images/kitchen.jpg` or
`images/kitchen.jpeg`. Capital letters do not matter. A scene without an image
works too.

If there are several with the same name, the PNG is used and you get a warning.
To use an image with another name, write it in `image`: it always wins.

### Exits

The directions are `north`, `south`, `east`, `west`, `northeast`, `northwest`,
`southeast`, `southwest`, `up`, `down`, `in` and `out`. Each one takes a scene
id, or these keys:

| Key | Required | Meaning |
| --- | --- | --- |
| `to` | yes | Id of the scene it leads to |
| `aliases` | no | Names for the place, as in "go to the stairs" |
| `when` | no | [Condition](#conditions) to go through |
| `otherwise` | no | Text shown when the condition does not hold |
| `hidden` | no | `true` keeps it out of the numbered options and of the list below |

When a direction leads nowhere, the player is told which ones do: "You can't go
that way. You can go: north, south."

Players think in compass points, so do not make `in` or `out` the only way
through a door. Add a compass point too, or let the door be opened with an
action that has `goto`.

The title of the scene an exit leads to works as a name without writing it in
`aliases`: "go to the cellar".

A closed exit without `otherwise` behaves as if it were not there.

### Verbs and sections

A scene can say which verbs work with each of its objects, and what the player
reads on using them:

```text
---
title: El pasillo
objects:
  clock: [look, use, wind]
  street-door: [look, open]
---

Un pasillo largo, con papel pintado de flores.

## look clock

Es tan alto como tú. En la caja hay un hueco cuadrado.

## open street-door

Empujas la puerta, que gira sin hacer ruido.
```

Verbs and titles are keys, so they are the same whatever the language of the
game: the [key of the verb](#verbs) in English and the id of the object, which is
the name of its file. Players never see them. They type `mirar reloj`, and the
engine finds `look clock` with the words of the language and the `name` and
`aliases` of the object. To translate a game, leave the keys as they are.

With an object, `look` and `examine` are the same.

**Verbs.** With any other verb the player reads "You can't do that with: wall
clock". An object with no list, as in `clock:` or `objects: [clock]`, allows
everything it can do. The list applies while the object is in the scene, not
when the player carries it.

**Sections.** A section begins with `## ` and a verb with one object, or with two
as in `## use rusty-key cellar-door`, with nothing between them. What is before
the first section is the text of the scene.

The scene and the file of the object work together:

- The section replaces the text of the object: its description, or the `say` of
  the action.
- The action of the object keeps its condition, its `otherwise` and its
  consequences.
- With a section and no action, the player just reads the text.
- A section always says the same. If the text has to change during the game, use
  actions with `when` in the object instead.

The game does not start if a verb in a list does nothing, or if a section does
not match a verb and an object of the scene.

## Objects

An object is anything the player can interact with. Each one is a `.json` file in
`objects/`:

```json
{
  "name": "puerta del sótano",
  "aliases": ["puerta", "cerradura"],
  "description": "Madera hinchada y una cerradura oxidada.",
  "actions": [
    {
      "verb": "open",
      "with": "rusty-key",
      "option": "Abrir la puerta con la llave",
      "when": "not cellar_open",
      "otherwise": "La puerta ya está abierta.",
      "set": { "cellar_open": true },
      "say": "La cerradura cede con un chasquido."
    }
  ]
}
```

| Key | Required | Meaning |
| --- | --- | --- |
| `name` | yes | Shown to the player, without an article |
| `id` | no | Replaces the name of the file as the id of the object |
| `aliases` | no | Other names the player can type |
| `description` | no | [Text](#long-texts) shown on examining it |
| `portable` | no | `true` lets the player take it |
| `wearable` | no | `true` for clothes: `use` puts it on, and takes it off if it was on |
| `when` | no | [Condition](#conditions) for the object to be seen |
| `in_scene` | no | [Text](#long-texts) added to the scene while the object is in its original place |
| `hidden` | no | `true` keeps it out of the numbered options |
| `actions` | no | What can be done with it |

Use `in_scene` for anything the player can take. If the scene text itself
mentions a key, it will still mention it after the key is gone.

The noun of a name always works on its own: `llave` for `llave oxidada`, `key`
for `rusty key`. If it could mean several objects, the player is asked which.

### Actions

| Key | Required | Meaning |
| --- | --- | --- |
| `verb` | yes | See [verbs](#verbs) |
| `with` | no | Id of a second object, as in "use key on door" |
| `option` | no | Label in the numbered options. Without it the action must be typed |
| `when` | no | [Condition](#conditions) for the action to work |
| `otherwise` | no | [Text](#long-texts) shown when the condition does not hold |
| `say` | no | [Text](#long-texts) shown when the action works |
| `set` | no | Facts to remember |
| `give` | no | Ids of objects the player receives |
| `remove` | no | Ids of objects that disappear from the game |
| `goto` | no | Id of the scene the player is taken to |

If several actions match a command, the first one whose condition holds is run.
A portable object used as `with` must be in the inventory.

`examine`, `take` and `drop` work without actions, and so does `use` with
clothes. An action with one of those verbs replaces the usual result, so a `take`
action needs `give` to hand over the object.

Players should not have to guess the exact verb, so `use` also stands for the
only thing an object can do. If all the actions in its file have the verb `read`,
"use letter" reads it. With actions of several verbs, add one for `use`.

### Long texts

JSON has no comfortable way to write a text of several lines. Instead of the
text, `description`, `in_scene`, `say` and `otherwise` can give the title of a
section:

```json
{ "verb": "read", "say": { "section": "read letter" } }
```

The sections of all the objects are in `objects/OBJECTS.md`:

```text
## read letter

«Si quieres salir, haz que el tiempo vuelva a correr. Lo que necesitas está
abajo. Abrígate».
```

A title can be any text, but it must match exactly. A verb and an object, as in
the scenes, make it easy to find. Several objects can use the same section. What
is before the first section is ignored, so you can write notes there.

The game does not start if a section is missing, repeated or empty. If no object
uses one, you get a warning.

## Facts

Facts are how an action affects the rest of the game. `set` gives them a value,
which can be `true`, `false`, a whole number or a word, and the game remembers
it until the end. A fact that was never set is `false`.

### Conditions

| Condition | Holds when |
| --- | --- |
| `cellar_open` | the fact is set and is not `false` or `0` |
| `has rusty-key` | the player carries the object |
| `wears robe` | the player has the object on |
| `coins == 3`, `mood != happy` | the fact has, or does not have, that value |
| `not cellar_open` | the condition does not hold |
| `has lamp and not dark` | both hold |
| `rich or has ticket` | at least one holds |

`and` is applied before `or`. Use parentheses to group:
`has key and (night or dark)`.

## Pictures

Images are converted into coloured blocks when the game is played, at the size of
each player's terminal. `config/display.json` sets how, and the `display` key of
a scene can change any of it for that scene:

```json
{
  "palette": "spectrum",
  "blocks": "quadrants",
  "rows": 22,
  "dither": true
}
```

| Key | Default | Meaning |
| --- | --- | --- |
| `palette` | `ansi` | `ansi`: the 16 colours of text terminals. `spectrum`: the 15 of the ZX Spectrum. `cpc`: the 16 that suit each picture best among the 27 of the Amstrad CPC |
| `blocks` | `quadrants` | `quadrants`: 2×2 dots per character. `halves`: 1×2, with bigger square dots |
| `rows` | `22` | Greatest height of the picture, in lines of text. It is smaller in windows of less than 36 lines, to leave room for the text |
| `dither` | `true` | Mixes dots of two colours where one tone turns into another |
| `prepare` | `true` | Lightens dark images and moves dull colours towards those of the palette. Turn it off for art already drawn with these colours |

### Choosing images

> **Warning:** not every image survives the conversion. A picture has about
> 150×44 dots and 16 colours, and each character can only have two of them.
> Check yours with `spector preview` before writing the scene around it.

| Works well | Works badly |
| --- | --- |
| A few large shapes: a door, a window, a table | Many small things, thin lines, writing |
| Things that differ in colour from what is behind them | Things that differ only in texture or in a slight shade |
| Clear light, or a night scene with bright spots | An even half-light, fog |
| Strong colours | Beige, olive and other greyish tones, which turn grey or change to a stronger colour |
| Plain walls, floors and skies | Patterned wallpaper, leaves, gravel, which turn into noise |
| Wide images, about 16:9 | Tall images, which end up very narrow |

The engine prepares each image to make up for dark and dull photos, so colours
will not be exactly those of the original. If an important object is lost, make
it larger or lighter in the photo, or give it a plain background. Do not rely on
the picture for a clue: say it in the text too.

## Verbs

These are built in, with their usual forms in each language: `look`, `examine`,
`take`, `drop`, `inventory`, `go`, `use`, `open`, `close`, `read`, `talk`,
`give`, `put`, `move`, `push`, `pull`, `eat`, `drink`, `sleep`, `attack`,
`break`, `light` and `extinguish`.

The player also has commands for the program: `help`, `save`, `load`, `mode`,
`text_mode`, `picture_mode`, `restart` and `quit`.

Add new verbs, or more ways to say these, in `config/vocabulary.json`:

```json
{
  "verbs": {
    "wind": ["dar cuerda", "girar"],
    "take": ["pillar"]
  }
}
```

Accents, capital letters, articles and prepositions do not matter in what the
player types. Several commands fit in one line, separated by punctuation or by
"and": `coge la llave y la carta, abre la puerta`. If one fails, the rest are
not run.

## Messages

Everything the engine says is in a JSON file for each language:
[`es.json`](../crates/spector-core/locales/es.json) and
[`en.json`](../crates/spector-core/locales/en.json). To say something in your
own way, copy its key to `config/messages.json`. The rest stay as they are:

```json
{
  "unknown_verb": "Vuestra merced dice «{word}», mas no os entiendo.",
  "game_saved": "Queda escrita vuestra historia: {name}."
}
```

Words in braces are filled in by the engine. You can leave them out, but each
message only accepts the ones it has in the original. `unknown_verb` and
`unknown_object` also accept `{word}`, the word that was not understood.

## Languages

To add a language, copy `en.json` to `config/languages/<code>.json`, such as
`config/languages/fr.json`, translate it and set `"language": "fr"` in
`game.json`. Translate the values only, never the keys.

| Key | Meaning |
| --- | --- |
| `noun` | Whether the noun is the `first` word of a name (`llave oxidada`) or the `last` (`rusty key`) |
| `yes`, `no` | Answers to a question |
| `connectors` | Words that separate commands, such as "and" |
| `ignored` | Articles, prepositions and adverbs |
| `ignored_endings` | Endings of words to ignore, such as `mente` in Spanish |
| `directions`, `verbs` | Ways to type each one. The first is the one shown to the player |
| `messages` | What the engine says |
