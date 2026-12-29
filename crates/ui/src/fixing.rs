//! What will be written, before anything is written, and what became of it.

use crate::desk::{Desk, empty, many};
use crate::list::{Col, Entry, table, words};
use crate::theme::*;
use crate::widgets::{button, dock, gap, head, note, note_in, pair, strip, switch, wide_button, write};
use egui::{Align, Rect, ScrollArea, Sense, Ui, pos2};
use normalwright_engine::Verdict;
use normalwright_engine::find::shown;
use normalwright_engine::fix::{Output, Plan, What};

fn happens(o: &Output) -> String {
    let turned = (!matches!(o.what, What::Model { .. })).then(|| "green turned around".to_string());
    turned.into_iter().chain(o.notes.iter().cloned()).collect::<Vec<_>>().join("; ")
}

fn maps_in(p: &Plan) -> usize {
    p.outputs.iter().map(|o| if let What::Model { turn, .. } = &o.what { turn.len() } else { 1 }).sum()
}

pub fn show(desk: &mut Desk, ui: &mut Ui, r: Rect) {
    let right = Rect::from_min_max(pos2(r.right() - 336.0, r.top()), r.max);
    let left = Rect::from_min_max(r.min, pos2(right.left() - 1.0, r.bottom()));
    dock(ui, left, "outputs", |ui| outputs(desk, ui));
    dock(ui, right, "choices", |ui| choices(desk, ui));
}

fn outputs(desk: &mut Desk, ui: &mut Ui) {
    let Some(d) = desk.done.clone() else { return };
    let title = if desk.written.is_some() { "What was written" } else { "What will be written" };
    head(ui, title, &many(desk.plan.outputs.len(), "file", "files"));
    if desk.plan.outputs.is_empty() {
        return empty(ui, "Nothing would be written with these choices.");
    }
    let last = if desk.written.is_some() { "Result" } else { "What happens" };
    let cols: [Col; 3] = [words("Copy", 0.0), words("From", 0.0).spare(1), words(last, 0.0)];
    let hits = table(ui, "outputs", &cols, desk.plan.outputs.len(), None, &[], desk.out_row, |row, col| {
        let o = &desk.plan.outputs[row];
        let result = desk.written.as_ref().map(|w| &w[row]);
        let there = desk.there.get(row) == Some(&true) && result.is_none();
        match col {
            0 => {
                let ink = match result {
                    Some(Ok(_)) => GOOD,
                    Some(Err(_)) => BAD,
                    None if there => WARN,
                    None => LOW,
                };
                Entry::path(&o.to).square(ink)
            }
            1 => Entry::path(shown(o.what.from(), &d.root)).ink(LOW),
            _ => match result {
                Some(Err(e)) => Entry::new(desk.path(std::path::Path::new(e))).ink(BAD),
                Some(Ok(_)) => Entry::new("written").ink(GOOD),
                None if there => Entry::new("there is a file already, it will not be written over").ink(WARN),
                None => Entry::new(happens(o)),
            },
        }
    });
    if let Some(i) = hits.row {
        desk.out_row = Some(i);
    }
}

