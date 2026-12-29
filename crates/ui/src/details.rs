//! Everything about the chosen map, in words and numbers.

use crate::desk::{Desk, State, kind_name, level_ink, rule_name};
use crate::theme::*;
use crate::widgets::{fitted, galley, gap, head, note, note_in, pair, pair_in, strip, switch, write};
use egui::{Align, Color32, Rect, ScrollArea, Sense, Ui, pos2, vec2};
use normalwright_engine::check::needed;
use normalwright_engine::*;

fn percent(v: f32) -> String {
    format!("{:.0}\u{a0}%", 100.0 * v)
}

fn bytes(n: usize) -> String {
    match n {
        0..1000 => format!("{n} B"),
        1000..1_000_000 => format!("{:.0} kB", n as f64 / 1e3),
        _ => format!("{:.1} MB", n as f64 / 1e6),
    }
}

/// The result in one or two sentences
fn sentences(c: &Checked, r: &Report, target: Convention) -> String {
    let (need, why) = needed(&c.map, target);
    let why = why.map(|w| format!(" ({w})")).unwrap_or_default();
    let e = &r.evidence;
    let tiles = format!("{} of the {} parts with relief", percent(e.agree), e.live);
    match r.answer {
        Some(Answer::Is(is, sure)) => {
            let verb = if sure == Sure::Clear { "This map is" } else { "This map is probably" };
            let both = if is == need {
                format!("{verb} {}, and that is what is needed{why}.", is.name())
            } else {
                format!("{verb} {}, but {} is needed{why}.", is.name(), need.name())
            };
            format!("{both} {tiles} agree.")
        }
        Some(Answer::Unsure(w)) => {
            let name = r.claim.map(|n| format!(" The name says {}.", n.name())).unwrap_or_default();
            format!("The pixels cannot say it: {}.{name} Compare the two lit pictures and decide yourself.", w.words())
        }
        None if r.facts.kind == Kind::Flat => "It is flat everywhere, so it looks the same in every engine.".into(),
        None if r.facts.kind == Kind::Normal => "It was saved in a way that moves its vectors, so its direction was not judged.".into(),
        None => format!(
            "It looks like {}, not like a tangent space normal map.",
            if r.facts.kind == Kind::ObjectSpace { "an object space map" } else { kind_name(r.facts.kind) }
        ),
    }
}

fn verdict(ui: &mut Ui, state: State, words: &str) {
    let g = ui.painter().layout(words.to_string(), text(), MID, ui.available_width() - 27.0);
    let (r, _) = strip(ui, g.size().y + 36.0, Sense::hover());
    let p = ui.painter();
    let ink = if state == State::Nothing { LOW } else { state.ink() };
    p.rect_filled(Rect::from_min_size(pos2(r.left() + 9.0, r.top() + 8.0), vec2(3.0, r.height() - 14.0)), 0.0, ink);
    write(p, pos2(r.left() + 18.0, r.top() + 16.0), Align::Min, state.name(), egui::FontId::new(15.0, medium().family), ink);
    p.galley(pos2(r.left() + 18.0, r.top() + 27.0), g, MID);
}

fn found(ui: &mut Ui, f: &Finding) {
    let width = ui.available_width() - 32.0;
    let exact = ui.painter().layout(capital(&f.text), text(), INK, width);
    let title = ui.painter().layout(f.rule.title().to_string(), text(), LOW, width);
    let (r, _) = strip(ui, 24.0 + exact.size().y + title.size().y + 7.0, Sense::hover());
    let p = ui.painter();
    let ink = level_ink(f.level);
    p.rect_filled(Rect::from_center_size(pos2(r.left() + 13.0, r.top() + 13.0), vec2(8.0, 8.0)), 0.0, if f.level == Level::Info { LOW } else { ink });
    write(p, pos2(r.left() + 23.0, r.top() + 13.0), Align::Min, rule_name(f.rule), medium(), ink);
    let y = r.top() + 23.0;
    let high = exact.size().y;
    p.galley(pos2(r.left() + 23.0, y), exact, INK);
    p.galley(pos2(r.left() + 23.0, y + high + 1.0), title, LOW);
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str() + ".").unwrap_or_default()
}

/// One number for each size, as bars around a middle
fn levels(ui: &mut Ui, all: &[f32]) {
    let names: &[&str] = match all.len() {
        1 => &["All sizes"],
        2 => &["Fine relief", "Coarse relief"],
        _ => &["Fine relief", "Middle relief", "Coarse relief", "Coarsest relief"],
    };
    for (v, name) in all.iter().zip(names) {
        let (r, _) = strip(ui, 20.0, Sense::hover());
        let p = ui.painter();
        let y = r.center().y;
        write(p, pos2(r.left() + 9.0, y), Align::Min, name, text(), MID);
        write(p, pos2(r.right() - 9.0, y), Align::Max, &format!("{v:+.2}"), mono(), INK);
        let track = Rect::from_min_max(pos2(r.left() + 112.0, y - 3.0), pos2(r.right() - 52.0, y + 3.0));
        p.rect_filled(track, 0.0, G3);
        let end = track.center().x + 0.5 * track.width() * v.clamp(-1.0, 1.0);
        let ink = colour(if *v > 0.0 { Convention::OpenGl } else { Convention::DirectX });
        p.rect_filled(Rect::from_x_y_ranges(end.min(track.center().x)..=end.max(track.center().x), track.y_range()), 0.0, ink);
        p.vline(track.center().x, track.y_range().expand(2.0), egui::Stroke::new(1.0, LOW));
    }
}

