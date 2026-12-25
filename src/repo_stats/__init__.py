"""Show how the code of a Git repository grew, as one interactive offline page.

It counts all lines of code files including comments and blank lines, but no
documentation, data, vendored or generated files. Apart from fetching the
default branch from your own remote, nothing leaves the computer."""

import argparse
import json
import os
import re
import subprocess
import sys
import webbrowser
from collections import Counter, defaultdict
from datetime import datetime
from fnmatch import fnmatchcase
from importlib.resources import files as resources
from pathlib import Path

from repo_stats.languages import by_first_line, by_path, is_foreign

# More colors than these are hard to tell apart. The other languages share one.
SHOWN_LANGUAGES = 5
OTHER = "Other"
# More boxes than these make the page slow and are too small to see.
SHOWN_FILES = 1500


class Problem(Exception):
    """Something the user can solve. The message says how."""


def git(repo, *args, text=None, allowed=(0,)):
    # Settings of the user must not change the output that is read here.
    plain = ["-c", "color.ui=false", "-c", "log.showSignature=false", "-c", "core.quotePath=false"]
    result = subprocess.run(
        ["git", "-C", str(repo), *plain, *args],
        input=text.encode(errors="surrogateescape") if text is not None else None,
        stdin=subprocess.DEVNULL if text is None else None,
        capture_output=True,
        check=False,
    )
    if result.returncode not in allowed:
        raise Problem(result.stderr.decode(errors="replace").strip() or f"git {args[0]} failed")
    return result.stdout.decode(errors="surrogateescape")


def local(seconds):
    """Seconds since 1970 as the clock on the wall shows them, so that the page
    needs no time zones."""
    offset = datetime.fromtimestamp(seconds).astimezone().utcoffset()
    return seconds + int(offset.total_seconds())


def on_clock(seconds, zone):
    """The same for the clock of an author in a zone such as -0530."""
    minutes = int(zone[1:-2]) * 60 + int(zone[-2:])
    return seconds + (-60 if zone[0] == "-" else 60) * minutes


def history(repo, branch, *options):
    """Time, hash, subject and changed files of every commit, newest first."""
    layout = "--format=%x01%ad %ct %h %s%x00"
    log = git(
        repo,
        "log",
        branch,
        *options,
        "--no-textconv",
        "--numstat",
        "-z",
        "--date=raw",
        layout,
        "--",
    )
    commits = []
    # A subject may contain \x01 itself, so the whole start has to match.
    for commit in re.split(r"\x01(?=\d+ [+-]\d+ \d+ [0-9a-f]+ )", log)[1:]:
        head, *fields = commit.split("\0")
        authored, zone, committed, short, subject = head.split(" ", 4)
        fields = iter(fields)
        changes = []
        for field in fields:
            if field.count("\t") < 2:
                continue
            added, removed, path = field.strip("\n").split("\t", 2)
            if not path:  # A renamed file, followed by its old and its new path.
                next(fields)
                path = next(fields)
            if added != "-":
                changes.append((path, int(added), int(removed)))
        commits.append((on_clock(int(authored), zone), int(committed), short, subject, changes))
    return commits


def own_code(repo, branch, paths, exclude):
    """The language of every path that is own code. A path keeps its language
    for the whole history, so that the changes add up."""
    marks = git(
        repo, "check-attr", f"--source={branch}", "-z", "--stdin",
        "linguist-generated", "linguist-vendored", text="".join(f"{path}\0" for path in paths),
    ).split("\0")  # fmt: skip
    marked = defaultdict(dict)
    for path, name, value in zip(marks[::3], marks[1::3], marks[2::3], strict=False):
        if value != "unspecified":
            marked[path][name] = value not in ("unset", "false")

    # Scripts often have no ending. Their first line names the interpreter.
    scripts = {}
    for entry in git(repo, "grep", "-Izn", "-m1", "", branch, allowed=(0, 1)).split("\n"):
        path, _, rest = entry.removeprefix(f"{branch}:").partition("\0")
        if "." not in path.rsplit("/", 1)[-1] and (first := rest.partition("\0")[2]).startswith(
            "#!"
        ):
            scripts[path] = by_first_line(first)

    languages = {}
    for path in paths:
        foreign = marked[path].values() if marked[path] else [is_foreign(path)]
        if any(foreign) or any(fnmatchcase(path, pattern) for pattern in exclude):
            continue
        if name := by_path(path) or scripts.get(path):
            languages[path] = name
    return languages


