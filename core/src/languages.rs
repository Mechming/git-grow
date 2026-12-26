//! Which files are code, and in which language.

use rustc_hash::FxHashMap;
use std::sync::LazyLock;

/// Position in `LANGUAGES`.
pub type Language = u8;

/// Name, endings and whole file names. The order is part of the saved results,
/// which `fingerprint` takes care of.
pub const LANGUAGES: &[(&str, &str, &str)] = &[
    ("Assembly", "asm s", ""),
    ("Astro", "astro", ""),
    ("C", "c h", ""),
    ("C#", "cs", ""),
    ("C++", "cc cpp cxx hh hpp hxx ino", ""),
    ("CMake", "cmake", "CMakeLists.txt"),
    ("CSS", "css less sass scss", ""),
    ("Clojure", "clj cljc cljs", ""),
    ("Dart", "dart", ""),
    ("Docker", "dockerfile", "Dockerfile Containerfile"),
    ("Elixir", "ex exs", ""),
    ("Elm", "elm", ""),
    ("Erlang", "erl hrl", ""),
    ("F#", "fs fsx", ""),
    ("Fortran", "f f90 f95 f03", ""),
    ("GDScript", "gd", ""),
    ("Go", "go", ""),
    ("Groovy", "gradle groovy", ""),
    ("HTML", "htm html", ""),
    ("Haskell", "hs", ""),
    ("Java", "java", ""),
    ("JavaScript", "cjs js jsx mjs", ""),
    ("Julia", "jl", ""),
    ("Kotlin", "kt kts", ""),
    ("Lua", "lua", ""),
    ("MATLAB", "", ""),
    ("Makefile", "mk", "Makefile makefile GNUmakefile Justfile justfile"),
    ("Nim", "nim", ""),
    ("Nix", "nix", ""),
    ("OCaml", "ml mli", ""),
    ("Objective-C", "m mm", ""),
    ("PHP", "php", ""),
    ("Pascal", "dpr pas", ""),
    ("Perl", "pl pm", ""),
    ("PowerShell", "ps1 psm1", ""),
    ("Protobuf", "proto", ""),
    ("Python", "py pyi pyx", ""),
    ("R", "r", ""),
    ("Ruby", "rake rb", "Gemfile Rakefile"),
    ("Rust", "rs", ""),
    ("SQL", "sql", ""),
    ("Scala", "sc scala", ""),
    ("Shaders", "comp frag glsl hlsl metal vert wgsl", ""),
    ("Shell", "bash fish sh zsh", ""),
    ("Solidity", "sol", ""),
    ("Svelte", "svelte", ""),
    ("Swift", "swift", ""),
    ("Terraform", "tf", ""),
    ("TypeScript", "cts mts ts tsx", ""),
    ("VHDL", "vhd vhdl", ""),
    ("Verilog", "sv v", ""),
    ("Vue", "vue", ""),
    ("Zig", "zig", ""),
];

const INTERPRETERS: &[(&str, &str)] = &[
    ("ash", "Shell"),
    ("bash", "Shell"),
    ("bun", "JavaScript"),
    ("dash", "Shell"),
    ("deno", "TypeScript"),
    ("fish", "Shell"),
    ("ksh", "Shell"),
    ("lua", "Lua"),
    ("node", "JavaScript"),
    ("perl", "Perl"),
    ("php", "PHP"),
    ("python", "Python"),
    ("ruby", "Ruby"),
    ("sh", "Shell"),
    ("uv", "Python"),
    ("zsh", "Shell"),
];

/// Folders with code that others wrote or a tool generated.
const FOREIGN_FOLDERS: &[&[u8]] = &[
    b"vendor",
    b"vendored",
    b"third_party",
    b"third-party",
    b"node_modules",
    b"bower_components",
    b"Pods",
    b"dist",
];
const GENERATED: &[&[u8]] = &[
    b".min.js",
    b".min.css",
    b".g.dart",
    b".freezed.dart",
    b".pb.dart",
    b".pb.go",
    b"_pb2.py",
    b"_pb2.pyi",
    b"_pb2_grpc.py",
];

