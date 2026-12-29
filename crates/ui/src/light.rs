//! Draws a normal map as a surface with a light over it, the way an engine would.

use crate::theme::{colour, mix};
use crate::work::Tiles;
use egui::{Color32, ColorImage};
use normalwright_engine::signal::Packing;
use normalwright_engine::{Convention, Picture};
use rayon::prelude::*;

/// Longest side that is kept for the screen
const KEPT: usize = 2048;

struct Level {
    w: usize,
    h: usize,
    px: Vec<[u16; 4]>,
}

/// A map in several sizes, each half of the one before
pub struct Look {
    pub w: usize,
    pub h: usize,
    levels: Vec<Level>,
    packing: Packing,
    /// Columns, edge and numbers of the evidence
    tiles: Tiles,
}

impl Look {
    pub fn new(pic: &Picture, packing: Packing) -> Self {
        let f = pic.w.max(pic.h).div_ceil(KEPT);
        let (w, h) = (pic.w.div_ceil(f), pic.h.div_ceil(f));
        let from = |c: usize| match (pic.channels, c) {
            (1 | 2, 0..3) => Some(0),
            (2, 3) => Some(1),
            (3, 3) => None,
            (4, c) | (3, c) => Some(c),
            _ => None,
        };
        let point = |x: usize, y: usize| {
            let (x1, y1) = (((x + 1) * f).min(pic.w), ((y + 1) * f).min(pic.h));
            std::array::from_fn(|c| {
                let Some(c) = from(c) else { return u16::MAX };
                let (mut sum, mut n) = (0.0, 0.0);
                for v in y * f..y1 {
                    for u in x * f..x1 {
                        sum += pic.part(u, v, c);
                        n += 1.0;
                    }
                }
                (sum / n * 65_535.0 + 0.5) as u16
            })
        };
        let px = (0..h).into_par_iter().flat_map_iter(|y| (0..w).map(move |x| point(x, y))).collect();
        let mut levels = vec![Level { w, h, px }];
        while let Some(l) = levels.last().filter(|l| l.w.min(l.h) > 8) {
            let (w, h) = (l.w / 2, l.h / 2);
            let half = |x: usize, y: usize| {
                std::array::from_fn(|c| {
                    let at = |dx: usize, dy: usize| l.px[(2 * y + dy) * l.w + 2 * x + dx][c] as u32;
                    ((at(0, 0) + at(1, 0) + at(0, 1) + at(1, 1) + 2) / 4) as u16
                })
            };
            let px = (0..w * h).map(|i| half(i % w, i / w)).collect();
            levels.push(Level { w, h, px });
        }
        Self { w: pic.w, h: pic.h, levels, packing, tiles: Tiles::default() }
    }

    pub fn with(mut self, tiles: Tiles) -> Self {
        self.tiles = tiles;
        self
    }

    /// The size where one point of the map is about one point of the screen. `shown` is how many
    /// points of the map fall on one of the screen.
    fn level(&self, shown: f32) -> &Level {
        let first = self.w as f32 / self.levels[0].w as f32;
        let k = (shown / first).max(1.0).log2().round() as usize;
        &self.levels[k.min(self.levels.len() - 1)]
    }

    fn vector(&self, p: [f32; 4], up: f32) -> [f32; 3] {
        let part = |v: f32| 2.0 * v - 1.0;
        let (x, y) = (part(if self.packing == Packing::AlphaGreen { p[3] } else { p[0] }), part(p[1]) * up);
        let z = if self.packing == Packing::Xyz { part(p[2]) } else { (1.0 - x * x - y * y).max(0.0).sqrt() };
        normal([x, y, z])
    }
}

impl Level {
    /// Between four neighbours. The picture repeats.
    fn at(&self, u: f32, v: f32) -> [f32; 4] {
        let (x, y) = (u * self.w as f32 - 0.5, v * self.h as f32 - 0.5);
        let (fx, fy) = (x - x.floor(), y - y.floor());
        let wrap = |a: f32, n: usize| (a as i64).rem_euclid(n as i64) as usize;
        let (x0, x1) = (wrap(x.floor(), self.w), wrap(x.floor() + 1.0, self.w));
        let (y0, y1) = (wrap(y.floor(), self.h) * self.w, wrap(y.floor() + 1.0, self.h) * self.w);
        let (a, b, c, d) = (self.px[y0 + x0], self.px[y0 + x1], self.px[y1 + x0], self.px[y1 + x1]);
        std::array::from_fn(|i| {
            let [a, b, c, d] = [a[i], b[i], c[i], d[i]].map(|v| v as f32);
            ((a + (b - a) * fx) * (1.0 - fy) + (c + (d - c) * fx) * fy) / 65_535.0
        })
    }

