//! Says from the pixels alone whether a normal map is OpenGL (green up) or DirectX (green down).
//!
//! The slopes of a real surface fit together: how the sideways slope changes on the way up is the same
//! as how the upward slope changes on the way to the right. With green the wrong way round, one of
//! the two gets the opposite sign. So `a` and `b` below are equal in an OpenGL map and opposite in a
//! DirectX map, and near 0 for straight patterns, where nobody can tell.
//!
//! The picture is cut into tiles, and every tile gives a number from -1 (DirectX) to 1 (OpenGL). The
//! average of all tiles is the score, so a few strong edges cannot outvote the rest.

use crate::picture::{Picture, Px, Value};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Convention {
    OpenGl,
    DirectX,
}

impl Convention {
    pub fn name(self) -> &'static str {
        match self {
            Convention::OpenGl => "OpenGL",
            Convention::DirectX => "DirectX",
        }
    }

    pub fn other(self) -> Self {
        match self {
            Convention::OpenGl => Convention::DirectX,
            Convention::DirectX => Convention::OpenGl,
        }
    }
}

/// Where the parts of the vector are in the picture
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Packing {
    /// Red, green and blue
    Xyz,
    /// Only red and green mean something, blue has to be worked out
    Xy,
    /// Sideways in alpha, up in green, as Unity packs them for DXT5
    AlphaGreen,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Why {
    /// Too few places where the surface bends in both directions
    Straight,
    /// The numbers are too close to 0
    Weak,
    /// Tiles or sizes contradict each other
    Divided,
    /// Some regions are clearly one, some clearly the other
    Mixed,
    /// Smaller than what can be judged
    Small,
    /// Details of two or three pixels, which can look turned around, as wheels in films do
    Fine,
}

impl Why {
    pub fn words(self) -> &'static str {
        match self {
            Why::Straight => "the pattern is flat or runs in one direction, and then both conventions look the same",
            Why::Weak => "the slopes hardly fit together either way",
            Why::Divided => "different parts of the picture say different things",
            Why::Mixed => "some regions are clearly OpenGL and others clearly DirectX",
            Why::Small => "the picture is too small",
            Why::Fine => "its details are finer than its pixels can show",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Sure {
    /// No such answer was wrong in the tests with real textures
    Clear,
    /// Usually right
    Likely,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Answer {
    Is(Convention, Sure),
    Unsure(Why),
}

impl Answer {
    pub fn convention(self) -> Option<Convention> {
        match self {
            Answer::Is(c, _) => Some(c),
            Answer::Unsure(_) => None,
        }
    }
}

/// What the tiles say
#[derive(Clone, Debug, Default)]
pub struct Evidence {
    pub cols: usize,
    pub rows: usize,
    /// One number for each tile, from -1 to 1. Not a number where there is nothing to see.
    pub tiles: Vec<f32>,
    /// Edge of a tile in pixels of the picture
    pub edge: usize,
    pub score: f32,
    /// Part of the tiles that agree with the score, from 0 to 1
    pub agree: f32,
    /// How many times the score is larger than what chance alone would give
    pub strength: f32,
    /// Tiles with something to see
    pub live: usize,
    /// Score of every size that was looked at, from fine to coarse
    pub levels: Vec<f32>,
    /// How much larger one of the two sides is. 1 for a perfect surface.
    pub balance: f32,
    pub mixed: bool,
    /// How much the slope changes from pixel to pixel, for pictures where the full size is used. 2 is
    /// pure noise, and more means that the details are too fine.
    pub rough: f32,
    pub small: bool,
}

/// From here on an answer is given at all.
pub const LIKELY: f32 = 0.10;
/// From here on it is called clear.
pub const CLEAR: f32 = 0.20;
const STRENGTH: f32 = 4.0;
const AGREE: f32 = 0.58;
const FINEST: f32 = 2.3;

/// Slopes at some size. `ok` is 1 where all pixels below it were vectors.
struct Slopes {
    w: usize,
    h: usize,
    p: Vec<f32>,
    q: Vec<f32>,
    ok: Vec<f32>,
}

/// Slopes to the right and up, as if the map were OpenGL. Nothing for a pixel that is not a vector.
fn slope<T: Value>(v: &[T], packing: Packing) -> Option<(f32, f32)> {
    let (x, y, z) = match packing {
        Packing::Xyz => (v[0].signed(), v[1].signed(), v[2].signed()),
        Packing::Xy => (v[0].signed(), v[1].signed(), 0.0),
        Packing::AlphaGreen => (v[3].signed(), v[1].signed(), 0.0),
    };
    let z = if packing == Packing::Xyz {
        let long = (x * x + y * y + z * z).sqrt();
        if z < 0.05 || !(0.5..1.35).contains(&long) {
            return None;
        }
        z
    } else {
        let left = 1.0 - x * x - y * y;
        if left < -0.05 {
            return None;
        }
        left.max(0.0).sqrt()
    };
    // Very steep places are mostly errors of baking. They may not count for more than others.
    let z = z.max(0.15);
    Some((-x / z, -y / z))
}

impl Slopes {
    /// `step` pixels become one, by their average.
    fn of(pic: &Picture, packing: Packing, step: usize) -> Self {
        match &pic.px {
            Px::B8(v) => Self::from(v, pic, packing, step),
            Px::B16(v) => Self::from(v, pic, packing, step),
        }
    }

    fn from<T: Value>(v: &[T], pic: &Picture, packing: Packing, step: usize) -> Self {
        let (w, h) = (pic.w / step, pic.h / step);
        let mut s = Self { w, h, p: vec![0.0; w * h], q: vec![0.0; w * h], ok: vec![0.0; w * h] };
        let c = pic.channels;
        let share = 1.0 / (step * step) as f32;
        for y in 0..h {
            for sy in 0..step {
                let row = &v[(y * step + sy) * pic.w * c..][..w * step * c];
                for (x, px) in row.chunks_exact(step * c).enumerate() {
                    for one in px.chunks_exact(c) {
                        if let Some((p, q)) = slope(one, packing) {
                            let i = y * w + x;
                            s.p[i] += p * share;
                            s.q[i] += q * share;
                            s.ok[i] += share;
                        }
                    }
                }
            }
        }
        s
    }

    fn half(&self) -> Self {
        let (w, h) = (self.w / 2, self.h / 2);
        let less = |v: &[f32]| {
            let mut out = Vec::with_capacity(w * h);
            for y in 0..h {
                let (a, b) = (&v[2 * y * self.w..][..2 * w], &v[(2 * y + 1) * self.w..][..2 * w]);
                out.extend(a.as_chunks::<2>().0.iter().zip(b.as_chunks::<2>().0).map(|(a, b)| (a[0] + a[1] + b[0] + b[1]) / 4.0));
            }
            out
        };
        Self { w, h, p: less(&self.p), q: less(&self.q), ok: less(&self.ok) }
    }
}

/// Averages with the neighbours, with 1 2 1 as weights, in both directions.
fn soften(v: &[f32], w: usize, h: usize) -> Vec<f32> {
    let mut mid = vec![0.0; w * h];
    for y in 0..h {
        let (from, to) = (&v[y * w..][..w], &mut mid[y * w..][..w]);
        to[0] = (3.0 * from[0] + from[1.min(w - 1)]) / 4.0;
        to[w - 1] = (3.0 * from[w - 1] + from[w.saturating_sub(2)]) / 4.0;
        for x in 1..w.saturating_sub(1) {
            to[x] = (from[x - 1] + 2.0 * from[x] + from[x + 1]) / 4.0;
        }
    }
    let mut out = vec![0.0; w * h];
    for y in 0..h {
        let (a, b, c) = (&mid[y.saturating_sub(1) * w..][..w], &mid[y * w..][..w], &mid[(y + 1).min(h - 1) * w..][..w]);
        for (x, to) in out[y * w..][..w].iter_mut().enumerate() {
            *to = (a[x] + 2.0 * b[x] + c[x]) / 4.0;
        }
    }
    out
}

/// Averages over a square of 2 r + 1, whatever its size, in the same time.
fn boxed(v: &[f32], w: usize, h: usize, r: usize) -> Vec<f32> {
    let share = 1.0 / (2 * r + 1) as f32;
    let mut mid = vec![0.0; w * h];
    for y in 0..h {
        let from = &v[y * w..][..w];
        let at = |x: isize| from[x.clamp(0, w as isize - 1) as usize];
        let mut sum: f32 = (-(r as isize)..=r as isize).map(at).sum();
        for x in 0..w {
            mid[y * w + x] = sum * share;
            sum += at((x + r + 1) as isize) - at(x as isize - r as isize);
        }
    }
    let mut out = vec![0.0; w * h];
    let row = |y: isize| &mid[y.clamp(0, h as isize - 1) as usize * w..][..w];
    let mut sum = vec![0.0f32; w];
    for y in -(r as isize)..=r as isize {
        sum.iter_mut().zip(row(y)).for_each(|(s, v)| *s += v);
    }
    for y in 0..h {
        for (x, to) in out[y * w..][..w].iter_mut().enumerate() {
            *to = sum[x] * share;
        }
        let (add, less) = (row((y + r + 1) as isize), row(y as isize - r as isize));
        for x in 0..w {
            sum[x] += add[x] - less[x];
        }
    }
    out
}

/// What is finer than about eight pixels. The broad shape of a baked model is not a surface that fits
/// together, but its fine details are.
fn fine(v: &[f32], w: usize, h: usize) -> Vec<f32> {
    let soft = soften(v, w, h);
    let broad = boxed(&boxed(&soft, w, h, 4), w, h, 4);
    soft.iter().zip(&broad).map(|(a, b)| a - b).collect()
}

#[derive(Clone, Copy, Default)]
struct Sum {
    ab: f64,
    aa: f64,
    bb: f64,
}

/// Sums of every tile at one size
fn sums(s: &Slopes, edge: usize, cols: usize, rows: usize) -> Vec<Sum> {
    let (w, h) = (s.w, s.h);
    let (p, q) = (fine(&s.p, w, h), fine(&s.q, w, h));
    let mut out = vec![Sum::default(); cols * rows];
    let mut bad = vec![false; w * h];
    // A pixel only counts when all its neighbours are vectors too. Borders of UV islands drop out.
    for y in 0..h {
        for x in 0..w {
            if s.ok[y * w + x] < 0.99 {
                for v in y.saturating_sub(1)..(y + 2).min(h) {
                    for u in x.saturating_sub(1)..(x + 2).min(w) {
                        bad[v * w + u] = true;
                    }
                }
            }
        }
    }
    for y in 1..(h - 1).min(rows * edge) {
        for x in 1..(w - 1).min(cols * edge) {
            let i = y * w + x;
            if bad[i] {
                continue;
            }
            // Rows are counted from the top, so up is minus the row.
            let a = ((p[i - w] - p[i + w]) / 2.0) as f64;
            let b = ((q[i + 1] - q[i - 1]) / 2.0) as f64;
            if a.abs() < 0.5 && b.abs() < 0.5 {
                let t = &mut out[y / edge * cols + x / edge];
                t.ab += a * b;
                t.aa += a * a;
                t.bb += b * b;
            }
        }
    }
    out
}

const NOTHING: f64 = 1e-9;

/// The larger one of the two directions
fn roughness(s: &Slopes) -> f32 {
    let (mut all, mut along, mut down) = ([0.0f64; 2], [0.0f64; 2], [0.0f64; 2]);
    for (k, v) in [&s.p, &s.q].into_iter().enumerate() {
        for y in 1..s.h {
            for x in 1..s.w {
                let i = y * s.w + x;
                if s.ok[i] > 0.99 && s.ok[i - 1] > 0.99 && s.ok[i - s.w] > 0.99 {
                    all[k] += (v[i] * v[i]) as f64;
                    along[k] += ((v[i] - v[i - 1]) as f64).powi(2);
                    down[k] += ((v[i] - v[i - s.w]) as f64).powi(2);
                }
            }
        }
    }
    // Slopes to the right along a row, slopes up along a column, and across
    let part = |v: f64, k: usize| if all[k] > NOTHING { v / all[k] } else { 0.0 };
    (0..2).flat_map(|k| [part(along[k], k), part(down[k], k)]).fold(0.0, f64::max) as f32
}

pub fn look(pic: &Picture, packing: Packing) -> Evidence {
    let short = pic.w.min(pic.h);
    if pic.channels < 3 || packing == Packing::AlphaGreen && pic.channels < 4 || short < 16 {
        return Evidence { balance: 1.0, ..Evidence::default() };
    }
    // The full size mostly holds the noise of the file. It is only used where there is nothing else.
    let first = if short >= 512 { 1 } else { 0 };
    // Larger pictures do not get more tiles, but larger ones.
    let edge = if short >= 512 { 64 * short.div_ceil(4096).max(1) } else { (short / 8).next_power_of_two().clamp(8, 64) };
    let (cols, rows) = (pic.w / edge, pic.h / edge);
    if cols == 0 || rows == 0 {
        return Evidence { balance: 1.0, ..Evidence::default() };
    }
    let mut slopes = Slopes::of(pic, packing, 1 << first);
    let rough = if first == 0 { roughness(&slopes) } else { 0.0 };
    let mut levels = Vec::new();
    let mut sum = vec![0.0f64; cols * rows];
    let mut count = vec![0u32; cols * rows];
    let (mut aa, mut bb) = (0.0, 0.0);
    for level in first..first + 3 {
        let e = edge >> level;
        if e < 8 && level > first || slopes.w.min(slopes.h) < 16 {
            break;
        }
        let t = sums(&slopes, e, cols, rows);
        let mut all: Vec<f64> = t.iter().map(|t| t.aa + t.bb).filter(|e| *e > NOTHING).collect();
        if !all.is_empty() {
            let mid = all.len() / 2;
            let usual = *all.select_nth_unstable_by(mid, f64::total_cmp).1;
            let (mut here, mut n) = (0.0, 0);
            for (i, t) in t.iter().enumerate() {
                let energy = t.aa + t.bb;
                if energy > NOTHING && energy > 0.02 * usual {
                    let s = 2.0 * t.ab / energy;
                    sum[i] += s;
                    count[i] += 1;
                    here += s;
                    n += 1;
                    aa += t.aa / usual;
                    bb += t.bb / usual;
                }
            }
            if n > 0 {
                levels.push((here / n as f64) as f32);
            }
        }
        if level + 1 < first + 3 {
            slopes = slopes.half();
        }
    }
    let tiles: Vec<f32> = sum.iter().zip(&count).map(|(s, n)| if *n > 0 { (s / *n as f64) as f32 } else { f32::NAN }).collect();
    let live: Vec<f32> = tiles.iter().copied().filter(|t| !t.is_nan()).collect();
    let (score, strength) = mean(&live);
    let agree = if live.is_empty() { 0.0 } else { live.iter().filter(|t| **t * score > 0.0).count() as f32 / live.len() as f32 };
    let balance = if aa > 0.0 && bb > 0.0 { (aa / bb).max(bb / aa) as f32 } else { f32::INFINITY };
    let mixed = is_mixed(&tiles, cols, rows);
    Evidence { cols, rows, tiles, edge, score, agree, strength, live: live.len(), levels, balance, mixed, rough, small: short < 128 }
}

/// Average, and how many times larger it is than its own uncertainty
fn mean(v: &[f32]) -> (f32, f32) {
    if v.is_empty() {
        return (0.0, 0.0);
    }
    let n = v.len() as f64;
    let m = v.iter().map(|t| *t as f64).sum::<f64>() / n;
    let spread = (v.iter().map(|t| (*t as f64 - m).powi(2)).sum::<f64>() / n).sqrt();
    // With few tiles the spread is not known well, so it never counts as smaller than this.
    (m as f32, (m.abs() / (spread.max(0.1) / n.sqrt())) as f32)
}

/// Whether there are regions that clearly contradict each other, as when two maps were put together.
fn is_mixed(tiles: &[f32], cols: usize, rows: usize) -> bool {
    let parts = 4;
    if cols < 2 * parts || rows < 2 * parts {
        return false;
    }
    let (mut up, mut down) = (0, 0);
    for j in 0..parts {
        for i in 0..parts {
            let mut v = Vec::new();
            for y in j * rows / parts..(j + 1) * rows / parts {
                v.extend(tiles[y * cols + i * cols / parts..y * cols + (i + 1) * cols / parts].iter().filter(|t| !t.is_nan()));
            }
            let (m, s) = mean(&v);
            if v.len() >= 4 && s > 8.0 && m.abs() > 0.5 {
                if m > 0.0 { up += 1 } else { down += 1 }
            }
        }
    }
    up > 0 && down > 0
}

impl Evidence {
    pub fn answer(&self) -> Answer {
        let size = self.score.abs();
        if self.cols * self.rows < 4 {
            return Answer::Unsure(Why::Small);
        }
        if self.live < 4 || self.live * 50 < self.cols * self.rows {
            return Answer::Unsure(Why::Straight);
        }
        if self.rough > FINEST {
            return Answer::Unsure(Why::Fine);
        }
        if self.mixed {
            return Answer::Unsure(Why::Mixed);
        }
        // Both sides are the same size on a real surface. If not, most of it is grain or an error.
        if self.balance > 6.0 {
            return Answer::Unsure(if size < CLEAR { Why::Straight } else { Why::Divided });
        }
        if size < LIKELY || self.strength < STRENGTH {
            return Answer::Unsure(Why::Weak);
        }
        let against = self.levels.iter().any(|l| l * self.score < 0.0 && l.abs() > 0.5 * size);
        if self.agree < AGREE || against {
            return Answer::Unsure(Why::Divided);
        }
        let sure = if size >= CLEAR && self.agree >= 0.65 && !self.small { Sure::Clear } else { Sure::Likely };
        Answer::Is(if self.score > 0.0 { Convention::OpenGl } else { Convention::DirectX }, sure)
    }
}
