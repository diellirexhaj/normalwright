//! Whole folders: what is found in them, what is planned and what is written.

use normalwright_engine::fix::{self, Choice, What};
use normalwright_engine::gltf::{Model, load};
use normalwright_engine::*;
use normalwright_sample::{example, made};
use std::path::{Path, PathBuf};
use tempfile::TempDir;

fn look(folder: &Path) -> (Found, Vec<Checked>) {
    let mut found = find(&[folder.to_path_buf()], &Options::default());
    let maps = check(std::mem::take(&mut found.maps), &Watch::default(), |_, _| {});
    (found, maps)
}

fn put(folder: &Path, name: &str, bytes: impl AsRef<[u8]>) -> PathBuf {
    let p = folder.join(name);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(&p, bytes).unwrap();
    p
}

fn state(folder: &Path) -> Vec<(String, Vec<u8>, std::time::SystemTime)> {
    let files = walkdir::WalkDir::new(folder).sort_by_file_name().into_iter().map(Result::unwrap).filter(|e| e.file_type().is_file());
    files.map(|e| (find::shown(e.path(), folder), std::fs::read(e.path()).unwrap(), e.metadata().unwrap().modified().unwrap())).collect()
}

fn write(plan: &fix::Plan, out: &Path) -> Vec<Result<PathBuf, String>> {
    fix::write_all(plan, out, &Watch::default(), |_, _| {})
}

fn names(plan: &fix::Plan) -> Vec<&str> {
    plan.outputs.iter().map(|o| o.to.as_str()).collect()
}

#[test]
fn the_example_holds_what_was_put_in() {
    let dir = TempDir::new().unwrap();
    let home = dir.path().join("Old Harbour");
    example::write(&home).unwrap();
    assert!(example::write(&home).is_err(), "never into a folder that is there");
    let before = state(&home);
    let (found, maps) = look(&home);
    let (target, why) = suggest(&found);
    assert_eq!(target, Convention::OpenGl);
    assert!(why.contains("Godot"));
    let all: Vec<(String, String)> = maps
        .iter()
        .map(|c| (c.map.path.clone(), c.findings(target).iter().filter(|f| f.level > Level::Info).map(|f| f.rule.name()).collect::<Vec<_>>().join(" ")))
        .collect();
    let want = [
        ("ground/cobbles_normal.png", ""),
        ("ground/sand_normal.tga", ""),
        ("ground/sand_ripples_seamless_normal.png", "seam"),
        ("ground/shore_rock_normal.jpg", "wrong-convention"),
        ("houses/bricks_nor_dx.png", "wrong-convention"),
        ("houses/plaster_normal.png", "not-a-normal-map"),
        ("houses/roof_scales_normal.png", "wrong-convention"),
        ("houses/shutter_grooves_normal.png", ""),
        ("props/barrel.glb > barrel_rivets", "wrong-convention"),
        ("ship/deck_tiles_normal.png", ""),
        ("ship/hull_rivets_normal_gl.png", "wrong-convention name-conflict"),
        ("ship/mast_bark.png", ""),
        ("ship/net_n.png", ""),
        ("ship/old_bell_normal.png", ""),
    ];
    assert_eq!(all, want.map(|(a, b)| (a.to_string(), b.to_string())));

    let plan = fix::plan(&maps, &found.root, target, &Choice::default());
    let to =
        ["ground/shore_rock_normal.png", "houses/bricks_nor_gl.png", "houses/roof_scales_normal.png", "props/barrel.glb", "ship/hull_rivets_normal_gl.png"];
    assert_eq!(names(&plan), to);
    assert_eq!(plan.not, []);
    let out = dir.path().join("out");
    assert!(write(&plan, &out).iter().all(Result::is_ok));
    assert_eq!(state(&home), before, "originals stay as they are");

    // The copies are right, and a second time nothing is written over.
    let (_, copies) = look(&out);
    assert_eq!(copies.len(), 5);
    assert!(copies.iter().all(|c| matches!(c.verdict(target), Verdict::Fits(_))));
    let written = state(&out);
    assert!(write(&plan, &out).iter().all(|r| r.as_ref().is_err_and(|e| e.contains("exists already"))));
    assert_eq!(state(&out), written);

    // Turned back, the pixels are the first ones again.
    let back = fix::plan(&copies, &out, Convention::DirectX, &Choice { keep_names: true, ..Choice::default() });
    let again = dir.path().join("again");
    assert!(write(&back, &again).iter().all(Result::is_ok));
    let pixels = |p: PathBuf| picture::read(&std::fs::read(&p).unwrap(), &p.to_string_lossy()).unwrap().px;
    assert!(pixels(home.join("houses/roof_scales_normal.png")) == pixels(again.join("houses/roof_scales_normal.png")));
    assert!(pixels(home.join("houses/bricks_nor_dx.png")) == pixels(again.join("houses/bricks_nor_gl.png")));
    assert!(pixels(home.join("ground/shore_rock_normal.jpg")) == pixels(again.join("ground/shore_rock_normal.png")));
}

