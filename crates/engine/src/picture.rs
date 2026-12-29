//! Reads picture files. All sizes are checked before memory is asked for, because the files may come
//! from anywhere.

use crate::tga;
use std::io::Cursor;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    Png,
    Jpeg,
    Tga,
    Bmp,
    WebP,
    Tiff,
}

impl Format {
    pub fn name(self) -> &'static str {
        match self {
            Format::Png => "PNG",
            Format::Jpeg => "JPEG",
            Format::Tga => "TGA",
            Format::Bmp => "BMP",
            Format::WebP => "WebP",
            Format::Tiff => "TIFF",
        }
    }

    /// By the first bytes. TGA has no mark of its own, so there the name has to say it.
    pub fn of(bytes: &[u8], name: &str) -> Option<Format> {
        let starts = |m: &[u8]| bytes.starts_with(m);
        if starts(b"\x89PNG\r\n\x1a\n") {
            Some(Format::Png)
        } else if starts(&[0xff, 0xd8, 0xff]) {
            Some(Format::Jpeg)
        } else if starts(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
            Some(Format::WebP)
        } else if starts(b"II*\0") || starts(b"MM\0*") {
            Some(Format::Tiff)
        } else if starts(b"BM") {
            Some(Format::Bmp)
        } else if name.to_ascii_lowercase().ends_with(".tga") {
            Some(Format::Tga)
        } else {
            None
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Px {
    B8(Vec<u8>),
    B16(Vec<u16>),
}

/// A picture with its rows from the top. Channels are grey, grey and alpha, RGB or RGBA.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub w: usize,
    pub h: usize,
    pub channels: usize,
    pub px: Px,
    pub format: Format,
    /// Number of colours, if the file has a palette
    pub palette: Option<usize>,
    pub lossy: bool,
}

/// Longest side and most pixels that are read.
pub const LONGEST: usize = 32_768;
pub const MOST_PIXELS: usize = 16_384 * 16_384;
/// Largest file that is read, picture or model.
pub const LARGEST_FILE: u64 = 2 << 30;

/// A number of a picture, from 0 to 1 and as a part of a vector from -1 to 1.
pub trait Value: Copy + Send + Sync {
    fn part(self) -> f32;
    /// Turning a value around gives exactly the negative number.
    fn signed(self) -> f32;
    fn high(self) -> u8;
}

impl Value for u8 {
    fn part(self) -> f32 {
        self as f32 / 255.0
    }
    fn signed(self) -> f32 {
        (2 * self as i32 - 255) as f32 / 255.0
    }
    fn high(self) -> u8 {
        self
    }
}

impl Value for u16 {
    fn part(self) -> f32 {
        self as f32 / 65_535.0
    }
    fn signed(self) -> f32 {
        (2 * self as i32 - 65_535) as f32 / 65_535.0
    }
    fn high(self) -> u8 {
        (self >> 8) as u8
    }
}

impl Picture {
    pub fn depth(&self) -> u8 {
        match self.px {
            Px::B8(_) => 8,
            Px::B16(_) => 16,
        }
    }

    pub fn has_alpha(&self) -> bool {
        self.channels == 2 || self.channels == 4
    }

    /// One value from 0 to 1
    pub fn part(&self, x: usize, y: usize, c: usize) -> f32 {
        let i = (y * self.w + x) * self.channels + c;
        match &self.px {
            Px::B8(v) => v[i].part(),
            Px::B16(v) => v[i].part(),
        }
    }

    /// Turns the green channel around. Twice gives the same picture again.
    pub fn flip_green(&mut self) {
        if self.channels < 3 {
            return;
        }
        match &mut self.px {
            Px::B8(v) => v.chunks_exact_mut(self.channels).for_each(|p| p[1] = !p[1]),
            Px::B16(v) => v.chunks_exact_mut(self.channels).for_each(|p| p[1] = !p[1]),
        }
    }
}

/// Width and height if a picture of that size is read at all.
pub fn fits(w: usize, h: usize) -> Result<(), String> {
    if w == 0 || h == 0 {
        Err("a picture without pixels".into())
    } else if w > LONGEST || h > LONGEST || w.saturating_mul(h) > MOST_PIXELS {
        Err(format!("{w} x {h} pixels is more than this program reads (16384 x 16384)"))
    } else {
        Ok(())
    }
}

/// Bytes that decoding will need, from the first bytes of the file. A guess for planning, not a check.
pub fn room(bytes: &[u8], format: Format) -> u64 {
    let size = match format {
        Format::Png => png_size(bytes),
        Format::Tga => tga::size(bytes),
        _ => image::ImageReader::new(Cursor::new(bytes)).with_guessed_format().ok().and_then(|r| r.into_dimensions().ok()),
    };
    let (w, h) = size.unwrap_or((0, 0));
    let deep = if format == Format::Png && bytes.get(24) == Some(&16) { 2 } else { 1 };
    // The picture itself, and the slopes at half its size
    w as u64 * h as u64 * (4 * deep + 4)
}

fn png_size(b: &[u8]) -> Option<(u32, u32)> {
    let n = |at: usize| Some(u32::from_be_bytes(b.get(at..at + 4)?.try_into().ok()?));
    Some((n(16)?, n(20)?))
}

pub fn read(bytes: &[u8], name: &str) -> Result<Picture, String> {
    let format = Format::of(bytes, name).ok_or_else(|| unknown(bytes))?;
    match format {
        Format::Png => read_png(bytes),
        Format::Tga => tga::read(bytes),
        _ => read_other(bytes, format),
    }
}

fn unknown(bytes: &[u8]) -> String {
    if bytes.is_empty() {
        "the file is empty".into()
    } else if bytes.starts_with(b"version https://git-lfs") {
        "a Git LFS pointer, run `git lfs pull`".into()
    } else {
        "not a picture this program can read".into()
    }
}

fn read_png(bytes: &[u8]) -> Result<Picture, String> {
    let told = |e: png::DecodingError| format!("damaged PNG: {e}");
    let (w, h) = png_size(bytes).ok_or("damaged PNG: it ends within its first bytes")?;
    fits(w as usize, h as usize)?;
    // Metadata may be large, but not without end.
    let mut d = png::Decoder::new_with_limits(Cursor::new(bytes), png::Limits { bytes: 256 << 20 });
    d.set_transformations(png::Transformations::EXPAND);
    d.set_ignore_text_chunk(true);
    let mut r = d.read_info().map_err(told)?;
    let palette = r.info().palette.as_ref().filter(|_| r.info().color_type == png::ColorType::Indexed).map(|p| p.len() / 3);
    let (color, depth) = r.output_color_type();
    let channels = color.samples();
    let size = r.output_buffer_size().ok_or("too large for this computer")?;
    let mut data = vec![0; size];
    let used = r.next_frame(&mut data).map_err(told)?.buffer_size();
    data.truncate(used);
    let px = match depth {
        png::BitDepth::Sixteen => Px::B16(data.as_chunks::<2>().0.iter().map(|b| u16::from_be_bytes([b[0], b[1]])).collect()),
        _ => Px::B8(data),
    };
    whole(Picture { w: w as usize, h: h as usize, channels, px, format: Format::Png, palette, lossy: false })
}

/// Everything else relies on this, so it is checked once more at the end.
pub fn whole(p: Picture) -> Result<Picture, String> {
    let n = match &p.px {
        Px::B8(v) => v.len(),
        Px::B16(v) => v.len(),
    };
    if n == p.w * p.h * p.channels { Ok(p) } else { Err("the picture has not as many pixels as its header says".into()) }
}

fn read_other(bytes: &[u8], format: Format) -> Result<Picture, String> {
    use image::DynamicImage as D;
    let told = |e: image::ImageError| format!("damaged {}: {e}", format.name());
    let kind = match format {
        Format::Jpeg => image::ImageFormat::Jpeg,
        Format::Bmp => image::ImageFormat::Bmp,
        Format::WebP => image::ImageFormat::WebP,
        _ => image::ImageFormat::Tiff,
    };
    let reader = || image::ImageReader::with_format(Cursor::new(bytes), kind);
    let (w, h) = reader().into_dimensions().map_err(told)?;
    fits(w as usize, h as usize)?;
    let mut r = reader();
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(3 << 30);
    r.limits(limits);
    let (channels, px) = match r.decode().map_err(told)? {
        D::ImageLuma8(p) => (1, Px::B8(p.into_raw())),
        D::ImageLumaA8(p) => (2, Px::B8(p.into_raw())),
        D::ImageRgb8(p) => (3, Px::B8(p.into_raw())),
        D::ImageRgba8(p) => (4, Px::B8(p.into_raw())),
        D::ImageLuma16(p) => (1, Px::B16(p.into_raw())),
        D::ImageLumaA16(p) => (2, Px::B16(p.into_raw())),
        D::ImageRgb16(p) => (3, Px::B16(p.into_raw())),
        D::ImageRgba16(p) => (4, Px::B16(p.into_raw())),
        _ => return Err("floating point pixels are not supported".into()),
    };
    // The lossless kind of WebP is named VP8L.
    let lossy = format == Format::Jpeg || format == Format::WebP && !bytes[..bytes.len().min(4096)].windows(4).any(|w| w == b"VP8L");
    whole(Picture { w: w as usize, h: h as usize, channels, px, format, palette: None, lossy })
}
