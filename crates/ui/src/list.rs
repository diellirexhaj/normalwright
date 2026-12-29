//! Tables that can hold a hundred thousand rows, because only the visible ones are drawn.

use crate::theme::*;
use crate::widgets::{fitted, fitted_end, named, strip, write};
use egui::{Align, Color32, Rect, Role, ScrollArea, Sense, Stroke, Ui, WidgetInfo, pos2, vec2};

pub struct Col {
    pub title: &'static str,
    /// 0 for a share of what is left
    pub width: f32,
    /// Texts stand on the left, numbers on the right.
    pub left: bool,
    /// Where there is little room, the column with the highest number goes first. 0 always stays.
    pub spare: u8,
}

impl Col {
    pub const fn spare(mut self, order: u8) -> Self {
        self.spare = order;
        self
    }
}

pub const fn number(title: &'static str, width: f32) -> Col {
    Col { title, width, left: false, spare: 0 }
}

pub const fn words(title: &'static str, width: f32) -> Col {
    Col { title, width, left: true, spare: 0 }
}

#[derive(Default)]
pub struct Entry {
    pub text: String,
    pub ink: Option<Color32>,
    /// A small square in front
    pub square: Option<Color32>,
    /// A bar in front of the number, from -1 to 1 around a middle
    pub bar: Option<(f32, Color32)>,
    /// A path, which is cut at its start
    pub path: bool,
}

impl Entry {
    pub fn new(text: impl Into<String>) -> Self {
        Self { text: text.into(), ..Self::default() }
    }
    pub fn low(text: impl Into<String>) -> Self {
        Self::new(text).ink(LOW)
    }
    pub fn path(text: impl Into<String>) -> Self {
        Self { path: true, ..Self::new(text) }
    }
    pub fn ink(mut self, ink: Color32) -> Self {
        self.ink = Some(ink);
        self
    }
    pub fn square(mut self, c: Color32) -> Self {
        self.square = Some(c);
        self
    }
    pub fn bar(mut self, length: f32, c: Color32) -> Self {
        self.bar = Some((length, c));
        self
    }
}

#[derive(Default)]
pub struct Hits {
    pub row: Option<usize>,
    pub double: Option<usize>,
    pub head: Option<usize>,
}

