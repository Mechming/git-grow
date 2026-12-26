# Contributing

Thank you for helping! Small pull requests are welcome right away. Please open an issue first for larger ones, so that we can agree on the direction.

## Good first changes

- **Add a language:** one line in [languages.rs](core/src/languages.rs), sorted by name.
- **Add an example to the website:** one line in [examples.txt](site/examples.txt). It should have fewer than 60,000 commits.

## Where things are

| Folder | Content |
|---|---|
| [core](core/src) | The engine: walks along the commits, finds changed files, counts lines, draws pictures. It knows no files, threads or time zones, so it runs everywhere |
| [src](src) | The program for the terminal. [scan.rs](src/scan.rs) runs the engine on all cores, [source.rs](src/source.rs) fetches and saves, [ui](src/ui) has one file for each view. [profile.rs](src/profile.rs) reads all repositories of a person for `--garden`, [garden.rs](core/src/garden.rs) draws them, [scene.rs](core/src/scene.rs) adds the sky, the bugs and the goose, and [publish.rs](src/publish.rs) puts the result on GitHub |
| [web](web/src) | The engine for the browser: downloads like Git and runs the engine in one thread |
| [site](site) | The website. [dashboard.js](site/dashboard.js) also makes the page of `--html` |
| [action.yml](action.yml), [action](action) | The action for other repositories |

## Test

```sh
cargo test --workspace
cargo clippy --workspace --all-targets
cargo run --release -- ~/some/project
```

This puts the website with three examples into `dist`. It needs Node.js, Chrome and `rustup target add wasm32-unknown-unknown`.

```sh
cargo build --release
ADDRESS=http://localhost:8000/ node site/build.mjs dist target/release/git-grow 3
python3 -m http.server --directory dist
```

The engine should stay exact and fast. The tests compare it with simple but slow ways to get the same numbers. When you change how it counts, compare a large repository with `git log --minimal --numstat`.

## Pull requests

GitHub runs the tests on Linux, macOS and Windows, and all three have to pass. For your first pull request they wait until a maintainer starts them. Everybody follows the [code of conduct](CODE_OF_CONDUCT.md). Report security problems [in private](SECURITY.md).

## Release

Change the version in `Cargo.toml`, run `cargo check` and push a tag such as `v1.2.3`. The [workflow](.github/workflows/release.yml) builds the program for all systems and moves the tag `v1`, which other repositories use.

Version tags and the files of a release are locked, nobody can move or replace them. When a release fails, run the workflow again, or use the next version if the code has to change.
