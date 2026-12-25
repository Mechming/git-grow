# repo-stats

Shows how the code of a Git repository grew, as one interactive page. It needs no account, and the page works offline.

- Lines of code over time, by language
- Lines added and removed per hour, day, week or month
- Commits by weekday and hour
- The largest commits, linked to GitHub, GitLab or Codeberg
- A map of all files by size

Buttons limit the page to the last year, 30 days, 7 days or 24 hours.

## Use

You need Git 2.41 or newer and [uv](https://docs.astral.sh/uv/). Install it once:

```sh
uv tool install git+https://github.com/Mechming/repo-stats
```

Then run it in any repository:

```sh
repo-stats                  # this folder
repo-stats ~/some/project   # another one
```

The page opens in the browser and stays in `~/.cache/repo-stats/`. `uv tool upgrade repo-stats` gets a new version.

| Option | Meaning |
|---|---|
| `-b`, `--branch NAME` | Read this branch or commit instead of the main branch of `origin` |
| `-x`, `--exclude GLOB` | Leave out files, such as `'assets/*'`. Can be repeated |
| `-o`, `--output FILE` | Write the page to this file |
| `--no-open` | Do not open a browser |
| `--no-fetch` | Do not fetch the main branch first |

## What counts

All lines of code files count, including comments and blank lines. Documentation, data and configuration such as Markdown, JSON or YAML do not. [languages.py](src/repo_stats/languages.py) lists the languages. Scripts without an ending are recognized by their first line, as long as they still exist.

Folders such as `vendor` or `node_modules` and minified files are left out. Mark other generated or foreign files in `.gitattributes`, which GitHub reads as well:

```gitattributes
src/schema.rs linguist-generated
libs/** linguist-vendored
```

A file follows the same rule through the whole history. The five largest languages have their own color, the others share one.

## Development

There are no dependencies. Run the tests and the program from the source with:

```sh
PYTHONPATH=src python3 -m unittest discover tests
PYTHONPATH=src python3 -m repo_stats
```