    fn nearest(&self, u: f32, v: f32) -> [f32; 4] {
        let at = |a: f32, n: usize| ((a.rem_euclid(1.0) * n as f32) as usize).min(n - 1);
        self.px[at(v, self.h) * self.w + at(u, self.w)].map(|v| v as f32 / 65_535.0)
    }
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn normal(v: [f32; 3]) -> [f32; 3] {
    let l = dot(v, v).sqrt().max(1e-6);
    v.map(|a| a / l)
}

/// Where somebody looks from, the same for all three pictures
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Eye {
    /// 1 shows all of it
    pub zoom: f32,
    /// The part of what is shown that is in the middle, from 0 to 1
    pub at: [f32; 2],
    /// Four copies next to each other
    pub repeat: bool,
    pub ball: bool,
    /// Place of the light from -1 to 1, up is positive
    pub light: [f32; 2],
}

impl Default for Eye {
    fn default() -> Self {
        Self { zoom: 1.0, at: [0.5, 0.5], repeat: false, ball: false, light: [-0.45, 0.6] }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Paint {
    Colours,
    Green,
    Heat,
    /// Lit in an engine that expects this, with green turned around or not
    Lit(Convention, bool),
}

/// What of the map is where on the screen
#[derive(Clone, Copy)]
pub struct Frame {
    size: [f32; 2],
    field: [f32; 2],
    /// Points of the screen for one of the map
    pub scale: f32,
    at: [f32; 2],
}

impl Eye {
    pub fn frame(&self, l: &Look, size: [usize; 2]) -> Frame {
        let n = if self.repeat { 2.0 } else { 1.0 };
        let (size, field) = (size.map(|v| v as f32), [n * l.w as f32, n * l.h as f32]);
        let scale = (size[0] / field[0]).min(size[1] / field[1]) * self.zoom;
        Frame { size, field, scale, at: self.at }
    }

    /// Makes it larger around a point of the screen, which stays where it is.
    pub fn magnify(&mut self, l: &Look, size: [usize; 2], point: [f32; 2], times: f32) {
        let before = self.frame(l, size).map_at(point);
        let most = (32.0 * l.w.max(l.h) as f32 / size[0].max(1) as f32).max(8.0);
        self.zoom = (self.zoom * times).clamp(1.0, most);
        let after = self.frame(l, size).map_at(point);
        let f = self.frame(l, size);
        for i in 0..2 {
            self.at[i] += (before[i] - after[i]) / f.field[i];
        }
        self.stay(l, size);
    }

    pub fn push(&mut self, l: &Look, size: [usize; 2], by: [f32; 2]) {
        let f = self.frame(l, size);
        for i in 0..2 {
            self.at[i] -= by[i] / f.scale / f.field[i];
        }
        self.stay(l, size);
    }

    /// Nothing next to the map is shown while there is something of it to show.
    fn stay(&mut self, l: &Look, size: [usize; 2]) {
        let f = self.frame(l, size);
        for i in 0..2 {
            let half = 0.5 * f.size[i] / f.scale / f.field[i];
            self.at[i] = if half >= 0.5 { 0.5 } else { self.at[i].clamp(half, 1.0 - half) };
        }
    }
}

impl Frame {
    pub fn map_at(&self, p: [f32; 2]) -> [f32; 2] {
        std::array::from_fn(|i| self.at[i] * self.field[i] + (p[i] - 0.5 * self.size[i]) / self.scale)
    }

    fn holds(&self, p: [f32; 2]) -> bool {
        (0..2).all(|i| p[i] >= 0.0 && p[i] < self.field[i])
    }
}

/// The colour of a surface point. `n` is where it faces, `at` where it is, both with z to the eye.
fn shade(n: [f32; 3], at: [f32; 3], light: [f32; 3]) -> [f32; 3] {
    let way = [light[0] - at[0], light[1] - at[1], light[2] - at[2]];
    let far = dot(way, way);
    let l = normal(way);
    let half = normal([l[0], l[1], l[2] + 1.0]);
    let lit = dot(n, l).max(0.0) * 1.75 / (0.75 + 0.55 * far);
    let shine = if lit > 0.0 { dot(n, half).max(0.0).powi(40) * 0.22 } else { 0.0 };
    let sky = 0.035 + 0.03 * (0.5 + 0.5 * n[1]);
    [0.50, 0.485, 0.465].map(|c| c * (lit + sky) + shine)
}

fn screen(c: [f32; 3]) -> Color32 {
    // Bright places get softer instead of white.
    let [r, g, b] = c.map(|v| (((v / (1.0 + 0.35 * v)).max(0.0).powf(1.0 / 2.2)) * 255.0 + 0.5) as u8);
    Color32::from_rgb(r, g, b)
}

/// The light on a tile hangs over it, so that its place can be seen.
const HEIGHT: f32 = 0.6;
/// Part of the picture that the ball fills
pub const BALL: f32 = 0.92;

pub fn draw(l: &Look, eye: &Eye, paint: Paint, size: [usize; 2], outside: Color32) -> ColorImage {
    let f = eye.frame(l, size);
    let half = 0.5 * size[0].min(size[1]) as f32;
    let middle = [0.5 * size[0] as f32, 0.5 * size[1] as f32];
    let ball = eye.ball && matches!(paint, Paint::Lit(..));
    let up = |needs: Convention, turned: bool| if (needs == Convention::OpenGl) != turned { 1.0 } else { -1.0 };
    let flat = l.level(1.0 / f.scale);
    // On the ball the map goes around half of it from left to right.
    let copies = if eye.repeat { 2.0 } else { 1.0 };
    let round = l.level(2.0 * copies * l.w as f32 / (std::f32::consts::PI * half * BALL).max(1.0));
    let point = |x: usize, y: usize| {
        let p = [x as f32 + 0.5, y as f32 + 0.5];
        let on = [(p[0] - middle[0]) / half, (middle[1] - p[1]) / half];
        if ball {
            let Paint::Lit(needs, turned) = paint else { return outside };
            let [bx, by] = on.map(|v| v / BALL);
            let r2 = bx * bx + by * by;
            if r2 >= 1.0 {
                return outside;
            }
            let bz = (1.0 - r2).sqrt();
            let (lon, lat) = (bx.atan2(bz), by.asin());
            let u = copies * (0.5 + lon / std::f32::consts::PI);
            let v = copies * (0.5 - lat / std::f32::consts::PI) * l.w as f32 / l.h as f32;
            let n = l.vector(round.at(u, v), up(needs, turned));
            let ground = [bx, by, bz];
            let side = [lon.cos(), 0.0, -lon.sin()];
            let above = [ground[1] * side[2], ground[2] * side[0] - ground[0] * side[2], -ground[1] * side[0]];
            let n = normal(std::array::from_fn(|i| side[i] * n[0] + above[i] * n[1] + ground[i] * n[2]));
            let light = [1.7 * eye.light[0], 1.7 * eye.light[1], 1.5];
            let c = screen(shade(n, ground, light));
            // A soft edge of one point
            let edge = ((1.0 - r2.sqrt()) * half * BALL).clamp(0.0, 1.0);
            return mix(outside, c, edge);
        }
        let m = f.map_at(p);
        if !f.holds(m) {
            return outside;
        }
        let (u, v) = (m[0] / l.w as f32, m[1] / l.h as f32);
        let c = if f.scale > 3.0 { flat.nearest(u, v) } else { flat.at(u, v) };
        let grey = |v: f32| Color32::from_gray((v * 255.0 + 0.5) as u8);
        match paint {
            Paint::Colours => {
                let [r, g, b, _] = c.map(|v| (v * 255.0 + 0.5) as u8);
                Color32::from_rgb(r, g, b)
            }
            Paint::Green => grey(c[1]),
            Paint::Heat => {
                let dim = grey(0.06 + 0.34 * (c[0] + c[1]) / 2.0);
                let (cols, edge, tiles) = &l.tiles;
                let edge = (*edge).max(1) as f32;
                let [tx, ty] = [m[0].rem_euclid(l.w as f32) / edge, m[1].rem_euclid(l.h as f32) / edge];
                let v = tiles.get(ty as usize * cols + (tx as usize).min(cols.saturating_sub(1))).copied().unwrap_or(f32::NAN);
                // Thin lines between tiles that are large enough for it
                let line = edge * f.scale > 9.0 && [tx, ty].iter().any(|t| t.fract() * edge * f.scale < 1.0);
                if v.is_nan() || line {
                    return dim;
                }
                mix(dim, colour(if v > 0.0 { Convention::OpenGl } else { Convention::DirectX }), 0.1 + 0.5 * v.abs().min(1.0))
            }
            Paint::Lit(needs, turned) => screen(shade(l.vector(c, up(needs, turned)), [on[0], on[1], 0.0], [eye.light[0], eye.light[1], HEIGHT])),
        }
    };
    let pixels = (0..size[1]).into_par_iter().flat_map_iter(|y| (0..size[0]).map(move |x| point(x, y))).collect();
    ColorImage::new(size, pixels)
}

#[cfg(test)]
mod tests {
    use super::*;
    use normalwright_sample::made;

    fn look(png: &[u8]) -> Look {
        Look::new(&normalwright_engine::picture::read(png, "a.png").unwrap(), Packing::Xyz)
    }

    fn bright(c: &ColorImage) -> f64 {
        c.pixels.iter().map(|p| p.r() as f64).sum::<f64>() / c.pixels.len() as f64
    }

    #[test]
    fn a_map_looks_the_same_in_its_own_engine() {
        let v = made("dents", 256, 256, 3);
        let (gl, dx) = (look(&v.png8()), look(&v.directx().png8()));
        for ball in [false, true] {
            let eye = Eye { ball, ..Eye::default() };
            let show = |l: &Look, c, t| draw(l, &eye, Paint::Lit(c, t), [128, 128], Color32::BLACK);
            let right = show(&gl, Convention::OpenGl, false);
            for other in [show(&dx, Convention::DirectX, false), show(&dx, Convention::OpenGl, true), show(&gl, Convention::DirectX, true)] {
                assert!(right.pixels.iter().zip(&other.pixels).all(|(a, b)| a.r().abs_diff(b.r()) < 3));
            }
            let wrong = show(&dx, Convention::OpenGl, false);
            assert!(right.pixels.iter().zip(&wrong.pixels).any(|(a, b)| a.r().abs_diff(b.r()) > 40));
        }
    }

    #[test]
    fn slopes_that_face_the_light_are_bright() {
        // Everything leans up in OpenGL.
        let lean = normalwright_sample::png(64, 64, png_rgb(), png_eight(), &[128, 200, 230].repeat(64 * 64));
        let l = look(&lean);
        let eye = |y: f32| Eye { light: [0.0, y], ..Eye::default() };
        let show = |y: f32| bright(&draw(&l, &eye(y), Paint::Lit(Convention::OpenGl, false), [64, 64], Color32::BLACK));
        assert!(show(1.0) > show(-1.0) + 20.0, "{} {}", show(1.0), show(-1.0));
    }

    fn png_rgb() -> normalwright_sample::ColorType {
        normalwright_sample::ColorType::Rgb
    }

    fn png_eight() -> normalwright_sample::BitDepth {
        normalwright_sample::BitDepth::Eight
    }

    #[test]
    fn zooming_keeps_the_point_under_the_mouse() {
        let l = look(&made("rock", 512, 256, 1).png8());
        let mut e = Eye::default();
        let (size, p) = ([400, 300], [250.0, 140.0]);
        let before = e.frame(&l, size).map_at(p);
        e.magnify(&l, size, p, 4.0);
        let after = e.frame(&l, size).map_at(p);
        assert!((before[0] - after[0]).abs() < 0.5 && (before[1] - after[1]).abs() < 0.5, "{before:?} {after:?}");
        e.magnify(&l, size, p, 0.001);
        assert_eq!((e.zoom, e.at), (1.0, [0.5, 0.5]));
    }
}
