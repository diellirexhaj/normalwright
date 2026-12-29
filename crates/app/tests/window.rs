//! The real window, drawn into memory, with a mouse and keys that follow a script. Needs a graphics
//! card or a program that acts as one. Without it, these tests say so and pass.

use normalwright_sample::made;
use std::path::Path;
use std::process::Command;

/// `DIR` in a script is a new folder. Nothing in its folder `maps` may change.
fn play(script: &str) {
    let dir = tempfile::tempdir().unwrap();
    let maps = dir.path().join("maps");
    std::fs::create_dir_all(maps.join("walls")).unwrap();
    let v = made("bricks", 256, 256, 1);
    std::fs::write(maps.join("walls/right_normal.png"), v.png8()).unwrap();
    std::fs::write(maps.join("walls/wrong_nor_dx.png"), v.directx().png8()).unwrap();
    std::fs::write(maps.join("grooves_normal.png"), made("grooves", 256, 256, 0).png8()).unwrap();
    std::fs::write(maps.join("broken_normal.png"), "not a picture").unwrap();
    let before = state(&maps);
    let file = dir.path().join("steps.txt");
    let place = dir.path().to_string_lossy().replace('\\', "/");
    std::fs::write(&file, script.replace("DIR", &place)).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_normalwright")).arg("--script").arg(&file).output().unwrap();
    let (said, errors) = (String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    if !out.status.success() && said.is_empty() && !errors.contains("panicked") {
        assert!(std::env::var_os("NORMALWRIGHT_NEEDS_WINDOW").is_none(), "{errors}");
        eprintln!("not tested, there is no graphics card: {errors}");
        return;
    }
    assert!(out.status.success(), "{said}\n{errors}");
    assert_eq!(state(&maps), before, "originals are never changed");
}

/// Names, contents and times of all files in a folder
fn state(folder: &Path) -> Vec<(std::path::PathBuf, Vec<u8>, std::time::SystemTime)> {
    let mut all = Vec::new();
    for e in std::fs::read_dir(folder).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            all.extend(state(&p));
        } else {
            all.push((p.clone(), std::fs::read(&p).unwrap(), p.metadata().unwrap().modified().unwrap()));
        }
    }
    all.sort();
    all
}

#[test]
fn a_folder_is_checked_and_sifted() {
    play(
        "
        expect Which of your normal maps are the wrong way round?
        drop DIR/maps
        wait
        expect 4 maps checked
        expect Wrong way round
        expect This map is DirectX, but OpenGL is needed.
        press Show: Right
        expect 1 of 4 maps
        expect This map is OpenGL, and that is what is needed.
        press Show: Right
        expect 4 maps checked
        press Show: Pixels cannot say
        wait
        expect decide yourself
        key Escape
        press Show: Could not be read
        wait
        expect This file could not be read.
        key Escape
        press Needed: DirectX
        expect chosen by you
        press walls/right_normal.png
        expect This map is OpenGL, but DirectX is needed.
        press Search by path
        type wrong
        expect 1 of 4 maps
        key Escape
        ",
    );
}

#[test]
fn the_pictures_can_be_used() {
    play(
        "
        do example
        wait
        press ship/hull
        wait
        expect bumps look like dents
        press Picture: Green
        expect Green channel
        press Picture: Map
        press Surface: Ball
        drag 640 700 560 620
        press Copies: Repeated
        press Surface: Tile
        wheel 640 700 5
        expect Show all
        drag 350 700 300 650
        slide 640 700 600 650
        press Show all
        without Show all
        key ArrowDown
        key ArrowDown
        wait
        press houses/plaster
        wait
        expect No vectors to put a light on
        press Sort by Map
        press Sort by Map
        expect Map (reversed)
        press Sort by Score
        size 980x620
        wait
        size 300x250
        size 2560x1440
        wait
        ",
    );
}

#[test]
fn copies_are_shown_written_and_checked() {
    play(
        "
        open
        drop DIR/maps
        wait
        press Correct…
        expect What will be written
        expect walls/wrong_nor_gl.png
        press Change \"gl\" and \"dx\" in names: No
        expect walls/wrong_nor_dx.png
        press Change \"gl\" and \"dx\" in names: Yes
        do out DIR/maps
        expect That folder holds the originals
        do out DIR/copies
        press Write the copies
        wait
        expect 1 file written. No original was changed.
        press Check the copies
        wait
        expect 1 map checked
        expect Nothing to correct
        "
        .replace("open\n", "\n")
        .as_str(),
    );
}

#[test]
fn a_map_can_be_decided_by_hand() {
    play(
        "
        drop DIR/maps
        wait
        press Correct it: Never
        expect Nothing to correct
        press grooves_normal.png
        press Correct it: Always
        expect Correct 1
        press Correct…
        expect You decided about 2 maps yourself
        do out DIR/copies
        press Write the copies
        wait
        press Back to the list
        press Read again
        wait
        press Correct…
        expect there is a file already
        key Escape
        expect Maps
        drop DIR/nothing
        expect does not exist
        press Close the message
        ",
    );
}
