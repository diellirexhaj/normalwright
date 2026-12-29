//! Writes corrected copies into another folder. Originals are never touched, and a file that is
//! already there is never written over.

use crate::check::{Checked, Gate, Verdict, Watch, bytes_of, needed};
use crate::find::{How, Source, shown};
use crate::flip::{flip, result};
use crate::gltf::{self, Model};
use crate::names;
use crate::picture::{Format, read, room};
use crate::signal::Convention;
use std::collections::{BTreeMap, HashSet};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::Relaxed;

/// Which maps are corrected
#[derive(Clone, Debug, Default)]
pub struct Choice {
    /// Also those that are only wrong by their name
    pub names: bool,
    /// Only those where the pixels are clear
    pub only_clear: bool,
    /// These in any case, by their paths as they are shown
    pub always: HashSet<String>,
    /// These not
    pub never: HashSet<String>,
    /// Keep "gl" and "dx" in file names, although they are not true any more
    pub keep_names: bool,
}

/// A file that will be written
#[derive(Clone, Debug)]
pub struct Output {
    /// Path within the output folder, with /
    pub to: String,
    pub what: What,
    /// What has to be known about it
    pub notes: Vec<String>,
}

#[derive(Clone, Debug)]
pub enum What {
    /// A copy of a picture with green turned around
    Picture(PathBuf),
    /// A copy of a model with these pictures turned around in it, and these pointing to a new name
    Model { file: PathBuf, turn: Vec<usize>, point: Vec<(usize, String)> },
}

