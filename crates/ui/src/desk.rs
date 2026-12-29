//! What the window knows, and everything that can be done in it.

use crate::icons::{self, Icon};
use crate::light::{Eye, Look};
use crate::list::{Col, Entry, number, table, words};
use crate::theme::*;
use crate::widgets::{button, dock, fitted, galley, head, icon_button, named, note, strip, switch, switch_width, write};
use crate::work::{Ask, Done, Tell, Worker};
use crate::{details, fixing, stage, start};
use egui::{Align, Color32, Context, Key, Modifiers, Rect, Role, ScrollArea, Sense, Stroke, Ui, WidgetInfo, pos2, vec2};
use normalwright_engine::check::RULES;
use normalwright_engine::fix::{self, Choice, Plan, wanted};
use normalwright_engine::*;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;

/// How a map stands, in the order in which people want to see them
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum State {
    Wrong,
    /// Only the name says that it is wrong.
    ByName,
    Unread,
    Unsure,
    Nothing,
    Right,
}

pub const STATES: [State; 6] = [State::Wrong, State::ByName, State::Unsure, State::Right, State::Nothing, State::Unread];

impl State {
    pub fn of(c: &Checked, target: Convention) -> Self {
        if c.report.is_err() {
            return State::Unread;
        }
        match c.verdict(target) {
            Verdict::Wrong(_) => State::Wrong,
            Verdict::ByName(false) => State::ByName,
            Verdict::ByName(true) | Verdict::Unsure => State::Unsure,
            Verdict::Nothing => State::Nothing,
            Verdict::Fits(_) => State::Right,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            State::Wrong => "Wrong way round",
            State::ByName => "Wrong by its name",
            State::Unsure => "Not sure",
            State::Right => "Right",
            State::Nothing => "Does not apply",
            State::Unread => "Could not be read",
        }
    }

