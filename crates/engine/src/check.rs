//! Puts everything about one map together.

use crate::find::{Candidate, How, Source};
use crate::gltf::{self, Model};
use crate::names;
use crate::picture::{Format, Picture, read, room};
use crate::pixels::{Facts, Kind, facts, is_surely_normal};
use crate::signal::{Answer, Convention, Evidence, Sure, Why, look};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Info,
    Warning,
    Error,
}

impl Level {
    pub fn name(self) -> &'static str {
        match self {
            Level::Info => "info",
            Level::Warning => "warning",
            Level::Error => "error",
        }
    }
}

/// Everything that can be found. The names are part of what scripts rely on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Rule {
    WrongConvention,
    NameConflict,
    NameOnly,
    MixedConventions,
    NotANormalMap,
    ObjectSpace,
    ColourCurve,
    SwappedChannels,
    DeadChannel,
    NotNormalised,
    PointsInward,
    Seam,
    FewSteps,
    Blocks,
    NotSure,
    EmptyBlue,
    Hollow16Bit,
    IdleAlpha,
    Flat,
}

pub const RULES: [Rule; 19] = [
    Rule::WrongConvention,
    Rule::NameConflict,
    Rule::NameOnly,
    Rule::MixedConventions,
    Rule::NotANormalMap,
    Rule::ObjectSpace,
    Rule::ColourCurve,
    Rule::SwappedChannels,
    Rule::DeadChannel,
    Rule::NotNormalised,
    Rule::PointsInward,
    Rule::Seam,
    Rule::FewSteps,
    Rule::Blocks,
    Rule::NotSure,
    Rule::EmptyBlue,
    Rule::Hollow16Bit,
    Rule::IdleAlpha,
    Rule::Flat,
];

impl std::str::FromStr for Rule {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        RULES.into_iter().find(|r| r.name() == s).ok_or_else(|| format!("there is no rule called {s}"))
    }
}

impl Rule {
    pub fn name(self) -> &'static str {
        match self {
            Rule::WrongConvention => "wrong-convention",
            Rule::NameConflict => "name-conflict",
            Rule::NameOnly => "name-only",
            Rule::MixedConventions => "mixed-conventions",
            Rule::NotANormalMap => "not-a-normal-map",
            Rule::ObjectSpace => "object-space",
            Rule::ColourCurve => "colour-curve",
            Rule::SwappedChannels => "swapped-channels",
            Rule::DeadChannel => "dead-channel",
            Rule::NotNormalised => "not-normalised",
            Rule::PointsInward => "points-inward",
            Rule::Seam => "seam",
            Rule::FewSteps => "few-steps",
            Rule::Blocks => "blocks",
            Rule::NotSure => "not-sure",
            Rule::EmptyBlue => "empty-blue",
            Rule::Hollow16Bit => "hollow-16-bit",
            Rule::IdleAlpha => "idle-alpha",
            Rule::Flat => "flat",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Rule::WrongConvention => "Green is the wrong way round for the target. Bumps are lit like dents.",
            Rule::NameConflict => "The file name says one convention, the pixels say the other.",
            Rule::NameOnly => "Wrong for the target by its file name. The pixels cannot confirm it.",
            Rule::MixedConventions => "Some regions are OpenGL and others DirectX. Flipping green cannot repair that.",
            Rule::NotANormalMap => "Used or named as a normal map, but it is another kind of picture.",
            Rule::ObjectSpace => "Vectors in the space of the model. OpenGL and DirectX do not apply.",
            Rule::ColourCurve => "Saved through a colour curve (sRGB). Flat areas lean to one side.",
            Rule::SwappedChannels => "Red and blue have changed places.",
            Rule::DeadChannel => "The surface only leans in one direction.",
            Rule::NotNormalised => "Many vectors do not have the length 1. Engines that do not repair that light them wrongly.",
            Rule::PointsInward => "Some vectors point into the surface.",
            Rule::Seam => "The edges do not fit together, though the name says that it repeats.",
            Rule::FewSteps => "Too few different values. Smooth areas show steps in the light.",
            Rule::Blocks => "The borders of compression blocks are visible.",
            Rule::NotSure => "The pixels cannot say which convention it is.",
            Rule::EmptyBlue => "Blue is empty, so the engine has to work it out from red and green.",
            Rule::Hollow16Bit => "Saved with 16 bits, but there are only 8 bits in it.",
            Rule::IdleAlpha => "Alpha is there but says nothing.",
            Rule::Flat => "Flat everywhere, without any relief.",
        }
    }

    pub fn level(self) -> Level {
        match self {
            Rule::WrongConvention | Rule::NameConflict => Level::Error,
            Rule::NotSure | Rule::EmptyBlue | Rule::Hollow16Bit | Rule::IdleAlpha | Rule::Flat | Rule::ObjectSpace | Rule::DeadChannel => Level::Info,
            _ => Level::Warning,
        }
    }
}

