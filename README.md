# Spector

A text adventure engine for the terminal, in the spirit of the games people
played on the ZX Spectrum and the Amstrad CPC. A game is a folder of markdown
and JSON files; Spector reads it and plays it.

![A bedroom at night drawn with coloured blocks, the text of the scene in Spanish below it, and a prompt to type commands](docs/images/demo.png)

*The first scene of the [example game](examples/demo), in a terminal.*

## Status

Play mode works: scenes with pictures in 16 colours, objects, inventory,
clothes, typed commands, optional numbered options and saved games, in Spanish,
English or a language you add.

Creation mode has a first version: an assistant that writes scenes, objects, verbs
and exits, and tries any scene. Conditions and consequences are written by hand, or
by a language model that you connect.

Not built yet: packaging (`spector pack`).

## Try it

You need [Rust](https://www.rust-lang.org/tools/install). From this folder:

```sh
cargo run -- play examples/demo
```

The demo is in Spanish. Type a verb and a thing, such as `coger bata`, or
`ayuda` to see the verbs. Page Up and Page Down scroll the text, and Esc leaves.
Add `--plain` for plain text output without pictures.

To see how the pictures of a game are converted, without playing it:

```sh
cargo run -- preview examples/demo
```

This saves them as PNG files in the `previews` folder of the game.

## Make a game

```sh
cargo run -- new my-game
```

An assistant asks for each thing step by step and writes the files. To go on
later, use `cargo run -- studio my-game`.

- [Using Spector](docs/using-spector.md): install it, play, make a game and solve
  problems. Start here.
- [Creating games](docs/creating-games.md): the assistant.
- [Writing with a language model](docs/writing-with-a-model.md): describe a rule
  and let Claude Code or a similar program write it.
- [Guide for models](docs/guide-for-models.md): what a language model needs to
  know to help with a game.
- [Project structure](docs/project-structure.md): the files and folders of a game.
- [File formats](docs/file-formats.md): every key you can use in them.

[`examples/demo`](examples/demo) is a complete small game to copy from.

## Code

| Crate | Contents |
| --- | --- |
| `crates/spector-core` | Loads games and applies their rules. Knows nothing about the terminal. |
| `crates/spector-picture` | Converts images into coloured blocks. |
| `crates/spector` | The `spector` program and its interface. |

Run the tests with `cargo test --workspace`.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md).

## License

[MIT](LICENSE)
