//! Asks GitHub which repositories a person has and which addresses are theirs.
//! The program `gh` does it, because it knows how to sign in.

use crate::model::Result;
use git_grow_core::history::person;
use rustc_hash::FxHashSet;
use serde_json::{Value, json};
use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::Mutex;

pub struct Account {
    pub login: String,
    /// The addresses in their commits, as `history::person` writes them.
    pub addresses: FxHashSet<u64>,
    /// Those with their commits. The originals come before the forks.
    pub repositories: Vec<Repository>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Repository {
    fork: bool,
    /// With the owner.
    pub name: String,
    pub private: bool,
    /// Kilobytes on the server.
    pub size: u64,
    id: String,
}

const ACCOUNT: &str = "query($login: String!, $after: String, $mine: [RepositoryAffiliation]) { user(login: $login) {
    id databaseId login
    repositories(first: 100, after: $after, affiliations: $mine, ownerAffiliations: [OWNER, COLLABORATOR, ORGANIZATION_MEMBER]) {
        pageInfo { hasNextPage endCursor }
        nodes { id nameWithOwner isPrivate isFork isEmpty diskUsage }
    }
} }";
const COMMITS: &str = "query($ids: [ID!]!, $person: ID!) { nodes(ids: $ids) { ... on Repository {
    id defaultBranchRef { target { ... on Commit {
        history(first: 30, author: { id: $person }) { nodes { author { email } } }
    } } }
} } }";
/// GitHub gives up when it has to look through too many histories at once.
const TOGETHER: usize = 20;
const THREADS: usize = 8;

impl Account {
    /// Without a name it is the one who is signed in.
    pub fn read(login: Option<&str>) -> Result<Self> {
        let me = text(&ask("query { viewer { login } }", &json!({}))?["viewer"]["login"]);
        let login = login.unwrap_or(&me).to_owned();
        // Only this shows the private repositories of organizations, but for
        // other people it would show nothing at all.
        let mine = me.eq_ignore_ascii_case(&login).then_some([
            "OWNER",
            "COLLABORATOR",
            "ORGANIZATION_MEMBER",
        ]);
        let (mut repositories, mut after) = (Vec::new(), Value::Null);
        let user = loop {
            let data = ask(ACCOUNT, &json!({ "login": login, "after": after, "mine": mine }))?;
            let user = &data["user"];
            if user["id"].is_null() {
                return Err(format!("There is no person {login} on GitHub."));
            }
            let page = &user["repositories"];
            repositories.extend(page["nodes"].as_array().into_iter().flatten().filter_map(found));
            after = page["pageInfo"]["endCursor"].clone();
            if page["pageInfo"]["hasNextPage"] != true {
                break user.clone();
            }
        };
        let login = text(&user["login"]);
        repositories.sort_unstable();
        repositories.dedup();

        // GitHub knows who has which address, so nobody has to list theirs.
        let hidden = format!("{login}@users.noreply.github.com");
        let mut addresses = FxHashSet::default();
        addresses.insert(person(format!("{}+{hidden}", user["databaseId"]).as_bytes()));
        addresses.insert(person(hidden.as_bytes()));
        let answers = own_commits(&repositories, &text(&user["id"]));
        let mut answers = answers.into_iter();
        repositories.retain(|_| match answers.next().flatten() {
            Some(found) => {
                let any = !found.is_empty();
                addresses.extend(found);
                any
            }
            // GitHub could not tell, so the history itself has to.
            None => true,
        });
        Ok(Self { login, addresses, repositories })
    }
}

fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_owned()
}

fn found(node: &Value) -> Option<Repository> {
    (node["isEmpty"] == false).then(|| Repository {
        fork: node["isFork"] == true,
        name: text(&node["nameWithOwner"]),
        private: node["isPrivate"] == true,
        size: node["diskUsage"].as_u64().unwrap_or(0),
        id: text(&node["id"]),
    })
}

