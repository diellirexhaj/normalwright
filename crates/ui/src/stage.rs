//! The chosen map three times: as a picture, lit as it is, and lit with green turned around.

use crate::desk::{Desk, Seen};
use crate::light::{BALL, Eye, Look, Paint, draw};
use crate::theme::*;
use crate::widgets::{button, galley, strip, switch, switch_width, write};
use egui::{Align, Color32, Pos2, Rect, Response, Role, Sense, Stroke, TextureHandle, TextureOptions, Ui, UiBuilder, WidgetInfo, pos2, vec2};
use normalwright_engine::check::needed;
use normalwright_engine::{Kind, Verdict};
use std::sync::Arc;

/// All that a picture on the screen depends on
#[derive(Clone, Copy, PartialEq)]
struct Key {
    look: usize,
    size: [usize; 2],
    eye: Eye,
    paint: Paint,
}

pub struct Stage {
    pub eye: Eye,
    paint: Paint,
    drawn: [Option<(Key, TextureHandle)>; 3],
}

impl Default for Stage {
    fn default() -> Self {
        Self { eye: Eye::default(), paint: Paint::Heat, drawn: [None, None, None] }
    }
}

pub fn show(desk: &mut Desk, ui: &mut Ui, r: Rect) {
    ui.painter().rect_filled(r, 0.0, G1);
    let bar = Rect::from_min_size(r.min, vec2(r.width(), 28.0));
    tools(desk, ui, bar);
    let wide = (r.width() - 2.0) / 3.0;
    let boxes: [Rect; 3] =
        std::array::from_fn(|i| Rect::from_min_size(pos2(r.left() + i as f32 * (wide + 1.0), bar.bottom()), vec2(wide, r.bottom() - bar.bottom())));
    let Some(c) = desk.chosen() else {
        write(ui.painter(), r.center(), Align::Center, "Choose a map in the list.", text(), LOW);
        return;
    };
    let (needs, _) = needed(&c.map, desk.target());
    let vectors = c.report.as_ref().is_ok_and(|r| matches!(r.facts.kind, Kind::Normal | Kind::Flat));
    let mark = match c.verdict(desk.target()) {
        Verdict::Fits(_) => [Some(true), Some(false)],
        Verdict::Wrong(_) => [Some(false), Some(true)],
        _ => [None, None],
    };
    let look = match &desk.look {
        Some((n, Seen::There(l))) if Some(*n) == desk.row => Some(l.clone()),
        Some((_, Seen::Not(e))) => {
            write(ui.painter(), r.center(), Align::Center, e, text(), LOW);
            return;
        }
        _ => None,
    };
    let eye = desk.stage.eye;
    let map = match desk.stage.paint {
        Paint::Green => "Green channel",
        Paint::Heat => "Evidence",
        _ => "The map",
    };
    let titles = [map.to_string(), format!("As it is, in {}", needs.name()), format!("Green turned, in {}", needs.name())];
    let paints = [desk.stage.paint, Paint::Lit(needs, false), Paint::Lit(needs, true)];
    for i in 0..3 {
        let b = boxes[i];
        let title = Rect::from_min_size(b.min, vec2(b.width(), 22.0));
        let p = ui.painter();
        p.rect_filled(title, 0.0, G2);
        let w = write(p, pos2(title.left() + 9.0, title.center().y), Align::Min, &titles[i], medium(), INK);
        if i == 0 && desk.stage.paint == Paint::Heat {
            legend(ui, title, w + 20.0);
        }
        if let Some(good) = (i > 0).then(|| mark[i - 1]).flatten() {
            let (word, ink) = if good { ("bumps look right", GOOD) } else { ("bumps look like dents", BAD) };
            if title.width() > w + 30.0 + galley(ui.painter(), word, text(), ink).size().x {
                write(ui.painter(), pos2(title.right() - 9.0, title.center().y), Align::Max, word, text(), ink);
            }
        }
        let field = Rect::from_min_max(pos2(b.left(), title.bottom()), b.max);
        if i > 0 {
            ui.painter().vline(b.left() - 0.5, field.y_range(), Stroke::new(1.0, G0));
        }
        let Some(l) = &look else {
            write(ui.painter(), field.center(), Align::Center, "Reading…", text(), LOW);
            continue;
        };
        if i > 0 && !vectors {
            write(ui.painter(), field.center(), Align::Center, "No vectors to put a light on", text(), LOW);
            continue;
        }
        let a = ui.interact(field, ui.scope_id().with(("stage", i)), Sense::click_and_drag());
        let name = ["Picture of the map", "Lit as it is", "Lit with green turned"][i];
        a.widget_info(|| WidgetInfo::labeled(Role::Image, true, name));
        picture(desk, ui, i, field, l, paints[i], eye);
        if i > 0 {
            sun(ui, field, eye);
        }
        act(desk, ui, i, field, &a, l);
    }
}

fn pixels(ui: &Ui, field: Rect) -> ([usize; 2], f32) {
    let k = ui.pixels_per_point();
    ([field.width(), field.height()].map(|v| ((v * k).round() as usize).clamp(1, 2048)), k)
}

