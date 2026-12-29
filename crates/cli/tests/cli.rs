use normalwright_sample::{example, made};
use std::path::Path;
use std::process::{Command, Output};
use tempfile::TempDir;

fn run(folder: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_nwright")).args(args).current_dir(folder).output().unwrap()
}

fn said(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr)
}

fn harbour() -> TempDir {
    let dir = TempDir::new().unwrap();
    example::write(&dir.path().join("game")).unwrap();
    dir
}

#[test]
fn check_says_what_is_wrong_and_fails() {
    let dir = harbour();
    let o = run(dir.path(), &["check", "game"]);
    let text = said(&o);
    assert_eq!(o.status.code(), Some(1), "{text}");
    for part in [
        "Needed: OpenGL (a suggestion: project.godot belongs to Godot",
        "14 maps: 7 right, 5 wrong, 1 where the pixels cannot say",
        "name-conflict: the name says OpenGL, the pixels are DirectX",
    ] {
        assert!(text.contains(part), "{part}\n{text}");
    }
    assert!(!text.contains("ship/net_n.png"), "maps that are fine are only listed with --all");
    assert!(said(&run(dir.path(), &["check", "game", "--all"])).contains("ship/net_n.png"));
    assert!(!text.contains('\x1b'), "no colours in a file");
}

#[test]
fn levels_and_patterns_change_the_exit_code() {
    let dir = harbour();
    let code = |args: &[&str]| run(dir.path(), args).status.code();
    assert_eq!(code(&["check", "game", "--fail-on", "never"]), Some(0));
    assert_eq!(code(&["check", "game/ground/cobbles_normal.png"]), Some(0));
    assert_eq!(code(&["check", "game/ground/cobbles_normal.png", "--target", "directx"]), Some(1));
    let seam = "game/ground/sand_ripples_seamless_normal.png";
    assert_eq!(code(&["check", seam]), Some(1));
    assert_eq!(code(&["check", seam, "--fail-on", "error"]), Some(0));
    assert_eq!(code(&["check", seam, "--rule", "seam=off"]), Some(0));
    assert_eq!(code(&["check", seam, "--rule", "seam=error", "--fail-on", "error"]), Some(1));
    assert_eq!(code(&["check", "game", "--ignore", "houses/**", "--ignore", "props/**", "--ignore", "ship/hull*", "--ignore", "ground/s*"]), Some(0));
    assert_eq!(code(&["check", "game", "--rule", "nothing=off"]), Some(2));
    assert_eq!(code(&["check", "not there"]), Some(2));
    assert_eq!(code(&["check"]), Some(2));
    std::fs::create_dir(dir.path().join("empty")).unwrap();
    assert_eq!(code(&["check", "empty"]), Some(2), "looking at nothing must not pass");
    std::fs::write(dir.path().join("empty/bad_normal.png"), "x").unwrap();
    assert_eq!(code(&["check", "empty"]), Some(2));
}

#[test]
fn json_can_be_read_by_scripts() {
    let dir = harbour();
    let o = run(dir.path(), &["check", "game", "--json"]);
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!((v["version"].as_i64(), v["target"]["convention"].as_str(), v["target"]["suggested"].as_bool()), (Some(1), Some("opengl"), Some(true)));
    let maps = v["maps"].as_array().unwrap();
    assert_eq!(maps.len(), 14);
    let hull = maps.iter().find(|m| m["path"] == "ship/hull_rivets_normal_gl.png").unwrap();
    assert_eq!((&hull["pixels"], &hull["sure"], &hull["name"], &hull["verdict"]), (&"directx".into(), &"clear".into(), &"opengl".into(), &"wrong".into()));
    assert_eq!(hull["findings"][0]["rule"], "wrong-convention");
    assert!(hull["score"].as_f64().unwrap() < -0.9);
}

#[test]
fn github_gets_notes_for_files() {
    let dir = harbour();
    let out = Command::new(env!("CARGO_BIN_EXE_nwright"))
        .args(["check", "game", "--github"])
        .current_dir(dir.path())
        .env("GITHUB_WORKSPACE", dir.path())
        .output()
        .unwrap();
    let text = said(&out);
    assert!(text.contains("::error file=game/houses/bricks_nor_dx.png,title=wrong-convention::"), "{text}");
}

/// The same folder can have two names. On macOS the folder for temporary files always has.
#[test]
fn github_finds_files_through_a_link() {
    let dir = harbour();
    let (real, link) = (dir.path().join("game"), dir.path().join("link"));
    #[cfg(unix)]
    std::os::unix::fs::symlink(&real, &link).unwrap();
    #[cfg(windows)]
    assert!(Command::new("cmd").args(["/c", "mklink", "/J"]).arg(&link).arg(&real).output().unwrap().status.success());
    for (from, workspace) in [(&real, &link), (&link, &real)] {
        let out = Command::new(env!("CARGO_BIN_EXE_nwright"))
            .args(["check", "houses", "--github"])
            .current_dir(from)
            .env("GITHUB_WORKSPACE", workspace)
            .output()
            .unwrap();
        let text = said(&out);
        assert!(text.contains("error file=houses/bricks_nor_dx.png,title=wrong-convention"), "{text}");
    }
}

#[test]
fn fix_shows_and_then_writes() {
    let dir = harbour();
    let out = dir.path().join("fixed");
    let o = run(dir.path(), &["fix", "game", "--out", "fixed", "--dry-run"]);
    assert_eq!(o.status.code(), Some(0));
    assert!(said(&o).contains("would write houses/bricks_nor_gl.png"), "{}", said(&o));
    assert!(!out.exists(), "nothing is written by --dry-run");
    let o = run(dir.path(), &["fix", "game", "--out", "fixed", "--keep", "ship/hull_rivets_normal_gl.png"]);
    assert_eq!(o.status.code(), Some(0), "{}", said(&o));
    assert!(out.join("props/barrel.glb").exists() && !out.join("ship").exists());
    assert_eq!(run(dir.path(), &["check", "fixed"]).status.code(), Some(0));
    let again = run(dir.path(), &["fix", "game", "--out", "fixed", "--json"]);
    assert_eq!(again.status.code(), Some(2));
    let v: serde_json::Value = serde_json::from_slice(&again.stdout).unwrap();
    assert_eq!(v["files"].as_array().unwrap().iter().filter(|f| f["written"] == true).count(), 1);
}

#[test]
fn fix_never_writes_over_originals() {
    let dir = TempDir::new().unwrap();
    let game = dir.path().join("game");
    std::fs::create_dir(&game).unwrap();
    let bytes = made("bricks", 256, 256, 1).directx().png8();
    std::fs::write(game.join("a_normal.png"), &bytes).unwrap();
    for out in ["game", ".", "game/../game"] {
        let o = run(dir.path(), &["fix", "game", "--out", out]);
        assert_eq!(o.status.code(), Some(2), "{out}: {}", said(&o));
    }
    assert_eq!(run(dir.path(), &["fix", "game", "--out", "x", "--flip", "b.png"]).status.code(), Some(2));
    assert!(run(dir.path(), &["fix", "game"]).status.code() == Some(2), "a folder is needed");
    assert_eq!(std::fs::read(game.join("a_normal.png")).unwrap(), bytes);
}

#[test]
fn rules_and_example_work() {
    let dir = TempDir::new().unwrap();
    assert!(said(&run(dir.path(), &["rules"])).contains("wrong-convention"));
    assert_eq!(run(dir.path(), &["example", "new"]).status.code(), Some(0));
    assert_eq!(run(dir.path(), &["example", "new"]).status.code(), Some(2));
}