/// The addresses in the commits of a person for every repository, or `None` if
/// GitHub did not answer.
fn own_commits(repositories: &[Repository], person: &str) -> Vec<Option<Vec<u64>>> {
    let answers = Mutex::new(vec![None; repositories.len()]);
    let jobs: Vec<_> = (0..repositories.len()).step_by(TOGETHER).rev().collect();
    let jobs = Mutex::new(
        jobs.into_iter().map(|at| at..(at + TOGETHER).min(repositories.len())).collect::<Vec<_>>(),
    );
    std::thread::scope(|scope| {
        for _ in 0..THREADS {
            scope.spawn(|| {
                loop {
                    let Some(range) = jobs.lock().expect("no thread stopped").pop() else { return };
                    // The rest of a job that was too large stays with this thread.
                    let mut open = vec![range];
                    while let Some(range) = open.pop() {
                        let ids: Vec<_> =
                            repositories[range.clone()].iter().map(|it| &it.id).collect();
                        match ask(COMMITS, &json!({ "ids": ids, "person": person })) {
                            Ok(data) => {
                                let mut answers = answers.lock().expect("no thread stopped");
                                for (at, node) in
                                    range.zip(data["nodes"].as_array().into_iter().flatten())
                                {
                                    answers[at] = addresses(node);
                                }
                            }
                            Err(_) if range.len() > 1 => {
                                let middle = range.start + range.len() / 2;
                                open.extend([range.start..middle, middle..range.end]);
                            }
                            Err(_) => {}
                        }
                    }
                }
            });
        }
    });
    answers.into_inner().expect("no thread stopped")
}

fn addresses(node: &Value) -> Option<Vec<u64>> {
    let commits = node["defaultBranchRef"]["target"]["history"]["nodes"].as_array()?;
    let emails = commits.iter().filter_map(|commit| commit["author"]["email"].as_str());
    Some(emails.map(|email| person(email.as_bytes())).collect())
}

/// Problems that concern only a part of the answer stay unsaid, because they can
/// contain names of private repositories.
fn ask(query: &str, variables: &Value) -> Result<Value> {
    let mut child = Command::new("gh")
        .args(["api", "graphql", "--input", "-"])
        .env("GH_PROMPT_DISABLED", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| "This needs the program gh from https://cli.github.com to ask GitHub.")?;
    let body = json!({ "query": query, "variables": variables }).to_string();
    if let Some(mut input) = child.stdin.take() {
        // When it stops early, its answer tells why.
        let _ = input.write_all(body.as_bytes());
    }
    let output = child.wait_with_output().map_err(|error| error.to_string())?;
    let answer: Value = serde_json::from_slice(&output.stdout).unwrap_or_default();
    if answer["data"].is_object() {
        return Ok(answer["data"].clone());
    }
    let said = String::from_utf8_lossy(&output.stderr);
    if said.contains("gh auth login") || said.contains("GH_TOKEN") {
        return Err("Sign in to GitHub first with: gh auth login".into());
    }
    Err(match answer["message"].as_str() {
        Some(message) => format!("GitHub says: {message}"),
        None => "GitHub did not answer.".into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn originals_come_before_forks() {
        let node = |name: &str, fork: bool, empty: bool| {
            json!({ "id": name, "nameWithOwner": name, "isFork": fork, "isEmpty": empty,
                "isPrivate": true, "diskUsage": 5 })
        };
        let nodes =
            [node("me/a", true, false), node("me/b", false, false), node("me/c", false, true)];
        let mut found: Vec<_> = nodes.iter().filter_map(found).collect();
        found.sort_unstable();
        assert_eq!(found.iter().map(|it| &*it.name).collect::<Vec<_>>(), ["me/b", "me/a"]);
        assert!(found[0].private && found[0].size == 5);
    }

    #[test]
    fn tells_no_commits_from_no_answer() {
        let answer =
            |history: Value| addresses(&json!({ "defaultBranchRef": { "target": history } }));
        assert_eq!(answer(json!({ "history": { "nodes": [] } })), Some(Vec::new()));
        let commit = json!({ "author": { "email": "Me@Example.com" } });
        let known = answer(json!({ "history": { "nodes": [commit] } }));
        assert_eq!(known, Some(vec![person(b"me@example.com")]));
        assert_eq!(addresses(&Value::Null), None);
    }
}
