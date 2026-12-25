//! Shows how the code of a Git repository grew.

mod compare;
mod data;
mod diff;
mod history;
mod languages;
mod packs;
mod page;
mod queue;
mod scan;
mod source;
#[cfg(test)]
mod testing;
mod tree;
mod ui;

use clap::Parser;
use data::{Data, full, plural};
use scan::Result;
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
/// main branch from your own remote, nothing leaves the computer.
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
    /// Write a page for the browser and open it
    #[arg(long, value_name = "FILE")]
    html: Option<Option<PathBuf>>,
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
            eprintln!("repo-stats: {message}");
            ExitCode::FAILURE
        }
    }
}

fn run(options: Options) -> Result<()> {
    let source = Source::open(&options.repo, options.branch.as_deref(), options.exclude)?;
    // Without these the interface would open for a moment and close again.
    source.tip()?;
    let terminal = std::io::stdout().is_terminal() && std::io::stdin().is_terminal();
    if options.html.is_none() && !options.plain && terminal {
        return ui::run(source, !options.no_fetch);
    }

    let data = read(&source, !options.no_fetch)?;
    if data.files.is_empty() && data.steps.iter().all(|step| step.sizes == [0; data::GROUPS]) {
        return Err("There is no code in this repository that repo-stats knows.".into());
    }
    if let Some(to) = options.html {
        let path = page::write(&data, &source, to.as_deref())?;
        println!("{}", path.display());
        if !options.no_open {
            source::open_in_browser(&path.to_string_lossy());
        }
    } else {
        print_summary(&data, &source);
    }
    Ok(())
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
    data.update_steps();
    problem.map_or(Ok(data), Err)
}

fn print_summary(data: &Data, source: &Source) {
    let sum =
        |lines: fn(&scan::Commit) -> u32| data.work().map(|c| i64::from(lines(c))).sum::<i64>();
    println!("{} on {}", source.name, source.branch);
    println!("{} of code", plural(data.total(), "line"));
    let commits = plural(data.work().count() as i64, "commit");
    println!("{commits}, +{} −{}", full(sum(|c| c.added)), full(sum(|c| c.removed)));
    let sizes = data.steps.last().map(|step| step.sizes).unwrap_or_default();
    for (group, name) in data.groups() {
        println!("{name:>12} {:>12}", full(sizes[group]));
    }
}