fn choices(desk: &mut Desk, ui: &mut Ui) {
    let Some(d) = desk.done.clone() else { return };
    let h = head(ui, "Corrected copies", "");
    let back = Rect::from_min_max(pos2(h.right() - 96.0, h.top()), h.max);
    if button(ui, back, "Back to the list", true).on_hover_text("Escape").clicked() {
        desk.fixing = false;
    }
    ScrollArea::vertical().id_salt("choices").auto_shrink([false, false]).show(ui, |ui| {
        gap(ui, 4.0);
        note(ui, "Your originals stay as they are. In a PNG or TGA only green changes. Size, bit depth, alpha and all other data stay the same. Other formats become a PNG with the same pixels.");
        gap(ui, 4.0);
        pair(ui, "Maps to correct", &maps_in(&desk.plan).to_string(), "");
        pair(ui, "Files to write", &desk.plan.outputs.len().to_string(), "");
        gap(ui, 6.0);

        head(ui, "Which maps", "");
        gap(ui, 4.0);
        let busy = desk.worker.busy();
        let mut changed = false;
        changed |= yes_no(ui, "Those that are only probably wrong", &mut desk.choice.only_clear, true);
        changed |= yes_no(ui, "Those that are wrong by name only", &mut desk.choice.names, false);
        let target = desk.target();
        let by_name = d.maps.iter().filter(|c| matches!(c.verdict(target), Verdict::ByName(false))).count();
        if by_name > 0 {
            note_in(ui, &format!("{} where only the name says it.", many(by_name, "map", "maps")), LOW);
        }
        let own = desk.choice.always.len() + desk.choice.never.len();
        if own > 0 {
            note_in(ui, &format!("You decided about {} yourself, in the details.", many(own, "map", "maps")), LOW);
        }
        gap(ui, 6.0);
        head(ui, "Names", "");
        gap(ui, 4.0);
        changed |= yes_no(ui, "Change \"gl\" and \"dx\" in names", &mut desk.choice.keep_names, true);
        gap(ui, 6.0);
        if changed && !busy {
            desk.sift();
        }

        head(ui, "Folder for the copies", "");
        gap(ui, 4.0);
        match &desk.out {
            Some(o) => note_in(ui, &desk.path(o), INK),
            None => note(ui, "Not chosen yet"),
        }
        if desk.is_example() {
            note_in(ui, "The example lies in a temporary folder. It goes away when the window closes, with its copies.", LOW);
        }
        gap(ui, 4.0);
        if full(ui, "Choose another folder…") {
            desk.ask_out();
        }
        gap(ui, 14.0);
        if desk.written.is_some() {
            if full(ui, "Check the copies") {
                desk.check_copies();
            }
            note_in(ui, "Opens the new folder and looks at the copies in the same way.", LOW);
        } else if !desk.plan.outputs.is_empty() && desk.out.is_some() && !busy {
            let (r, _) = strip(ui, 30.0, Sense::hover());
            let b = Rect::from_min_max(pos2(r.left() + 9.0, r.top()), pos2(r.right() - 9.0, r.bottom()));
            let label = format!("Write {}", many(desk.plan.outputs.len(), "file", "files"));
            let a = ui.interact(b, ui.scope_id().with("write"), Sense::click());
            crate::widgets::named(&a, "Write the copies");
            let p = ui.painter();
            p.rect_filled(b, 0.0, if a.hovered() || a.has_focus() { mix(ACCENT, INK, 0.4) } else { ACCENT });
            write(p, b.center(), Align::Center, &label, medium(), ON_LIGHT);
            if a.clicked() {
                desk.write();
            }
        }
        if let Some(o) = desk.out_row.and_then(|i| desk.plan.outputs.get(i)) {
            gap(ui, 14.0);
            head(ui, "The chosen file", "");
            gap(ui, 2.0);
            note_in(ui, &o.to, INK);
            note(ui, &format!("From {}", shown(o.what.from(), &d.root)));
            let words = match desk.written.as_ref().map(|w| &w[desk.out_row.unwrap_or(0)]) {
                Some(Err(e)) => desk.path(std::path::Path::new(e)),
                _ => happens(o),
            };
            note(ui, &(words[..1].to_uppercase() + &words[1..] + "."));
        }
        if !desk.plan.not.is_empty() {
            gap(ui, 10.0);
            head(ui, "Cannot be corrected", &desk.plan.not.len().to_string());
            for (p, why) in &desk.plan.not {
                note(ui, &format!("{p}: {why}"));
            }
        }
    });
}

fn full(ui: &mut Ui, label: &str) -> bool {
    let (r, _) = strip(ui, 24.0, Sense::hover());
    wide_button(ui, Rect::from_min_max(pos2(r.left() + 9.0, r.top()), pos2(r.right() - 9.0, r.bottom())), label).clicked()
}

/// A line with a switch. `turned` for things that are saved the other way round.
fn yes_no(ui: &mut Ui, name: &str, value: &mut bool, turned: bool) -> bool {
    let (r, _) = strip(ui, 26.0, Sense::hover());
    write(ui.painter(), pos2(r.left() + 9.0, r.center().y), Align::Min, name, text(), MID);
    let on = *value != turned;
    let hit = switch(ui, name, pos2(r.right() - 95.0, r.center().y), Some(86.0), &["No", "Yes"], Some(on as usize));
    match hit {
        Some(i) if (i == 1) != on => {
            *value = !*value;
            true
        }
        _ => false,
    }
}
