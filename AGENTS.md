# Instructions for AI agents

Spector is a text adventure engine for the terminal, written in Rust. A game is a
folder of markdown and JSON files. First decide which of these you were asked for:

## Write or change a game

A game is any folder with a `game.json`, such as `examples/demo`.

- Follow [the guide for models](docs/guide-for-models.md). Read it before you
  change anything.
- Every key is in [file formats](docs/file-formats.md).
- Do not change the code of the engine to make a game work. If the engine cannot
  do something, tell the author.

## Change the engine

- Follow [CONTRIBUTING.md](CONTRIBUTING.md): the checks to run, and which crate
  each thing belongs to.
- Code, comments and documentation are in English. What players read is in
  `crates/spector-core/locales`, never in the code.
- If you change how something is used, update its page in `docs/` too. The tool
  `read_guide` of `spector mcp` serves `docs/file-formats.md` as it is.

## In both cases

- Do not touch the games of other people in this folder unless you are asked to.
- Do not commit or push unless you are asked to.
