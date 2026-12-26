//! The same statistics as one interactive page for the browser.

use crate::model::Result;
use crate::source::{Source, cache_folder};
use git_grow_core::data::Data;
use git_grow_core::picture::{self, Theme};
use git_grow_core::report;
use std::path::{Path, PathBuf};

/// The pictures with the full name of the repository. READMEs link to them, so
/// their names stay the same.
type Draw = fn(&Data, &str) -> String;
const SMALL: [(&str, Draw); 3] = [
    ("card.svg", picture::draw_card),
    ("banner.svg", picture::draw_banner),
    ("badge.svg", picture::draw_badge),
];

pub fn write(data: &Data, source: &Source, to: Option<&Path>) -> Result<PathBuf> {
    let text = render(data, source)?;
    let path = match to {
        Some(path) => path.to_owned(),
        None => cache_folder().join(format!("{}.html", source.name)),
    };
    let failed = |error| format!("Could not write {}: {error}", path.display());
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(failed)?;
    }
    std::fs::write(&path, text).map_err(failed)?;
    Ok(path.canonicalize().unwrap_or(path))
}

/// Writes all pictures into a folder: everything for light and for dark pages, and
/// a card, a banner and a badge.
pub fn write_pictures(data: &Data, source: &Source, folder: &Path) -> Result<()> {
    let failed = |error| format!("Could not write to {}: {error}", folder.display());
    std::fs::create_dir_all(folder).map_err(failed)?;
    for (theme, name) in [(Theme::Light, "light.svg"), (Theme::Dark, "dark.svg")] {
        let picture = picture::draw(data, &source.name, theme);
        std::fs::write(folder.join(name), picture).map_err(failed)?;
    }
    for (name, draw) in SMALL {
        std::fs::write(folder.join(name), draw(data, source.full_name())).map_err(failed)?;
    }
    Ok(())
}

pub fn json(data: &Data, source: &Source) -> Result<String> {
    report::json(data, &source.name, &source.branch, source.web.as_deref())
}

fn render(data: &Data, source: &Source) -> Result<String> {
    // The data comes last, because it could contain the other marks.
    Ok(include_str!("page.html")
        .replace("/*NAME*/", &picture::escape(&source.name))
        .replace("/*STYLE*/", include_str!("../site/dashboard.css"))
        .replace("/*SCRIPT*/", include_str!("../site/dashboard.js"))
        .replace("/*DATA*/ null", &json(data, source)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{Example, lines};

    #[test]
    fn page_is_complete_and_keeps_secrets() {
        let mut example = Example::new();
        example.write("main.rs", &lines(3));
        example.commit("Start </script><b>");
        let remote = "https://me:secret@github.com/me/thing.git";
        example.git(&["remote", "add", "origin", remote]);
        let page = render(&example.read(&[]), &example.source(&[])).unwrap();
        assert!(!page.contains("/*DATA*/"));
        assert_eq!(page.matches("</script>").count(), 1);
        assert!(page.contains(r#""web":"https://github.com/me/thing/commit/""#));
        assert!(page.contains(r#""languages":["Rust"]"#));
        assert!(!page.contains("secret"));

        let folder = example.path().join("pictures");
        write_pictures(&example.read(&[]), &example.source(&[]), &folder).unwrap();
        for name in ["light.svg", "dark.svg", "card.svg", "banner.svg", "badge.svg"] {
            let picture = std::fs::read_to_string(folder.join(name)).unwrap();
            assert!(picture.starts_with("<svg ") && picture.ends_with("</svg>\n"));
            let small = SMALL.iter().any(|(small, _)| *small == name);
            assert_eq!(picture.contains("me/thing: 3 lines of code"), small);
            assert!(picture.contains("thing: 3 lines of code") && !picture.contains("secret"));
        }
    }
}