    pub fn ink(self) -> Color32 {
        match self {
            State::Wrong | State::Unread => BAD,
            State::ByName => WARN,
            State::Unsure => LOW,
            State::Right => GOOD,
            State::Nothing => G4,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Only {
    State(State),
    Rule(Rule),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum By {
    State,
    Name,
    Score,
    Size,
}

pub enum Seen {
    Asked,
    There(Arc<Look>),
    Not(String),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Good,
    Bad,
}

pub struct Desk {
    pub ctx: Context,
    pub worker: Worker,
    pub done: Option<Arc<Done>>,
    /// What somebody chose. Without it, the suggestion counts.
    pub chosen_target: Option<Convention>,
    pub only: Option<Only>,
    pub search: String,
    pub sort: (By, bool),
    /// Numbers of the maps in the list
    pub shown: Vec<usize>,
    pub row: Option<usize>,
    /// How every map stands to the target, and what was found in it
    pub judged: Vec<(State, Vec<Finding>)>,
    stale: bool,
    pub look: Option<(usize, Seen)>,
    pub stage: stage::Stage,
    /// The page with what will be written
    pub fixing: bool,
    pub choice: Choice,
    pub out: Option<PathBuf>,
    pub plan: Plan,
    /// Outputs that are there already
    pub there: Vec<bool>,
    pub written: Option<Vec<Result<PathBuf, String>>>,
    pub out_row: Option<usize>,
    pub message: Option<(Tone, String)>,
    pub pair: Option<start::Pair>,
    example: Option<tempfile::TempDir>,
    /// Whether dialogs of the system may open
    pub dialogs: bool,
}

const EXAMPLE: &str = "Old Harbour";

impl Desk {
    pub fn new(ctx: &Context) -> Self {
        Self {
            ctx: ctx.clone(),
            worker: Worker::new(ctx),
            done: None,
            chosen_target: None,
            only: None,
            search: String::new(),
            sort: (By::State, false),
            shown: Vec::new(),
            row: None,
            judged: Vec::new(),
            stale: true,
            look: None,
            stage: stage::Stage::default(),
            fixing: false,
            choice: Choice::default(),
            out: None,
            plan: Plan::default(),
            there: Vec::new(),
            written: None,
            out_row: None,
            message: None,
            pair: None,
            example: None,
            dialogs: true,
        }
    }

    pub fn tell(&mut self, tone: Tone, text: impl Into<String>) {
        self.message = Some((tone, text.into()));
    }

    pub fn resting(&self) -> bool {
        self.worker.jobs.is_empty()
    }

    pub fn target(&self) -> Convention {
        self.chosen_target.or(self.done.as_ref().map(|d| d.suggested.0)).unwrap_or(Convention::OpenGl)
    }

    /// The engine whose files made the suggestion
    pub fn engine(&self) -> Option<Engine> {
        self.done.as_ref()?.projects.first().map(|p| p.engine)
    }

    /// A path for the screen. Of the example only the name counts, not where it lies.
    pub fn path(&self, p: &Path) -> String {
        let base = self.example.as_ref().filter(|e| p.starts_with(e.path())).map(|e| e.path());
        base.map_or_else(|| find::shown(p, Path::new("")), |b| find::shown(p, b))
    }

    /// Has to be called when anything changes that says which maps are shown or corrected.
    pub fn sift(&mut self) {
        self.stale = true;
    }

    // ---- files

    /// Files and folders that were dropped, chosen or given on the command line
    pub fn add(&mut self, paths: &[PathBuf]) {
        if self.worker.busy() || paths.is_empty() {
            return;
        }
        if let Some(p) = paths.iter().find(|p| !p.exists()) {
            return self.tell(Tone::Bad, format!("{} does not exist", p.display()));
        }
        (self.chosen_target, self.choice, self.out) = (None, Choice::default(), None);
        self.read(paths.to_vec());
    }

    fn read(&mut self, paths: Vec<PathBuf>) {
        (self.message, self.fixing, self.written) = (None, false, None);
        self.worker.ask(Ask::Check(paths));
    }

    /// Checks the same again.
    pub fn again(&mut self) {
        if let Some(d) = self.done.clone()
            && !self.worker.busy()
        {
            self.read(d.paths.clone());
        }
    }

    pub fn example(&mut self) {
        if self.worker.busy() {
            return;
        }
        if self.example.is_none() {
            match tempfile::Builder::new().prefix("normalwright-").tempdir() {
                Ok(t) => self.example = Some(t),
                Err(e) => return self.tell(Tone::Bad, format!("The example could not be written: {e}")),
            }
        }
        let Some(e) = &self.example else { return };
        let folder = e.path().join(EXAMPLE);
        (self.chosen_target, self.choice, self.out, self.message, self.fixing, self.written) = (None, Choice::default(), None, None, false, None);
        self.worker.ask(Ask::Example(folder));
    }

    pub fn is_example(&self) -> bool {
        matches!((&self.example, &self.done), (Some(e), Some(d)) if d.root.starts_with(e.path()))
    }

    pub fn ask_files(&mut self) {
        let endings = ["png", "jpg", "jpeg", "tga", "bmp", "webp", "tif", "tiff", "gltf", "glb"];
        if self.dialogs
            && let Some(f) = rfd::FileDialog::new().set_title("Open pictures or models").add_filter("Pictures and glTF models", &endings).pick_files()
        {
            self.add(&f);
        }
    }

    pub fn ask_folder(&mut self) {
        if self.dialogs
            && let Some(f) = rfd::FileDialog::new().set_title("Check a folder").pick_folder()
        {
            self.add(&[f]);
        }
    }

    pub fn ask_out(&mut self) {
        if self.dialogs
            && let Some(f) = rfd::FileDialog::new().set_title("A folder for the copies").pick_folder()
        {
            self.set_out(f);
        }
    }

    fn set_out(&mut self, f: PathBuf) {
        let f = find::plain(&f);
        if self.done.as_ref().is_some_and(|d| d.root.starts_with(&f)) {
            return self.tell(Tone::Bad, "That folder holds the originals. Choose another one for the copies.");
        }
        (self.out, self.written) = (Some(f), None);
        self.sift();
    }

    /// Writes what the plan says.
    pub fn write(&mut self) {
        if self.worker.busy() || self.plan.outputs.is_empty() || self.written.is_some() {
            return;
        }
        if let Some(out) = self.out.clone() {
            self.message = None;
            self.worker.ask(Ask::Write(self.plan.clone(), out));
        }
    }

    /// Opens what was written, to check it the same way.
    pub fn check_copies(&mut self) {
        let Some(out) = self.out.clone() else { return };
        // The copies are for the same engine, but its files are not among them.
        let target = self.target();
        self.add(&[out]);
        self.chosen_target = Some(target);
    }

    // ---- every frame

    fn hear(&mut self) {
        while let Some(t) = self.worker.hear() {
            match t {
                Tell::Check(Err(e)) => self.tell(Tone::Bad, e),
                Tell::Check(Ok(d)) => {
                    let same = self.done.as_ref().is_some_and(|o| o.root == d.root);
                    let chosen = self.chosen().filter(|_| same).map(|c| c.map.path.clone());
                    if !same {
                        (self.only, self.search) = (None, String::new());
                        self.stage.eye = Eye { light: self.stage.eye.light, ball: self.stage.eye.ball, ..Eye::default() };
                    }
                    if d.maps.is_empty() {
                        self.tell(Tone::Bad, "No normal map was found there.");
                    }
                    self.row = chosen.and_then(|p| d.maps.iter().position(|c| c.map.path == p));
                    if self.out.is_none() {
                        let name = d.root.file_name().map(|n| format!("{} corrected", n.to_string_lossy()));
                        self.out = name.and_then(|n| Some(d.root.parent()?.join(n)));
                    }
                    self.look = None;
                    self.done = Some(Arc::new(d));
                    self.stale = true;
                }
                Tell::Look(n, l) => {
                    if let Some(x) = self.look.as_mut().filter(|x| x.0 == n && matches!(x.1, Seen::Asked)) {
                        match l {
                            // An older question for the same map. The newer one is still on its way.
                            Err(e) if e == crate::work::STOPPED => {}
                            Err(e) => x.1 = Seen::Not(e),
                            Ok(l) => x.1 = Seen::There(Arc::new(l)),
                        }
                    }
                }
                Tell::Write(all) => {
                    let good = all.iter().filter(|r| r.is_ok()).count();
                    let bad = all.len() - good;
                    let files = |n: usize| if n == 1 { "1 file".to_string() } else { format!("{n} files") };
                    if bad == 0 {
                        self.tell(Tone::Good, format!("{} written. No original was changed.", files(good)));
                    } else {
                        self.tell(Tone::Bad, format!("{} written, {} not. The list says why.", files(good), files(bad)));
                    }
                    self.written = Some(all);
                }
            }
        }
    }

    pub fn chosen(&self) -> Option<&Checked> {
        self.done.as_ref()?.maps.get(self.row?)
    }

    /// Works out again what is in the list and what would be written.
    fn fresh(&mut self) {
        if !std::mem::take(&mut self.stale) {
            return;
        }
        let Some(d) = self.done.clone() else { return };
        let target = self.target();
        self.judged = d.maps.iter().map(|c| (State::of(c, target), c.findings(target))).collect();
        let find = self.search.trim().to_lowercase();
        let judged = &self.judged;
        let fits = |i: usize| {
            (match self.only {
                None => true,
                Some(Only::State(s)) => judged[i].0 == s,
                Some(Only::Rule(r)) => judged[i].1.iter().any(|f| f.rule == r),
            }) && (find.is_empty() || d.maps[i].map.path.to_lowercase().contains(&find))
        };
        let mut v: Vec<usize> = (0..d.maps.len()).filter(|i| fits(*i)).collect();
        // The list comes in the order of the paths.
        let score = |c: &Checked| c.report.as_ref().ok().filter(|r| r.answer.is_some()).map_or(9.0, |r| r.evidence.score);
        match self.sort.0 {
            By::Name => {}
            By::State => v.sort_by_key(|i| (judged[*i].0, std::cmp::Reverse(judged[*i].1.first().map(|f| f.level)))),
            By::Score => v.sort_by(|a, b| score(&d.maps[*a]).total_cmp(&score(&d.maps[*b]))),
            By::Size => v.sort_by_key(|i| std::cmp::Reverse(d.maps[*i].report.as_ref().map_or(0, |r| r.width * r.height))),
        }
        if self.sort.1 {
            v.reverse();
        }
        self.shown = v;
        if self.row.is_none_or(|c| !self.shown.contains(&c)) {
            self.row = self.shown.first().copied();
        }
        self.plan = fix::plan(&d.maps, &d.root, target, &self.choice);
        let out = self.out.clone().unwrap_or_default();
        self.there = self.plan.outputs.iter().map(|o| out.join(&o.to).exists()).collect();
        self.written = None;
        self.out_row = (!self.plan.outputs.is_empty()).then_some(0);
    }

    fn want_look(&mut self) {
        let Some(n) = self.row else { return };
        if self.look.as_ref().is_some_and(|l| l.0 == n) || self.fixing {
            return;
        }
        let Some(c) = self.chosen() else { return };
        let Ok(r) = &c.report else {
            self.look = Some((n, Seen::Not("This file could not be read.".into())));
            return;
        };
        let e = &r.evidence;
        let ask = Ask::Look(n, c.map.source.clone(), c.map.name.clone(), r.facts.packing, (e.cols, e.edge, e.tiles.clone()));
        self.look = Some((n, Seen::Asked));
        self.worker.ask(ask);
    }

    pub fn tick(&mut self, ctx: &Context) {
        self.hear();
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect());
        self.add(&dropped);
        if self.worker.busy() {
            // For the progress
            ctx.request_repaint_after(std::time::Duration::from_millis(80));
        }
        self.keys(ctx);
        self.fresh();
        if !self.worker.busy() {
            self.want_look();
        }
    }

    fn keys(&mut self, ctx: &Context) {
        let hit = |m: Modifiers, k: Key| ctx.input_mut(|i| i.consume_key(m, k));
        if hit(Modifiers::COMMAND | Modifiers::SHIFT, Key::O) {
            self.ask_files();
        }
        if hit(Modifiers::COMMAND, Key::O) {
            self.ask_folder();
        }
        if hit(Modifiers::COMMAND, Key::F) {
            ctx.memory_mut(|m| m.request_focus(egui::Id::unique("search")));
        }
        if hit(Modifiers::NONE, Key::F5) {
            self.again();
        }
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        if hit(Modifiers::NONE, Key::Escape) {
            if self.fixing {
                self.fixing = false;
            } else {
                (self.only, self.search) = (None, String::new());
                self.sift();
            }
        }
        let step = hit(Modifiers::NONE, Key::ArrowDown) as i64 - hit(Modifiers::NONE, Key::ArrowUp) as i64
            + 10 * (hit(Modifiers::NONE, Key::PageDown) as i64 - hit(Modifiers::NONE, Key::PageUp) as i64);
        if step != 0 && !self.fixing && !self.shown.is_empty() {
            let at = self.row.and_then(|r| self.shown.iter().position(|i| *i == r)).map_or(0, |a| a as i64 + step);
            self.row = Some(self.shown[at.clamp(0, self.shown.len() as i64 - 1) as usize]);
        }
    }

    /// Commands for scripts
    pub fn run(&mut self, command: &str) -> Result<(), String> {
        match command.split_once(' ').unwrap_or((command, "")) {
            ("example", _) => self.example(),
            ("open", p) => self.add(&[p.into()]),
            ("out", p) => self.set_out(p.into()),
            ("zoom", n) => {
                self.stage.eye.zoom = n.parse().map_err(|_| "zoom needs a number")?;
            }
            _ => return Err(format!("there is no command {command:?}")),
        }
        Ok(())
    }

    // ---- drawing

    pub fn show(&mut self, ui: &mut Ui) {
        let all = ui.max_rect();
        ui.painter().rect_filled(all, 0.0, G0);
        let bar = Rect::from_min_size(all.min, vec2(all.width(), 32.0));
        self.bar(ui, bar);
        let foot = Rect::from_min_max(pos2(all.left(), all.bottom() - 22.0), all.max);
        let rest = Rect::from_min_max(pos2(all.left(), bar.bottom() + 1.0), pos2(all.right(), foot.top() - 1.0));
        if self.done.is_none() {
            start::show(self, ui, rest);
        } else if self.fixing {
            fixing::show(self, ui, rest);
        } else {
            self.body(ui, rest);
        }
        self.foot(ui, foot);
        if ui.input(|i| !i.raw.hovered_files.is_empty()) {
            let p = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("drop")));
            p.rect_filled(all, 0.0, Color32::from_black_alpha(170));
            p.rect_stroke(all.shrink(12.0), 0.0, Stroke::new(2.0, ACCENT), egui::StrokeKind::Inside);
            write(&p, all.center(), Align::Center, "Drop a folder, pictures or models", big(), INK);
        }
    }

    fn body(&mut self, ui: &mut Ui, r: Rect) {
        let left = Rect::from_min_max(r.min, pos2(r.left() + 214.0, r.bottom()));
        let right = Rect::from_min_max(pos2(r.right() - 306.0, r.top()), r.max);
        let middle = Rect::from_min_max(pos2(left.right() + 1.0, r.top()), pos2(right.left() - 1.0, r.bottom()));
        // The three pictures are squares if there is room for them.
        let high = ((middle.width() - 2.0) / 3.0 + 52.0).min(middle.height() * 0.56);
        let list = Rect::from_min_max(middle.min, pos2(middle.right(), middle.bottom() - high - 1.0));
        dock(ui, left, "filters", |ui| self.filters(ui));
        dock(ui, list, "maps", |ui| self.list(ui));
        stage::show(self, ui, Rect::from_min_max(pos2(middle.left(), list.bottom() + 1.0), middle.max));
        dock(ui, right, "details", |ui| details::show(self, ui));
    }

    fn filters(&mut self, ui: &mut Ui) {
        let Some(d) = self.done.clone() else { return };
        head(ui, "Show", "");
        let mut set = None;
        if row(ui, "All maps", d.maps.len(), None, self.only.is_none()) {
            set = Some(None);
        }
        for s in STATES {
            let n = self.judged.iter().filter(|j| j.0 == s).count();
            if n > 0 && row(ui, s.name(), n, Some(s.ink()), self.only == Some(Only::State(s))) {
                set = Some(Some(Only::State(s)));
            }
        }
        strip(ui, 8.0, Sense::hover());
        head(ui, "Findings", "");
        ScrollArea::vertical().id_salt("rules").auto_shrink([false, false]).show(ui, |ui| {
            let mut any = false;
            for r in RULES {
                let n = self.judged.iter().filter(|j| j.1.iter().any(|f| f.rule == r)).count();
                if n > 0 {
                    any = true;
                    let ink = match r.level() {
                        Level::Error => BAD,
                        Level::Warning => WARN,
                        Level::Info => LOW,
                    };
                    if row(ui, rule_name(r), n, Some(ink), self.only == Some(Only::Rule(r))) {
                        set = Some(Some(Only::Rule(r)));
                    }
                }
            }
            if !any {
                note(ui, "Nothing was found.");
            }
            if let Some(n) = d.note {
                strip(ui, 8.0, Sense::hover());
                head(ui, "Not checked", "");
                note(ui, n);
            }
            if !d.skipped.is_empty() {
                strip(ui, 8.0, Sense::hover());
                head(ui, "Not looked at", &d.skipped.len().to_string());
                for (p, why) in d.skipped.iter().take(200) {
                    let (r, a) = strip(ui, 34.0, Sense::hover());
                    let paint = ui.painter();
                    let name = p.file_name().unwrap_or_default().to_string_lossy();
                    write(paint, pos2(r.left() + 9.0, r.top() + 11.0), Align::Min, &fitted(paint, &name, text(), r.width() - 18.0), text(), MID);
                    write(paint, pos2(r.left() + 9.0, r.top() + 25.0), Align::Min, &fitted(paint, why, text(), r.width() - 18.0), text(), LOW);
                    a.on_hover_text(format!("{}\n{why}", self.path(p)));
                }
            }
        });
        if let Some(o) = set {
            // The same again shows everything.
            self.only = if o == self.only { None } else { o };
            self.sift();
        }
    }

    fn list(&mut self, ui: &mut Ui) {
        let Some(d) = self.done.clone() else { return };
        let target = self.target();
        let h = head(ui, "Maps", "");
        self.search_box(ui, h);
        if self.shown.is_empty() {
            return empty(ui, if d.maps.is_empty() { "No normal map was found there." } else { "No map fits. Escape shows all." });
        }
        const COLS: [Col; 7] = [
            words("Map", 0.0),
            words("Reads as", 118.0),
            number("Score", 140.0).spare(1),
            words("Findings", 168.0).spare(2),
            number("Size", 92.0).spare(3),
            words("Format", 88.0).spare(4),
            words("Fix", 52.0),
        ];
        let order = [Some(By::Name), None, Some(By::Score), Some(By::State), Some(By::Size)];
        let sorted = order.iter().position(|b| *b == Some(self.sort.0)).map(|i| (i, self.sort.1));
        let chosen = self.row.and_then(|r| self.shown.iter().position(|i| *i == r));
        let hits = table(ui, "maps", &COLS, self.shown.len(), sorted, &[0, 2, 3, 4], chosen, |row, col| {
            let c = &d.maps[self.shown[row]];
            let state = self.judged[self.shown[row]].0;
            let r = match &c.report {
                Ok(r) => r,
                Err(e) => {
                    return match col {
                        0 => Entry::path(&c.map.path).square(state.ink()),
                        3 => Entry::new(e).ink(BAD),
                        _ => Entry::default(),
                    };
                }
            };
            match col {
                0 => Entry::path(&c.map.path).square(state.ink()),
                1 => match r.answer {
                    Some(Answer::Is(c, Sure::Clear)) => Entry::new(c.name()).ink(colour(c)),
                    Some(Answer::Is(c, Sure::Likely)) => Entry::new(format!("probably {}", c.name())).ink(colour(c)),
                    Some(Answer::Unsure(_)) => Entry::low("not sure"),
                    None => Entry::low(kind_name(r.facts.kind)),
                },
                2 if r.answer.is_none() => Entry::default(),
                2 => {
                    let s = r.evidence.score;
                    let by = if s > 0.0 { Convention::OpenGl } else { Convention::DirectX };
                    let ink = if r.answer.and_then(Answer::convention).is_some() { colour(by) } else { LOW };
                    Entry::low(format!("{s:+.2}")).bar(s, ink)
                }
                3 => {
                    let f = &self.judged[self.shown[row]].1;
                    let Some(first) = f.first() else { return Entry::default() };
                    let more = if f.len() > 1 { format!("  +{}", f.len() - 1) } else { String::new() };
                    Entry::new(format!("{}{more}", rule_name(first.rule))).ink(level_ink(first.level))
                }
                4 => Entry::low(format!("{} x {}", r.width, r.height)),
                5 => Entry::low(format!("{} {} bit", r.format.name(), r.depth)),
                _ if wanted(c, target, &self.choice) => Entry::new("turn").ink(ACCENT),
                _ if self.choice.never.contains(&c.map.path) => Entry::low("leave"),
                _ => Entry::default(),
            }
        });
        if let Some(i) = hits.row.or(hits.double) {
            self.row = Some(self.shown[i]);
        }
        if let Some(by) = hits.head.and_then(|i| order[i]) {
            self.sort = (by, self.sort.0 == by && !self.sort.1);
            self.sift();
        }
    }

    fn search_box(&mut self, ui: &mut Ui, h: Rect) {
        let box_ = Rect::from_min_max(pos2((h.right() - 230.0).max(h.left() + 60.0), h.top() + 1.0), pos2(h.right() - 1.0, h.bottom() - 1.0));
        ui.painter().rect_filled(box_, 0.0, G0);
        icons::draw(ui.painter(), pos2(box_.left() + 11.0, box_.center().y), 11.0, 1.6, Icon::Find, LOW);
        let field = Rect::from_min_max(pos2(box_.left() + 22.0, box_.top()), box_.max);
        let edit = egui::TextEdit::singleline(&mut self.search)
            .id(egui::Id::unique("search"))
            .frame(egui::Frame::NONE)
            .margin(egui::Margin::symmetric(2, 2))
            .hint_text("Search by path")
            .desired_width(field.width());
        let a = ui.put(field, edit);
        a.widget_info(|| WidgetInfo::labeled(Role::TextInput, true, "Search by path"));
        if a.changed() {
            self.sift();
        }
    }

    fn bar(&mut self, ui: &mut Ui, r: Rect) {
        ui.painter().rect_filled(r, 0.0, G1);
        let y = r.center().y;
        icons::mark(ui.painter(), Rect::from_center_size(pos2(r.left() + 19.0, y), vec2(16.0, 16.0)));
        write(ui.painter(), pos2(r.left() + 34.0, y), Align::Min, "normalwright", medium(), INK);
        let mut x = r.right() - 8.0;
        let mut place = |ui: &Ui, label: &str| {
            let w = galley(ui.painter(), label, text(), INK).size().x + 18.0;
            x -= w + 5.0;
            Rect::from_min_size(pos2(x + 5.0, y - 10.0), vec2(w, 20.0))
        };
        if self.done.is_some() && !self.fixing {
            let n = self.plan.outputs.len();
            let label = if n == 0 { "Nothing to correct".to_string() } else { format!("Correct {n}…") };
            let b = place(ui, &label);
            if n > 0 {
                let a = ui.interact(b, ui.scope_id().with("correct"), Sense::click());
                named(&a, "Correct…");
                let p = ui.painter();
                p.rect_filled(b, 0.0, if a.hovered() || a.has_focus() { mix(ACCENT, INK, 0.4) } else { ACCENT });
                write(p, b.center(), Align::Center, &label, text(), ON_LIGHT);
                if a.on_hover_text("Shows first what would be written").clicked() {
                    self.fixing = true;
                }
            } else {
                write(ui.painter(), b.center(), Align::Center, &label, text(), LOW);
            }
        }
        let b = place(ui, "Open files…");
        if button(ui, b, "Open files…", true).on_hover_text("Ctrl+Shift+O").clicked() {
            self.ask_files();
        }
        let b = place(ui, "Open folder…");
        if button(ui, b, "Open folder…", true).on_hover_text("Ctrl+O").clicked() {
            self.ask_folder();
        }
        let Some(d) = self.done.clone() else { return };
        let b = place(ui, "Read again");
        if button(ui, b, "Read again", true).on_hover_text("F5").clicked() {
            self.again();
        }
        let both = [Convention::OpenGl, Convention::DirectX];
        let names = both.map(Convention::name);
        let at = r.left() + 132.0;
        let w = write(ui.painter(), pos2(at, y), Align::Min, "Needed", text(), LOW) + 9.0;
        let now = self.target();
        if let Some(i) = switch(ui, "Needed", pos2(at + w, y), None, &names, both.iter().position(|c| *c == now)) {
            self.chosen_target = Some(both[i]);
            self.sift();
        }
        let from = at + w + switch_width(ui, &names) + 10.0;
        let why = if self.chosen_target.is_some_and(|c| c != d.suggested.0) { "chosen by you".to_string() } else { format!("a suggestion: {}", d.suggested.1) };
        let room = x - 12.0 - from;
        if room > 60.0 {
            let t = fitted(ui.painter(), &why, text(), room);
            let w = write(ui.painter(), pos2(from, y), Align::Min, &t, text(), LOW);
            let place = Rect::from_min_size(pos2(from, y - 9.0), vec2(w, 18.0));
            ui.interact(place, ui.scope_id().with("why"), Sense::hover()).on_hover_text(why);
        }
    }

    fn foot(&mut self, ui: &mut Ui, r: Rect) {
        ui.painter().rect_filled(r, 0.0, G1);
        let y = r.center().y;
        if self.worker.busy()
            && let Some((word, w)) = self.worker.jobs.iter().find(|j| j.0 != crate::work::LOOKING)
        {
            let (done, total) = (w.done.load(Relaxed), w.total.load(Relaxed));
            let line = Rect::from_min_size(pos2(r.left() + 9.0, y - 2.0), vec2(180.0, 4.0));
            let p = ui.painter();
            p.rect_filled(line, 0.0, G4);
            if total > 0 {
                p.rect_filled(Rect::from_min_size(line.min, vec2(line.width() * (done as f32 / total as f32).clamp(0.0, 1.0), 4.0)), 0.0, ACCENT);
            }
            let count = if total > 0 { format!("  {done} of {total}") } else { String::new() };
            let w = write(p, pos2(line.right() + 10.0, y), Align::Min, &format!("{word}{count}"), text(), MID);
            if button(ui, Rect::from_min_size(pos2(line.right() + 24.0 + w, y - 9.0), vec2(44.0, 18.0)), "Stop", true).clicked() {
                self.worker.stop();
            }
            return;
        }
        if let Some((tone, words)) = &self.message {
            let (icon, ink) = if *tone == Tone::Good { (Icon::Ok, GOOD) } else { (Icon::Warn, WARN) };
            icons::draw(ui.painter(), pos2(r.left() + 15.0, y), 11.0, 1.8, icon, ink);
            let words = fitted(ui.painter(), words, text(), r.width() - 70.0);
            write(ui.painter(), pos2(r.left() + 26.0, y), Align::Min, &words, text(), INK);
            if icon_button(ui, Rect::from_min_size(pos2(r.right() - 26.0, y - 9.0), vec2(18.0, 18.0)), Icon::No, "Close the message").clicked() {
                self.message = None;
            }
            return;
        }
        let Some(d) = &self.done else { return };
        let all = d.maps.len();
        let some = if self.shown.len() == all { many(all, "map", "maps") } else { format!("{} of {}", self.shown.len(), many(all, "map", "maps")) };
        let words = format!("{some} checked in {:.1} s   {}", d.seconds, self.path(&d.root));
        let words = fitted(ui.painter(), &words, text(), r.width() - 20.0);
        write(ui.painter(), pos2(r.left() + 9.0, y), Align::Min, &words, text(), LOW);
    }
}

pub fn many(n: usize, one: &str, more: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { more })
}

