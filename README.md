# repo-stats

Shows how the code of a Git repository grew, in the terminal. It needs no account and nothing leaves the computer.

- **Growth:** lines of code by language over time, and the lines added and removed
- **Rhythm:** commits by day, weekday and hour
- **Commits:** all commits by size or time, linked to GitHub, GitLab or Codeberg
- **Files:** a map of all folders and files that you can walk through

The same statistics are available as a web page that works offline.

## Use

Install it with [Rust](https://rustup.rs):

```sh
cargo install --git https://github.com/Mechming/repo-stats
```

The same command gets a new version. Then run it in any repository:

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
| `--html[=FILE]` | Write the web page and open it |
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

Measured on a small computer with two cores (Intel i3-8109U):

| Repository | Lines | Commits | First time | Later |
|---|---|---|---|---|
| ripgrep | 60,918 | 2,320 | 0.05 s | 0.003 s |
| Django | 551,001 | 34,619 | 1.1 s | 0.015 s |

`git log --numstat` alone takes 19 seconds for Django. These things make the difference:

- All cores work. One thread follows a file from new to old, because Git stores old versions as small changes to newer ones. So every version is unpacked once and in a single step.
- Objects come straight from the pack files.
- Only code files are compared, and only the numbers of changed lines are calculated.
- Finished commits stay in `~/.cache/repo-stats`. Later runs only read new ones.

The numbers are the smallest possible ones, the same as those of `git log --minimal`.

## Development

| File | Content |
|---|---|
| [scan.rs](src/scan.rs) | Reads the history on all cores, described at its top |
| [history.rs](src/history.rs), [compare.rs](src/compare.rs), [diff.rs](src/diff.rs) | Walk along the commits, find changed files, count changed lines |
| [packs.rs](src/packs.rs) | Reads objects from pack files |
| [source.rs](src/source.rs) | Chooses the branch, fetches it and saves results |
| [data.rs](src/data.rs) | Calculates what the interface and the page show |
| [ui](src/ui) | The interface, one file for each view |
| [page.html](src/page.html) | The web page |

```sh
cargo test
cargo clippy --all-targets
cargo run --release -- ~/some/project
```
