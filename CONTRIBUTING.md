# Contributing to Spector

Bug reports, fixes, documentation and new languages are welcome. You can write
issues and pull requests in English or Spanish.

## Report a bug or suggest a change

Open an [issue](https://github.com/roden0/spector/issues). For a bug, include
what you typed, what happened, what you expected, and your system and terminal.
If it depends on a game, attach the smallest scene that shows it.

For a new feature or a change to the game file formats, open an issue before
writing code, so we can agree on the approach first.

## Send a change

1. Fork the repository and create a branch from `main`.
2. Make your change. Keep each pull request to one subject.
3. Run the same checks as the automatic ones:

   ```sh
   cargo fmt --all --check
   cargo clippy --workspace --all-targets --locked -- -D warnings
   cargo test --workspace --locked
   ```

4. Open a pull request against `main` that says what changes and why.

`main` is protected: changes arrive through pull requests, and the `check` job
must pass before merging.

## What to keep in mind

- Rules and game loading go in `crates/spector-core`, which knows nothing about
  the terminal. The [README](README.md#code) describes each crate.
- Add a test for each bug fixed or behaviour added. The tests in
  `crates/spector-core/tests/play.rs` play small games and are a good model.
- If you change a key or a file of the game format, update
  [file formats](docs/file-formats.md) or
  [project structure](docs/project-structure.md) in the same pull request.
- The languages included in the engine are in `crates/spector-core/locales` and
  are registered in `crates/spector-core/src/vocabulary.rs`.
- Only add images and texts that you have the right to share.

## License

By contributing, you agree that your contribution is published under the
[MIT license](LICENSE) of the project.