#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct Finding {
    pub rule: Rule,
    pub level: Level,
    /// What exactly, with numbers
    pub text: String,
}

#[derive(Clone, Debug)]
pub struct Report {
    pub width: usize,
    pub height: usize,
    pub format: Format,
    pub depth: u8,
    pub channels: usize,
    pub palette: Option<usize>,
    pub bytes: usize,
    pub facts: Facts,
    pub evidence: Evidence,
    /// Nothing for pictures where the question makes no sense
    pub answer: Option<Answer>,
    /// What the file name says
    pub claim: Option<Convention>,
    /// Everything that does not depend on the target
    pub findings: Vec<Finding>,
}

pub struct Checked {
    pub map: Candidate,
    pub report: Result<Report, String>,
}

/// How a map stands to what is needed
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Verdict {
    Fits(Sure),
    Wrong(Sure),
    /// The pixels do not say it, but the name does
    ByName(bool),
    Unsure,
    /// Flat, or not a normal map of this kind
    Nothing,
}

/// The convention that a file has to have, and the reason if it is not simply the target
pub fn needed(map: &Candidate, target: Convention) -> (Convention, Option<&'static str>) {
    if map.how == How::Material {
        return (Convention::OpenGl, Some("glTF models need OpenGL, whatever the engine wants"));
    }
    if map.import.as_ref().is_some_and(|i| i.flips) {
        return (target.other(), Some("the engine turns green around when it imports this file"));
    }
    (target, None)
}

impl Checked {
    pub fn verdict(&self, target: Convention) -> Verdict {
        let Ok(r) = &self.report else { return Verdict::Nothing };
        let need = needed(&self.map, target).0;
        match (r.answer, r.claim) {
            (None, _) => Verdict::Nothing,
            (Some(Answer::Is(c, s)), _) if c == need => Verdict::Fits(s),
            (Some(Answer::Is(_, s)), _) => Verdict::Wrong(s),
            (Some(Answer::Unsure(Why::Mixed)), _) | (_, None) => Verdict::Unsure,
            (_, Some(c)) => Verdict::ByName(c == need),
        }
    }

    /// All findings for a target, the worst first
    pub fn findings(&self, target: Convention) -> Vec<Finding> {
        let Ok(r) = &self.report else { return Vec::new() };
        let (need, why) = needed(&self.map, target);
        let because = why.map(|w| format!("; {w}")).unwrap_or_default();
        let mut all = Vec::new();
        match self.verdict(target) {
            Verdict::Wrong(s) => {
                let word = if s == Sure::Clear { "is" } else { "is probably" };
                all.push(finding(Rule::WrongConvention, format!("{word} {}, needed is {}{because}", need.other().name(), need.name())));
            }
            Verdict::ByName(false) => {
                all.push(finding(Rule::NameOnly, format!("the name says {}, needed is {}{because}", need.other().name(), need.name())));
            }
            _ => {}
        }
        all.extend(r.findings.iter().cloned());
        all.sort_by_key(|f| std::cmp::Reverse(f.level));
        all
    }
}

fn finding(rule: Rule, text: String) -> Finding {
    Finding { rule, level: rule.level(), text }
}