#[test]
fn engines_are_known_by_their_files() {
    let dir = TempDir::new().unwrap();
    let v = made("bricks", 256, 256, 1);
    put(dir.path(), "game/Game.uproject", "{}");
    put(dir.path(), "game/Content/wall_normal.png", v.png8());
    let (found, maps) = look(&dir.path().join("game/Content"));
    assert_eq!(suggest(&found).0, Convention::DirectX);
    assert!(unchecked(&found).unwrap().contains("not checked"));
    assert!(matches!(maps[0].verdict(Convention::DirectX), Verdict::Wrong(Sure::Clear)));

    put(dir.path(), "unity/ProjectSettings/ProjectVersion.txt", "m_EditorVersion: 6000.0.1f1");
    put(dir.path(), "unity/Assets/a_normal.png", v.png8());
    put(dir.path(), "unity/Assets/a_normal.png.meta", "TextureImporter:\n  bumpmap:\n    convertToNormalMap: 0\n    flipGreenChannel: 1\n  textureType: 1\n");
    put(dir.path(), "unity/Assets/height.png", v.png8());
    put(dir.path(), "unity/Assets/height.png.meta", "TextureImporter:\n  bumpmap:\n    convertToNormalMap: 1\n");
    let (found, maps) = look(&dir.path().join("unity"));
    assert_eq!(suggest(&found).0, Convention::OpenGl);
    assert_eq!(maps.len(), 1, "a picture that Unity makes a normal map from is a height map");
    // Unity turns this one, so an OpenGL map is wrong there.
    assert!(matches!(maps[0].verdict(Convention::OpenGl), Verdict::Wrong(_)));
}

#[test]
fn gltf_files_say_what_is_a_normal_map() {
    let dir = TempDir::new().unwrap();
    let v = made("bricks", 512, 512, 1);
    put(dir.path(), "maps/wall_nor_dx.png", v.clone().directx().png8());
    put(dir.path(), "maps/strange name.png", v.clone().png8());
    let doc = r#"{"asset":{"version":"2.0"},"extras":{"a":0.1},
        "images":[{"uri":"maps/wall_nor_dx.png"},{"uri":"maps/strange%20name.png"},{"uri":"https://a.b/c.png"},{"uri":"../../../up.png"}],
        "textures":[{"source":0},{"source":1},{"source":2},{"source":3}],
        "materials":[{"name":"Wall","normalTexture":{"index":0}},{"name":"Floor","normalTexture":{"index":1}},{"name":"Web","normalTexture":{"index":2}}]}"#;
    put(dir.path(), "house.gltf", doc);
    let (found, maps) = look(dir.path());
    assert_eq!(
        maps.iter().map(|c| (c.map.path.as_str(), c.map.how)).collect::<Vec<_>>(),
        [("maps/strange name.png", How::Material), ("maps/wall_nor_dx.png", How::Material)]
    );
    assert_eq!(found.skipped.len(), 1, "nothing is fetched from the web");
    // A model needs OpenGL, whatever the engine wants.
    let plan = fix::plan(&maps, &found.root, Convention::DirectX, &Choice::default());
    assert_eq!(names(&plan), ["house.gltf", "maps/wall_nor_gl.png"]);
    let out = dir.path().join("out");
    assert!(write(&plan, &out).iter().all(Result::is_ok));
    let new = std::fs::read_to_string(out.join("house.gltf")).unwrap();
    assert!(new.contains("maps/wall_nor_gl.png") && new.contains("maps/strange%20name.png") && new.contains("0.1"), "{new}");
}

