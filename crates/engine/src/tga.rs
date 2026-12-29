//! TGA files. One walk over the file finds every stored colour, both for reading and for turning green
//! around in place, so that a corrected copy differs from the original in its green bytes only.

use crate::picture::{Format, Picture, Px, fits, whole};

struct Head {
    w: usize,
    h: usize,
    /// Colours are looked up in a palette.
    mapped: bool,
    grey: bool,
    packed: bool,
    /// Bytes of a stored pixel
    size: usize,
    alpha: bool,
    /// The first row is at the top, the first column on the right.
    top: bool,
    right: bool,
    /// Where the palette is, how many colours it has, their bytes and the number of the first one
    map_at: usize,
    map_len: usize,
    map_size: usize,
    map_first: usize,
    data: usize,
}

fn n16(b: &[u8], at: usize) -> usize {
    u16::from_le_bytes([b[at], b[at + 1]]) as usize
}

pub fn size(b: &[u8]) -> Option<(u32, u32)> {
    (b.len() >= 18).then(|| (n16(b, 12) as u32, n16(b, 14) as u32))
}

fn head(b: &[u8]) -> Result<Head, String> {
    if b.len() < 18 {
        return Err("damaged TGA: it ends within its header".into());
    }
    let kind = b[2];
    let bits = b[16];
    let (mapped, grey) = (matches!(kind, 1 | 9), matches!(kind, 3 | 11));
    if !matches!(kind, 1 | 2 | 3 | 9 | 10 | 11) {
        return Err("not a TGA picture".into());
    }
    let fine = if mapped {
        bits == 8 || bits == 16
    } else if grey {
        bits == 8
    } else {
        bits == 24 || bits == 32
    };
    if !fine {
        return Err(format!("a TGA with {bits} bits per pixel is not supported"));
    }
    let (w, h) = (n16(b, 12), n16(b, 14));
    fits(w, h)?;
    let map_bits = b[7];
    if mapped && (b[1] != 1 || !matches!(map_bits, 24 | 32)) {
        return Err(format!("a TGA palette with {map_bits} bits is not supported"));
    }
    let map_at = 18 + b[0] as usize;
    let map_bytes = if b[1] == 1 { n16(b, 5) * (map_bits as usize).div_ceil(8) } else { 0 };
    let data = map_at + map_bytes;
    if data > b.len() {
        return Err("damaged TGA: it ends within its palette".into());
    }
    let turn = b[17];
    Ok(Head {
        w,
        h,
        mapped,
        grey,
        packed: kind > 8,
        size: bits as usize / 8,
        // The header says how many bits of alpha there are. Without them the fourth byte means nothing.
        alpha: if mapped { map_bits == 32 } else { bits == 32 && turn & 15 != 0 },
        top: turn & 0x20 != 0,
        right: turn & 0x10 != 0,
        map_at,
        map_len: n16(b, 5),
        map_size: (map_bits as usize).div_ceil(8),
        map_first: n16(b, 3),
        data,
    })
}

/// Calls `f` with the place of every stored value, and for how many pixels in a row it stands.
fn walk(b: &[u8], t: &Head, mut f: impl FnMut(usize, usize)) -> Result<(), String> {
    let (mut at, mut left) = (t.data, t.w * t.h);
    let cut = || "damaged TGA: it ends before its last pixel".to_string();
    if !t.packed {
        if b.len() < at + left * t.size {
            return Err(cut());
        }
        (0..left).for_each(|i| f(at + i * t.size, 1));
        return Ok(());
    }
    while left > 0 {
        let c = *b.get(at).ok_or_else(cut)? as usize;
        at += 1;
        // Some programs let the last packet go past the end.
        let n = ((c & 127) + 1).min(left);
        let stored = if c & 128 != 0 { 1 } else { n };
        if b.len() < at + stored * t.size {
            return Err(cut());
        }
        if stored == 1 {
            f(at, n);
        } else {
            (0..n).for_each(|i| f(at + i * t.size, 1));
        }
        at += stored * t.size;
        left -= n;
    }
    Ok(())
}

pub fn read(b: &[u8]) -> Result<Picture, String> {
    let t = head(b)?;
    // A packed file can stand for 128 times its size at most, so this cannot be made to ask for more.
    if t.packed && t.w * t.h > b.len().saturating_mul(128) || !t.packed && t.w * t.h > b.len() {
        return Err("damaged TGA: it ends before its last pixel".into());
    }
    let channels = if t.grey { 1 } else { 3 + t.alpha as usize };
    let mut data = vec![0u8; t.w * t.h * channels];
    let mut i = 0;
    let mut wrong = false;
    walk(b, &t, |at, n| {
        let from = if t.mapped {
            let k = if t.size == 1 { b[at] as usize } else { n16(b, at) };
            match k.checked_sub(t.map_first).filter(|k| *k < t.map_len) {
                Some(k) => t.map_at + k * t.map_size,
                None => {
                    wrong = true;
                    t.map_at
                }
            }
        } else {
            at
        };
        for _ in 0..n {
            let (x, y) = (i % t.w, i / t.w);
            let (x, y) = (if t.right { t.w - 1 - x } else { x }, if t.top { y } else { t.h - 1 - y });
            let to = (y * t.w + x) * channels;
            if t.grey {
                data[to] = b[from];
            } else if from + channels <= b.len() {
                (data[to], data[to + 1], data[to + 2]) = (b[from + 2], b[from + 1], b[from]);
                if t.alpha {
                    data[to + 3] = b[from + 3];
                }
            }
            i += 1;
        }
    })?;
    if wrong {
        return Err("damaged TGA: a pixel uses a colour that is not in the palette".into());
    }
    whole(Picture { w: t.w, h: t.h, channels, px: Px::B8(data), format: Format::Tga, palette: t.mapped.then_some(t.map_len), lossy: false })
}

/// The same file with every green byte turned around.
pub fn flip(b: &[u8]) -> Result<Vec<u8>, String> {
    let t = head(b)?;
    if t.grey {
        return Err("a grey picture has no green channel".into());
    }
    let mut out = b.to_vec();
    if t.mapped {
        for i in 0..t.map_len {
            let g = t.map_at + i * t.map_size + 1;
            out[g] = !out[g];
        }
    } else {
        walk(b, &t, |at, _| out[at + 1] = !out[at + 1])?;
    }
    Ok(out)
}
