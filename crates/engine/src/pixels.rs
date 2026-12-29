//! What the pixels are, apart from the convention: whether they are vectors at all, and what is wrong
//! with them. Limits are chosen so that a finding means something. When in doubt nothing is said.

use crate::picture::{Picture, Px, Value};
use crate::signal::Packing;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    /// Tangent space, mostly blue
    Normal,
    /// A normal map without any relief
    Flat,
    /// Vectors that point in all directions of the model. Such maps have no OpenGL or DirectX kind of
    /// this sort.
    ObjectSpace,
    /// Grey, such as a height or bump map
    Grey,
    /// Neither
    Colour,
}

#[derive(Clone, Debug)]
pub struct Facts {
    pub kind: Kind,
    pub packing: Packing,
    /// Part of the vectors that are clearly too short or too long
    pub off_length: f32,
    /// Part that is clearly too long. Scaling a map down only makes vectors shorter.
    pub too_long: f32,
    /// Part of the vectors that point into the surface
    pub inward: f32,
    /// The usual red and green, from 0 to 255
    pub middle: [f32; 2],
    /// Red and blue have changed places.
    pub swapped: bool,
    /// Saved through a colour curve, so that flat is not in the middle any more
    pub curve: bool,
    /// Red says the same everywhere, though green does not, or the other way round
    pub dead: Option<char>,
    /// Alpha is there, but fully opaque everywhere
    pub idle_alpha: bool,
    /// 16 bits that only hold 8
    pub hollow: bool,
    /// Used steps of the steps that a smooth map of this strength would use, if far too few
    pub steps: Option<(u32, u32)>,
    /// Edge of the blocks that compression left behind, and how much stronger their borders are
    pub blocks: Option<(usize, f32)>,
    /// How much larger the jump over the left and right, and over the top and bottom edge is than between
    /// neighbours
    pub seam: [Seam; 2],
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Seam {
    /// Times the usual step between neighbours
    pub times: f32,
    /// Average jump, in steps of 255
    pub jump: f32,
}

impl Seam {
    pub fn shows(&self) -> bool {
        self.times > 2.5 && self.jump > 5.0
    }
}

struct Counts {
    n: u64,
    grey: u64,
    unit: u64,
    off: u64,
    long: u64,
    /// Unit vectors when red and blue change places
    unit_swapped: u64,
    /// x and y alone fit into a vector
    inside: u64,
    inside_alpha: u64,
    inward: u64,
    sum: [f64; 4],
    hist: [[u32; 256]; 4],
    hollow: bool,
}

fn count<T: Value + PartialEq>(v: &[T], c: usize) -> Counts {
    let mut k = Counts {
        n: 0,
        grey: 0,
        unit: 0,
        off: 0,
        long: 0,
        unit_swapped: 0,
        inside: 0,
        inside_alpha: 0,
        inward: 0,
        sum: [0.0; 4],
        hist: [[0; 256]; 4],
        hollow: false,
    };
    let pixels = v.len() / c;
    // Ten million pixels say the same as a hundred million.
    let step = pixels.div_ceil(12_000_000).max(1);
    for p in v.chunks_exact(c).step_by(step) {
        let s: [f32; 4] = std::array::from_fn(|i| if i < c { p[i].signed() } else { 1.0 });
        // Black, white and see-through is what programs put where there is nothing. Black with green
        // turned around is pure green.
        let nothing = s[0] == s[2] && (s[0] == -1.0 && s[1].abs() == 1.0 || s[0] == 1.0 && s[1] == 1.0);
        if nothing || c == 4 && s[3] == -1.0 && s[..3].iter().all(|v| (*v - s[0]).abs() < 0.01) {
            continue;
        }
        k.n += 1;
        for i in 0..c {
            k.hist[i][p[i].high() as usize] += 1;
            k.sum[i] += s[i] as f64;
        }
        let (lo, hi) = (s[0].min(s[1]).min(s[2]), s[0].max(s[1]).max(s[2]));
        k.grey += (hi - lo < 0.04) as u64;
        let flat = s[0] * s[0] + s[1] * s[1];
        let long = (flat + s[2] * s[2]).sqrt();
        k.unit += ((long - 1.0).abs() < 0.1) as u64;
        k.off += ((long - 1.0).abs() > 0.15) as u64;
        k.long += (long > 1.15) as u64;
        k.unit_swapped += ((long - 1.0).abs() < 0.1 && s[0] > 0.4) as u64;
        k.inside += (flat < 1.03) as u64;
        k.inside_alpha += (s[3] * s[3] + s[1] * s[1] < 1.03) as u64;
        k.inward += (s[2] < -0.02) as u64;
    }
    k
}

/// Value below which this part of all counted pixels lies
fn rank(h: &[u32; 256], n: u64, part: f64) -> usize {
    let goal = (n as f64 * part) as u64;
    let mut sum = 0;
    h.iter()
        .position(|v| {
            sum += *v as u64;
            sum > goal
        })
        .unwrap_or(255)
}

pub fn facts(pic: &Picture) -> Facts {
    let mut f = Facts {
        kind: Kind::Grey,
        packing: Packing::Xyz,
        off_length: 0.0,
        too_long: 0.0,
        inward: 0.0,
        middle: [0.0; 2],
        swapped: false,
        curve: false,
        dead: None,
        idle_alpha: false,
        hollow: false,
        steps: None,
        blocks: None,
        seam: [Seam::default(); 2],
    };
    if pic.channels < 3 {
        return f;
    }
    let mut k = match &pic.px {
        Px::B8(v) => count(v, pic.channels),
        Px::B16(v) => count(v, pic.channels),
    };
    if let Px::B16(v) = &pic.px {
        // 8 bits blown up to 16 are either doubled bytes or have zeros below. The four or three
        // channels are looked at together, alpha is often plain in good files as well.
        let colours = || v.chunks_exact(pic.channels).flat_map(|p| &p[..3]);
        k.hollow = colours().all(|v| v >> 8 == v & 255) || colours().all(|v| v & 255 == 0);
    }
    f.hollow = k.hollow;
    if k.n < 16 {
        // Black or white all over
        return f;
    }
    let n = k.n as f64;
    let part = |v: u64| (v as f64 / n) as f32;
    let mean = |i: usize| (k.sum[i] / n) as f32;
    let span = |i: usize| rank(&k.hist[i], k.n, 0.998) - rank(&k.hist[i], k.n, 0.002);
    let spans = [span(0), span(1), span(2)];
    f.middle = [rank(&k.hist[0], k.n, 0.5) as f32, rank(&k.hist[1], k.n, 0.5) as f32];
    f.idle_alpha = pic.channels == 4 && k.hist[3][255] as u64 == k.n;
    f.inward = part(k.inward);
    f.off_length = part(k.off);
    f.too_long = part(k.long);

    let central = |i: usize| mean(i).abs() < 0.3;
    if part(k.grey) > 0.98 {
        f.kind = Kind::Grey;
        // Packed for DXT5: grey to look at, and the other half in alpha.
        if pic.channels == 4 && spans[1] > 3 && span(3) > 3 && k.hist[0][255] as f64 > 0.99 * n && part(k.inside_alpha) > 0.99 {
            (f.kind, f.packing) = (Kind::Normal, Packing::AlphaGreen);
        }
        return f;
    }
    if pic.channels == 4 && spans[0] <= 2 && mean(0) > 0.95 && span(3) > 3 && central(1) && central(3) && part(k.inside_alpha) > 0.99 {
        (f.kind, f.packing) = (Kind::Normal, Packing::AlphaGreen);
        f.off_length = 0.0;
        f.inward = 0.0;
        return edges(pic, f);
    }
    let unit = part(k.unit);
    let both_flat = spans[0] <= 2 && spans[1] <= 2;
    if both_flat && central(0) && central(1) && mean(2) > 0.7 {
        f.kind = Kind::Flat;
        return f;
    }
    if spans[2] <= 2 && !both_flat && central(0) && central(1) && part(k.inside) > 0.99 && !(unit > 0.98 && mean(2) > 0.95) {
        // Blue says nothing, so it cannot be too short or too long either.
        (f.kind, f.packing) = (Kind::Normal, Packing::Xy);
        f.off_length = 0.0;
        f.inward = 0.0;
        return edges(pic, f);
    }
    if unit > 0.8 && f.inward > 0.1 && part(k.unit_swapped) < 0.9 {
        f.kind = Kind::ObjectSpace;
        return f;
    }
    if part(k.unit_swapped) > 0.9 && mean(2).abs() < 0.3 && mean(0) > 0.6 {
        (f.kind, f.swapped) = (Kind::Colour, true);
        return f;
    }
    let (r, g) = (f.middle[0], f.middle[1]);
    let near = |v: f32, to: f32| (v - to).abs() < 6.0;
    // 128 saved through the curve of sRGB once too often, or once too rarely
    if mean(2) > 0.6 && (near(r, 188.0) && near(g, 188.0) || near(r, 55.0) && near(g, 55.0)) {
        (f.kind, f.curve) = (Kind::Normal, true);
        return edges(pic, f);
    }
    // Maps that lost their length on the way are still normal maps, colours are not: they are not
    // around the middle in red and green and full in blue at the same time.
    let around = |most: f32| mean(0).abs() < most && mean(1).abs() < most;
    let short = mean(2) > 0.6 && around(0.12) || mean(2) > 0.4 && around(0.06) && f.middle.iter().all(|m| near(*m, 127.5));
    if central(0) && central(1) && mean(2) > 0.35 && f.inward < 0.1 && (unit > 0.35 || short) {
        f.kind = Kind::Normal;
        if spans[0] <= 1 && spans[1] >= 12 {
            f.dead = Some('r');
        } else if spans[1] <= 1 && spans[0] >= 12 {
            f.dead = Some('g');
        }
        f.steps = steps(&k, pic);
        return edges(pic, f);
    }
    f.kind = Kind::Colour;
    f
}

/// Whether the map can be a normal map although nothing but its pixels says so. Stricter than for a
/// file whose name or material says it.
pub fn is_surely_normal(pic: &Picture, f: &Facts) -> bool {
    f.kind == Kind::Normal
        && f.packing == Packing::Xyz
        && !f.curve
        && f.off_length < 0.03
        && f.inward < 0.005
        && f.middle.iter().all(|m| (m - 127.5).abs() < 12.0)
        && pic.w * pic.h >= 64 * 64
}

/// Steps that were left out evenly, as rounding to fewer bits does it. A pattern that repeats can also
/// have few different values, but they are not the same distance from each other.
fn steps(k: &Counts, pic: &Picture) -> Option<(u32, u32)> {
    if pic.w * pic.h < 128 * 128 {
        return None;
    }
    let mut worst: Option<(u32, u32)> = None;
    for i in 0..2 {
        let (lo, hi) = (rank(&k.hist[i], k.n, 0.005), rank(&k.hist[i], k.n, 0.995));
        // A step that hardly any pixel uses is noise.
        let least = (k.n / 100_000).max(1) as u32;
        let used: Vec<usize> = (lo..=hi).filter(|v| k.hist[i][*v] >= least).collect();
        if hi - lo < 24 || used.len() < 5 {
            continue;
        }
        let mut gaps: Vec<usize> = used.windows(2).map(|w| w[1] - w[0]).collect();
        gaps.sort_unstable();
        let usual = gaps[gaps.len() / 2];
        let even = gaps.iter().filter(|g| g.abs_diff(usual) <= 1).count();
        if usual >= 3 && even * 10 >= gaps.len() * 9 {
            let new = (used.len() as u32, (hi - lo + 1) as u32);
            if worst.is_none_or(|w| new.0 * w.1 < w.0 * new.1) {
                worst = Some(new);
            }
        }
    }
    worst
}

/// Seams and the borders of blocks, which both compare neighbours
fn edges(pic: &Picture, mut f: Facts) -> Facts {
    let (cx, cy) = if f.packing == Packing::AlphaGreen { (3, 1) } else { (0, 1) };
    let (w, h) = (pic.w, pic.h);
    if w < 32 || h < 32 {
        return f;
    }
    let diff = |x: usize, y: usize, u: usize, v: usize| (pic.part(x, y, cx) - pic.part(u, v, cx)).abs() + (pic.part(x, y, cy) - pic.part(u, v, cy)).abs();
    let seam = |over: f32, near: f32, n: usize| {
        let k = 255.0 / (2 * n) as f32;
        let (over, near) = (over * k, near * k);
        Seam { times: over / near.max(0.25), jump: over }
    };
    let (mut over, mut near) = (0.0, 0.0);
    for y in 0..h {
        over += diff(0, y, w - 1, y);
        near += (diff(0, y, 1, y) + diff(1, y, 2, y) + diff(w - 1, y, w - 2, y) + diff(w - 2, y, w - 3, y)) / 4.0;
    }
    f.seam[0] = seam(over, near, h);
    let (mut over, mut near) = (0.0, 0.0);
    for x in 0..w {
        over += diff(x, 0, x, h - 1);
        near += (diff(x, 0, x, 1) + diff(x, 1, x, 2) + diff(x, h - 1, x, h - 2) + diff(x, h - 2, x, h - 3)) / 4.0;
    }
    f.seam[1] = seam(over, near, w);
    f.blocks = blocks(pic, &diff);
    f
}

/// The grid that JPEG (8 pixels) and the compression of graphics cards (4 pixels) leave behind. It is
/// there in all places and in both directions, so it is counted how often a border is a stronger step
/// than the steps next to it. By chance that is one time in three. Patterns that happen to have the
/// same period only hit the grid here and there.
fn blocks(pic: &Picture, diff: &impl Fn(usize, usize, usize, usize) -> f32) -> Option<(usize, f32)> {
    let (w, h) = (pic.w / 8 * 8, pic.h / 8 * 8);
    if w < 256 || h < 256 {
        return None;
    }
    // How often each of the eight places wins, how often it could, and the size of its steps
    let mut by = [[(0u32, 0u32, 0.0f64); 8]; 2];
    let mut line = |d: usize, n: usize, step: &dyn Fn(usize) -> f32| {
        let mut last = [step(1), step(2)];
        for i in 3..n {
            let next = step(i);
            let k = &mut by[d][(i - 1) % 8];
            if last[0] > 0.0 || last[1] > 0.0 || next > 0.0 {
                k.0 += (last[1] > last[0] && last[1] > next) as u32;
                k.1 += 1;
            }
            k.2 += last[1] as f64;
            last = [last[1], next];
        }
    };
    let (down, along) = (h.div_ceil(512), w.div_ceil(512));
    (0..h).step_by(down).for_each(|y| line(0, w, &|x| diff(x, y, x - 1, y)));
    (0..w).step_by(along).for_each(|x| line(1, h, &|y| diff(x, y, x, y - 1)));
    let wins = |d: usize, k: usize| by[d][k].0 as f64 / by[d][k].1.max(1) as f64;
    let size = |d: usize, k: usize| by[d][k].2;
    let clear = |edge: usize| {
        let borders = || (0..8).step_by(edge);
        let inner = || (0..8).filter(move |k| k % edge != 0);
        (0..2).all(|d| {
            let least = borders().map(|k| wins(d, k)).fold(1.0, f64::min);
            least > 0.5 && inner().all(|k| wins(d, k) < least - 0.12) && by[d][0].1 > 1000
        })
    };
    let times = |edge: usize| {
        let ratio = |d: usize| {
            let border = (0..8).step_by(edge).map(|k| size(d, k)).fold(f64::MAX, f64::min);
            border / (0..8).filter(|k| k % edge != 0).map(|k| size(d, k)).fold(1e-9, f64::max)
        };
        ratio(0).min(ratio(1))
    };
    // The step also has to be large enough to be seen.
    let lines = [h.div_ceil(down) * w / 8, w.div_ceil(along) * h / 8];
    let seen = (0..2).all(|d| size(d, 0) / lines[d] as f64 * 127.5 > 1.0);
    [4, 8].into_iter().find(|e| clear(*e)).map(|e| (e, times(e) as f32)).filter(|b| seen && b.1 > 1.25)
}
