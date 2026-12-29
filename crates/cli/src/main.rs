//! Normalwright without a window, for terminals and CI.

mod print;

use clap::{Args, Parser, Subcommand, ValueEnum};
use normalwright_engine::fix::{self, Choice, Plan};
use normalwright_engine::*;
use std::collections::HashMap;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// Finds normal maps with green the wrong way round, by looking at their pixels, and writes
/// corrected copies. It never changes a file.
#[derive(Parser)]
#[command(
    name = "nwright",
    bin_name = "nwright",
    version,
    after_help = "Exit codes:\n  0  fine\n  1  check found something at or above --fail-on\n  2  wrong use, or a file that could not be read or written"
)]
struct Cli {
    #[command(subcommand)]
    what: Do,
}

#[derive(Subcommand)]
enum Do {
    /// Look at every normal map and say what is wrong with it
    Check(Check),
    /// Write corrected copies into another folder
    Fix(Fix),
    /// List everything that check can find
    Rules,
    /// Write a small made-up project to try this out
    Example {
        /// A folder that does not exist yet
        folder: PathBuf,
    },
}

#[derive(Args)]
struct What {
    /// Folders, pictures, and models as .gltf or .glb
    #[arg(required = true)]
    paths: Vec<PathBuf>,
    /// What the maps should be. Without it, the files of the engine decide
    #[arg(long, value_enum, value_name = "CONVENTION")]
    target: Option<Target>,
    /// Leave out these paths, for example --ignore "old/**". Can be given several times
    #[arg(long, value_name = "PATTERN")]
    ignore: Vec<String>,
    /// Only take files that a name, a material or an engine calls a normal map
    #[arg(long)]
    no_guess: bool,
}

#[derive(Args)]
struct Check {
    #[command(flatten)]
    what: What,
    /// List every map, also those that are fine
    #[arg(long, short)]
    all: bool,
    /// Print JSON
    #[arg(long, conflicts_with = "github")]
    json: bool,
    /// Print notes that GitHub Actions shows next to the files
    #[arg(long)]
    github: bool,
    /// The lowest level that makes the exit code 1
    #[arg(long, value_enum, value_name = "LEVEL", default_value = "warning")]
    fail_on: Fail,
    /// Change how much a finding counts, for example --rule seam=off
    #[arg(long = "rule", value_name = "RULE=LEVEL", value_parser = rule)]
    rules: Vec<(Rule, Option<Level>)>,
}

#[derive(Args)]
struct Fix {
    #[command(flatten)]
    what: What,
    /// The folder for the copies. Files that are there already are never written over
    #[arg(long, short, value_name = "FOLDER")]
    out: PathBuf,
    /// Only say what would be written
    #[arg(long, short = 'n')]
    dry_run: bool,
    /// Also turn maps where only the file name says that they are wrong
    #[arg(long)]
    names: bool,
    /// Leave out maps where the pixels are only probably wrong
    #[arg(long)]
    only_clear: bool,
    /// Turn this one in any case, by its path as check shows it. Can be given several times
    #[arg(long, value_name = "PATH")]
    flip: Vec<String>,
    /// Do not turn this one. Can be given several times
    #[arg(long, value_name = "PATH")]
    keep: Vec<String>,
    /// Keep "gl" and "dx" in file names, although they are not true any more
    #[arg(long)]
    keep_names: bool,
    /// Print JSON
    #[arg(long)]
    json: bool,
}

#[derive(Clone, Copy, ValueEnum)]
enum Target {
    Opengl,
    Directx,
}

#[derive(Clone, Copy, PartialEq, ValueEnum)]
enum Fail {
    Info,
    Warning,
    Error,
    Never,
}

fn rule(s: &str) -> Result<(Rule, Option<Level>), String> {
    let (rule, level) = s.split_once('=').ok_or("it has to look like seam=off")?;
    let level = match level {
        "off" => None,
        "info" => Some(Level::Info),
        "warning" => Some(Level::Warning),
        "error" => Some(Level::Error),
        _ => return Err(format!("{level} is not one of off, info, warning, error")),
    };
    Ok((rule.parse()?, level))
}

/// What was looked at, for both commands
pub struct Seen {
    pub root: PathBuf,
    pub target: Convention,
    /// Why this target, if nobody chose it
    pub suggested: Option<String>,
    pub note: Option<&'static str>,
    pub skipped: Vec<(String, String)>,
    pub maps: Vec<Checked>,
    pub levels: HashMap<Rule, Option<Level>>,
}

impl Seen {
    pub fn findings(&self, c: &Checked) -> Vec<Finding> {
        let change = |mut f: Finding| match self.levels.get(&f.rule) {
            Some(None) => None,
            Some(Some(l)) => {
                f.level = *l;
                Some(f)
            }
            None => Some(f),
        };
        let mut all: Vec<_> = c.findings(self.target).into_iter().filter_map(change).collect();
        all.sort_by_key(|f| std::cmp::Reverse(f.level));
        all
    }
}

