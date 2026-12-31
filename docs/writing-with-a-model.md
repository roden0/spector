# Writing with a language model

Complex rules are easier to say than to write. With `spector mcp`, a program such
as Claude Code can do it for you: you describe what should happen, and the model
writes the rule, tries it and tells you the result.

> "The drawer only opens with the robe on. Otherwise, say that my hands are
> frozen."

This is optional. Spector has no model inside and asks for no keys; `play`, `new`
and `studio` work the same without it.

## Connect it

`spector mcp` is a local server for the
[Model Context Protocol](https://modelcontextprotocol.io). You do not run it by
hand: the program with the model starts it.

First build Spector, from the folder with its source code:

```sh
cargo build --release
```

The program is `target/release/spector`, or `target\release\spector.exe` on
Windows. Below, write the full paths of that file and of your game, which must
already exist (`spector new` creates one).

| Program | How to add it |
| --- | --- |
| [Claude Code](https://code.claude.com/docs/en/mcp-quickstart) | `claude mcp add my-game -- /path/to/spector mcp /path/to/my-game` |
| [Codex](https://learn.chatgpt.com/docs/extend/mcp?surface=cli) | `codex mcp add my-game -- /path/to/spector mcp /path/to/my-game` |
| [VS Code](https://code.visualstudio.com/docs/copilot/chat/mcp-servers) | Add a server of the type "Command (stdio)" with the command `/path/to/spector mcp /path/to/my-game` |

Claude Code adds it only for the folder where you run the command. Other programs
that can start local MCP servers should work too, but have not been tried.

Then ask for something, such as "look at my game and tell me what is missing".

The model gets short instructions with the tools. If it works in the folder of the
source code, it can also read the [guide for models](guide-for-models.md), which
has the usual rules and mistakes.

## What the model can do

| Tools | What for |
| --- | --- |
| `read_game`, `read_scene`, `read_object`, `read_guide` | See the game and learn the format |
| `create_scene`, `edit_scene`, `set_exit`, `remove_exit` | Scenes, and conditions to go through an exit |
| `create_object`, `edit_object`, `place_object`, `take_object_out` | Objects, and which verbs work in each scene |
| `set_action`, `remove_action`, `set_scene_reply`, `add_verb`, `set_inventory` | What can be done, when, and what happens then |
| `check_game` | Find mistakes, scenes without a way out, and facts or objects that play no part |
| `play` | Try commands from any scene, without touching your saved games |
| `undo` | Take back the last change |

It cannot delete or rename scenes and objects, or change the messages of the
engine, the pictures or anything outside the folder of the game.

## Your work is safe

- **Changes are saved at once.** Many programs ask you before using a tool that
  writes; that is up to the program and its settings, not to Spector.
- **Nothing that breaks the game is saved.** The model gets the reason instead.
- **It changes only what it is about**, and keeps your comments and the rest of
  the file. Object files may get a different spacing.
- **It does not write over your edits.** If you changed a file after the model
  read it, it has to read it again.
- **You can undo.** Ask for it: "undo the last change". The last 100 changes are
  remembered, also after closing the program. If you edited one of the files in
  the meantime, that change cannot be undone, so your edit is not lost.
- **Your texts are yours.** The model is told not to rewrite them unless you ask.
  This is an instruction, not a lock.

What the model reads from your game is sent to the company that runs it, unless
you use a model on your own computer.