/// `sorted` is the column that gives the order, and whether it is turned around. Only the titles in
/// `can_sort` can be clicked.
pub fn table(
    ui: &mut Ui,
    name: &str,
    cols: &[Col],
    rows: usize,
    sorted: Option<(usize, bool)>,
    can_sort: &[usize],
    chosen: Option<usize>,
    entry: impl Fn(usize, usize) -> Entry,
) -> Hits {
    let mut hits = Hits::default();
    let mut shown: Vec<usize> = (0..cols.len()).collect();
    let room = loop {
        let fixed: f32 = shown.iter().map(|i| cols[*i].width).sum();
        let open = shown.iter().filter(|i| cols[**i].width == 0.0).count().max(1) as f32;
        let room = (ui.available_width() - fixed - 8.0) / open;
        let least = shown.iter().map(|i| cols[*i].spare).max().unwrap_or(0);
        if room >= 215.0 || least == 0 {
            break room.max(40.0);
        }
        shown.retain(|i| cols[*i].spare != least);
    };
    let wide = |c: &Col| if c.width == 0.0 { room } else { c.width };
    let (r, _) = strip(ui, ROW, Sense::hover());
    let mut x = r.left();
    for &i in &shown {
        let c = &cols[i];
        let w = wide(c);
        let cell = Rect::from_min_size(pos2(x, r.top()), vec2(w, r.height()));
        x += w;
        let by = sorted.filter(|s| s.0 == i);
        let mut ink = if by.is_some() { INK } else { LOW };
        if can_sort.contains(&i) {
            let a = ui.interact(cell, ui.scope_id().with((name, "head", i)), Sense::click());
            named(&a, &format!("Sort by {}", c.title));
            if a.hovered() || a.has_focus() {
                ink = INK;
            }
            if a.clicked() {
                hits.head = Some(i);
            }
        }
        // The usual order is the largest first and A to Z, without a sign.
        let title = if by.is_some_and(|s| s.1) { format!("{} (reversed)", c.title) } else { c.title.to_string() };
        let at = if c.left { (pos2(cell.left() + 9.0, r.center().y), Align::Min) } else { (pos2(cell.right() - 7.0, r.center().y), Align::Max) };
        let title = fitted(ui.painter(), &title, text(), w - 10.0);
        write(ui.painter(), at.0, at.1, &title, text(), ink);
    }
    ui.painter().hline(r.x_range(), r.bottom() - 0.5, Stroke::new(1.0, LINE));

    // A row that has just been chosen comes into view.
    let memory = ui.scope_id().with((name, "rows"));
    let (before, top, height) = ui.data(|d| d.get_temp::<(Option<usize>, f32, f32)>(memory)).unwrap_or((None, 0.0, 0.0));
    let mut area = ScrollArea::vertical().id_salt(name).auto_shrink([false, false]);
    if let Some(c) = chosen.filter(|_| chosen != before && height > ROW) {
        let y = c as f32 * ROW;
        if y < top {
            area = area.vertical_scroll_offset(y);
        } else if y + ROW > top + height {
            area = area.vertical_scroll_offset(y + ROW - height);
        }
    }
    let out = area.show_rows(ui, ROW, rows, |ui, range| {
        for row in range {
            let (r, a) = strip(ui, ROW, Sense::click());
            let on = chosen == Some(row);
            if on || a.hovered() {
                ui.painter().rect_filled(r, 0.0, if on { CHOSEN } else { HOVER });
            }
            if a.has_focus() {
                ui.painter().rect_stroke(r, 0.0, Stroke::new(1.0, ACCENT), egui::StrokeKind::Inside);
            }
            if a.double_clicked() || a.triple_clicked() {
                hits.double = Some(row);
            } else if a.clicked() {
                hits.row = Some(row);
            }
            let mut x = r.left();
            let mut label = String::new();
            for &i in &shown {
                let c = &cols[i];
                let w = wide(c);
                let cell = Rect::from_min_size(pos2(x, r.top()), vec2(w, r.height()));
                x += w;
                let e = entry(row, i);
                if !e.text.is_empty() {
                    label += &e.text;
                    label.push(' ');
                }
                draw(ui, cell, c, &e, on);
            }
            a.widget_info(|| WidgetInfo::selected(Role::Row, true, on, label.trim()));
        }
    });
    ui.data_mut(|d| d.insert_temp(memory, (chosen, out.state.clamped_offset().y, out.inner_rect.height())));
    hits
}

fn draw(ui: &Ui, cell: Rect, c: &Col, e: &Entry, on: bool) {
    let p = ui.painter();
    let y = cell.center().y;
    let ink = match e.ink {
        Some(LOW) if on => mix(ON_CHOSEN, CHOSEN, 0.25),
        Some(i) => i,
        None if on => ON_CHOSEN,
        None => INK,
    };
    if let Some((v, colour)) = e.bar {
        // Numbers on the right, bars in what is left of the cell
        let track = Rect::from_min_max(pos2(cell.left() + 8.0, y - 3.0), pos2(cell.right() - 50.0, y + 3.0));
        if track.width() > 8.0 {
            p.rect_filled(track, 0.0, if on { mix(CHOSEN, G0, 0.4) } else { G2 });
            let end = track.center().x + 0.5 * track.width() * v.clamp(-1.0, 1.0);
            p.rect_filled(Rect::from_x_y_ranges(end.min(track.center().x)..=end.max(track.center().x), track.y_range()), 0.0, colour);
            p.vline(track.center().x, track.y_range().expand(1.5), Stroke::new(1.0, LOW));
        }
    }
    if c.left {
        let mut x = cell.left() + 9.0;
        if let Some(s) = e.square {
            p.rect_filled(Rect::from_center_size(pos2(x + 4.0, y), vec2(8.0, 8.0)), 0.0, s);
            x += 15.0;
        }
        let cut = if e.path { fitted_end } else { fitted };
        let t = cut(p, &e.text, text(), cell.right() - 5.0 - x);
        write(p, pos2(x, y), Align::Min, &t, text(), ink);
    } else {
        write(p, pos2(cell.right() - 7.0, y), Align::Max, &e.text, mono(), ink);
    }
}