impl What {
    pub fn from(&self) -> &Path {
        match self {
            What::Picture(p) | What::Model { file: p, .. } => p,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Plan {
    pub outputs: Vec<Output>,
    /// Maps that should be corrected but cannot be, and why
    pub not: Vec<(String, String)>,
}

pub fn wanted(c: &Checked, target: Convention, choice: &Choice) -> bool {
    use crate::signal::Sure;
    if choice.never.contains(&c.map.path) || c.report.is_err() {
        return false;
    }
    choice.always.contains(&c.map.path)
        || match c.verdict(target) {
            Verdict::Wrong(s) => s == Sure::Clear || !choice.only_clear,
            Verdict::ByName(fits) => !fits && choice.names,
            _ => false,
        }
}

/// Where a file goes. What lies outside of the opened folder gets a folder of its own.
fn place(p: &Path, root: &Path) -> String {
    if p.starts_with(root) { shown(p, root) } else { format!("outside/{}", p.file_name().unwrap_or_default().to_string_lossy()) }
}

/// Says what would be written, without writing anything.
pub fn plan(all: &[Checked], root: &Path, target: Convention, choice: &Choice) -> Plan {
    let mut plan = Plan::default();
    let mut models: BTreeMap<PathBuf, (Vec<usize>, Vec<(usize, String)>)> = BTreeMap::new();
    let mut taken = HashSet::new();
    for c in all.iter().filter(|c| wanted(c, target, choice)) {
        let Ok(r) = &c.report else { continue };
        if r.channels < 3 {
            plan.not.push((c.map.path.clone(), "a grey picture has no green channel".into()));
            continue;
        }
        match &c.map.source {
            Source::Inside(p, k) => models.entry(p.clone()).or_default().0.push(*k),
            Source::File(p) => {
                let mut notes = Vec::new();
                let mut name = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
                let old = name.clone();
                // What the copy is afterwards. A map that is turned by hand becomes what is needed.
                let after = c.report.as_ref().ok().and_then(|r| r.answer?.convention()).map_or(needed(&c.map, target).0, Convention::other);
                if !choice.keep_names
                    && let Some(new) = names::renamed(&name, after)
                {
                    name = new;
                }
                if result(r.format) != r.format {
                    name = format!("{}.png", name.rsplit_once('.').map_or(name.as_str(), |n| n.0));
                    let why = if r.format == Format::Jpeg { "a JPEG would lose a little more with every save" } else { "this format is not written" };
                    notes.push(format!("becomes a PNG, because {why}"));
                }
                if name != old {
                    let stem = |n: &str| n.rsplit_once('.').map_or(n.to_string(), |n| n.0.to_string());
                    if stem(&name) != stem(&old) {
                        notes.push(format!("the new name is {name}"));
                    }
                    for (m, k) in &c.map.models {
                        models.entry(m.clone()).or_default().1.push((*k, name.clone()));
                    }
                    if c.map.how == How::Import || c.map.import.is_some() {
                        notes.push("the engine will see it as a new file, so materials have to be pointed to it".into());
                    }
                }
                let to = place(p, root);
                let to = to.rsplit_once('/').map_or(name.clone(), |t| format!("{}/{name}", t.0));
                if taken.insert(to.to_lowercase()) {
                    plan.outputs.push(Output { to, what: What::Picture(p.clone()), notes });
                } else {
                    plan.not.push((c.map.path.clone(), format!("another file would also be called {to}")));
                }
            }
        }
    }
    for (file, (turn, point)) in models {
        let mut notes = Vec::new();
        if !turn.is_empty() {
            notes.push(format!("{} within it corrected", if turn.len() == 1 { "one map".into() } else { format!("{} maps", turn.len()) }));
        }
        if !point.is_empty() {
            notes.push("points to the new file names".into());
        }
        let to = place(&file, root);
        if taken.insert(to.to_lowercase()) {
            plan.outputs.push(Output { to, what: What::Model { file, turn, point }, notes });
        } else {
            plan.not.push((shown(&file, root), format!("another file would also be called {to}")));
        }
    }
    plan.outputs.sort_by_cached_key(|o| o.to.to_lowercase());
    plan
}

/// Turns a picture around and reads the result again, to be sure that only green changed.
fn turned(bytes: &[u8], name: &str) -> Result<(Vec<u8>, Format), String> {
    let new = flip(bytes, name)?;
    let mut old = read(bytes, name)?;
    old.flip_green();
    let ending = if new.format == Format::Tga { "x.tga" } else { "x.png" };
    let back = read(&new.bytes, ending)?;
    if (back.w, back.h, back.channels) != (old.w, old.h, old.channels) || back.px != old.px {
        return Err("the copy did not come out right, so it was not written".into());
    }
    Ok((new.bytes, new.format))
}

/// The contents of a corrected copy
pub fn make(what: &What) -> Result<Vec<u8>, String> {
    match what {
        What::Picture(p) => Ok(turned(&bytes_of(&Source::File(p.clone()))?, &p.to_string_lossy())?.0),
        What::Model { file, turn, point } => {
            let mut m = Model::read(&gltf::load(file)?)?;
            if turn.iter().chain(point.iter().map(|p| &p.0)).any(|k| m.needs_extension(*k)) {
                return Err(format!("{}: it needs its picture in a format that this program does not write", file.display()));
            }
            for k in turn {
                let (bytes, _) = turned(&m.image(*k)?, "picture")?;
                m.replace(*k, &bytes, "image/png")?;
            }
            for (k, name) in point {
                m.point_to(*k, name)?;
            }
            m.write()
        }
    }
}

/// Writes one file. Fails if it exists already.
pub fn write(o: &Output, folder: &Path) -> Result<PathBuf, String> {
    let to = folder.join(&o.to);
    let told = |e: std::io::Error| match e.kind() {
        std::io::ErrorKind::AlreadyExists => format!("{} exists already and was not changed", to.display()),
        _ => format!("{} could not be written: {e}", to.display()),
    };
    if to.exists() {
        return Err(told(std::io::ErrorKind::AlreadyExists.into()));
    }
    let bytes = make(&o.what)?;
    if let Some(p) = to.parent() {
        std::fs::create_dir_all(p).map_err(told)?;
    }
    let mut f = std::fs::OpenOptions::new().write(true).create_new(true).open(&to).map_err(told)?;
    if let Err(e) = f.write_all(&bytes).and_then(|_| f.sync_all()) {
        // Half a file is worse than none, and this one was made a moment ago.
        drop(f);
        let _ = std::fs::remove_file(&to);
        return Err(told(e));
    }
    Ok(to)
}

/// The memory that a file needs while it is written, roughly
fn memory(what: &What) -> u64 {
    let size = std::fs::metadata(what.from()).map_or(0, |m| m.len());
    match what {
        What::Picture(p) => {
            let mut head = Vec::new();
            let _ = std::fs::File::open(p).and_then(|f| std::io::Read::read_to_end(&mut std::io::Read::take(f, 1 << 16), &mut head));
            let format = Format::of(&head, &p.to_string_lossy());
            // The old one, the new one and the copy that is read again
            3 * format.map_or(0, |f| room(&head, f)) + 2 * size
        }
        What::Model { .. } => 6 * size + (256 << 20),
    }
}

/// Writes all of a plan on all cores. `each` hears of every file as soon as it is done, in any order.
pub fn write_all(plan: &Plan, folder: &Path, watch: &Watch, each: impl Fn(usize, &Result<PathBuf, String>) + Sync) -> Vec<Result<PathBuf, String>> {
    use rayon::prelude::*;
    watch.total.store(plan.outputs.len(), Relaxed);
    let gate = Gate::new();
    let run = |(i, o): (usize, &Output)| {
        let out =
            if watch.stop.load(Relaxed) { Err(format!("{} was not written, it was stopped", o.to)) } else { gate.with(memory(&o.what), || write(o, folder)) };
        watch.done.fetch_add(1, Relaxed);
        each(i, &out);
        out
    };
    plan.outputs.par_iter().enumerate().with_max_len(1).map(run).collect()
}
