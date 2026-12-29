//! Files are read and written in a thread of its own, so that the window never waits.

use crate::light::Look;
use egui::Context;
use normalwright_engine::check::bytes_of;
use normalwright_engine::fix::{self, Plan};
use normalwright_engine::signal::Packing;
use normalwright_engine::{Checked, Convention, Options, Project, Source, Watch, check, find, picture, suggest, unchecked};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::{Receiver, Sender, channel};

/// Tiles of the evidence: columns, their edge and what they say
pub type Tiles = (usize, usize, Vec<f32>);

pub enum Ask {
    Check(Vec<PathBuf>),
    /// Writes the made-up project into this folder and checks it.
    Example(PathBuf),
    /// One map, to be shown: its number, its name and how to read it
    Look(usize, Source, String, Packing, Tiles),
    Write(Plan, PathBuf),
}

/// Everything that is known about what was opened
pub struct Done {
    pub paths: Vec<PathBuf>,
    pub root: PathBuf,
    pub maps: Vec<Checked>,
    pub projects: Vec<Project>,
    pub suggested: (Convention, String),
    pub note: Option<&'static str>,
    pub skipped: Vec<(PathBuf, String)>,
    pub seconds: f64,
}

pub enum Tell {
    Check(Result<Done, String>),
    Look(usize, Result<Look, String>),
    Write(Vec<Result<PathBuf, String>>),
}

pub struct Worker {
    send: Sender<(Ask, Arc<Watch>)>,
    get: Receiver<Tell>,
    /// What is being done and what waits, with a word for the screen
    pub jobs: Vec<(&'static str, Arc<Watch>)>,
}

pub const STOPPED: &str = "Stopped.";

fn checked(paths: Vec<PathBuf>, watch: &Watch) -> Result<Done, String> {
    let begun = std::time::Instant::now();
    let found = find(&paths, &Options::default());
    let (suggested, note) = (suggest(&found), unchecked(&found));
    let maps = check(found.maps, watch, |_, _| {});
    if watch.stop.load(Relaxed) {
        return Err(STOPPED.into());
    }
    let seconds = begun.elapsed().as_secs_f64();
    Ok(Done { paths, root: found.root, maps, projects: found.projects, suggested, note, skipped: found.skipped, seconds })
}

fn work(a: Ask, watch: &Watch) -> Tell {
    match a {
        Ask::Check(paths) => Tell::Check(checked(paths, watch)),
        Ask::Example(folder) => {
            let there = if folder.exists() { Ok(()) } else { normalwright_sample::example::write(&folder) };
            Tell::Check(there.map_err(|e| e.to_string()).and_then(|_| checked(vec![folder], watch)))
        }
        Ask::Look(n, ..) if watch.stop.load(Relaxed) => Tell::Look(n, Err(STOPPED.into())),
        Ask::Look(n, source, name, packing, tiles) => {
            Tell::Look(n, bytes_of(&source).and_then(|b| picture::read(&b, &name)).map(|p| Look::new(&p, packing).with(tiles)))
        }
        Ask::Write(plan, folder) => Tell::Write(fix::write_all(&plan, &folder, watch, |_, _| {})),
    }
}

impl Worker {
    pub fn new(ctx: &Context) -> Self {
        let (send, asks) = channel::<(Ask, Arc<Watch>)>();
        let (tell, get) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            while let Ok((ask, watch)) = asks.recv() {
                if tell.send(work(ask, &watch)).is_err() {
                    return;
                }
                ctx.request_repaint();
            }
        });
        Self { send, get, jobs: Vec::new() }
    }

    pub fn ask(&mut self, a: Ask) {
        let word = match &a {
            Ask::Check(_) => "Checking the maps",
            Ask::Example(_) => "Making the example",
            Ask::Look(..) => LOOKING,
            Ask::Write(..) => "Writing the copies",
        };
        if word == LOOKING {
            // Only the last one is still wanted.
            self.jobs.iter().filter(|j| j.0 == LOOKING).for_each(|j| j.1.stop.store(true, Relaxed));
        }
        let watch = Arc::new(Watch::default());
        if self.send.send((a, watch.clone())).is_ok() {
            self.jobs.push((word, watch));
        }
    }

    pub fn hear(&mut self) -> Option<Tell> {
        let t = self.get.try_recv().ok()?;
        self.jobs.remove(0);
        Some(t)
    }

    /// Something that takes longer than a look at one map
    pub fn busy(&self) -> bool {
        self.jobs.iter().any(|j| j.0 != LOOKING)
    }

    /// Stops everything that is still to be done.
    pub fn stop(&self) {
        self.jobs.iter().for_each(|j| j.1.stop.store(true, Relaxed));
    }
}

pub const LOOKING: &str = "Reading the map";