pub fn level_ink(l: Level) -> Color32 {
    match l {
        Level::Error => BAD,
        Level::Warning => WARN,
        Level::Info => MID,
    }
}

pub fn kind_name(k: Kind) -> &'static str {
    match k {
        Kind::Normal => "cannot be judged",
        Kind::Flat => "flat",
        Kind::ObjectSpace => "object space",
        Kind::Grey => "a grey picture",
        Kind::Colour => "another picture",
    }
}

pub fn rule_name(r: Rule) -> &'static str {
    match r {
        Rule::WrongConvention => "Green the wrong way",
        Rule::NameConflict => "Name says otherwise",
        Rule::NameOnly => "Wrong by name only",
        Rule::MixedConventions => "Both mixed",
        Rule::NotANormalMap => "Not a normal map",
        Rule::ObjectSpace => "Object space",
        Rule::ColourCurve => "Colour curve",
        Rule::SwappedChannels => "Red and blue swapped",
        Rule::DeadChannel => "Leans one way only",
        Rule::NotNormalised => "Not normalised",
        Rule::PointsInward => "Points inward",
        Rule::Seam => "Visible seam",
        Rule::FewSteps => "Few steps",
        Rule::Blocks => "Compression blocks",
        Rule::NotSure => "Pixels cannot say",
        Rule::EmptyBlue => "Empty blue",
        Rule::Hollow16Bit => "16 bits for nothing",
        Rule::IdleAlpha => "Unused alpha",
        Rule::Flat => "Flat",
    }
}

