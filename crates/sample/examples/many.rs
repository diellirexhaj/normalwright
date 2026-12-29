//! Writes a folder of large made-up maps to measure the speed with.
//!
//!     cargo run --release -p normalwright-sample --example many -- FOLDER

use normalwright_sample::{SURFACES, made};

fn main() {
    let folder = std::path::PathBuf::from(std::env::args().nth(1).expect("a folder"));
    for size in [2048usize, 4096] {
        std::fs::create_dir_all(folder.join(size.to_string())).expect("a folder");
        for (i, name) in SURFACES.iter().enumerate() {
            let v = made(name, size, size, 1).grainy(0.01, 1);
            let v = if i % 2 == 0 { v } else { v.directx() };
            let (ending, bytes) = match i % 4 {
                0 => ("jpg", v.jpeg(92)),
                1 => ("tga", v.tga(false)),
                2 if size == 2048 => ("png", v.png16()),
                _ => ("png", v.png8()),
            };
            // The same bytes under several names, so that making them does not take long
            for k in 0..if size == 2048 { 10 } else { 5 } {
                std::fs::write(folder.join(size.to_string()).join(format!("{name}_{k}_normal.{ending}")), &bytes).expect("a file");
            }
        }
    }
}
