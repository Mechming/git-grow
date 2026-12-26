//! Shows how the code of a Git repository grew.

mod github;
mod page;
mod profile;
mod publish;
mod queue;
mod scan;
mod source;
#[cfg(test)]
mod testing;
mod ui;

use clap::Parser;
use git_grow_core::data::{Data, full, plural};
use git_grow_core::garden::{self, Garden};
use git_grow_core::{data, model};
use model::Result;
use source::{News, Source};
use std::io::IsTerminal;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Mutex;

/// Many versions of files come and go, which it handles faster than the default.
#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

/// Shows how the code of a Git repository grew.
///
/// Counts all lines of code files including comments and blank lines, but no
/// documentation, data, vendored or generated files. Apart from fetching the
/// main branch from your own remote, nothing leaves the computer. Only --garden
/// asks GitHub.
#[derive(Parser)]
#[command(version)]
struct Options {
    /// A folder in the repository
    #[arg(default_value = ".")]
    repo: PathBuf,
    /// Branch or commit to read instead of the main branch of origin
    #[arg(short, long)]
    branch: Option<String>,
    /// Leave out files, such as 'assets/*'. Can be repeated
    #[arg(short = 'x', long, value_name = "GLOB")]
    exclude: Vec<String>,
    /// Show all commits of a person on GitHub as a garden, without a name your own.
    /// Needs the program gh
    #[arg(long, value_name = "USER", conflicts_with_all = ["repo", "branch", "no_fetch"])]
    garden: Option<Option<String>>,
    /// Put the garden into the branch garden of your profile on GitHub
    #[arg(long, requires = "garden")]
    publish: bool,
    /// Write a page for the browser and open it
    #[arg(long, value_name = "FILE")]
    html: Option<Option<PathBuf>>,
    /// Write light.svg, dark.svg, card.svg, banner.svg and badge.svg into a folder,
    /// for a garden garden-light.svg, garden-dark.svg and garden.json
    #[arg(long, value_name = "FOLDER")]
    svg: Option<PathBuf>,
    /// Print the statistics as JSON
    #[arg(long)]
    json: bool,
    /// Print a summary instead of opening the interface
    #[arg(short, long)]
    plain: bool,
    /// Do not open a browser
    #[arg(long)]
    no_open: bool,
    /// Do not fetch the branch first
    #[arg(long)]
    no_fetch: bool,
}

fn main() -> ExitCode {
    match run(Options::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("git-grow: {message}");
            ExitCode::FAILURE
        }
    }
}

fn run(options: Options) -> Result<()> {
    if let Some(login) = &options.garden {
        return show_garden(login.as_deref(), &options);
    }
    let source = Source::open(&options.repo, options.branch.as_deref(), options.exclude)?;
    // Without these the interface would open for a moment and close again.
    source.tip()?;
    let terminal = std::io::stdout().is_terminal() && std::io::stdin().is_terminal();
    let files = options.html.is_some() || options.svg.is_some();
    if !files && !options.plain && !options.json && terminal {
        return ui::run(source, !options.no_fetch);
    }

    let data = read(&source, !options.no_fetch)?;
    if data.files.is_empty() && data.steps.iter().all(|step| step.sizes == [0; data::GROUPS]) {
        return Err("There is no code in this repository that git-grow knows.".into());
    }
    if let Some(folder) = &options.svg {
        page::write_pictures(&data, &source, folder)?;
    }
    if options.json {
        print(&page::json(&data, &source)?);
    } else if let Some(to) = options.html {
        let path = page::write(&data, &source, to.as_deref())?;
        print(&path.to_string_lossy());
        if !options.no_open {
            source::open_in_browser(&path.to_string_lossy());
        }
    } else if options.plain || options.svg.is_none() {
        print(&summary(&data, &source));
    }
    Ok(())
}

