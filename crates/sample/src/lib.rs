//! Made-up surfaces with exact normal maps. The slopes come from the height itself and not from
//! neighbouring pixels, so the right answer is known for every pixel and does not depend on the way
//! the program measures.
#![forbid(unsafe_code)]

pub mod example;

pub use png::{BitDepth, ColorType};
use std::f64::consts::{PI, TAU};

/// Height of a surface at a place. Both run from 0 to 1, to the right and up, and start again after.
pub type Height = Box<dyn Fn(f64, f64) -> f64 + Send + Sync>;

fn hash(x: i64, y: i64, seed: u64) -> f64 {
    let mut h = (x as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ (y as u64).wrapping_mul(0xc2b2_ae3d_27d4_eb4f) ^ seed.wrapping_mul(0x1656_67b1_9e37_79f9);
    h = (h ^ (h >> 31)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    h = (h ^ (h >> 29)).wrapping_mul(0x94d0_49bb_1331_11eb);
    ((h ^ (h >> 32)) >> 11) as f64 / (1u64 << 53) as f64
}

/// Without a corner, also in its second slope
fn ease(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

/// Soft noise that repeats after `n` by `m` cells, from 0 to 1
fn noise(u: f64, v: f64, n: i64, m: i64, seed: u64) -> f64 {
    let (x, y) = (u * n as f64, v * m as f64);
    let (i, j) = (x.floor() as i64, y.floor() as i64);
    let (a, b) = (ease(x - i as f64), ease(y - j as f64));
    let at = |di: i64, dj: i64| hash((i + di).rem_euclid(n), (j + dj).rem_euclid(m), seed);
    (at(0, 0) * (1.0 - a) + at(1, 0) * a) * (1.0 - b) + (at(0, 1) * (1.0 - a) + at(1, 1) * a) * b
}

fn cloud(u: f64, v: f64, n: i64, m: i64, seed: u64) -> f64 {
    (0..5u32).map(|k| noise(u, v, n << k, m << k, seed + k as u64) / (1u32 << k) as f64).sum::<f64>() / 1.94
}

/// Distance to the closest and the second closest point of a scattered grid, in cells
fn cells(u: f64, v: f64, n: i64, wild: f64, seed: u64) -> (f64, f64, f64) {
    let (x, y) = (u * n as f64, v * n as f64);
    let (i, j) = (x.floor() as i64, y.floor() as i64);
    let (mut a, mut b, mut id) = (9.0f64, 9.0f64, 0.0);
    for dj in -2..=2 {
        for di in -2..=2 {
            let (ci, cj) = ((i + di).rem_euclid(n), (j + dj).rem_euclid(n));
            let px = (i + di) as f64 + 0.5 + wild * (hash(ci, cj, seed) - 0.5);
            let py = (j + dj) as f64 + 0.5 + wild * (hash(ci, cj, seed + 1) - 0.5);
            let d = (x - px).hypot(y - py);
            if d < a {
                (b, a, id) = (a, d, hash(ci, cj, seed + 2));
            } else if d < b {
                b = d;
            }
        }
    }
    (a, b, id)
}

/// Names of all surfaces that [`surface`] knows
pub const SURFACES: [&str; 14] =
    ["cobbles", "bricks", "scales", "weave", "rivets", "sand", "rock", "hexagons", "dents", "bark", "scratches", "planks", "grooves", "waves"];

/// Surfaces of which nobody can tell the convention, because they only change in one direction
pub const STRAIGHT: [&str; 1] = ["grooves"];

/// How strong each of them looks right
pub fn strength(name: &str) -> f64 {
    match name {
        "cobbles" | "rock" | "dents" => 0.09,
        "bricks" | "planks" | "hexagons" => 0.05,
        "scales" => 0.1,
        "sand" | "waves" => 0.05,
        "weave" => 0.022,
        "scratches" => 0.02,
        _ => 0.06,
    }
}

pub fn surface(name: &str, seed: u64) -> Height {
    match name {
        "cobbles" => Box::new(move |u, v| {
            let (a, b, id) = cells(u, v, 7, 0.75, seed);
            let stone = ease((b - a) * 1.9);
            stone * (0.75 + 0.25 * id) - 0.18 * a * a + 0.05 * cloud(u, v, 24, 24, seed + 5)
        }),
        "bricks" => Box::new(move |u, v| {
            let row = (v * 10.0).floor();
            let x = u * 5.0 + 0.5 * row.rem_euclid(2.0);
            let (fx, fy) = (x - x.floor(), v * 10.0 - row);
            let edge = |t: f64, w: f64| ease(t / w) * ease((1.0 - t) / w);
            let id = hash((x.floor() as i64).rem_euclid(5), row as i64, seed);
            let lean = (id - 0.5) * 0.25 * (fx - 0.5) + (hash(row as i64, x.floor() as i64 % 5, seed + 3) - 0.5) * 0.2 * (fy - 0.5);
            edge(fx, 0.09) * edge(fy, 0.18) * (0.85 + 0.15 * id + lean) + 0.12 * cloud(u, v, 16, 16, seed + 9)
        }),
        "scales" => Box::new(move |u, v| {
            // Rows of round scales, each row over the one below it
            let mut top: f64 = 0.0;
            for k in 0..3 {
                let y = v * 12.0 + k as f64;
                let row = y.floor();
                let x = u * 8.0 + 0.5 * row.rem_euclid(2.0);
                let (fx, fy) = (x - x.floor() - 0.5, y - row + (2 - k) as f64 - 1.4);
                let d = (fx * 1.7).hypot(fy * 0.75);
                top = top.max(ease((1.0 - d) * 1.6) * (0.55 + 0.2 * (1.0 - fy)));
            }
            top + 0.02 * cloud(u, v, 32, 32, seed)
        }),
        "weave" => Box::new(move |u, v| {
            let n = 24.0;
            let (x, y) = (u * n, v * n);
            let over = (x.floor() + y.floor()).rem_euclid(2.0) < 1.0;
            let (fx, fy) = (x - x.floor(), y - y.floor());
            let bow = |along: f64, across: f64| (PI * along).sin().max(0.0) * (PI * across).sin().max(0.0).sqrt();
            let (a, b) = (bow(fx, fy), bow(fy, fx));
            (if over { a } else { b }) + 0.05 * noise(u, v, 96, 96, seed)
        }),
        "rivets" => Box::new(move |u, v| {
            let (px, py) = ((u * 2.0).fract() - 0.5, (v * 2.0).fract() - 0.5);
            let plate = ease((0.5 - px.abs()) * 22.0) * ease((0.5 - py.abs()) * 22.0);
            let mut h = 0.5 * plate + 0.03 * cloud(u, v, 8, 8, seed);
            for i in -3..=3i32 {
                for j in -3..=3i32 {
                    if i.abs() == 3 || j.abs() == 3 {
                        let d = (px - i as f64 * 0.135).hypot(py - j as f64 * 0.135) / 0.032;
                        if d < 1.0 {
                            h += 0.5 * (1.0 - d * d).powf(1.5);
                        }
                    }
                }
            }
            let d = px.hypot(py) / 0.25;
            h + if d < 1.0 { 0.35 * ease((1.0 - d) * 3.0) } else { 0.0 }
        }),
        "sand" => Box::new(move |u, v| {
            let bend = 0.06 * cloud(u, v, 3, 3, seed);
            0.6 * (0.5 + 0.5 * (TAU * (14.0 * (v + bend) + u * 2.0)).sin()).powf(1.4) + 0.12 * cloud(u, v, 40, 40, seed + 2)
        }),
        "rock" => Box::new(move |u, v| {
            let ridge = |n: i64, s: u64| 1.0 - (2.0 * cloud(u, v, n, n, s) - 1.0).abs();
            0.8 * cloud(u, v, 5, 5, seed) + 0.35 * ridge(9, seed + 7).powi(2)
        }),
        "hexagons" => Box::new(move |u, v| {
            // Two grids of points, the closest one is the middle of the tile
            let (x, y) = (u * 6.0, v * 10.0);
            let s = 0.5 * 3f64.sqrt() * 10.0 / 6.0 / 1.443_375_672_974_064_5;
            let near = |ox: f64, oy: f64| {
                let (dx, dy) = ((x + ox - (x + ox).round()), (y / 2.0 + oy - (y / 2.0 + oy).round()) * 2.0 * 0.866);
                let (ax, ay) = (dx.abs(), dy.abs() * s);
                0.5 - ax.max(0.5 * ax + 0.866 * ay)
            };
            let d = near(0.0, 0.0).max(near(0.5, 0.5));
            ease(d * 14.0) + 0.04 * cloud(u, v, 20, 20, seed)
        }),
        "dents" => Box::new(move |u, v| {
            let (a, _, id) = cells(u, v, 6, 0.6, seed);
            -0.6 * (0.4 + 0.6 * id) * ease(1.0 - a * 2.1) + 0.05 * cloud(u, v, 10, 10, seed)
        }),
        "bark" => Box::new(move |u, v| {
            let bend = 0.05 * cloud(u, v, 4, 4, seed);
            let c = cloud(u + bend, v, 18, 4, seed + 1);
            1.0 - (2.0 * c - 1.0).abs() * 1.6
        }),
        "scratches" => Box::new(move |u, v| {
            let mut h = 0.15 * cloud(u, v, 6, 6, seed);
            for k in 0..60 {
                let r = |n: i64| hash(k, n, seed);
                let (sin, cos) = (TAU * r(0)).sin_cos();
                let wrap = |t: f64| t - t.round();
                let (dx, dy) = (wrap(u - r(1)), wrap(v - r(2)));
                let (along, across) = (dx * cos + dy * sin, dy * cos - dx * sin);
                let length = 0.08 + 0.3 * r(3);
                if along.abs() < length && across.abs() < 0.004 {
                    h -= 0.4 * ease(1.0 - across.abs() / 0.004) * ease((length - along.abs()) * 20.0);
                }
            }
            h
        }),
        "planks" => Box::new(move |u, v| {
            let x = u * 6.0;
            let (i, f) = (x.floor() as i64, x - x.floor());
            let knot = 0.03 * noise(u, v + hash(i, 0, seed), 12, 6, seed);
            let grain = noise(u + knot, v + hash(i, 1, seed), 90, 3, seed + 4);
            ease(f * 14.0) * ease((1.0 - f) * 14.0) * (0.8 + 0.2 * hash(i, 2, seed)) + 0.12 * grain
        }),
        "grooves" => Box::new(|u, _| 0.5 + 0.5 * (TAU * 12.0 * u).sin()),
        _ => Box::new(|u, v| 0.5 + 0.25 * (TAU * 5.0 * u).sin() * (TAU * 4.0 * v).cos() + 0.25 * (TAU * (3.0 * u + 4.0 * v)).sin()),
    }
}

/// Vectors of a picture, from the top row on, as OpenGL has them: right, up and out
#[derive(Clone)]
pub struct Vectors {
    pub w: usize,
    pub h: usize,
    pub v: Vec<[f64; 3]>,
}

fn unit(v: [f64; 3]) -> [f64; 3] {
    let l = v.iter().map(|v| v * v).sum::<f64>().sqrt().max(1e-12);
    v.map(|v| v / l)
}

/// `strength` is the height of the surface as a part of its width.
pub fn vectors(w: usize, h: usize, strength: f64, height: &Height) -> Vectors {
    let mut out = vec![[0.0; 3]; w * h];
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).min(8);
    std::thread::scope(|s| {
        for (n, part) in out.chunks_mut(w * h.div_ceil(threads)).enumerate() {
            s.spawn(move || {
                for (i, o) in part.iter_mut().enumerate() {
                    let (x, y) = (i % w, i / w + n * h.div_ceil(threads));
                    let (u, v) = ((x as f64 + 0.5) / w as f64, 1.0 - (y as f64 + 0.5) / h as f64);
                    // Half a pixel to each side: the slope that a camera with these pixels would see
                    let (du, dv) = (0.5 / w as f64, 0.5 / h as f64);
                    let right = (height(u + du, v) - height(u - du, v)) / (2.0 * du);
                    let up = (height(u, v + dv) - height(u, v - dv)) / (2.0 * dv);
                    *o = unit([-strength * right, -strength * up, 1.0]);
                }
            });
        }
    });
    Vectors { w, h, v: out }
}

pub fn made(name: &str, w: usize, h: usize, seed: u64) -> Vectors {
    vectors(w, h, strength(name), &surface(name, seed))
}

impl Vectors {
    /// As DirectX has them
    pub fn directx(mut self) -> Self {
        self.v.iter_mut().for_each(|v| v[1] = -v[1]);
        self
    }

    pub fn both_flipped(mut self) -> Self {
        self.v.iter_mut().for_each(|v| (v[0], v[1]) = (-v[0], -v[1]));
        self
    }

    /// The same grain on every vector, as scans have it. 0.02 is a little, 0.1 a lot.
    pub fn grainy(mut self, much: f64, seed: u64) -> Self {
        for (i, v) in self.v.iter_mut().enumerate() {
            let r = |k: i64| {
                let (a, b) = (hash(i as i64, k, seed).max(1e-12), hash(i as i64, k + 50, seed));
                (-2.0 * a.ln()).sqrt() * (TAU * b).cos()
            };
            *v = unit([v[0] + much * r(0), v[1] + much * r(1), v[2]]);
        }
        self
    }

    /// Broad leaning that belongs to no surface, as baking on a coarse model leaves it
    pub fn baked(mut self, much: f64, seed: u64) -> Self {
        let (w, h) = (self.w, self.h);
        for (i, v) in self.v.iter_mut().enumerate() {
            let (a, b) = ((i % w) as f64 / w as f64, (i / w) as f64 / h as f64);
            let lean = |s: u64| much * 2.0 * (noise(a, b, 5, 5, seed + s) - 0.5);
            *v = unit([v[0] / v[2] + lean(0), v[1] / v[2] + lean(9), 1.0]);
        }
        self
    }

    /// Turned islands on an empty ground, as the texture of a model has them
    pub fn atlas(self, black: bool, seed: u64) -> (Self, Vec<bool>) {
        let (w, h) = (self.w, self.h);
        let mut out = vec![[0.0, 0.0, 1.0]; w * h];
        let mut filled = vec![false; w * h];
        for k in 0..9i64 {
            let r = |n: i64| hash(k, n, seed);
            let (cx, cy) = (((k % 3) as f64 + 0.5) / 3.0 * w as f64, ((k / 3) as f64 + 0.5) / 3.0 * h as f64);
            let (rx, ry) = (w as f64 * (0.1 + 0.045 * r(0)), h as f64 * (0.1 + 0.045 * r(1)));
            // Quarter turns keep the pixels where they are, so the vectors stay exact.
            let turn = (r(2) * 4.0) as usize;
            for y in 0..h {
                for x in 0..w {
                    let (dx, dy) = (x as f64 - cx, y as f64 - cy);
                    if (dx / rx).powi(4) + (dy / ry).powi(4) > 1.0 {
                        continue;
                    }
                    let (dx, dy) = (dx as i64, dy as i64);
                    let (sx, sy) = [(dx, dy), (dy, -dx), (-dx, -dy), (-dy, dx)][turn];
                    let at = |c: f64, d: i64, n: usize| (c as i64 + d).rem_euclid(n as i64) as usize;
                    let v = self.v[at(cy, sy, h) * w + at(cx, sx, w)];
                    // The picture was turned, so its vectors turn with it. Up is minus the row.
                    let (a, b) = [(v[0], v[1]), (v[1], -v[0]), (-v[0], -v[1]), (-v[1], v[0])][turn];
                    out[y * w + x] = [a, b, v[2]];
                    filled[y * w + x] = true;
                }
            }
        }
        if black {
            for (v, f) in out.iter_mut().zip(&filled) {
                if !f {
                    *v = [-1.0; 3];
                }
            }
        }
        (Self { w, h, v: out }, filled)
    }

    pub fn rgb8(&self) -> Vec<u8> {
        self.v.iter().flat_map(|v| v.map(|v| ((v + 1.0) * 127.5).round() as u8)).collect()
    }

    pub fn rgb16(&self) -> Vec<u16> {
        self.v.iter().flat_map(|v| v.map(|v| ((v + 1.0) * 32_767.5).round() as u16)).collect()
    }

    pub fn png8(&self) -> Vec<u8> {
        png(self.w, self.h, png::ColorType::Rgb, png::BitDepth::Eight, &self.rgb8())
    }

    pub fn png16(&self) -> Vec<u8> {
        let data: Vec<u8> = self.rgb16().iter().flat_map(|v| v.to_be_bytes()).collect();
        png(self.w, self.h, png::ColorType::Rgb, png::BitDepth::Sixteen, &data)
    }

    pub fn jpeg(&self, quality: u8) -> Vec<u8> {
        jpeg(self.w, self.h, &self.rgb8(), quality)
    }

    /// Uncompressed, or packed in runs
    pub fn tga(&self, packed: bool) -> Vec<u8> {
        let mut out = vec![0, 0, if packed { 10 } else { 2 }, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        out.extend((self.w as u16).to_le_bytes());
        out.extend((self.h as u16).to_le_bytes());
        // 24 bits, the first row at the bottom, as most programs write it
        out.extend([24, 0]);
        let rgb = self.rgb8();
        for row in rgb.chunks_exact(3 * self.w).rev() {
            let bgr: Vec<[u8; 3]> = row.as_chunks::<3>().0.iter().map(|p| [p[2], p[1], p[0]]).collect();
            if !packed {
                out.extend(bgr.iter().flatten());
                continue;
            }
            let mut i = 0;
            while i < bgr.len() {
                let same = bgr[i..].iter().take(128).take_while(|p| **p == bgr[i]).count();
                if same > 1 {
                    out.push(127 + same as u8);
                    out.extend(bgr[i]);
                    i += same;
                } else {
                    let n = bgr[i..].windows(2).take(127).take_while(|p| p[0] != p[1]).count().max(1);
                    out.push(n as u8 - 1);
                    out.extend(bgr[i..i + n].iter().flatten());
                    i += n;
                }
            }
        }
        out
    }
}

pub fn png(w: usize, h: usize, color: png::ColorType, depth: png::BitDepth, data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut e = png::Encoder::new(&mut out, w as u32, h as u32);
    e.set_color(color);
    e.set_depth(depth);
    e.set_compression(png::Compression::Balanced);
    let mut writer = e.write_header().expect("a header");
    writer.write_image_data(data).expect("pixels");
    writer.finish().expect("an end");
    out
}

pub fn jpeg(w: usize, h: usize, rgb: &[u8], quality: u8) -> Vec<u8> {
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality).encode(rgb, w as u32, h as u32, image::ExtendedColorType::Rgb8).expect("a JPEG");
    out
}