def collect(repo, branch, exclude=()):
    # The size after every step of the branch. A merge counts as one step.
    # Without rename detection the sum of the changes is the exact size.
    steps = history(repo, branch, "--first-parent", "--diff-merges=first-parent", "--no-renames")
    # The work itself: every commit once, moved files are no new lines.
    work = history(repo, branch, "--no-merges", "-M")
    counted = git(repo, "grep", "-Icz", "", branch, allowed=(0, 1)).split("\n")
    sizes = {}
    for line in filter(None, counted):
        path, count = line.removeprefix(f"{branch}:").rsplit("\0", 1)
        sizes[path] = int(count)

    paths = sizes.keys() | {change[0] for commit in steps + work for change in commit[4]}
    languages = own_code(repo, branch, sorted(paths), exclude)
    if not languages:
        raise Problem("There is no code in this repository that repo-stats knows.")

    # The languages with the largest size at any time get their own color.
    size, peak = Counter(), Counter()
    for *_, changes in reversed(steps):
        for path, added, removed in changes:
            if name := languages.get(path):
                size[name] += added - removed
                peak[name] = max(peak[name], size[name])
    names = [name for name, _ in peak.most_common(SHOWN_LANGUAGES)]
    if len(peak) > SHOWN_LANGUAGES:
        names.append(OTHER)
    index = {
        path: names.index(n) if n in names else len(names) - 1 for path, n in languages.items()
    }

    growth, size, latest = [], [0] * len(names), 0
    for _, committed, _, _, changes in reversed(steps):
        for path, added, removed in changes:
            if path in index:
                size[index[path]] += added - removed
        latest = max(latest, committed)
        growth.append([local(latest), *size])

    commits = []
    for authored, _, short, subject, changes in work:
        own = [change for change in changes if change[0] in index]
        added, removed = sum(change[1] for change in own), sum(change[2] for change in own)
        commits.append([authored, added, removed, short, subject])
    return {
        "languages": names,
        "growth": growth,
        "commits": sorted(commits),
        "files": boxes({path: count for path, count in sizes.items() if path in index}, index),
    }


def boxes(sizes, index):
    """Path, language and lines of the largest files. The rest of a folder
    shares one box per language."""
    ranked = sorted(sizes.items(), key=lambda file: -file[1])
    files = [[path, index[path], count] for path, count in ranked[:SHOWN_FILES]]
    rest = defaultdict(list)
    for path, count in ranked[SHOWN_FILES:]:
        folder = "/".join(path.split("/")[:-1][:2])
        rest[folder, index[path]].append(count)
    for (folder, language), counts in rest.items():
        path = f"{folder}/" if folder else ""
        files.append([f"{path}{len(counts)} smaller files", language, sum(counts)])
    return files


def web_address(remote):
    """The start of links to commits, for remotes with a known website. Leaves out
    user names and passwords in the address."""
    found = re.search(
        r"^(?:\w+://)?(?:[^@/]*@)?(github\.com|gitlab\.com|codeberg\.org)(?::\d+/|[:/])(.+?)(?:\.git)?/?$",
        remote,
    )
    if not found:
        return None
    middle = "/-/commit/" if found[1] == "gitlab.com" else "/commit/"
    return f"https://{found[1]}/{found[2]}{middle}"


