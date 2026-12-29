//! Turns the green channel of a file around and keeps everything else.
//!
//! PNG and TGA stay what they are, with their bit depth, alpha and metadata. Everything else becomes a
//! PNG, because writing a JPEG again would lose a little of the picture each time.

use crate::picture::{Format, Picture, Px, read};
use crate::tga;
use std::io::Cursor;

pub struct Flipped {
    pub bytes: Vec<u8>,
    pub format: Format,
}

/// The format of the corrected copy
pub fn result(format: Format) -> Format {
    if format == Format::Tga { Format::Tga } else { Format::Png }
}

pub fn flip(bytes: &[u8], name: &str) -> Result<Flipped, String> {
    let format = Format::of(bytes, name).ok_or("not a picture this program can read")?;
    let out = match format {
        Format::Png => flip_png(bytes)?,
        Format::Tga => tga::flip(bytes)?,
        _ => {
            let mut p = read(bytes, name)?;
            if p.channels < 3 {
                return Err("a grey picture has no green channel".into());
            }
            p.flip_green();
            write_png(&p)?
        }
    };
    Ok(Flipped { bytes: out, format: result(format) })
}

struct Chunk<'a> {
    kind: [u8; 4],
    data: &'a [u8],
}

const MARK: &[u8; 8] = b"\x89PNG\r\n\x1a\n";

/// The parts of a PNG file, up to its end. What comes after the end does not belong to the picture.
fn chunks(b: &[u8]) -> Result<Vec<Chunk<'_>>, String> {
    let cut = "damaged PNG: it ends within a part";
    let mut at = MARK.len();
    let mut out = Vec::new();
    loop {
        let head = b.get(at..at + 8).ok_or(cut)?;
        let len = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as usize;
        let kind = [head[4], head[5], head[6], head[7]];
        let data = at.checked_add(8 + len).and_then(|end| b.get(at + 8..end)).ok_or(cut)?;
        out.push(Chunk { kind, data });
        at += 12 + len;
        if &kind == b"IEND" {
            return Ok(out);
        }
    }
}

fn push(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend((data.len() as u32).to_be_bytes());
    out.extend(kind);
    out.extend(data);
    let mut crc = crc32fast::Hasher::new();
    crc.update(kind);
    crc.update(data);
    out.extend(crc.finalize().to_be_bytes());
}

fn flip_png(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let parts = chunks(bytes)?;
    let head = parts.first().filter(|c| &c.kind == b"IHDR" && c.data.len() == 13).ok_or("damaged PNG: no header")?.data;
    let (depth, color) = (head[8], head[9]);
    if parts.iter().any(|c| &c.kind == b"acTL") {
        return Err("an animated PNG is not supported".into());
    }
    let mut out = Vec::with_capacity(bytes.len() + bytes.len() / 8);
    out.extend(MARK);
    if color == 3 {
        // Only the colours of the palette change, the pixels stay as they are.
        for c in &parts {
            if &c.kind == b"PLTE" {
                let turned: Vec<u8> = c.data.iter().enumerate().map(|(i, v)| if i % 3 == 1 { !v } else { *v }).collect();
                push(&mut out, &c.kind, &turned);
            } else {
                push(&mut out, &c.kind, c.data);
            }
        }
        return Ok(out);
    }
    if color != 2 && color != 6 {
        return Err("a grey picture has no green channel".into());
    }
    let pixels = turned_pixels(bytes)?;
    let mut done = false;
    for c in &parts {
        match &c.kind {
            b"IHDR" => {
                let mut h = head.to_vec();
                // Interlaced files are written in the plain order, which only changes how they load.
                h[12] = 0;
                push(&mut out, &c.kind, &h);
            }
            b"IDAT" if done => {}
            b"IDAT" => {
                done = true;
                for p in chunks(&pixels)?.iter().filter(|p| &p.kind == b"IDAT") {
                    push(&mut out, &p.kind, p.data);
                }
            }
            // One colour that counts as see-through
            b"tRNS" if color == 2 && c.data.len() == 6 => {
                let mut t = c.data.to_vec();
                if depth == 16 {
                    t[2] = !t[2];
                }
                t[3] = !t[3];
                push(&mut out, &c.kind, &t);
            }
            _ => push(&mut out, &c.kind, c.data),
        }
    }
    Ok(out)
}

/// A bare PNG with the same pixels and green turned around
fn turned_pixels(bytes: &[u8]) -> Result<Vec<u8>, String> {
    // Reads it once with all checks. The transparent colour of an RGB file must not become a channel
    // here, so the pixels are read a second time as they are stored.
    let told = |e: png::DecodingError| format!("damaged PNG: {e}");
    let size = |at: usize| bytes.get(at..at + 4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]])).unwrap_or(0);
    let (w, h) = (size(16), size(20));
    crate::picture::fits(w as usize, h as usize)?;
    let mut d = png::Decoder::new_with_limits(Cursor::new(bytes), png::Limits { bytes: 256 << 20 });
    d.set_transformations(png::Transformations::IDENTITY);
    d.set_ignore_text_chunk(true);
    let mut r = d.read_info().map_err(told)?;
    let (color, depth) = r.output_color_type();
    let mut data = vec![0; r.output_buffer_size().ok_or("too large for this computer")?];
    let used = r.next_frame(&mut data).map_err(told)?.buffer_size();
    data.truncate(used);
    let one = if depth == png::BitDepth::Sixteen { 2 } else { 1 };
    // 255 - v and 65535 - v are the same as turning every bit around.
    for p in data.chunks_exact_mut(one * color.samples()) {
        p[one..2 * one].iter_mut().for_each(|v| *v = !*v);
    }
    encode(w, h, color, depth, &data)
}

fn encode(w: u32, h: u32, color: png::ColorType, depth: png::BitDepth, data: &[u8]) -> Result<Vec<u8>, String> {
    let told = |e: png::EncodingError| format!("the PNG could not be written: {e}");
    let mut out = Vec::new();
    let mut e = png::Encoder::new(&mut out, w, h);
    e.set_color(color);
    e.set_depth(depth);
    e.set_compression(png::Compression::Balanced);
    let mut writer = e.write_header().map_err(told)?;
    writer.write_image_data(data).map_err(told)?;
    writer.finish().map_err(told)?;
    Ok(out)
}

/// A plain PNG of a picture
pub fn write_png(p: &Picture) -> Result<Vec<u8>, String> {
    let color = match p.channels {
        1 => png::ColorType::Grayscale,
        2 => png::ColorType::GrayscaleAlpha,
        3 => png::ColorType::Rgb,
        _ => png::ColorType::Rgba,
    };
    match &p.px {
        Px::B8(v) => encode(p.w as u32, p.h as u32, color, png::BitDepth::Eight, v),
        Px::B16(v) => encode(p.w as u32, p.h as u32, color, png::BitDepth::Sixteen, &v.iter().flat_map(|v| v.to_be_bytes()).collect::<Vec<_>>()),
    }
}
