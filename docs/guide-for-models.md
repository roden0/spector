# Guide for models

Instructions for a language model that helps an author to write a game for
Spector, a text adventure engine. People can start at
[using Spector](using-spector.md).

## Your part

- The story belongs to the author. Do not rewrite, correct or translate their
  texts unless they ask.
- Turn what they describe into scenes, objects and rules. If a rule needs a text
  they did not give, write a short one in the language and tone of the game, and
  show it to them.
- If a request can mean two different things for the player, ask before writing.
- Change only what the request needs. Keep keys, comments and order as they are.
- Finish by saying what changed, how you tested it and what is left to decide.

## Two ways to work

| | With the tools of `spector mcp` | Editing the files |
| --- | --- | --- |
| Use it when | You have tools such as `read_game` and `set_action` | You do not have them, or they cannot do what is needed |
| Mistakes | A change that breaks the game is refused | You have to check |
| Take back | `undo` | Whatever the author uses, such as Git |
| Cannot do | Delete or rename scenes and objects; messages, pictures | |

Prefer the tools when you have them. To connect them, see
[writing with a language model](writing-with-a-model.md).

### With the tools

1. `read_game`: scenes, exits, objects, facts, verbs and mistakes.
2. `read_guide`: every key and condition. Read it once, before writing rules.
3. `read_scene` or `read_object` for each thing you will change. A change to a
   file that you have not read, or that changed since then, is refused.
4. Make the change.
5. `play`: test it, as explained in [test every rule](#test-every-rule).
6. `check_game`: look for loose ends.

In the tools that change something, what you leave out stays as it is and an
empty value removes it. `set`, `give`, `remove`, `aliases` and `verbs` are
replaced whole, so send the complete list.

### Editing the files

1. Read `game.json`, then the scenes and objects involved.
   [Project structure](project-structure.md) says where they are, and
   [file formats](file-formats.md) explains every key. Do not invent keys: an
   unknown one is an error.
2. Edit them, in UTF-8.
3. Check the game. This prints the errors and warnings, and the first scene:

   ```sh
   echo "" | spector play my-game --plain
   ```

   From the source code, write `cargo run -q --` instead of `spector`.
4. Test it by sending commands, one in each line, in the language of the game:

   ```sh
   printf 'coger llave\nusar llave en puerta\n' | spector play my-game --plain
   ```

Do not send the commands to save, such as `grabar`: they write in the real saved
games of the player. Do not run `spector new` or `spector studio`, which need a
person at the keyboard.

## The model of a game

- A **scene** is a place: `scenes/<id>.md`. The game begins in `start`.
- An **exit** joins a scene to another in one direction. The way back is another
  exit, in the other scene.
- An **object** is anything the player can interact with, also a door or a
  person: `objects/<id>.json`. A scene lists the ones it has.
- An **action** belongs to an object: a verb, perhaps a second object, a
  condition, a text and its consequences.
- A **fact** is something the game remembers, such as `cellar_open`. It exists as
  soon as an action sets it, and is `false` until then.

What goes in each language:

| In English, never translated | In the language of the game |
| --- | --- |
| Keys, verbs (`open`), directions (`north`) | Titles, names, aliases and every text |
| Titles of sections in a scene: `## look clock` | What the player types |

Ids and facts can be any word. The ones made by the tools come from the title or
the name, so do not guess them: read them.

## From a sentence to a rule

> "The drawer only opens with the robe on. Otherwise, say that my hands are
> frozen."

Look for four things:

| Question | Here | Key |
| --- | --- | --- |
| What does the player do, and with what? | Open the workbench | `verb`, on that object |
| When does it work? | With the robe on, and only once | `when` |
| What do they read otherwise? | The author's sentence | `otherwise` |
| What changes afterwards? | The drawer is open | `set`, `give`, `remove`, `goto` |

The actions of the object:

```json
"actions": [
  {
    "verb": "open",
    "when": "drawer_open",
    "say": "El cajón ya está abierto."
  },
  {
    "verb": "open",
    "when": "wears robe and not drawer_open",
    "otherwise": "Tienes las manos heladas y no consigues sujetar el tirador.",
    "set": { "drawer_open": true },
    "say": "El cajón cede. Dentro hay una llave."
  }
]
```

With the tools, that is one `set_action` for each action.

### Common rules

| The author wants | Write |
| --- | --- |
| A door that needs a key | On the door, an action `open` with `with: <key>` that sets a fact. In the scene, the exit with `when: <fact>` and an `otherwise` |
| Something found inside something | `give` in the action. The object found is not listed in any scene |
| Something that appears later | `when` in the object |
| Something that is used up | `remove` in the action |
| A door that takes the player through on opening it | `goto` in the action, besides the exit |
| A reply that is different in one scene | A section in that scene: `## look clock` |
| A reply that changes during the game | Several actions with `when` in the object, not a section |
| An ending | A scene with `ending: true`, reached by an exit or by `goto` |

## Easy to get wrong

- **Order matters.** With several actions for the same verb, the first one whose
  condition holds is run. If none holds, the player reads the first `otherwise`.
- **A scene can limit the verbs.** If it says `clock: [look, use]`, a new action
  for `open` does nothing there until you add `open` to that list. It does not
  apply to what the player carries.
- **A section in a scene always wins** over the description or the `say` of the
  object, whatever the facts are.
- **A closed exit without `otherwise` is a secret.** The player is told that
  there is no way.
- **Things to take need `in_scene`.** If the text of the scene mentions a key, it
  still does after the player takes it.
- **An action for `take` replaces taking.** It needs `give` to hand over the
  object.
- **A second object that can be taken must be carried** to use it as `with`.
- **`look` with an object is `examine`.** In the actions of an object, write
  `examine`; in the scenes, both work.
- **`use` already stands for the only verb of an object.** Add an action for
  `use` only when there are several verbs.
- **`in` and `out` are not obvious.** Always give a compass direction too.
- **Do not hide a clue in a picture.** Say it in the text.
- **Verbs that the engine does not know** go in `config/vocabulary.json`. With the
  tools, use `add_verb`.

## Test every rule

A game without errors can still be impossible to finish. For each rule, try:

1. The command when the condition does **not** hold: the right refusal appears.
2. The command when it holds: the text appears and the consequence happens.
3. The same command again: it does not repeat what should happen once.
4. What depends on it, such as going through the door that is now open.

With the tools, `play` can begin at any point, without repeating the whole game:

```json
{
  "scene": "cellar",
  "worn": ["robe"],
  "facts": { "drawer_open": false },
  "commands": ["abrir cajón", "abrir cajón", "inventario"]
}
```

It answers with what the player would read and how the game is at the end.
Without the tools, send all the commands from the beginning.

After a large change, also play from the start to an ending, to be sure that it
can still be reached.
