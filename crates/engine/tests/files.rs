//! Reading and writing: nothing but green may change, and damaged files may not do any harm.

use normalwright_engine::flip::flip;
use normalwright_engine::picture::{Format, Px, read};
use normalwright_sample::{BitDepth, ColorType, example, made, png};

fn part(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut all = (data.len() as u32).to_be_bytes().to_vec();
    all.extend(kind);
    all.extend(data);
    let mut c = crc32fast::Hasher::new();
    c.update(kind);
    c.update(data);
    all.extend(c.finalize().to_be_bytes());
    all
}

/// Puts parts behind the header of a PNG.
fn with(b: &[u8], parts: &[(&[u8; 4], &[u8])]) -> Vec<u8> {
    let mut out = b[..33].to_vec();
    parts.iter().for_each(|(k, d)| out.extend(part(k, d)));
    out.extend(&b[33..]);
    out
}

fn has(b: &[u8], kind: &[u8; 4], data: &[u8]) -> bool {
    let p = part(kind, data);
    b.windows(p.len()).any(|w| w == p)
}

/// Turned once, only green is different. Turned twice, the pixels are the first ones again.
fn both_ways(bytes: &[u8], name: &str) -> Vec<u8> {
    let first = read(bytes, name).unwrap();
    let one = flip(bytes, name).unwrap();
    let ending = if one.format == Format::Tga { "x.tga" } else { "x.png" };
    let turned = read(&one.bytes, ending).unwrap();
    assert_eq!((turned.w, turned.h, turned.channels, turned.depth()), (first.w, first.h, first.channels, first.depth()), "{name}");
    let differs = |i: usize| match (&first.px, &turned.px) {
        (Px::B8(a), Px::B8(b)) => (a[i] != b[i], a[i] == !b[i]),
        (Px::B16(a), Px::B16(b)) => (a[i] != b[i], a[i] == !b[i]),
        _ => panic!("another depth"),
    };
    for i in 0..first.w * first.h * first.channels {
        let (changed, opposite) = differs(i);
        assert!(if i % first.channels == 1 { opposite } else { !changed }, "{name}, value {i}");
    }
    let two = flip(&one.bytes, ending).unwrap();
    assert!(read(&two.bytes, ending).unwrap().px == first.px, "{name}");
    one.bytes
}

#[test]
fn a_png_keeps_everything_but_green() {
    let v = made("rock", 200, 100, 1);
    let notes: [(&[u8; 4], &[u8]); 4] =
        [(b"gAMA", &45455u32.to_be_bytes()), (b"pHYs", &[0, 0, 11, 19, 0, 0, 11, 19, 1]), (b"tEXt", b"Author\0nobody"), (b"zzZz", b"unknown")];
    for b in [v.png8(), v.png16()] {
        let out = both_ways(&with(&b, &notes), "a.png");
        notes.iter().for_each(|(k, d)| assert!(has(&out, k, d), "{:?}", std::str::from_utf8(*k)));
    }
}

#[test]
fn alpha_and_a_see_through_colour_stay() {
    let v = made("rock", 64, 64, 1);
    let rgba: Vec<u8> = v.rgb8().as_chunks::<3>().0.iter().enumerate().flat_map(|(i, p)| [p[0], p[1], p[2], i as u8]).collect();
    both_ways(&png(64, 64, ColorType::Rgba, BitDepth::Eight, &rgba), "a.png");
    let b = with(&v.png8(), &[(b"tRNS", &[0, 10, 0, 20, 0, 30])]);
    let out = both_ways(&b, "a.png");
    assert!(has(&out, b"tRNS", &[0, 10, 0, 235, 0, 30]));
}

#[test]
fn a_palette_is_turned_without_touching_the_pixels() {
    let index: Vec<u8> = (0..64 * 64).map(|i| (i % 7) as u8).collect();
    let mut file = Vec::new();
    let mut e = ::png::Encoder::new(&mut file, 64, 64);
    e.set_color(ColorType::Indexed);
    e.set_palette((0..7u8).flat_map(|i| [100 + i, 120 + 3 * i, 240 + i]).collect::<Vec<u8>>());
    let mut w = e.write_header().unwrap();
    w.write_image_data(&index).unwrap();
    w.finish().unwrap();
    let out = both_ways(&file, "a.png");
    assert_eq!(out.len(), file.len());
    assert_eq!(read(&out, "a.png").unwrap().palette, Some(7));
}