def default_branch(repo, fetch):
    """The main branch as it is on the server now, or else the current commit."""
    if "origin" not in git(repo, "remote").split():
        return "HEAD"
    head = git(repo, "symbolic-ref", "-q", "refs/remotes/origin/HEAD", allowed=(0, 1)).strip()
    names = [head.removeprefix("refs/remotes/origin/")] if head else ["main", "master"]
    for name in names:
        ref = f"refs/remotes/origin/{name}"
        if not git(repo, "for-each-ref", ref):
            continue
        if fetch:
            try:
                subprocess.run(
                    ["git", "-C", str(repo), "fetch", "--quiet", "origin", name],
                    env={"GIT_SSH_COMMAND": "ssh -o BatchMode=yes"}
                    | os.environ
                    | {"GIT_TERMINAL_PROMPT": "0"},
                    stdin=subprocess.DEVNULL,
                    stderr=subprocess.DEVNULL,
                    timeout=30,
                    check=True,
                )
            except (subprocess.CalledProcessError, subprocess.TimeoutExpired):
                print(f"Could not fetch origin/{name}, using what is on this computer.")
        return f"origin/{name}"
    return "HEAD"


def page(data):
    # A commit message must not be able to end the script element.
    text = json.dumps(data, ensure_ascii=False, separators=(",", ":")).replace("<", "\\u003c")
    template = resources("repo_stats").joinpath("page.html").read_text(encoding="utf-8")
    return template.replace("/*DATA*/ null", text)


def write(options):
    folder = options.repo.expanduser()
    if not folder.is_dir():
        raise Problem(f"{folder} is no folder.")
    # A subfolder stands for its whole repository. A bare one has no top folder.
    bare = git(folder, "rev-parse", "--is-bare-repository").strip() == "true"
    repo = Path(folder if bare else git(folder, "rev-parse", "--show-toplevel").strip()).resolve()
    if git(repo, "rev-parse", "--is-shallow-repository").strip() == "true":
        print("This clone has only a part of the history. `git fetch --unshallow` gets the rest.")

    branch = options.branch or default_branch(repo, not options.no_fetch)
    if not git(repo, "rev-parse", "-q", "--verify", f"{branch}^{{commit}}", allowed=(0, 1, 128)):
        raise Problem(
            f"{branch} has no commits." if branch == "HEAD" else f"Unknown branch {branch}."
        )
    data = collect(repo, branch, options.exclude)

    remote = git(repo, "config", "remote.origin.url", allowed=(0, 1)).strip()
    name = re.split(r"[/:]", remote.rstrip("/"))[-1] if remote else repo.name
    name = name.removesuffix(".git")
    shown = branch
    if branch == "HEAD":
        shown = git(repo, "rev-parse", "--abbrev-ref", "HEAD").strip()
    data |= {"name": name, "branch": shown, "web": web_address(remote)}

    cache = Path(os.environ.get("XDG_CACHE_HOME") or Path.home() / ".cache")
    output = (options.output or cache / "repo-stats" / f"{name}.html").expanduser().resolve()
    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_text(page(data), encoding="utf-8", errors="replace")
    count = len(data["commits"])
    lines = sum(data["growth"][-1][1:])
    print(f"{name}: {lines:,} lines of code, {count:,} commit{'s' * (count != 1)} on {shown}")
    print(output)
    return output


def main():
    parser = argparse.ArgumentParser(
        prog="repo-stats",
        description=__doc__,
        formatter_class=argparse.RawDescriptionHelpFormatter,
    )
    parser.add_argument(
        "repo", nargs="?", type=Path, default=Path(), help="folder, default: this one"
    )
    parser.add_argument("-b", "--branch", help="default: the main branch of origin")
    parser.add_argument("-o", "--output", type=Path, help="default: ~/.cache/repo-stats/NAME.html")
    parser.add_argument(
        "-x", "--exclude", action="append", default=[], metavar="GLOB",
        help="leave out files, such as 'assets/*'. Can be repeated",
    )  # fmt: skip
    parser.add_argument("--no-open", action="store_true", help="do not open a browser")
    parser.add_argument("--no-fetch", action="store_true", help="do not ask the server for news")
    options = parser.parse_args()
    try:
        output = write(options)
    except Problem as problem:
        sys.exit(f"repo-stats: {problem}")
    except FileNotFoundError as missing:
        sys.exit(f"repo-stats: {missing}. Is Git installed?")
    # Without a screen Python would start a text browser in the terminal.
    screen = os.environ.get("DISPLAY") or os.environ.get("WAYLAND_DISPLAY")
    if not options.no_open and (sys.platform in ("win32", "darwin") or screen):
        webbrowser.open(output.as_uri())
