<div align="center">

# git-grow

**Watch the code of any Git repository grow, in the browser, in the terminal and in your README.**

[![Tests](https://github.com/Mechming/git-grow/actions/workflows/test.yml/badge.svg)](https://github.com/Mechming/git-grow/actions/workflows/test.yml)
[![Release](https://img.shields.io/github/v/release/Mechming/git-grow?color=338ced)](https://github.com/Mechming/git-grow/releases/latest)
[![License: MIT](https://img.shields.io/badge/license-MIT-338ced)](LICENSE)

**[Try it in the browser](https://mechming.github.io/git-grow/)** · [Install](#in-the-terminal) · [Add it to your repository](#on-your-own-repository)

<a href="https://mechming.github.io/git-grow/django/django/"><img src="docs/website.gif" alt="The history of Django plays: lines of code by language and every commit as a dot" width="800"></a>

</div>

## Try it now

On any repository on GitHub, replace `github.com` in the address with `mechming.github.io/git-grow`:

> <s>github.com</s>/BurntSushi/ripgrep<br>
> **[mechming.github.io/git-grow](https://mechming.github.io/git-grow/BurntSushi/ripgrep)**/BurntSushi/ripgrep

You see lines of code over time by language, every single commit, when people work and where the code is now. There is no account and no server that counts: the Rust engine runs in your browser as WebAssembly. For your private projects, drop the folder on the page. It stays on your computer.

## In the terminal

<img src="docs/terminal.gif" alt="git-grow in the terminal reads Django and shows its growth, rhythm, commits and files" width="800">

```sh
curl -fsSL https://mechming.github.io/git-grow/install.sh | sh   # Linux and macOS
git grow                                                         # in any repository
```

<details>
<summary>Other ways to install</summary>

| | |
|---|---|
| Windows, or by hand | Download it from the [releases](https://github.com/Mechming/git-grow/releases/latest) and put it into a folder in your `PATH` |
| Rust | `cargo install --git https://github.com/Mechming/git-grow` |
| Nix | `nix run github:Mechming/git-grow` |

</details>

### It is fast

Django has 34,619 commits. On a small computer with two cores:

| | First time | Later |
|---|---|---|
| **git-grow** | **1.0 s** | **0.015 s** |
| `git log --numstat` | 18.8 s | 18.8 s |

(The recording above slows it down.) It reads the pack files of Git directly, on all cores. One thread follows each file from new to old, because Git stores old versions as small changes to newer ones, so every version is unpacked only once. Finished commits are remembered. The numbers are the same as those of `git log --minimal --numstat`, compared for 35,000 commits.

<details>
<summary>Keys and options</summary>

| Key | |
|---|---|
| <kbd>Tab</kbd>, <kbd>1</kbd> to <kbd>4</kbd> | Change the view: growth, rhythm, commits, files |
| <kbd>-</kbd> <kbd>+</kbd> | Longer or shorter time range |
| <kbd>←</kbd> <kbd>→</kbd> | Move through time |
| <kbd>s</kbd> | Sort commits by size or time |
| <kbd>Enter</kbd>, <kbd>Esc</kbd> | Open a commit or folder, leave a folder |
| <kbd>h</kbd> | Open everything as a web page |
| <kbd>?</kbd>, <kbd>q</kbd> | Help, quit |

| Option | |
|---|---|
| `-b`, `--branch NAME` | Read this branch or commit instead of the main branch of `origin` |
| `-x`, `--exclude GLOB` | Leave out files, such as `'assets/*'`. Can be repeated |
| `--html[=FILE]` | Write a web page that works offline, and open it |
| `--svg FOLDER` | Write the charts as `light.svg` and `dark.svg` and a small `card.svg` |
| `--json` | Print everything as JSON |
| `-p`, `--plain` | Print a summary, which also happens without a terminal |
| `--no-open`, `--no-fetch` | Do not open a browser, do not fetch the branch first |

</details>

## On your own repository

GitHub can keep the statistics of your repository up to date. **[This form](https://mechming.github.io/git-grow/#setup) adds the one file that it takes.** You can also copy it from here to `.github/workflows/git-grow.yml`.

### For everyone, on GitHub Pages

Choose **GitHub Actions** as the source in **Settings > Pages** first. The interactive page is then at `https://OWNER.github.io/REPOSITORY/`.

```yaml
name: git-grow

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
    uses: Mechming/git-grow/.github/workflows/publish-pages.yml@v1
```

This replaces what is on the Pages of the repository. The action [below](#in-your-own-workflow) adds the statistics to a site that you already have.

### Only for people with access, also in private repositories

This makes a branch `git-grow` with the charts and a link to the interactive page, which GitHub opens in the browser. Nothing leaves GitHub. It [looks like this](https://github.com/Mechming/git-grow/tree/git-grow).

```yaml
name: git-grow

on:
  schedule:
    - cron: "23 4 * * *"
  push:
    branches: [main]
    paths: [.github/workflows/git-grow.yml]
  workflow_dispatch:

permissions:
  contents: write

jobs:
  statistics:
    uses: Mechming/git-grow/.github/workflows/publish-private.yml@v1
```

It runs once a day, because private repositories have a limited time for workflows.

### In your README

With the second workflow this shows a card that is always current:

```html
<a href="../../tree/git-grow"><img src="../../raw/git-grow/card.svg" alt="Lines of code over time" width="600"></a>
```

<a href="../../tree/git-grow"><img src="../../raw/git-grow/card.svg" alt="Lines of code of git-grow over time" width="600"></a>

### In your own workflow

```yaml
- uses: actions/checkout@v7
  with:
    fetch-depth: 0 # the whole history
- uses: Mechming/git-grow@v1
  with:
    html: site/statistics.html
    svg: site/pictures
    exclude: |
      assets/*
```

## What counts

All lines of code files count, including comments and blank lines. Documentation, data and configuration such as Markdown, JSON or YAML do not. [languages.rs](core/src/languages.rs) lists the more than 50 languages. The first line tells the language of scripts without an ending.

Folders such as `vendor` or `node_modules`, minified files and some generated ones are left out. Mark others in `.gitattributes`, which GitHub reads as well. The marks of the newest commit count for the whole history.

```gitattributes
src/schema.rs linguist-generated
libs/** linguist-vendored
```

A moved file adds nothing, only the lines that changed on the way count. Merges are no commits of their own.

## Privacy

Folders from your computer never leave it. Browsers may not download from GitHub, GitLab or Codeberg directly, so public repositories come through the [free proxy of isomorphic-git](https://github.com/isomorphic-git/cors-proxy), which sees which one you open. There files above 1 MB are left out, and of very large repositories only the newest part is read. The program for the terminal only talks to your own remote.

## Contributing

A language is missing, a number looks wrong or you have an idea? [Open an issue](https://github.com/Mechming/git-grow/issues/new/choose) or read [how to contribute](CONTRIBUTING.md). A new language is one line of code.

[MIT license](LICENSE)
