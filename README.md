<div align="center">

<h1><img src="site/icon.svg" alt="" width="44" align="absmiddle">&nbsp; git-grow</h1>

**Watch the code of any Git repository grow.**<br>
Lines of code over time and every single commit, in the browser, in the terminal and in your README.

[![Tests](https://github.com/Mechming/git-grow/actions/workflows/test.yml/badge.svg)](https://github.com/Mechming/git-grow/actions/workflows/test.yml)
[![Release](https://img.shields.io/github/v/release/Mechming/git-grow?color=338ced)](https://github.com/Mechming/git-grow/releases/latest)
[![License: MIT](https://img.shields.io/badge/license-MIT-338ced)](LICENSE)
[![Lines of code](../../raw/git-grow/badge.svg)](https://mechming.github.io/git-grow/#Mechming/git-grow)

**[Try it in the browser](https://mechming.github.io/git-grow/)** · [Install](#install) · [Options](#options) · [Keys](#keys) · [Add it to your repository](#add-it-to-your-repository) · [Your profile](#your-profile-as-a-garden) · [Badges](#badges-and-banners) · [What counts](#what-counts) · [Privacy](#privacy)

<a href="https://mechming.github.io/git-grow/#Mechming/git-grow"><img src="../../raw/git-grow/banner.svg" alt="Lines of code of git-grow over time" width="100%"></a>

</div>

## Start here

| You want to see | Do this |
|---|---|
| **A public repository** | Open **[mechming.github.io/git-grow](https://mechming.github.io/git-grow/)** and enter its address |
| **A project on your computer** | [Install git-grow](#install) and run `git grow` in its folder |
| **A badge or banner in your README** | [Copy one line](#badges-and-banners) |
| **Everything that you ever wrote, on your profile** | [Plant a garden](#your-profile-as-a-garden) |
| **Your repository on GitHub, always current** | Fill in **[this form](https://mechming.github.io/git-grow/#setup)**, which adds one small file |

> [!TIP]
> On GitHub, replace `github.com` in the address of any repository with `mechming.github.io/git-grow`. [This is ripgrep](https://mechming.github.io/git-grow/BurntSushi/ripgrep).

<div align="center">
<a href="https://mechming.github.io/git-grow/django/django/"><img src="docs/website.gif" alt="The history of Django plays: lines of code by language and every commit as a dot" width="520"></a>
</div>

## Install

On Linux and macOS:

```sh
curl -fsSL https://mechming.github.io/git-grow/install.sh | sh
```

Then run this in any repository:

```sh
git grow
```

[The script](site/install.sh) only puts the file `git-grow` into `~/.local/bin`. Run it again to update, delete the file to uninstall.

| Other ways | |
|---|---|
| **Windows** | Unpack [this download](https://github.com/Mechming/git-grow/releases/latest/download/git-grow-Windows-X64.tar.gz) and put `git-grow.exe` into a folder in your `PATH` |
| **Rust** | `cargo install --git https://github.com/Mechming/git-grow` |
| **Nix** | `nix run github:Mechming/git-grow` |
| **By hand** | All files are in the [latest release](https://github.com/Mechming/git-grow/releases/latest) |

## In the terminal

<div align="center">
<img src="docs/terminal.gif" alt="git-grow in the terminal reads Django and shows its growth, rhythm, commits and files" width="700">
</div>

```sh
git grow                         # this repository
git grow ~/some/project          # another one
git grow --html                  # open it as a web page that works offline
git grow --svg pictures          # save the charts as pictures
git grow --exclude 'assets/*'    # leave out files
git grow -h                      # all options
```

### Options

| Option | |
|---|---|
| `-b`, `--branch NAME` | Read this branch or commit instead of the main branch of `origin` |
| `-x`, `--exclude GLOB` | Leave out files, such as `'assets/*'`. Can be repeated |
| `--garden [USER]` | Show [all commits of a person](#your-profile-as-a-garden) on GitHub, without a name your own |
| `--publish` | Put your garden into the branch `garden` of your profile. Only with `--garden` |
| `--html[=FILE]` | Write a web page that works offline, and open it |
| `--svg FOLDER` | Write the charts as `light.svg` and `dark.svg`, and `banner.svg`, `badge.svg` and `card.svg` for a README |
| `--json` | Print everything as JSON |
| `-p`, `--plain` | Print a summary, which also happens without a terminal |
| `--no-open` | Do not open a browser |
| `--no-fetch` | Do not fetch the branch first |

### Keys

| Key | |
|---|---|
| <kbd>Tab</kbd>, <kbd>1</kbd> to <kbd>4</kbd> | Change the view: growth, rhythm, commits, files |
| <kbd>-</kbd> <kbd>+</kbd> | Longer or shorter time range |
| <kbd>←</kbd> <kbd>→</kbd> | Move through time |
| <kbd>s</kbd> | Sort commits by size or time |
| <kbd>Enter</kbd>, <kbd>Esc</kbd> | Open a commit or folder, leave a folder |
| <kbd>h</kbd> | Open everything as a web page |
| <kbd>?</kbd>, <kbd>q</kbd> | Help, quit |

### Speed

Django has 34,619 commits. On a small computer with two cores:

| | First time | Later |
|---|---|---|
| **git-grow** | **1.0 s** | **0.015 s** |
| `git log --numstat` | 18.8 s | 18.8 s |

It reads the pack files of Git directly, on all cores, and remembers finished commits. The numbers are the same as those of `git log --minimal --numstat`, compared for 35,000 commits.

## Add it to your repository

GitHub can keep the statistics of your repository current. **[This form](https://mechming.github.io/git-grow/#setup) adds the one file that it takes.** There are two kinds:

| | For everyone | Only for people with access |
|---|---|---|
| **Where** | Its own page on GitHub Pages | The branch `git-grow` with charts and a link to the interactive page |
| **Private repositories** | No, the page is public | Yes, nothing leaves GitHub |
| **Updates** | With every push | With every push |
| **Before you start** | Choose **GitHub Actions** as the source in **Settings > Pages**. This replaces the page that is there now | Nothing |
| **Looks like this** | [Django](https://mechming.github.io/git-grow/django/django/) | [This repository](https://github.com/Mechming/git-grow/tree/git-grow) |

The page for everyone is then at `https://OWNER.github.io/REPOSITORY/`.

You can also add the file yourself, as `.github/workflows/git-grow.yml`:

<details>
<summary><b>The file for everyone</b></summary>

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

</details>

<details>
<summary><b>The file for people with access</b></summary>

```yaml
name: git-grow

on:
  push:
    branches: [main]
  schedule:
    - cron: "23 4 1 * *"
  workflow_dispatch:

permissions:
  contents: write

jobs:
  statistics:
    uses: Mechming/git-grow/.github/workflows/publish-private.yml@v1
```

It also runs once a month, because GitHub deletes the interactive page after 90 days. Every run takes about a minute of the time that private repositories have for workflows. If you push very often, replace the two lines of `push` with a daily `cron: "23 4 * * *"`.

</details>

<details>
<summary><b>A step in a workflow that you already have</b></summary>

This also adds the statistics to a website that you already publish.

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

</details>

## Badges and banners

### A button, without any setup

[![Watch it grow](https://mechming.github.io/git-grow/button.svg)](https://mechming.github.io/git-grow/BurntSushi/ripgrep)

It opens the history of your repository. Replace `OWNER/REPOSITORY`:

```md
[![Watch it grow](https://mechming.github.io/git-grow/button.svg)](https://mechming.github.io/git-grow/#OWNER/REPOSITORY)
```

For GitLab and Codeberg, open your repository [on the website](https://mechming.github.io/git-grow/) and choose **Copy for README**.

### A banner and a badge with your numbers

<a href="https://mechming.github.io/git-grow/django/django/"><img src="https://mechming.github.io/git-grow/django/django/banner.svg" alt="Lines of code of Django over time" width="100%"></a>

<a href="https://mechming.github.io/git-grow/django/django/"><img src="https://mechming.github.io/git-grow/django/django/badge.svg" alt="Lines of code of Django"></a>

The banner plays the whole history when somebody opens your README. [Add git-grow to your repository](#add-it-to-your-repository) first, then copy this. The [form](https://mechming.github.io/git-grow/#setup) also fills it in for you.

<details open>
<summary><b>With the page for everyone</b></summary>

```html
<a href="https://OWNER.github.io/REPOSITORY/"><img src="https://OWNER.github.io/REPOSITORY/banner.svg" alt="Lines of code over time" width="100%"></a>
<a href="https://OWNER.github.io/REPOSITORY/"><img src="https://OWNER.github.io/REPOSITORY/badge.svg" alt="Lines of code"></a>
```

</details>

<details>
<summary><b>With the branch for people with access</b></summary>

```html
<a href="../../tree/git-grow"><img src="../../raw/git-grow/banner.svg" alt="Lines of code over time" width="100%"></a>
<a href="../../tree/git-grow"><img src="../../raw/git-grow/badge.svg" alt="Lines of code"></a>
```

</details>

There is also `card.svg`, a larger picture with every commit:

<a href="../../tree/git-grow"><img src="../../raw/git-grow/card.svg" alt="Lines of code of git-grow over time" width="420"></a>

### How they stay current

- **The button** has nothing that gets old. The page behind it reads the repository when somebody opens it.
- **Banner, badge and card** are drawn again after every push to your main branch, which takes about a minute. GitHub can show the old picture for up to ten more minutes.
- **New versions of git-grow** arrive by themselves, because the workflow uses `@v1`.

## Your profile as a garden

<div align="center">
<a href="https://mechming.github.io/git-grow/#Mechming">
<picture>
<source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/Mechming/Mechming/garden/garden-dark.svg">
<img src="https://raw.githubusercontent.com/Mechming/Mechming/garden/garden-light.svg" alt="A garden that grows: every dot is a commit, every flower a month" width="840">
</picture>
</a>
</div>

Everything that you did on GitHub, with the net lines of code that you wrote. Every dot is a commit and every flower a month. Whoever did more gets flowers for quarters or years, and dots for several commits. Sometimes there are bugs, but a duck and a goose take care of them.

**[Walk through it](https://mechming.github.io/git-grow/#Mechming)**, touch the flowers and smash the bugs yourself.

**[This form](https://mechming.github.io/git-grow/#setup-garden) guides you**, with a button for every step. Everything public counts by itself. Choose what to show of your private repositories:

| | What it shows of them | What it needs |
|---|---|---|
| **A. The number** | A dot for every contribution | One setting on your profile |
| **B. Lines as well** | Lines and languages of your own repositories | A token that can only read |
| **C. Lines everywhere** | Also those of organizations and other people | Your computer, whenever you want to update it |

### A and B: every night on GitHub

1. [Create the public repository](https://github.com/new) with your own name, such as `octocat/octocat`, with a README. GitHub shows it on your profile.
2. Allow your private repositories:
   - **A:** On your profile, open **Contribution settings** above the calendar and turn on **Private contributions**.
   - **B:** [Make a token](https://github.com/settings/personal-access-tokens/new?name=git-grow&description=Shows+my+work+as+a+garden&expires_in=366&contents=read) and choose **All repositories** there. Save it as the secret `GARDEN_TOKEN` in the repository from step 1, in **Settings > Secrets and variables > Actions**.
3. Add the file below as `.github/workflows/git-grow.yml`. It is the same for A and B.
4. Wait a few minutes until there is a branch `garden`, then put the picture below into your README.

### C: on your computer

1. Create the same repository as above.
2. [Install git-grow](#install) and the [GitHub CLI](https://cli.github.com), and sign in with `gh auth login`.
3. Run this, and again whenever you want to update the garden. Leave out the file below, because it would replace this garden every night.

   ```sh
   git grow --garden --publish
   ```
4. Put the picture below into your README.

<details>
<summary><b>The file for your profile</b></summary>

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
  garden:
    uses: Mechming/git-grow/.github/workflows/publish-garden.yml@v1
    secrets:
      token: ${{ secrets.GARDEN_TOKEN }}
```

</details>

<details>
<summary><b>The picture for your README</b></summary>

Replace `YOUR-NAME` in both places. For a click that opens your own garden to walk through, link to `https://mechming.github.io/git-grow/#YOUR-NAME` instead.

```html
<a href="https://github.com/Mechming/git-grow">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/YOUR-NAME/YOUR-NAME/garden/garden-dark.svg">
    <img src="https://raw.githubusercontent.com/YOUR-NAME/YOUR-NAME/garden/garden-light.svg" alt="All of my work as a garden" width="840">
  </picture>
</a>
```

</details>

**What others see:** the numbers of commits, lines and private contributions for every month, the languages, and whether most of it is private. Names of repositories, messages, days and times never leave the workflow or your computer. They are not even in the log.

**What counts:** your commits on the main branch of your own repositories, those of your organizations and others that you work on together, without merges. GitHub decides which commits are yours, so an address that is missing in [your settings](https://github.com/settings/emails) is missing here as well. Private contributions of A are what GitHub counts, so they also include issues, pull requests and reviews. In B and C the private commits themselves count instead.

**How long it takes:** about half a minute for 40 repositories and less than ten for 1,100.

**When it stops growing,** look at the last run in the tab **Actions** of the repository, which tells what is missing. A token works for a year at most. GitHub also pauses nightly runs when nothing happens in a repository for 60 days, and has a button there to start them again.

To only look at a garden, run `git grow --garden`, or `git grow --garden torvalds` for somebody else.

## What counts

- **Counted:** all lines of code files, including comments and blank lines, in [more than 50 languages](core/src/languages.rs).
- **Not counted:** documentation, data and configuration such as Markdown, JSON or YAML, folders such as `vendor` or `node_modules`, minified files and some generated ones.
- **Moved files** add nothing, only the lines that changed on the way count. Merges are no commits of their own.

Leave out more in `.gitattributes`, which GitHub reads as well. The marks of the newest commit count for the whole history.

```gitattributes
src/schema.rs linguist-generated
libs/** linguist-vendored
```

## Privacy

- **In the terminal,** git-grow only talks to your own remote. Only `--garden` asks GitHub, through its own program `gh`, and only `--publish` puts something there: the pictures and sums of your garden.
- **Folders that you drop on the website** never leave your computer.
- **Public repositories on the website** come through the [free proxy of isomorphic-git](https://github.com/isomorphic-git/cors-proxy), which sees which one you open, because browsers may not download from GitHub, GitLab or Codeberg directly. There files above 1 MB are left out, and of very large repositories only the newest part is read.

## Contributing

A language is missing, a number looks wrong or you have an idea? [Open an issue](https://github.com/Mechming/git-grow/issues/new/choose) or read [how to contribute](CONTRIBUTING.md). A new language is one line of code.

[MIT license](LICENSE)
