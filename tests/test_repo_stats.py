import os
import subprocess
import tempfile
import unittest
from argparse import Namespace
from contextlib import redirect_stdout
from io import StringIO
from pathlib import Path

import repo_stats
from repo_stats.languages import by_first_line, by_path, is_foreign

NOBODY = {
    f"GIT_{role}_{key}": value
    for role in ("AUTHOR", "COMMITTER")
    for key, value in (("NAME", "Test"), ("EMAIL", "test@example.com"))
}


def lines(count, first="line\n"):
    return first + "".join(f"line {n}\n" for n in range(1, count))


class Repository(unittest.TestCase):
    """Runs every test in an empty repository."""

    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.repo = Path(folder.name) / "example"
        self.repo.mkdir()
        self.day = 0
        self.git("init", "--quiet", "--initial-branch=main")

    def git(self, *args):
        self.day += 1
        date = f"2026-01-{self.day:02}T12:00:00+0000"
        clean = {key: value for key, value in os.environ.items() if not key.startswith("GIT_")}
        env = clean | NOBODY | {"GIT_AUTHOR_DATE": date, "GIT_COMMITTER_DATE": date}
        env |= {"GIT_CONFIG_GLOBAL": os.devnull, "GIT_CONFIG_NOSYSTEM": "1"}
        subprocess.run(["git", *args], cwd=self.repo, env=env, check=True)

    def commit(self, subject, files=()):
        for name, text in dict(files).items():
            path = self.repo / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text)
        self.git("add", "--all")
        self.git("commit", "--quiet", "--message", subject)

    def write(self, **changes):
        options = {
            "repo": self.repo,
            "branch": None,
            "output": self.repo.parent / "page.html",
            "exclude": [],
            "no_fetch": True,
        }
        with redirect_stdout(StringIO()) as printed:
            path = repo_stats.write(Namespace(**options | changes))
        return path.read_text(encoding="utf-8"), printed.getvalue()


class History(Repository):
    def test_changes_add_up_to_the_files(self):
        start = {"src/main.rs": lines(10), "README.md": lines(50), "vendor/three.js": lines(900)}
        self.commit("Start </script>", start)
        self.git("switch", "--quiet", "--create", "side")
        self.commit("Add a tool", {"tool": lines(4, "#!/usr/bin/env python3\n")})
        self.git("switch", "--quiet", "main")
        self.commit("Shorten", {"src/main.rs": lines(7)})
        self.git("merge", "--quiet", "--no-ff", "--message", "Merge", "side")
        self.git("mv", "src/main.rs", "src/ä b.rs")
        self.commit("Move")

        data = repo_stats.collect(self.repo, "main")
        self.assertEqual(data["languages"], ["Rust", "Python"])
        sizes = [step[1:] for step in data["growth"]]
        self.assertEqual(sizes, [[10, 0], [7, 0], [7, 4], [7, 4]])
        # The merge is no commit of its own and moving a file adds nothing.
        self.assertEqual(
            [(added, removed, subject) for _, added, removed, _, subject in data["commits"]],
            [(10, 0, "Start </script>"), (4, 0, "Add a tool"), (0, 3, "Shorten"), (0, 0, "Move")],
        )
        self.assertEqual(sorted(data["files"]), [["src/ä b.rs", 0, 7], ["tool", 1, 4]])

        page = repo_stats.page(data)
        self.assertNotIn("/*DATA*/", page)
        self.assertEqual(page.count("</script>"), 1)

    def test_attributes_and_options_choose_the_files(self):
        self.commit(
            "Start",
            {
                "main.go": lines(5),
                "made.go": lines(100),
                "assets/icons.js": lines(200),
                "vendor/ours.go": lines(3),
                ".gitattributes": "made.go linguist-generated\nvendor/** -linguist-vendored\n",
            },
        )
        data = repo_stats.collect(self.repo, "main", ["assets/*"])
        self.assertEqual(sorted(data["files"]), [["main.go", 0, 5], ["vendor/ours.go", 0, 3]])

    def test_small_languages_share_one_color(self):
        endings = "rs py go rb lua zig nix"
        self.commit("Start", {f"a.{e}": lines(90 - 10 * n) for n, e in enumerate(endings.split())})
        data = repo_stats.collect(self.repo, "main")
        self.assertEqual(data["languages"], ["Rust", "Python", "Go", "Ruby", "Lua", "Other"])
        self.assertEqual(data["growth"][-1][1:], [90, 80, 70, 60, 50, 40 + 30])


class Command(Repository):
    def test_a_subfolder_means_the_whole_repository(self):
        self.commit("Start", {"a.py": lines(3), "deep/b.py": lines(4)})
        _, printed = self.write(repo=self.repo / "deep")
        self.assertIn("example: 7 lines of code, 1 commit on main", printed)

    def test_the_page_never_contains_a_password(self):
        self.commit("Start", {"a.py": lines(3)})
        self.git("remote", "add", "origin", "https://me:secret@github.com/me/thing.git")
        page, _ = self.write()
        self.assertIn('"https://github.com/me/thing/commit/"', page)
        self.assertNotIn("secret", page)

    def test_problems_are_explained(self):
        with self.assertRaisesRegex(repo_stats.Problem, "has no commits"):
            self.write()
        self.commit("Start", {"README.md": lines(3)})
        with self.assertRaisesRegex(repo_stats.Problem, "no code"):
            self.write()
        with self.assertRaisesRegex(repo_stats.Problem, "Unknown branch nope"):
            self.write(branch="nope")
        with self.assertRaisesRegex(repo_stats.Problem, "not a git repository"):
            self.write(repo=self.repo.parent)


class Rules(unittest.TestCase):
    def test_languages(self):
        for path, name in {
            "a/B.RS": "Rust",
            "Dockerfile": "Docker",
            "notes.md": None,
            "data.json": None,
            "LICENSE": None,
        }.items():
            self.assertEqual(by_path(path), name, path)
        for line, name in {
            "#!/bin/sh": "Shell",
            "#!/usr/bin/env -S uv run --script": "Python",
            "#!/usr/bin/python3.13 -B": "Python",
            "#!": None,
        }.items():
            self.assertEqual(by_first_line(line), name, line)

    def test_foreign_code(self):
        self.assertTrue(is_foreign("web/node_modules/x/a.js"))
        self.assertTrue(is_foreign("site/three.min.js"))
        self.assertFalse(is_foreign("src/distance/a.js"))

    def test_author_clock(self):
        self.assertEqual(repo_stats.on_clock(100_000, "+0100"), 103_600)
        self.assertEqual(repo_stats.on_clock(100_000, "-0530"), 80_200)

    def test_links(self):
        for remote, link in {
            "git@github.com:me/thing.git": "https://github.com/me/thing/commit/",
            "ssh://git@codeberg.org:22/me/thing": "https://codeberg.org/me/thing/commit/",
            "https://gitlab.com/a/b/c.git": "https://gitlab.com/a/b/c/-/commit/",
            "https://example.com/me/thing": None,
            "/srv/github.com/thing": None,
            "": None,
        }.items():
            self.assertEqual(repo_stats.web_address(remote), link, remote)


if __name__ == "__main__":
    unittest.main()