#[test]
fn a_model_keeps_its_other_parts() {
    let dir = TempDir::new().unwrap();
    // JPEG in a GLB becomes a PNG, which is larger, so everything behind it moves.
    let file = put(dir.path(), "a.glb", example::model(&made("rivets", 256, 256, 1).directx().jpeg(80), "n", "Metal"));
    let (found, maps) = look(dir.path());
    let plan = fix::plan(&maps, &found.root, Convention::OpenGl, &Choice::default());
    assert!(matches!(&plan.outputs[0].what, What::Model { turn, .. } if turn == &[0]));
    let out = dir.path().join("out");
    let new = write(&plan, &out).remove(0).unwrap();
    // The places of the triangles are the last 12 bytes of the data in both.
    let (a, b) = (load(&file).unwrap(), load(&new).unwrap());
    assert_eq!(a[a.len() - 12..], b[b.len() - 12..]);
    assert_eq!(b.len() % 4, 0);
    assert_eq!(u32::from_le_bytes(b[8..12].try_into().unwrap()) as usize, b.len());
    let m = Model::read(&b).unwrap();
    assert!(m.image(0).unwrap().starts_with(b"\x89PNG"));
    let (_, copies) = look(&out);
    assert!(matches!(copies[0].verdict(Convention::OpenGl), Verdict::Fits(_)));
}

#[test]
fn choices_are_kept() {
    let dir = TempDir::new().unwrap();
    let v = made("bricks", 256, 256, 1);
    put(dir.path(), "right_normal.png", v.png8());
    put(dir.path(), "wrong_normal.png", v.clone().directx().png8());
    put(dir.path(), "straight_normal_dx.png", made("grooves", 256, 256, 0).png8());
    let (found, maps) = look(dir.path());
    let plan = |c: Choice| names(&fix::plan(&maps, &found.root, Convention::OpenGl, &c)).join(" ");
    assert_eq!(plan(Choice::default()), "wrong_normal.png");
    assert_eq!(plan(Choice { names: true, ..Choice::default() }), "straight_normal_gl.png wrong_normal.png");
    assert_eq!(plan(Choice { names: true, keep_names: true, ..Choice::default() }), "straight_normal_dx.png wrong_normal.png");
    assert_eq!(plan(Choice { always: ["right_normal.png".into()].into(), never: ["wrong_normal.png".into()].into(), ..Choice::default() }), "right_normal.png");
}

#[test]
fn names_that_meet_are_not_lost() {
    let dir = TempDir::new().unwrap();
    let v = made("bricks", 256, 256, 1).directx();
    put(dir.path(), "a_normal.jpg", v.jpeg(95));
    put(dir.path(), "a_normal.png", v.png8());
    let (found, maps) = look(dir.path());
    let plan = fix::plan(&maps, &found.root, Convention::OpenGl, &Choice::default());
    assert_eq!((plan.outputs.len(), plan.not.len()), (1, 1));
}

#[test]
fn files_that_cannot_be_read_are_said() {
    let dir = TempDir::new().unwrap();
    put(dir.path(), "cut_normal.png", &made("rock", 64, 64, 1).png8()[..200]);
    put(dir.path(), "empty_normal.png", "");
    put(dir.path(), "text_normal.tga", "not a picture");
    put(dir.path(), "wall_normal.dds", "DDS ");
    put(dir.path(), "photo.jpg", "not a picture either");
    put(dir.path(), "bad.glb", "glTF");
    let (found, maps) = look(dir.path());
    assert_eq!(maps.len(), 3);
    assert!(maps.iter().all(|c| c.report.is_err()));
    assert_eq!(found.skipped.len(), 2);
}

#[test]
fn pictures_without_a_name_are_only_taken_when_they_are_sure() {
    let dir = TempDir::new().unwrap();
    put(dir.path(), "tile_01.png", made("cobbles", 256, 256, 1).png8());
    let blue: Vec<u8> = (0..256 * 256).flat_map(|i| [100 + (i % 40) as u8, 120, 230]).collect();
    put(dir.path(), "sky.png", normalwright_sample::png(256, 256, normalwright_sample::ColorType::Rgb, normalwright_sample::BitDepth::Eight, &blue));
    let (_, maps) = look(dir.path());
    assert_eq!(maps.iter().map(|c| c.map.path.as_str()).collect::<Vec<_>>(), ["tile_01.png"]);
}

#[test]
fn a_check_can_be_stopped() {
    let dir = TempDir::new().unwrap();
    put(dir.path(), "a_normal.png", made("rock", 64, 64, 1).png8());
    let found = find(&[dir.path().to_path_buf()], &Options::default());
    let watch = Watch::default();
    watch.stop.store(true, std::sync::atomic::Ordering::Relaxed);
    assert!(check(found.maps, &watch, |_, _| {}).is_empty());
}