pub fn show(desk: &mut Desk, ui: &mut Ui) {
    let target = desk.target();
    let Some(done) = desk.done.clone() else { return };
    let Some(c) = desk.row.and_then(|n| done.maps.get(n)) else {
        head(ui, "Details", "");
        return note(ui, "Choose a map in the list.");
    };
    let h = head(ui, "", "");
    let name = fitted(ui.painter(), &c.map.name, medium(), h.width() - 18.0);
    write(ui.painter(), pos2(h.left() + 9.0, h.center().y), Align::Min, &name, medium(), INK);
    ui.interact(h, ui.scope_id().with("name"), Sense::hover()).on_hover_text(&c.map.path);
    ScrollArea::vertical().id_salt(("details", desk.row)).auto_shrink([false, false]).show(ui, |ui| {
        let state = State::of(c, target);
        let r = match &c.report {
            Ok(r) => r,
            Err(e) => return verdict(ui, state, e),
        };
        verdict(ui, state, &sentences(c, r, target));
        if r.channels >= 3 && r.facts.kind == Kind::Normal {
            decide(desk, ui, &c.map.path);
        }
        gap(ui, 6.0);
        let all = c.findings(target);
        if !all.is_empty() {
            head(ui, "Findings", &all.len().to_string());
            gap(ui, 2.0);
            all.iter().for_each(|f| found(ui, f));
            gap(ui, 4.0);
        }
        let e = &r.evidence;
        if r.answer.is_some() && !e.levels.is_empty() {
            head(ui, "Evidence", "-1 DirectX, +1 OpenGL");
            pair(ui, "Score", &format!("{:+.2}", e.score), "");
            levels(ui, &e.levels);
            pair(ui, "Parts that agree", &percent(e.agree), &format!("of {}", e.live));
            pair(ui, "Times stronger than chance", &format!("{:.0}", e.strength), "");
            note_in(ui, "Two cases look the same to this test: red and green both turned around, and a bump that was meant as a dent.", LOW);
            gap(ui, 4.0);
        }
        head(ui, "File", "");
        pair(ui, "Size", &format!("{} x {}", r.width, r.height), "");
        let kind = r.palette.map_or(format!("{} channels", r.channels), |n| format!("{n} colours in a palette"));
        pair(ui, "Format", &format!("{} {} bit", r.format.name(), r.depth), &kind);
        pair(ui, "On disk", &bytes(r.bytes), "");
        if r.answer.is_some() {
            let ink = if r.facts.off_length > 0.5 { WARN } else { INK };
            pair_in(ui, "Vectors with a wrong length", &percent(r.facts.off_length), "", ink);
        }
        if let Some(n) = r.claim {
            line(ui, "Name says", n.name(), colour(n));
        }
        note(ui, &format!("Found because {}.", c.map.how.words()));
        if !c.map.materials.is_empty() {
            note(ui, &format!("Used by {}.", c.map.materials.join(", ")));
        }
        if let Some(i) = &c.map.import {
            let turns = if i.flips { "turns green around when it loads this file" } else { "loads green as it is" };
            note(ui, &format!("{} says that the engine {turns}.", i.file.file_name().unwrap_or_default().to_string_lossy()));
        }
        gap(ui, 10.0);
    });
}

fn line(ui: &mut Ui, name: &str, words: &str, ink: Color32) {
    let (r, _) = strip(ui, 20.0, Sense::hover());
    let p = ui.painter();
    write(p, pos2(r.left() + 9.0, r.center().y), Align::Min, name, text(), MID);
    write(p, pos2(r.right() - 9.0, r.center().y), Align::Max, words, text(), ink);
}

/// Whether this map is turned: as the program thinks, always or never
fn decide(desk: &mut Desk, ui: &mut Ui, path: &str) {
    let (r, _) = strip(ui, 30.0, Sense::hover());
    let label = "Correct it";
    let w = galley(ui.painter(), label, text(), MID).size().x;
    write(ui.painter(), pos2(r.left() + 18.0, r.center().y), Align::Min, label, text(), MID);
    let on = if desk.choice.always.contains(path) {
        1
    } else if desk.choice.never.contains(path) {
        2
    } else {
        0
    };
    let left = r.left() + 18.0 + w + 12.0;
    if let Some(i) = switch(ui, "Correct it", pos2(left, r.center().y), Some(r.right() - 9.0 - left), &["If wrong", "Always", "Never"], Some(on)) {
        desk.choice.always.remove(path);
        desk.choice.never.remove(path);
        match i {
            1 => desk.choice.always.insert(path.to_string()),
            2 => desk.choice.never.insert(path.to_string()),
            _ => false,
        };
        desk.sift();
    }
}