fn look(w: &What) -> Result<Seen, String> {
    if let Some(p) = w.paths.iter().find(|p| !p.exists()) {
        return Err(format!("{} does not exist", p.display()));
    }
    let mut ignore = globset::GlobSetBuilder::new();
    for i in &w.ignore {
        ignore.add(globset::Glob::new(i).map_err(|e| e.to_string())?);
    }
    let options = Options { pixels: !w.no_guess, ignore: ignore.build().map_err(|e| e.to_string())? };
    let found = find(&w.paths, &options);
    let (target, suggested) = match w.target {
        Some(Target::Opengl) => (Convention::OpenGl, None),
        Some(Target::Directx) => (Convention::DirectX, None),
        None => {
            let (t, why) = suggest(&found);
            (t, Some(why))
        }
    };
    let note = unchecked(&found);
    let skipped = found.skipped.iter().map(|(p, why)| (find::shown(p, &found.root), why.clone())).collect();
    let maps = check(found.maps, &Watch::default(), |_, _| {});
    Ok(Seen { root: found.root, target, suggested, note, skipped, maps, levels: HashMap::new() })
}

fn run_check(o: Check) -> Result<ExitCode, String> {
    let mut seen = look(&o.what)?;
    seen.levels = o.rules.into_iter().collect();
    let mut out = io::BufWriter::new(io::stdout().lock());
    let done = if o.json {
        serde_json::to_writer_pretty(&mut out, &print::json(&seen)).map_err(io::Error::from).and_then(|_| writeln!(out))
    } else if o.github {
        print::github(&mut out, &seen)
    } else {
        print::text(&mut out, &seen, o.all)
    };
    finish(done.and_then(|_| out.flush()))?;
    let bad = seen.maps.iter().any(|c| c.report.is_err());
    if seen.maps.is_empty() {
        // The wrong folder, or files that were never fetched. Looking at nothing must not pass.
        eprintln!("error: found no normal map");
        return Ok(ExitCode::from(2));
    }
    if bad {
        return Ok(ExitCode::from(2));
    }
    let least = match o.fail_on {
        Fail::Never => return Ok(ExitCode::SUCCESS),
        Fail::Info => Level::Info,
        Fail::Warning => Level::Warning,
        Fail::Error => Level::Error,
    };
    let fails = seen.maps.iter().any(|c| seen.findings(c).iter().any(|f| f.level >= least));
    Ok(ExitCode::from(fails as u8))
}

fn run_fix(o: Fix) -> Result<ExitCode, String> {
    let seen = look(&o.what)?;
    let folder = find::plain(&o.out);
    if seen.root.starts_with(&folder) {
        return Err("the folder for the copies holds the originals, choose another one".into());
    }
    let known: std::collections::HashSet<&str> = seen.maps.iter().map(|c| c.map.path.as_str()).collect();
    if let Some(p) = o.flip.iter().chain(&o.keep).find(|p| !known.contains(p.as_str())) {
        return Err(format!("there is no map with the path {p}, see `nwright check --all`"));
    }
    let choice = Choice {
        names: o.names,
        only_clear: o.only_clear,
        always: o.flip.into_iter().collect(),
        never: o.keep.into_iter().collect(),
        keep_names: o.keep_names,
    };
    let plan: Plan = fix::plan(&seen.maps, &seen.root, seen.target, &choice);
    let results = if o.dry_run { None } else { Some(fix::write_all(&plan, &folder, &Watch::default(), |_, _| {})) };
    let mut out = io::BufWriter::new(io::stdout().lock());
    let done = if o.json {
        serde_json::to_writer_pretty(&mut out, &print::json_plan(&seen, &plan, &folder, results.as_deref()))
            .map_err(io::Error::from)
            .and_then(|_| writeln!(out))
    } else {
        print::plan(&mut out, &seen, &plan, &folder, results.as_deref())
    };
    finish(done.and_then(|_| out.flush()))?;
    let failed = results.iter().flatten().any(|r| r.is_err()) || seen.maps.iter().any(|c| c.report.is_err());
    Ok(ExitCode::from(if failed || !plan.not.is_empty() { 2 } else { 0 }))
}

/// `nwright check | head` closes the pipe early. That is not an error.
fn finish(done: io::Result<()>) -> Result<(), String> {
    match done {
        Err(e) if e.kind() != io::ErrorKind::BrokenPipe => Err(e.to_string()),
        _ => Ok(()),
    }
}

fn example(folder: &Path) -> Result<ExitCode, String> {
    normalwright_sample::example::write(folder).map_err(|e| e.to_string())?;
    println!("Wrote a made-up project to {}. Try:\n\n    nwright check \"{}\"", folder.display(), folder.display());
    Ok(ExitCode::SUCCESS)
}

fn main() -> ExitCode {
    let done = match Cli::parse().what {
        Do::Check(o) => run_check(o),
        Do::Fix(o) => run_fix(o),
        Do::Rules => finish(print::rules(&mut io::stdout().lock())).map(|_| ExitCode::SUCCESS),
        Do::Example { folder } => example(&folder),
    };
    done.unwrap_or_else(|e| {
        eprintln!("error: {e}");
        ExitCode::from(2)
    })
}
