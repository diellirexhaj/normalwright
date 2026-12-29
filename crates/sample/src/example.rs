//! A small made-up game project with maps that are right, wrong and undecided. The program shows it
//! when somebody has no files at hand, and the tests check that it finds exactly what was put in.

use crate::{Vectors, jpeg, made, png};
use serde_json::json;

/// All files of the example, with their paths
pub fn files() -> Vec<(&'static str, Vec<u8>)> {
    // Each picture is made on its own, so they can be made at the same time.
    let jobs: Vec<(&'static str, fn() -> Vec<u8>)> = vec![
        ("project.godot", || b"config_version=5\n\n[application]\n\nconfig/name=\"Old Harbour\"\n".to_vec()),
        ("ground/cobbles_normal.png", || made("cobbles", 1024, 1024, 3).grainy(0.01, 1).png8()),
        ("ground/cobbles_albedo.jpg", albedo),
        ("ground/sand_normal.tga", || made("sand", 512, 512, 4).tga(true)),
        ("ground/sand_ripples_seamless_normal.png", cut_sand),
        ("ground/shore_rock_normal.jpg", || made("rock", 1024, 1024, 8).directx().grainy(0.01, 2).jpeg(92)),
        ("houses/bricks_nor_dx.png", || made("bricks", 1024, 1024, 5).directx().grainy(0.01, 3).png8()),
        ("houses/roof_scales_normal.png", || made("scales", 1024, 1024, 6).directx().png8()),
        ("houses/shutter_grooves_normal.png", || made("grooves", 512, 512, 0).png8()),
        ("houses/plaster_normal.png", height),
        ("ship/hull_rivets_normal_gl.png", || made("rivets", 1024, 1024, 7).directx().png8()),
        ("ship/deck_tiles_normal.png", || made("hexagons", 512, 512, 9).png16()),
        ("ship/net_n.png", || made("weave", 512, 512, 2).png8()),
        ("ship/old_bell_normal.png", || made("dents", 512, 512, 12).directx().png8()),
        ("ship/old_bell_normal.png.import", || {
            b"[remap]\n\nimporter=\"texture\"\n\n[params]\n\ncompress/normal_map=1\nprocess/normal_map_invert_y=true\n".to_vec()
        }),
        ("ship/mast_bark.png", || made("bark", 512, 512, 13).png8()),
        ("props/barrel.glb", || model(&made("rivets", 512, 512, 21).directx().png8(), "barrel_rivets", "Barrel")),
    ];
    std::thread::scope(|s| {
        let all: Vec<_> = jobs.into_iter().map(|(name, f)| (name, s.spawn(f))).collect();
        all.into_iter().map(|(name, t)| (name, t.join().expect("a picture"))).collect()
    })
}

/// Writes the example into a folder that does not exist yet.
pub fn write(folder: &std::path::Path) -> std::io::Result<()> {
    if folder.exists() {
        return Err(std::io::Error::new(std::io::ErrorKind::AlreadyExists, format!("{} exists already", folder.display())));
    }
    for (name, bytes) in files() {
        let to = folder.join(name);
        std::fs::create_dir_all(to.parent().unwrap_or(folder))?;
        std::fs::write(to, bytes)?;
    }
    Ok(())
}

/// Sand of which a part was cut off, so that its edges do not fit any more
fn cut_sand() -> Vec<u8> {
    let v = made("sand", 640, 640, 15);
    let rows = v.v.as_chunks::<640>().0.iter().take(512).flat_map(|r| r[..512].iter().copied()).collect();
    Vectors { w: 512, h: 512, v: rows }.png8()
}

/// A height map that was named wrong
fn height() -> Vec<u8> {
    let f = crate::surface("rock", 30);
    let grey: Vec<u8> = (0..512 * 512).flat_map(|i| [(f((i % 512) as f64 / 512.0, (i / 512) as f64 / 512.0).clamp(0.0, 1.0) * 255.0) as u8; 3]).collect();
    png(512, 512, png::ColorType::Rgb, png::BitDepth::Eight, &grey)
}

fn albedo() -> Vec<u8> {
    let f = crate::surface("cobbles", 3);
    let rgb: Vec<u8> = (0..512 * 512)
        .flat_map(|i| {
            let h = f((i % 512) as f64 / 512.0, 1.0 - (i / 512) as f64 / 512.0).clamp(0.0, 1.0);
            [70.0 + 90.0 * h, 66.0 + 82.0 * h, 62.0 + 70.0 * h].map(|v| v as u8)
        })
        .collect();
    jpeg(512, 512, &rgb, 85)
}

/// A square of two triangles as a GLB, with one picture as its normal map
pub fn model(picture: &[u8], picture_name: &str, material: &str) -> Vec<u8> {
    let mut bin: Vec<u8> = Vec::new();
    let mut views = Vec::new();
    let mut part = |data: Vec<u8>, bin: &mut Vec<u8>| {
        views.push(json!({"buffer": 0, "byteOffset": bin.len(), "byteLength": data.len()}));
        bin.extend(data);
        bin.resize(bin.len().next_multiple_of(4), 0);
    };
    let floats = |v: &[f32]| v.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>();
    part(floats(&[-1.0, -1.0, 0.0, 1.0, -1.0, 0.0, 1.0, 1.0, 0.0, -1.0, 1.0, 0.0]), &mut bin);
    part(floats(&[0.0, 0.0, 1.0].repeat(4)), &mut bin);
    // The picture lies in the middle, so that something has to move when its size changes.
    part(picture.to_vec(), &mut bin);
    part(floats(&[0.0, 1.0, 1.0, 1.0, 1.0, 0.0, 0.0, 0.0]), &mut bin);
    part([0u16, 1, 2, 0, 2, 3].iter().flat_map(|v| v.to_le_bytes()).collect(), &mut bin);
    let mime = if picture.starts_with(&[0xff, 0xd8]) { "image/jpeg" } else { "image/png" };
    let doc = json!({
        "asset": {"version": "2.0"},
        "scene": 0,
        "scenes": [{"nodes": [0]}],
        "nodes": [{"mesh": 0, "name": material}],
        "meshes": [{"primitives": [{"attributes": {"POSITION": 0, "NORMAL": 1, "TEXCOORD_0": 2}, "indices": 3, "material": 0}]}],
        "materials": [{"name": material, "normalTexture": {"index": 0, "scale": 0.8}}],
        "textures": [{"source": 0}],
        "images": [{"name": picture_name, "mimeType": mime, "bufferView": 2}],
        "accessors": [
            {"bufferView": 0, "componentType": 5126, "count": 4, "type": "VEC3", "min": [-1.0, -1.0, 0.0], "max": [1.0, 1.0, 0.0]},
            {"bufferView": 1, "componentType": 5126, "count": 4, "type": "VEC3"},
            {"bufferView": 3, "componentType": 5126, "count": 4, "type": "VEC2"},
            {"bufferView": 4, "componentType": 5123, "count": 6, "type": "SCALAR"}
        ],
        "bufferViews": views,
        "buffers": [{"byteLength": bin.len()}]
    });
    let mut text = doc.to_string().into_bytes();
    text.resize(text.len().next_multiple_of(4), b' ');
    let mut out = Vec::new();
    for n in [0x4654_6c67, 2, (28 + text.len() + bin.len()) as u32, text.len() as u32, 0x4e4f_534a] {
        out.extend(n.to_le_bytes());
    }
    out.extend(text);
    out.extend((bin.len() as u32).to_le_bytes());
    out.extend(0x004e_4942u32.to_le_bytes());
    out.extend(bin);
    out
}