/// A line of the filters with a number
fn row(ui: &mut Ui, name: &str, n: usize, square: Option<Color32>, on: bool) -> bool {
    let (r, a) = strip(ui, ROW, Sense::click());
    a.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, on, format!("Show: {name}")));
    let p = ui.painter();
    if on || a.hovered() {
        p.rect_filled(r, 0.0, if on { CHOSEN } else { HOVER });
    }
    if a.has_focus() {
        p.rect_stroke(r, 0.0, Stroke::new(1.0, ACCENT), egui::StrokeKind::Inside);
    }
    let y = r.center().y;
    if let Some(c) = square {
        p.rect_filled(Rect::from_center_size(pos2(r.left() + 13.0, y), vec2(8.0, 8.0)), 0.0, c);
    }
    write(p, pos2(r.left() + 24.0, y), Align::Min, name, text(), if on { ON_CHOSEN } else { INK });
    write(p, pos2(r.right() - 9.0, y), Align::Max, &n.to_string(), mono(), if on { ON_CHOSEN } else { LOW });
    a.clicked()
}

/// Room of a fixed height with a text in the middle
pub fn empty(ui: &mut Ui, words: &str) {
    let (r, _) = strip(ui, ui.available_height().clamp(20.0, 60.0), Sense::hover());
    write(ui.painter(), r.center(), Align::Center, words, text(), LOW);
}
