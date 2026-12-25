"""Which files are code, and in which language."""

import re
from pathlib import PurePosixPath

ENDINGS = {
    "Assembly": "asm s",
    "Astro": "astro",
    "C": "c h",
    "C#": "cs",
    "C++": "cc cpp cxx hh hpp hxx ino",
    "CSS": "css less sass scss",
    "Clojure": "clj cljc cljs",
    "Dart": "dart",
    "Elixir": "ex exs",
    "Elm": "elm",
    "Erlang": "erl hrl",
    "F#": "fs fsx",
    "Fortran": "f f90 f95 f03",
    "GDScript": "gd",
    "Go": "go",
    "Groovy": "gradle groovy",
    "HTML": "htm html",
    "Haskell": "hs",
    "Java": "java",
    "JavaScript": "cjs js jsx mjs",
    "Julia": "jl",
    "Kotlin": "kt kts",
    "Lua": "lua",
    "Nim": "nim",
    "Nix": "nix",
    "OCaml": "ml mli",
    "Objective-C": "m mm",
    "PHP": "php",
    "Pascal": "dpr pas",
    "Perl": "pl pm",
    "PowerShell": "ps1 psm1",
    "Protobuf": "proto",
    "Python": "py pyi pyx",
    "R": "r",
    "Ruby": "rake rb",
    "Rust": "rs",
    "SQL": "sql",
    "Scala": "sc scala",
    "Shaders": "comp frag glsl hlsl metal vert wgsl",
    "Shell": "bash fish sh zsh",
    "Solidity": "sol",
    "Svelte": "svelte",
    "Swift": "swift",
    "Terraform": "tf",
    "TypeScript": "cts mts ts tsx",
    "VHDL": "vhd vhdl",
    "Verilog": "sv v",
    "Vue": "vue",
    "Zig": "zig",
}
BY_ENDING = {f".{end}": name for name, ends in ENDINGS.items() for end in ends.split()}
BY_NAME = {
    "Containerfile": "Docker",
    "Dockerfile": "Docker",
    "GNUmakefile": "Makefile",
    "Justfile": "Makefile",
    "Makefile": "Makefile",
    "justfile": "Makefile",
    "makefile": "Makefile",
    "CMakeLists.txt": "CMake",
    "Gemfile": "Ruby",
    "Rakefile": "Ruby",
}
BY_INTERPRETER = {
    "ash": "Shell",
    "bash": "Shell",
    "bun": "JavaScript",
    "dash": "Shell",
    "deno": "TypeScript",
    "fish": "Shell",
    "lua": "Lua",
    "node": "JavaScript",
    "perl": "Perl",
    "php": "PHP",
    "python": "Python",
    "ruby": "Ruby",
    "sh": "Shell",
    "uv": "Python",
    "zsh": "Shell",
}
FOREIGN = re.compile(
    r"(^|/)(vendor|vendored|third[_-]party|node_modules|bower_components|Pods|dist)/"
    r"|\.min\.(js|css)$"
    r"|\.(g|freezed|pb)\.dart$|\.pb\.go$|_pb2(_grpc)?\.pyi?$"
)


def by_path(path):
    """The language of a file, or None if it is no code or its name does not tell."""
    file = PurePosixPath(path)
    return BY_NAME.get(file.name) or BY_ENDING.get(file.suffix.lower())


def by_first_line(line):
    """The language of a script from its first line, such as #!/usr/bin/env python3."""
    words = line.removeprefix("#!").split()
    if words and PurePosixPath(words[0]).name == "env":
        words = [word for word in words[1:] if not word.startswith("-") and "=" not in word]
    name = PurePosixPath(words[0]).name if words else ""
    return BY_INTERPRETER.get(re.sub(r"[\d.]+$", "", name))


def is_foreign(path):
    """Whether the path looks like code that others wrote or a tool generated."""
    return bool(FOREIGN.search(path))