fn picture(desk: &mut Desk, ui: &Ui, i: usize, field: Rect, l: &Arc<Look>, paint: Paint, eye: Eye) {
    let (size, _) = pixels(ui, field);
    // The light says nothing about the picture of the map itself.
    let eye = if matches!(paint, Paint::Lit(..)) { eye } else { Eye { light: [0.0; 2], ball: false, ..eye } };
    let key = Key { look: Arc::as_ptr(l) as usize, size, eye, paint };
    if desk.stage.drawn[i].as_ref().is_none_or(|d| d.0 != key) {
        let image = draw(l, &eye, paint, size, G1);
        match &mut desk.stage.drawn[i] {
            Some((k, t)) => {
                t.set(image, TextureOptions::LINEAR);
                *k = key;
            }
            none => *none = Some((key, ui.ctx().load_texture(format!("stage {i}"), image, TextureOptions::LINEAR))),
        }
    }
    if let Some((_, t)) = &desk.stage.drawn[i] {
        ui.painter().image(t.id(), field, Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), Color32::WHITE);
    }
}

fn place(field: Rect, eye: Eye) -> Pos2 {
    let half = 0.5 * field.width().min(field.height()) * if eye.ball { 1.0 } else { BALL };
    field.center() + vec2(eye.light[0], -eye.light[1]) * half
}

/// A small sign where the light is
fn sun(ui: &Ui, field: Rect, eye: Eye) {
    let p = ui.painter().with_clip_rect(field);
    let c = place(field, eye);
    p.circle_filled(c, 6.0, Color32::from_black_alpha(120));
    p.circle_filled(c, 3.5, Color32::from_rgb(0xff, 0xe9, 0xb8));
    for i in 0..8 {
        let a = i as f32 * std::f32::consts::FRAC_PI_4;
        let way = vec2(a.cos(), a.sin());
        p.line_segment([c + way * 5.5, c + way * 8.0], Stroke::new(1.2, Color32::from_rgb(0xff, 0xe9, 0xb8)));
    }
}

/// Dragging moves the light, or the map in its own picture. The wheel magnifies.
fn act(desk: &mut Desk, ui: &Ui, i: usize, field: Rect, a: &Response, l: &Look) {
    let (size, k) = pixels(ui, field);
    let eye = &mut desk.stage.eye;
    let light = i > 0 && (a.dragged_by(egui::PointerButton::Primary) || a.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_down()));
    if light {
        if let Some(p) = a.interact_pointer_pos() {
            let half = 0.5 * field.width().min(field.height()) * if eye.ball { 1.0 } else { BALL };
            let v = (p - field.center()) / half;
            eye.light = [v.x.clamp(-1.0, 1.0), (-v.y).clamp(-1.0, 1.0)];
        }
    } else if a.dragged() {
        let d = a.drag_delta() * k;
        eye.push(l, size, [d.x, d.y]);
    }
    if a.double_clicked() && i == 0 {
        (eye.zoom, eye.at) = (1.0, [0.5, 0.5]);
    }
    if let Some(p) = a.hover_pos() {
        let turned = ui.input(|i| i.smooth_scroll_delta().y);
        if turned != 0.0 {
            let at = (p - field.min) * k;
            eye.magnify(l, size, [at.x, at.y], (turned / 160.0).exp());
        }
    }
    let icon = if i > 0 { egui::CursorIcon::Crosshair } else { egui::CursorIcon::Grab };
    a.clone().on_hover_cursor(icon);
}

fn legend(ui: &Ui, r: Rect, left: f32) {
    let p = ui.painter();
    let both = [("OpenGL", OPENGL), ("DirectX", DIRECTX)].map(|(word, ink)| (word, ink, galley(p, word, text(), MID).size().x));
    // Both or none
    if both.iter().map(|b| b.2 + 23.0).sum::<f32>() + left > r.width() {
        return;
    }
    let mut x = r.right() - 9.0;
    for (word, ink, wide) in both {
        write(p, pos2(x, r.center().y), Align::Max, word, text(), MID);
        x -= wide + 7.0;
        p.rect_filled(Rect::from_center_size(pos2(x - 2.0, r.center().y), vec2(8.0, 8.0)), 0.0, ink);
        x -= 16.0;
    }
}

fn tools(desk: &mut Desk, ui: &mut Ui, r: Rect) {
    let mut ui = ui.new_child(UiBuilder::new().id_salt("tools").max_rect(r));
    let ui = &mut ui;
    let y = r.center().y;
    let mut x = r.left() + 9.0;
    let paints = [Paint::Colours, Paint::Green, Paint::Heat];
    let mut group = |ui: &mut Ui, what: &str, names: &[&str], on: usize| {
        let hit = switch(ui, what, pos2(x, y), None, names, Some(on));
        x += switch_width(ui, names) + 14.0;
        hit
    };
    let on = paints.iter().position(|p| *p == desk.stage.paint).unwrap_or(0);
    if let Some(i) = group(ui, "Picture", &["Map", "Green", "Evidence"], on) {
        desk.stage.paint = paints[i];
    }
    let eye = &mut desk.stage.eye;
    if let Some(i) = group(ui, "Surface", &["Tile", "Ball"], eye.ball as usize) {
        eye.ball = i == 1;
    }
    if let Some(i) = group(ui, "Copies", &["Once", "Repeated"], eye.repeat as usize) {
        (eye.repeat, eye.zoom, eye.at) = (i == 1, 1.0, [0.5, 0.5]);
    }
    if eye.zoom > 1.0 {
        let b = Rect::from_min_size(pos2(x, y - 10.0), vec2(74.0, 20.0));
        if button(ui, b, "Show all", true).on_hover_text("Double click on the map").clicked() {
            (eye.zoom, eye.at) = (1.0, [0.5, 0.5]);
        }
        x += 84.0;
    }
    let hint = "Drag the light. The wheel magnifies.";
    if r.right() - x > galley(ui.painter(), hint, text(), LOW).size().x + 20.0 {
        write(ui.painter(), pos2(r.right() - 9.0, y), Align::Max, hint, text(), LOW);
    }
    strip(ui, 0.0, Sense::hover());
}
