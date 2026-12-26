//! Asks GitHub which repositories a person has, which addresses are theirs and how
//! much they did in private. The program `gh` does it, because it knows how to sign
//! in.

use crate::model::{Result, problem};
use chrono::Datelike;
use git_grow_core::history::person;
use rustc_hash::FxHashSet;
use serde_json::{Value, json};
use std::io::Write;
use std::ops::Range;
use std::process::{Command, Stdio};
use std::sync::Mutex;

pub struct Owner {
    pub login: String,
    /// GitHub gives one to everybody.
    pub number: u64,
    /// Whether it is their own token.
    pub signed_in: bool,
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
const YEARS: &str = "query($login: String!) { user(login: $login) {
    contributionsCollection { contributionYears }
} }";
/// GitHub gives up when it has to look through too many histories or months at once.
const TOGETHER: usize = 20;
const YEAR: usize = 12;
const THREADS: usize = 8;

impl Owner {
    /// Without a name it is the one who is signed in.
    pub fn read(login: Option<&str>) -> Result<Self> {
        let me = text(&ask("query { viewer { login } }", &json!({}))?["viewer"]["login"]);
        let login = login.unwrap_or(&me).to_owned();
        // Only this shows the private repositories of organizations, but for
        // other people it would show nothing at all.
        let signed_in = me.eq_ignore_ascii_case(&login);
        let mine = signed_in.then_some(["OWNER", "COLLABORATOR", "ORGANIZATION_MEMBER"]);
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
        let number = user["databaseId"].as_u64().unwrap_or(0);
        repositories.sort_unstable();
        repositories.dedup();

        // GitHub knows who has which address, so nobody has to list theirs.
        let hidden = format!("{login}@users.noreply.github.com");
        let mut addresses = FxHashSet::default();
        addresses.insert(person(format!("{number}+{hidden}").as_bytes()));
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
        Ok(Self { login, number, signed_in, addresses, repositories })
    }

    /// The months in which they did something that this token cannot read, and how
    /// often. GitHub only tells it when they allow it in their settings.
    pub fn hidden(&self) -> Result<Vec<(i64, u64)>> {
        let years = ask(YEARS, &json!({ "login": self.login }))?;
        let years = &years["user"]["contributionsCollection"]["contributionYears"];
        let months: Vec<_> = years
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_i64)
            .flat_map(|year| (0..12).map(move |month| year * 12 + month))
            .collect();
        let counts = in_parts(months.len(), YEAR, |part| {
            let months = &months[part];
            let user = ask(&count_hidden(months), &json!({ "login": self.login })).ok()?;
            let count =
                |at: usize| user["user"][format!("m{at}")]["restrictedContributionsCount"].as_u64();
            (0..months.len()).map(count).collect()
        });
        let counts: Option<Vec<u64>> = counts.into_iter().collect();
        let counts = counts.ok_or("GitHub did not tell the number of private contributions.")?;
        Ok(months.into_iter().zip(counts).filter(|(_, count)| *count > 0).collect())
    }
}

/// Asks for several months at once, because there is no list of them.
fn count_hidden(months: &[i64]) -> String {
    let first = |month: i64| {
        let (year, month) = (month.div_euclid(12) as i32, month.rem_euclid(12) as u32 + 1);
        chrono::NaiveDate::from_ymd_opt(year, month, 1).unwrap_or_default()
    };
    let parts = months.iter().enumerate().map(|(at, &month)| {
        let (from, days) = (first(month), (first(month + 1) - first(month)).num_days());
        let to = from.with_day(days as u32).unwrap_or(from);
        format!(
            "m{at}: contributionsCollection(from: \"{from}T00:00:00Z\", to: \"{to}T23:59:59Z\") {{ \
             restrictedContributionsCount }} "
        )
    });
    let parts: String = parts.collect();
    format!("query($login: String!) {{ user(login: $login) {{ {parts} }} }}")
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
    let answers = in_parts(repositories.len(), TOGETHER, |part| {
        let ids: Vec<_> = repositories[part].iter().map(|it| &it.id).collect();
        let data = ask(COMMITS, &json!({ "ids": ids, "person": person })).ok()?;
        Some(data["nodes"].as_array()?.iter().map(addresses).collect())
    });
    answers.into_iter().map(Option::flatten).collect()
}

/// Asks for `count` things, several at once. When that is too much for GitHub, it
/// asks for fewer. What stays `None` has no answer.
fn in_parts<T: Send>(
    count: usize,
    together: usize,
    ask: impl Fn(Range<usize>) -> Option<Vec<T>> + Sync,
) -> Vec<Option<T>> {
    let answers = Mutex::new((0..count).map(|_| None).collect::<Vec<_>>());
    let jobs = (0..count).step_by(together).rev().map(|at| at..(at + together).min(count));
    let jobs = Mutex::new(jobs.collect::<Vec<_>>());
    std::thread::scope(|scope| {
        for _ in 0..THREADS {
            scope.spawn(|| {
                loop {
                    let Some(range) = jobs.lock().expect("no thread stopped").pop() else { return };
                    // The rest of a job that was too large stays with this thread.
                    let mut open = vec![range];
                    while let Some(range) = open.pop() {
                        if let Some(found) = ask(range.clone()) {
                            let mut answers = answers.lock().expect("no thread stopped");
                            range.zip(found).for_each(|(at, found)| answers[at] = Some(found));
                        } else if range.len() > 1 {
                            let middle = range.start + range.len() / 2;
                            open.extend([range.start..middle, middle..range.end]);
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

/// Runs Git, which asks `gh` for the token when it needs one. What it says stays
/// unsaid, because it can contain names of private repositories.
pub fn git(arguments: &[&str], input: &str, variables: &[(&str, &str)]) -> Result<()> {
    let mut command = Command::new("git");
    command.args(["-c", "credential.helper=", "-c", "credential.helper=!gh auth git-credential"]);
    command.args(arguments).env("GIT_TERMINAL_PROMPT", "0").envs(variables.iter().copied());
    command.stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null());
    let mut child = command.spawn().map_err(problem)?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(input.as_bytes());
    }
    let status = child.wait().map_err(problem)?;
    if status.success() { Ok(()) } else { Err("Git stopped with a problem.".into()) }
}

/// Problems that concern only a part of the answer stay unsaid, because they can
/// contain names of private repositories.
pub fn ask(query: &str, variables: &Value) -> Result<Value> {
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
    fn asks_for_less_when_it_was_too_much() {
        let few = |part: Range<usize>| (part.len() < 3).then(|| part.map(|at| at * 2).collect());
        let all: Vec<_> = (0..45).map(|at| Some(at * 2)).collect();
        assert_eq!(in_parts(45, 20, few), all);
        assert_eq!(in_parts(0, 20, few), []);
        // One of them never works, which does not harm the others.
        let broken = |part: Range<usize>| (!part.contains(&3)).then(|| part.collect());
        assert_eq!(in_parts(5, 5, broken), [Some(0), Some(1), Some(2), None, Some(4)]);
    }

    #[test]
    fn months_have_all_of_their_days() {
        let query = count_hidden(&[2024 * 12 + 1, 2026 * 12 + 11]);
        assert!(query.contains(r#"m0: contributionsCollection(from: "2024-02-01T00:00:00Z", to: "2024-02-29T23:59:59Z")"#));
        assert!(query.contains(r#"m1: contributionsCollection(from: "2026-12-01T00:00:00Z", to: "2026-12-31T23:59:59Z")"#));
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