fn show_garden(login: Option<&str>, options: &Options) -> Result<()> {
    let owner = github::Owner::read(login)?;
    let place = options.publish.then(|| publish::Place::find(&owner)).transpose()?;
    let hidden = owner.hidden()?;
    let work = profile::read(&owner, &options.exclude)?;
    if work.missing > 0 {
        let missing = plural(work.missing as i64, "repository").replace("ys", "ies");
        eprintln!("{missing} could not be read.");
    }
    // Whoever can read private repositories needs no number of what is in them.
    let hidden = if work.private == 0 { hidden } else { Vec::new() };
    let private = work.private * 2 > work.commits.len();
    let now = chrono::Utc::now().timestamp();
    let garden = garden::plant(&owner.login, &work.commits, &hidden, private, now)
        .ok_or_else(|| format!("{} has no commits that git-grow can see.", owner.login))?;
    if let Some(folder) = &options.svg {
        page::write_garden_pictures(&garden, folder)?;
    }
    if options.json {
        print(&page::garden_json(&garden)?);
    } else if options.plain || (options.svg.is_some() || options.publish) && options.html.is_none()
    {
        print(&garden_summary(&garden));
    }
    if let Some(place) = &place {
        // Not into the JSON.
        let next = place.publish(&garden)?;
        if options.json {
            eprintln!("{next}")
        } else {
            print(&format!("\n{next}"))
        }
        if !owner.signed_in && garden.hidden == 0 {
            eprintln!(
                "\nThere are no private contributions. If you have some, open \
                 https://github.com/{} and turn on Contribution settings > Private contributions.",
                owner.login
            );
        }
    }
    // A picture of a person is for looking at, so the page is what usually happens.
    if options.html.is_some()
        || !(options.json || options.plain || options.publish || options.svg.is_some())
    {
        let path = page::write_garden(&garden, options.html.clone().flatten().as_deref())?;
        print(&path.to_string_lossy());
        if !options.no_open {
            source::open_in_browser(&path.to_string_lossy());
        }
    }
    Ok(())
}

fn garden_summary(garden: &Garden) -> String {
    let [what, more] = garden::lines(garden);
    let (added, removed) = (full(garden.added), full(garden.removed));
    format!(
        "{}\n{} {what}\n{more}\n+{added} −{removed}\n{}",
        garden.name,
        full(garden::total(garden)),
        garden.languages.join(", ")
    )
}

/// Seconds that the clock of this computer is ahead of UTC at a time.
fn clock_offset(seconds: i64) -> i64 {
    use chrono::{Offset, TimeZone};
    let time = chrono::Local.timestamp_opt(seconds, 0).earliest();
    time.map_or(0, |time| time.offset().fix().local_minus_utc().into())
}

/// Reads everything before it returns.
fn read(source: &Source, fetch: bool) -> Result<Data> {
    let state = Mutex::new((Data::default(), None));
    source.read(fetch, &|news| {
        let mut state = state.lock().expect("the other thread did not stop");
        match news {
            News::Start => state.0 = Data::default(),
            News::Progress(progress) => state.0.add(progress),
            News::Done(_) => state.0.complete = true,
            News::Fetched(Err(message)) => eprintln!("{message}."),
            News::Failed(message) => state.1 = Some(message),
            News::Fetching | News::Fetched(Ok(())) => {}
        }
    });
    let (mut data, problem) = state.into_inner().expect("the other thread did not stop");
    data.update_steps(clock_offset);
    problem.map_or(Ok(data), Err)
}

fn summary(data: &Data, source: &Source) -> String {
    let sum =
        |lines: fn(&model::Commit) -> u32| data.work().map(|c| i64::from(lines(c))).sum::<i64>();
    let mut text = format!("{} on {}\n", source.name, source.branch);
    text += &format!("{} of code\n", plural(data.total(), "line"));
    let commits = plural(data.work().count() as i64, "commit");
    text += &format!("{commits}, +{} −{}\n", full(sum(|c| c.added)), full(sum(|c| c.removed)));
    let sizes = data.steps.last().map(|step| step.sizes).unwrap_or_default();
    for (group, name) in data.groups() {
        text += &format!("{name:>12} {:>12}\n", full(sizes[group]));
    }
    text
}

/// Whoever reads this may have seen enough, for example `head`.
fn print(text: &str) {
    use std::io::Write;
    let _ = writeln!(std::io::stdout(), "{}", text.trim_end());
}
