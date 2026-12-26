# repo-stats

Shows how the code of a Git repository grew, in the terminal and [in the browser](https://mechming.github.io/repo-stats/). It needs no account.

- **Growth:** lines of code by language over time, and the lines added and removed
- **Rhythm:** commits by day, weekday and hour
- **Commits:** all commits by size or time, linked to GitHub, GitLab or Codeberg
- **Files:** a map of all folders and files that you can walk through

<a href="../../tree/repo-stats">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="../../raw/repo-stats/dark.svg">
    <img src="../../raw/repo-stats/light.svg" alt="The statistics of this repository">
  </picture>
</a>

## In the browser

Open [mechming.github.io/repo-stats](https://mechming.github.io/repo-stats/) and enter a public repository on GitHub, GitLab or Codeberg, or drop the folder of a repository from your computer. The same Rust engine as in the terminal then runs in the browser. Links such as `mechming.github.io/repo-stats/#django/django` open a repository directly.

Folders from your computer stay there. Browsers may not download from GitHub directly, so public repositories come through the [free proxy of isomorphic-git](https://github.com/isomorphic-git/cors-proxy), which sees which repository you open. Files above 1 MB are left out, and of very large repositories only the newest part is read.

## On your own repository

GitHub can calculate the statistics of your repository and keep them up to date. The [form on the website](https://mechming.github.io/repo-stats/#setup) adds the file that this needs. By hand, save one of these as `.github/workflows/repo-stats.yml`.

### For everyone, on GitHub Pages

First open **Settings > Pages** in your repository and choose **GitHub Actions** as the source. The page then is at `https://OWNER.github.io/REPOSITORY/`.

```yaml
name: Code statistics

on:
  push:
    branches: [main]
  workflow_dispatch:

permissions:
  contents: read
  pages: write
  id-token: write

jobs:
  statistics:
    uses: Mechming/repo-stats/.github/workflows/publish-pages.yml@v1
```

This replaces what is on the Pages of the repository. To add the statistics to a page that you already have, use the action below.

### Only for people with access, also in private repositories

This makes a branch `repo-stats` in your repository. It [looks like this](https://github.com/Mechming/repo-stats/tree/repo-stats): the charts as pictures and a link to the interactive page, which GitHub opens in the browser. Nothing leaves GitHub.

```yaml
name: Code statistics

on:
  schedule:
    - cron: "23 4 * * *"
  push:
    branches: [main]
    paths: [.github/workflows/repo-stats.yml]
  workflow_dispatch:

permissions:
  contents: write

jobs:
  statistics:
    uses: Mechming/repo-stats/.github/workflows/publish-private.yml@v1
```

It runs once a day, because private repositories have a limited time for workflows. This shows the pictures in your README as well:

```html
<a href="../../tree/repo-stats">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="../../raw/repo-stats/dark.svg">
    <img src="../../raw/repo-stats/light.svg" alt="Code statistics">
  </picture>
</a>
```

### In your own workflow

The action writes the page, the pictures or both. It needs the whole history:

```yaml
- uses: actions/checkout@v7
  with:
    fetch-depth: 0
- uses: Mechming/repo-stats@v1
  with:
    html: site/statistics.html
    svg: site/pictures
    exclude: |
      assets/*
```

## In the terminal

Download it for Linux, macOS or Windows from the [releases](https://github.com/Mechming/repo-stats/releases/latest), or build it with [Rust](https://rustup.rs):

```sh
cargo install --git https://github.com/Mechming/repo-stats
```

Then run it in any repository:

```sh
repo-stats                  # this folder
repo-stats ~/some/project   # another one
```

| Key | Action |
|---|---|
| <kbd>Tab</kbd>, <kbd>1</kbd> to <kbd>4</kbd> | Change the view |
| <kbd>-</kbd> <kbd>+</kbd> | Longer or shorter time range, up to the last 24 hours |
| <kbd>←</kbd> <kbd>→</kbd> | Move through time |
| <kbd>s</kbd> | Sort commits by size or time |
| <kbd>Enter</kbd>, <kbd>Esc</kbd> | Open a commit or folder, leave a folder |
| <kbd>h</kbd> | Open the web page |
| <kbd>?</kbd>, <kbd>q</kbd> | Help, quit |

The mouse works as well.

| Option | Meaning |
|---|---|
| `-b`, `--branch NAME` | Read this branch or commit instead of the main branch of `origin` |
| `-x`, `--exclude GLOB` | Leave out files, such as `'assets/*'`. Can be repeated |
| `--html[=FILE]` | Write everything as a web page that works offline, and open it |
| `--svg FOLDER` | Write the charts as `light.svg` and `dark.svg` |
| `--json` | Print everything as JSON |
| `-p`, `--plain` | Print a summary, which also happens without a terminal |
| `--no-open` | Do not open a browser |
| `--no-fetch` | Do not fetch the branch first |

## What counts

All lines of code files count, including comments and blank lines. Documentation, data and configuration such as Markdown, JSON or YAML do not. [languages.rs](src/languages.rs) lists the languages. The first line tells the language of scripts without an ending.

Folders such as `vendor` or `node_modules`, minified files and some generated ones are left out. Mark others in `.gitattributes`, which GitHub reads as well. The marks of the newest commit count for the whole history. They can be in the main folder or up to three folders deep.

```gitattributes
src/schema.rs linguist-generated
libs/** linguist-vendored
```

A moved file adds nothing, only the lines that changed on the way count. Merges are no commits of their own. The five largest languages have their own color, the others share one.

## Speed

Measured in the terminal on a small computer with two cores:

| Repository | Lines | Commits | First time | Later |
|---|---|---|---|---|
| ripgrep | 60,918 | 2,320 | 0.05 s | 0.003 s |
| Django | 551,001 | 34,619 | 1.0 s | 0.015 s |

In the browser, where only one core works, ripgrep takes 0.3 s and Django 6 s after the download.

`git log --numstat` alone takes 19 seconds for Django. These things make the difference:

- All cores work. One thread follows a file from new to old, because Git stores old versions as small changes to newer ones. So every version is unpacked once and in a single step.
- Objects come straight from the pack files.
- Only code files are compared, and only the numbers of changed lines are calculated.
- Finished commits stay in `~/.cache/repo-stats`. Later runs only read new ones.

The numbers are the smallest possible ones, the same as those of `git log --minimal`.

## Development

| Folder | Content |
|---|---|
| [core](core/src) | The engine: walks along the commits, finds changed files, counts lines. It knows no files, threads or time zones, so it runs everywhere |
| [src](src) | The program for the terminal. [scan.rs](src/scan.rs) runs the engine on all cores, [source.rs](src/source.rs) fetches and saves, [ui](src/ui) has one file for each view |
| [web](web/src) | The engine for the browser: downloads like Git and runs the engine in one thread |
| [site](site) | The website. [dashboard.js](site/dashboard.js) also makes the page of `--html` |
| [action](action) | The action for other repositories, with [action.yml](action.yml) |
| [gallery](gallery) | The examples on the website. Add a line to [repositories.txt](gallery/repositories.txt) for another one |

```sh
cargo test --workspace
cargo clippy --workspace --all-targets
cargo run --release -- ~/some/project
```

This puts the website into `dist`. It needs Node.js and `rustup target add wasm32-unknown-unknown`. Show it with any local web server.

```sh
cargo build --release
sh site/build.sh dist
node gallery/build.mjs target/release/repo-stats dist/data
```

GitHub does the same after every change on `main` and once a week, see the [workflow](.github/workflows/pages.yml).

For a new version, change it in `Cargo.toml`, run `cargo check` and push a tag such as `v1.0.1`. The [release workflow](.github/workflows/release.yml) builds the program for all systems and moves the tag `v1`, which other repositories use.