#[test]
fn a_tga_stays_a_tga() {
    let v = made("rock", 65, 33, 1);
    for packed in [false, true] {
        let mut b = v.tga(packed);
        b.extend(b"something at the end TRUEVISION-XFILE.\0");
        let out = both_ways(&b, "a.tga");
        assert_eq!(out.len(), b.len());
        assert!(out.ends_with(b"something at the end TRUEVISION-XFILE.\0"));
        assert!(read(&b, "a.tga").unwrap().px == read(&v.png8(), "a.png").unwrap().px, "rows and colours in the right order");
    }
}

#[test]
fn other_formats_become_a_png_with_the_same_pixels() {
    let v = made("rock", 120, 80, 1);
    let rgb = image::RgbImage::from_raw(120, 80, v.rgb8()).unwrap();
    for (f, name) in [(image::ImageFormat::Bmp, "a.bmp"), (image::ImageFormat::Tiff, "a.tif"), (image::ImageFormat::WebP, "a.webp")] {
        let mut b = std::io::Cursor::new(Vec::new());
        rgb.write_to(&mut b, f).unwrap();
        both_ways(b.get_ref(), name);
    }
    both_ways(&v.jpeg(90), "a.jpg");
}

#[test]
fn grey_and_moving_pictures_are_refused() {
    let grey = png(16, 16, ColorType::Grayscale, BitDepth::Eight, &[9; 256]);
    assert!(flip(&grey, "a.png").is_err());
    let moving = with(&made("rock", 16, 16, 1).png8(), &[(b"acTL", &[0, 0, 0, 1, 0, 0, 0, 0])]);
    assert!(flip(&moving, "a.png").is_err());
}

/// Everything that a file can be cut to or changed to has to end in an answer, not in a crash.
fn harm(bytes: &[u8], name: &str) {
    use normalwright_engine::check::judge;
    use normalwright_engine::find::{Candidate, How, Source};
    let try_it = |b: &[u8]| {
        if let Ok(p) = read(b, name) {
            let map = Candidate {
                source: Source::File(name.into()),
                name: name.into(),
                path: name.into(),
                how: How::Name,
                materials: vec![],
                models: vec![],
                import: None,
            };
            judge(&p, &map, b.len());
        }
        let _ = flip(b, name);
        if let Ok(mut m) = normalwright_engine::gltf::Model::read(b) {
            for s in m.normal_maps(std::path::Path::new("folder")) {
                let _ = m.image(s.image);
                let _ = m.replace(s.image, b"new", "image/png");
            }
            let _ = m.write();
        }
    };
    for n in (0..bytes.len().min(80)).chain((80..bytes.len()).step_by(bytes.len() / 60 + 1)) {
        try_it(&bytes[..n]);
    }
    let mut seed = 7u64;
    let mut next = |n: usize| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) as usize % n
    };
    for round in 0..400 {
        let mut b = bytes.to_vec();
        for _ in 0..1 + round % 4 {
            // The start of a file holds the numbers that do harm.
            let at = if round % 2 == 0 { next(b.len().min(1600)) } else { next(b.len()) };
            b[at] = [0, 0xff, 0x7f, 0x80, next(256) as u8][next(5)];
        }
        try_it(&b);
    }
}

#[test]
fn damaged_pngs_do_no_harm() {
    harm(&made("rock", 40, 30, 1).png8(), "a.png");
    harm(&made("rock", 40, 30, 1).png16(), "a.png");
}

#[test]
fn damaged_tgas_do_no_harm() {
    harm(&made("rock", 40, 30, 1).tga(false), "a.tga");
    harm(&made("rock", 40, 30, 1).tga(true), "a.tga");
}

#[test]
fn damaged_jpegs_do_no_harm() {
    harm(&made("rock", 40, 30, 1).jpeg(80), "a.jpg");
}

#[test]
fn damaged_models_do_no_harm() {
    harm(&example::model(&made("rock", 40, 30, 1).png8(), "n", "m"), "a.glb");
}

#[test]
fn a_file_that_promises_too_much_is_refused_at_once() {
    let mut b = made("rock", 16, 16, 1).png8();
    b[16..24].copy_from_slice(&[0, 1, 0, 0, 0, 1, 0, 0]);
    let mut c = crc32fast::Hasher::new();
    c.update(&b[12..29]);
    let sum = c.finalize().to_be_bytes();
    b[29..33].copy_from_slice(&sum);
    assert!(read(&b, "a.png").unwrap_err().contains("more than this program reads"));
    let mut t = made("rock", 16, 16, 1).tga(false);
    t[12..16].copy_from_slice(&[0xff; 4]);
    assert!(read(&t, "a.tga").is_err());
}
