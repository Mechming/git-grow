//! Puts a garden into the branch `garden` of the repository that GitHub shows on
//! the profile of a person. Does the same in a workflow and on a computer.

use crate::github::{self, Owner};
use crate::model::{Result, problem};
use crate::page;
use crate::profile::Folder;
use git_grow_core::garden::Garden;
use serde_json::{Value, json};

/// Tells that the branch may be replaced.
const MARK: &str = "<!-- Written by git-grow. Changes here get lost. -->";
const WEBSITE: &str = "https://mechming.github.io/git-grow/";
/// In a workflow this one writes, and the one that reads needs no more than that.
const TOKEN: &str = "PUBLISH_TOKEN";

const PROFILE: &str = "query($login: String!) { repository(owner: $login, name: $login) {
    isPrivate
    defaultBranchRef { name }
    branch: ref(qualifiedName: \"refs/heads/garden\") { name }
    page: object(expression: \"garden:README.md\") { ... on Blob { text } }
    readme: object(expression: \"HEAD:README.md\") { ... on Blob { text } }
} }";

/// Where a garden can go.
pub struct Place<'a> {
    owner: &'a Owner,
    token: Option<String>,
    /// Where to add the picture, unless their README shows it already.
    edit: Option<String>,
}

impl<'a> Place<'a> {
    /// Finds problems before the long work starts.
    pub fn find(owner: &'a Owner) -> Result<Self> {
        let token = std::env::var(TOKEN).ok().filter(|token| !token.is_empty());
        let login = &owner.login;
        if token.is_none() && !owner.signed_in {
            return Err(format!("Only {login} can publish this garden."));
        }
        let profile = github::ask(PROFILE, &json!({ "login": login }))?;
        let edit = check(&profile["repository"], login)?;
        Ok(Self { owner, token, edit })
    }

    /// Returns what to do next.
    pub fn publish(&self, garden: &Garden) -> Result<String> {
        let (folder, login) = (Folder::new()?, &self.owner.login);
        page::write_garden_pictures(garden, &folder.0)?;
        let date = chrono::Utc::now().format("%-d %B %Y").to_string();
        std::fs::write(folder.0.join("README.md"), readme(login, &date)).map_err(problem)?;

        // Neither the address nor the settings of whoever runs this belong into it.
        let address = format!("{}+{login}@users.noreply.github.com", self.owner.number);
        let mut variables = vec![
            ("GIT_AUTHOR_NAME", &**login),
            ("GIT_AUTHOR_EMAIL", &address),
            ("GIT_COMMITTER_NAME", login),
            ("GIT_COMMITTER_EMAIL", &address),
        ];
        variables.extend(self.token.as_deref().map(|token| ("GH_TOKEN", token)));
        let place = folder.0.to_string_lossy();
        let settings = ["core.hooksPath=none", "core.autocrlf=false", "commit.gpgSign=false"];
        let mut start = vec!["-C", &place];
        start.extend(settings.iter().flat_map(|setting| ["-c", setting]));
        let run = |rest: &[&str]| github::git(&[&start[..], rest].concat(), "", &variables);
        run(&["init", "--quiet"])?;
        run(&["add", "--all", "--force"])?;
        // A single commit without a history, so that the repository stays small.
        run(&["commit", "--quiet", "--message", "Update the garden"])?;
        let address = format!("https://github.com/{login}/{login}.git");
        run(&["push", "--quiet", "--force", &address, "HEAD:refs/heads/garden"]).map_err(|_| {
            format!(
                "GitHub did not accept the garden. A workflow for it has to be in the repository \
                 {login}/{login} and needs the permission \"contents: write\"."
            )
        })?;
        let mut next = format!("Published on {WEBSITE}#{login}");
        if let Some(edit) = &self.edit {
            next += &format!("\n\nPut this into {edit}\n\n{}", picture(login));
        }
        Ok(next)
    }
}

/// Whether a garden fits there. Returns where to add it to the README, unless it is
/// in there.
fn check(profile: &Value, login: &str) -> Result<Option<String>> {
    let text = |file: &str| profile[file]["text"].as_str().unwrap_or_default();
    if profile.is_null() {
        return Err(format!(
            "First create the public repository {login}/{login}, which GitHub shows on your \
             profile: https://github.com/new?name={login}&visibility=public"
        ));
    }
    if profile["isPrivate"] == true {
        return Err(format!("The repository {login}/{login} has to be public."));
    }
    if !profile["branch"].is_null() && !text("page").contains(MARK) {
        return Err(format!("There is another branch with the name garden in {login}/{login}."));
    }
    let branch = profile["defaultBranchRef"]["name"].as_str().unwrap_or("main");
    let edit = format!("https://github.com/{login}/{login}/edit/{branch}/README.md");
    Ok((!text("readme").contains("/garden/garden-")).then_some(edit))
}

/// The page of the branch.
fn readme(login: &str, date: &str) -> String {
    format!(
        "{MARK}
<picture>
  <source media=\"(prefers-color-scheme: dark)\" srcset=\"garden-dark.svg\">
  <img src=\"garden-light.svg\" alt=\"All work of {login} as a garden\" width=\"840\">
</picture>

**[Walk through the garden]({WEBSITE}#{login})**

{date}, made with [git-grow](https://github.com/Mechming/git-grow).
"
    )
}

/// The same as on the website and in the README.
fn picture(login: &str) -> String {
    let files = format!("https://raw.githubusercontent.com/{login}/{login}/garden/garden");
    format!(
        "<a href=\"https://github.com/Mechming/git-grow\">
  <picture>
    <source media=\"(prefers-color-scheme: dark)\" srcset=\"{files}-dark.svg\">
    <img src=\"{files}-light.svg\" alt=\"All of my work as a garden\" width=\"840\">
  </picture>
</a>"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replaces_only_its_own_branch() {
        let profile = |private: bool, branch: Value, page: Value, readme: Value| {
            let file = |text: Value| if text.is_null() { text } else { json!({ "text": text }) };
            json!({ "isPrivate": private, "branch": branch, "page": file(page), "readme": file(readme) })
        };
        let (none, branch) = (Value::Null, json!({ "name": "garden" }));
        assert!(check(&none, "me").unwrap_err().contains("new?name=me"));
        assert!(check(&profile(true, none.clone(), none.clone(), none.clone()), "me").is_err());
        assert!(check(&profile(false, branch.clone(), none.clone(), none.clone()), "me").is_err());
        let foreign = profile(false, branch.clone(), json!("# Plants"), none.clone());
        assert!(check(&foreign, "me").is_err());

        let new = check(&profile(false, none.clone(), none.clone(), none), "me").unwrap();
        assert_eq!(new.unwrap(), "https://github.com/me/me/edit/main/README.md");
        let own = profile(false, branch, json!(readme("me", "today")), json!(picture("me")));
        assert_eq!(check(&own, "me"), Ok(None));
    }

    #[test]
    fn other_places_show_the_same_picture() {
        // Git for Windows writes other ends of lines.
        let guide = include_str!("../README.md").replace("\r\n", "\n");
        assert!(guide.contains(&picture("YOUR-NAME")));
    }
}