/// Judges a decoded picture.
pub fn judge(pic: &Picture, map: &Candidate, bytes: usize) -> Report {
    let f = facts(pic);
    let normal = f.kind == Kind::Normal;
    let evidence = if normal && !f.curve { look(pic, f.packing) } else { Evidence::default() };
    let answer = (normal && !f.curve).then(|| evidence.answer());
    let claim = if normal || f.kind == Kind::Flat { names::claim(&map.name) } else { None };
    let mut all = Vec::new();
    let percent = |v: f32| if v < 0.1 { format!("{:.1} %", v * 100.0) } else { format!("{:.0} %", v * 100.0) };
    match f.kind {
        Kind::Grey => all.push(finding(Rule::NotANormalMap, "it is grey, like a height, bump or roughness map".into())),
        Kind::Colour if f.swapped => all.push(finding(Rule::SwappedChannels, "blue holds what red should hold".into())),
        Kind::Colour => all.push(finding(Rule::NotANormalMap, "its colours are not vectors".into())),
        Kind::ObjectSpace => all.push(finding(Rule::ObjectSpace, format!("{} of the vectors point away from the surface", percent(f.inward)))),
        Kind::Flat => all.push(finding(Rule::Flat, "every pixel says the same".into())),
        Kind::Normal => {}
    }
    if normal {
        if f.curve {
            all.push(finding(Rule::ColourCurve, format!("the usual red and green are {:.0} and {:.0}, it should be 128", f.middle[0], f.middle[1])));
        }
        if let Some(c) = f.dead {
            let (name, way) = if c == 'r' { ("red", "sideways") } else { ("green", "up and down") };
            all.push(finding(
                Rule::DeadChannel,
                format!("{name} is the same everywhere, so nothing leans {way}; right for grooves or hair, a mistake for most other surfaces"),
            ));
        }
        if !f.curve && f.off_length > 0.1 {
            let text = if f.too_long * 2.0 > f.off_length {
                format!("{} of the vectors are more than 15 % too long or too short", percent(f.off_length))
            } else {
                format!("{} of the vectors are more than 15 % too short, as scaling a map down leaves them", percent(f.off_length))
            };
            all.push(Finding { rule: Rule::NotNormalised, level: if f.off_length > 0.5 { Level::Warning } else { Level::Info }, text });
        }
        if f.inward > 0.02 && !f.curve {
            all.push(finding(Rule::PointsInward, format!("{} of the vectors, blue is below the middle there", percent(f.inward))));
        }
        if f.packing == crate::signal::Packing::Xy {
            all.push(finding(Rule::EmptyBlue, "blue is the same everywhere".into()));
        }
        if let Some((used, could)) = f.steps {
            all.push(finding(Rule::FewSteps, format!("{used} values where a smooth map would have about {could}")));
        }
        if let Some((edge, times)) = f.blocks {
            let from = if edge == 8 { "JPEG" } else { "texture compression such as DXT" };
            let text = format!("blocks of {edge} pixels, as {from} leaves them, with borders {times:.1} times as strong as the rest");
            all.push(Finding { rule: Rule::Blocks, level: if times >= 2.0 { Level::Warning } else { Level::Info }, text });
        }
        if names::tiles(&map.name) {
            let sides: Vec<&str> = [(0, "left and right"), (1, "top and bottom")].iter().filter(|s| f.seam[s.0].shows()).map(|s| s.1).collect();
            if !sides.is_empty() {
                let worst = f.seam[0].times.max(f.seam[1].times);
                all.push(finding(Rule::Seam, format!("{}, the jump is {worst:.1} times the usual step", sides.join(", "))));
            }
        }
        match (answer, claim) {
            (Some(Answer::Is(c, s)), Some(n)) if c != n => {
                let word = if s == Sure::Clear { "are" } else { "are probably" };
                all.push(Finding {
                    rule: Rule::NameConflict,
                    level: if s == Sure::Clear { Level::Error } else { Level::Warning },
                    text: format!("the name says {}, the pixels {word} {}", n.name(), c.name()),
                });
            }
            (Some(Answer::Unsure(Why::Mixed)), _) => all.push(finding(Rule::MixedConventions, "see the evidence".into())),
            (Some(Answer::Unsure(w)), _) => all.push(finding(Rule::NotSure, w.words().into())),
            _ => {}
        }
    }
    if f.hollow && f.kind != Kind::Flat {
        all.push(finding(Rule::Hollow16Bit, "a file with 8 bits would hold the same".into()));
    }
    if f.idle_alpha && f.kind != Kind::Colour {
        all.push(finding(Rule::IdleAlpha, "fully opaque everywhere, a file without it would hold the same".into()));
    }
    Report {
        width: pic.w,
        height: pic.h,
        format: pic.format,
        depth: pic.depth(),
        channels: pic.channels,
        palette: pic.palette,
        bytes,
        facts: f,
        evidence,
        answer,
        claim,
        findings: all,
    }
}

