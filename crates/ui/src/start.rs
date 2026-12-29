//! What the window shows before anything is open.

use crate::desk::Desk;
use crate::light::{Eye, Look, Paint, draw};
use crate::theme::*;
use crate::widgets::{button, write};
use egui::{Align, Color32, Rect, Stroke, StrokeKind, TextureHandle, TextureOptions, Ui, pos2, vec2};
use normalwright_engine::signal::Packing;
use normalwright_engine::{Convention, picture};

/// The same map in an engine that fits it, and in one that does not
pub struct Pair([TextureHandle; 2]);

/// Size of one of them on the screen
const EDGE: f32 = 208.0;

impl Pair {
    fn new(ui: &Ui) -> Self {
        let v = normalwright_sample::made("cobbles", 384, 384, 5);
        let pic = picture::read(&v.png8(), "example.png").expect("a picture that was just made");
        let l = Look::new(&pic, Packing::Xyz);
        let edge = (EDGE * ui.pixels_per_point()).round() as usize;
        let eye = Eye { light: [-0.35, 1.0], ..Eye::default() };
        Self([false, true].map(|turned| {
            let image = draw(&l, &eye, Paint::Lit(Convention::OpenGl, turned), [edge, edge], G1);
            ui.ctx().load_texture("start", image, TextureOptions::LINEAR)
        }))
    }
}

pub fn show(desk: &mut Desk, ui: &mut Ui, r: Rect) {
    let pair = desk.pair.get_or_insert_with(|| Pair::new(ui));
    let p = ui.painter();
    p.rect_filled(r, 0.0, G1);
    let c = r.center() + vec2(0.0, 46.0);
    for (i, word, ink) in [(0, "The right way round", GOOD), (1, "The wrong way round", BAD)] {
        let m = c + vec2((i as f32 - 0.5) * (EDGE + 14.0), -168.0);
        let all = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        p.image(pair.0[i].id(), Rect::from_center_size(m, vec2(EDGE, EDGE)), all, Color32::WHITE);
        write(p, m + vec2(0.0, EDGE / 2.0 + 15.0), Align::Center, word, medium(), ink);
    }
    write(p, c, Align::Center, "Which of your normal maps are the wrong way round?", egui::FontId::new(22.0, medium().family), INK);
    write(
        p,
        c + vec2(0.0, 26.0),
        Align::Center,
        "Drop a project folder, pictures or glTF models here. The pixels say whether a map is OpenGL or DirectX.",
        text(),
        MID,
    );
    write(p, c + vec2(0.0, 44.0), Align::Center, "Your files are never changed. Corrected copies go into another folder.", text(), MID);
    let y = c.y + 82.0;
    let mut hit = None;
    let labels = ["Open folder…", "Open files…", "Try the example"];
    let mut x = c.x - 0.5 * (3.0 * 126.0 + 2.0 * 8.0);
    for (i, l) in labels.iter().enumerate() {
        if button(ui, Rect::from_min_size(pos2(x, y - 13.0), vec2(126.0, 26.0)), l, true).clicked() {
            hit = Some(i);
        }
        x += 134.0;
    }
    match hit {
        Some(0) => desk.ask_folder(),
        Some(1) => desk.ask_files(),
        Some(_) => desk.example(),
        None => {}
    }
    ui.painter().rect_stroke(r.shrink(14.0), 0.0, Stroke::new(1.0, Color32::from_gray(0x33)), StrokeKind::Inside);
}