struct Tables {
    endings: FxHashMap<&'static [u8], Language>,
    names: FxHashMap<&'static [u8], Language>,
}

static TABLES: LazyLock<Tables> = LazyLock::new(|| {
    let words = |pick: fn(&(&'static str, &'static str, &'static str)) -> &'static str| {
        let all = LANGUAGES.iter().enumerate();
        all.flat_map(|(i, l)| pick(l).split(' ').map(move |w| (w.as_bytes(), i as Language)))
            .filter(|(word, _)| !word.is_empty())
            .collect()
    };
    Tables { endings: words(|l| l.1), names: words(|l| l.2) }
});

pub fn name(language: Language) -> &'static str {
    LANGUAGES[language as usize].0
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Code(Language),
    /// Several languages share this ending, so the content has to tell.
    Unclear(Language),
    /// No ending, so the first line has to tell.
    MaybeScript,
}

/// What the name of a file tells. `None` for files that are no code.
pub fn by_name(file: &[u8]) -> Option<Kind> {
    let tables = &*TABLES;
    if let Some(dot) = memchr::memrchr(b'.', file) {
        let ending = &file[dot + 1..];
        let mut lower = [0; 12];
        if dot > 0 && ending.len() <= lower.len() {
            let lower = &mut lower[..ending.len()];
            lower.copy_from_slice(ending);
            lower.make_ascii_lowercase();
            if let Some(&language) = tables.endings.get(&*lower) {
                let unclear = matches!(&*lower, b"h" | b"m" | b"ts");
                return Some(if unclear { Kind::Unclear(language) } else { Kind::Code(language) });
            }
        }
        return tables.names.get(file).map(|&l| Kind::Code(l));
    }
    Some(tables.names.get(file).map_or(Kind::MaybeScript, |&l| Kind::Code(l)))
}

/// The language of a file, or `None` if it is no code.
pub fn find(kind: Kind, text: &[u8]) -> Option<Language> {
    match kind {
        Kind::Code(language) => Some(language),
        Kind::Unclear(language) if name(language) == "Objective-C" => {
            if is_objective_c(text) {
                Some(language)
            } else {
                by_title("MATLAB")
            }
        }
        // Qt keeps translations in XML files with the ending of TypeScript.
        Kind::Unclear(_) if text.trim_ascii_start().starts_with(b"<") => None,
        Kind::Unclear(language) if name(language) == "C" && is_cpp(text) => by_title("C++"),
        Kind::Unclear(language) => Some(language),
        Kind::MaybeScript => by_first_line(text),
    }
}

/// Recognize Objective-C by lines that MATLAB, which shares the ending .m, does not have.
fn is_objective_c(text: &[u8]) -> bool {
    let directives: [&[u8]; 8] = [
        b"//",
        b"#include",
        b"#import",
        b"@import",
        b"@interface",
        b"@implementation",
        b"@protocol",
        b"@autoreleasepool",
    ];
    text.split(|&byte| byte == b'\n')
        .map(<[u8]>::trim_ascii_start)
        .any(|line| directives.iter().any(|directive| line.starts_with(directive)))
}

/// Whether a header has something that C does not know.
fn is_cpp(text: &[u8]) -> bool {
    let has = |word: &[u8]| memchr::memmem::find(text, word).is_some();
    let words: [&[u8]; 8] = [
        b"std::",
        b"\nnamespace ",
        b"\nclass ",
        b"\ntemplate <",
        b"\ntemplate<",
        b"public:\n",
        b"\nconstexpr ",
        b"\nusing ",
    ];
    // Headers for both languages have parts that C does not see.
    words.into_iter().any(has) && !has(b"__cplusplus")
}

fn by_title(title: &str) -> Option<Language> {
    LANGUAGES.iter().position(|language| language.0 == title).map(|at| at as Language)
}

/// The language of a script from its start, such as `#!/usr/bin/env python3`.
fn by_first_line(text: &[u8]) -> Option<Language> {
    let line = text.strip_prefix(b"#!")?;
    let line = &line[..memchr::memchr(b'\n', line).unwrap_or(line.len()).min(200)];
    let line = std::str::from_utf8(line).ok()?;
    let mut words = line.split_whitespace();
    let mut program = words.next()?.rsplit('/').next()?;
    if program == "env" {
        program = words.find(|w| !w.starts_with('-') && !w.contains('='))?.rsplit('/').next()?;
    }
    let program = program.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.');
    let (_, language) = INTERPRETERS.iter().find(|(name, _)| *name == program)?;
    by_title(language)
}

pub fn is_foreign_folder(name: &[u8]) -> bool {
    FOREIGN_FOLDERS.contains(&name)
}

pub fn is_generated(file: &[u8]) -> bool {
    GENERATED.iter().any(|end| file.ends_with(end))
}

/// Changes when these rules change, so that saved results are not reused.
pub fn fingerprint() -> u64 {
    use std::hash::BuildHasher;
    // Count up when the engine finds other results than before.
    const RESULTS: u32 = 4;
    let rules = (LANGUAGES, INTERPRETERS, FOREIGN_FOLDERS, GENERATED, RESULTS);
    foldhash::quality::FixedState::default().hash_one(rules)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_tell_the_language() {
        for (file, language) in [
            ("B.RS", Some("Rust")),
            ("Dockerfile", Some("Docker")),
            ("CMakeLists.txt", Some("CMake")),
            ("notes.md", None),
            ("data.json", None),
            (".gitignore", None),
            (".rs", None),
        ] {
            let found = by_name(file.as_bytes()).map(|kind| match kind {
                Kind::Code(language) | Kind::Unclear(language) => name(language),
                Kind::MaybeScript => "script",
            });
            assert_eq!(found, language, "{file}");
        }
        assert_eq!(by_name(b"tool"), Some(Kind::MaybeScript));
    }

    #[test]
    fn first_line_tells_the_language() {
        for (text, language) in [
            ("#!/bin/sh", Some("Shell")),
            ("#!/usr/bin/env -S uv run --script\n", Some("Python")),
            ("#!/usr/bin/python3.13 -B\nimport os", Some("Python")),
            ("#!/usr/bin/awk -f", None),
            ("#!", None),
            ("MIT License", None),
        ] {
            assert_eq!(find(Kind::MaybeScript, text.as_bytes()).map(name), language, "{text}");
        }
    }

    #[test]
    fn content_tells_languages_with_the_same_ending() {
        for (file, text, language) in [
            ("plot.m", "% MATLAB script\nx = 1:10;\nplot(x);\n", Some("MATLAB")),
            ("plot.M", "function out = twice(x)\nout = 2 * x;\nend\n", Some("MATLAB")),
            ("App.m", "  #import <Foundation/Foundation.h>\n", Some("Objective-C")),
            ("App.m", "@implementation App\n@end\n", Some("Objective-C")),
            ("main.m", "// Copyright\nint main() {}\n", Some("Objective-C")),
            ("test.m", "#include <a.h>\n", Some("Objective-C")),
            ("App.mm", "int main() {}\n", Some("Objective-C")),
            ("a.ts", "export const a = 1;\n", Some("TypeScript")),
            ("bitcoin_de.ts", "<?xml version=\"1.0\"?>\n<!DOCTYPE TS>\n", None),
            ("bitcoin_en.ts", "\n<TS language=\"en\">", None),
            ("a.h", "#include <stdint.h>\nstruct a { int b; };\n", Some("C")),
            ("a.h", "#pragma once\nnamespace a {\n}\n", Some("C++")),
            ("a.h", "#include <string>\nstd::string a();\n", Some("C++")),
            ("a.h", "#ifdef __cplusplus\nnamespace a {\n#endif\nint b();\n", Some("C")),
        ] {
            let kind = by_name(file.as_bytes()).unwrap();
            assert_eq!(find(kind, text.as_bytes()).map(name), language, "{text}");
        }
    }

    #[test]
    fn endings_are_unique() {
        let count = LANGUAGES.iter().flat_map(|l| l.1.split(' ')).filter(|e| !e.is_empty()).count();
        assert_eq!(TABLES.endings.len(), count);
        for (_, language) in INTERPRETERS {
            assert!(LANGUAGES.iter().any(|l| l.0 == *language), "{language}");
        }
    }
}