/// The bytes of a map, from its file or from within its model
pub fn bytes_of(source: &Source) -> Result<Vec<u8>, String> {
    match source {
        Source::File(p) => gltf::load(p),
        Source::Inside(p, k) => Model::read(&gltf::load(p)?)?.image(*k),
    }
}

/// Lets only as many pictures into memory at once as there is room for.
pub(crate) struct Gate {
    left: Mutex<u64>,
    free: Condvar,
}

const ROOM: u64 = 3 << 30;

impl Gate {
    pub(crate) fn new() -> Self {
        Self { left: Mutex::new(ROOM), free: Condvar::new() }
    }

    pub(crate) fn with<T>(&self, need: u64, f: impl FnOnce() -> T) -> T {
        let need = need.min(ROOM);
        let lock = || self.left.lock().unwrap_or_else(|e| e.into_inner());
        let mut left = lock();
        while *left < need {
            left = self.free.wait(left).unwrap_or_else(|e| e.into_inner());
        }
        *left -= need;
        drop(left);
        let out = f();
        *lock() += need;
        self.free.notify_all();
        out
    }
}

/// How far it is, and a way to stop it
#[derive(Default)]
pub struct Watch {
    pub done: AtomicUsize,
    pub total: AtomicUsize,
    pub stop: AtomicBool,
}

/// Nothing if the picture turns out not to be a normal map and nobody said that it is one.
fn one(map: &Candidate, load: impl Fn(&Source) -> Result<Vec<u8>, String>, gate: &Gate) -> Option<Result<Report, String>> {
    let quiet = matches!(map.how, How::Hint | How::Pixels);
    let bytes = match load(&map.source) {
        Ok(b) => b,
        Err(e) => return (!quiet).then_some(Err(e)),
    };
    let need = Format::of(&bytes, &map.name).map_or(0, |f| room(&bytes, f)) + bytes.len() as u64;
    let judged = gate.with(need, || {
        read(&bytes, &map.name)
            .map(|p| (judge(&p, map, bytes.len()), map.how == How::Pixels && p.channels < 3 || { map.how == How::Pixels && !is_surely_normal(&p, &facts(&p)) }))
    });
    match judged {
        Err(_) if map.how == How::Pixels => None,
        Err(e) => Some(Err(e)),
        Ok((_, true)) => None,
        Ok((r, _)) if map.how == How::Hint && !matches!(r.facts.kind, Kind::Normal | Kind::Flat) => None,
        Ok((r, _)) => Some(Ok(r)),
    }
}

/// Checks all of them on all cores. `each` hears of every map as soon as it is done, in any order.
pub fn check(maps: Vec<Candidate>, watch: &Watch, each: impl Fn(usize, &Checked) + Sync) -> Vec<Checked> {
    use rayon::prelude::*;
    watch.total.store(maps.len(), Relaxed);
    let gate = Gate::new();
    // A model with several maps is only read once.
    let models: HashMap<PathBuf, Mutex<Option<Arc<Result<Model, String>>>>> =
        maps.iter().filter_map(|m| if let Source::Inside(p, _) = &m.source { Some((p.clone(), Mutex::new(None))) } else { None }).collect();
    let left: HashMap<&PathBuf, AtomicUsize> = models.keys().map(|p| (p, AtomicUsize::new(maps.iter().filter(|m| m.source.file() == p).count()))).collect();
    let load = |s: &Source| match s {
        Source::File(p) => gltf::load(p),
        Source::Inside(p, k) => {
            let mut slot = models[p].lock().unwrap_or_else(|e| e.into_inner());
            let model = slot.get_or_insert_with(|| Arc::new(gltf::load(p).and_then(|b| Model::read(&b)))).clone();
            if left[p].fetch_sub(1, Relaxed) == 1 {
                *slot = None;
            }
            drop(slot);
            model.as_ref().as_ref().map_err(Clone::clone)?.image(*k)
        }
    };
    let run = |(i, map): (usize, &Candidate)| {
        if watch.stop.load(Relaxed) {
            return None;
        }
        let report = one(map, load, &gate);
        watch.done.fetch_add(1, Relaxed);
        let c = Checked { map: map.clone(), report: report? };
        each(i, &c);
        Some(c)
    };
    // Pictures take long and differ a lot in size, so they are handed out one by one.
    maps.par_iter().enumerate().with_max_len(1).filter_map(run).collect()
}
