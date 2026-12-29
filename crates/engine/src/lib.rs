//! Reads normal maps, says from their pixels whether they are OpenGL or DirectX and what else is
//! wrong with them, and writes corrected copies. It never changes a file.
#![forbid(unsafe_code)]

pub mod check;
pub mod find;
pub mod fix;
pub mod flip;
pub mod gltf;
pub mod names;
pub mod picture;
pub mod pixels;
pub mod project;
pub mod signal;
mod tga;

pub use check::{Checked, Finding, Level, Report, Rule, Verdict, Watch, check, needed};
pub use find::{Candidate, Found, How, Options, Source, find};
pub use picture::{Format, Picture};
pub use pixels::Kind;
pub use project::{Engine, Project};
pub use signal::{Answer, Convention, Sure, Why};

/// The convention to suggest for a folder, and why
pub fn suggest(found: &Found) -> (Convention, String) {
    let Some(first) = found.projects.first() else {
        return (Convention::OpenGl, "no engine project was found; Blender, Godot, Unity and glTF use OpenGL, Unreal uses DirectX".into());
    };
    let file = first.file.file_name().unwrap_or_default().to_string_lossy();
    let wants = first.engine.wants();
    let mut why = format!("{file} belongs to {}, which uses {}", first.engine.name(), wants.name());
    if let Some(other) = found.projects.iter().find(|p| p.engine.wants() != wants) {
        why += &format!("; there is also a project of {}, which uses {}", other.engine.name(), wants.other().name());
    }
    (wants, why)
}

/// What has to be said once for a project of this engine
pub fn unchecked(found: &Found) -> Option<&'static str> {
    found
        .projects
        .iter()
        .any(|p| p.engine == Engine::Unreal)
        .then_some("Unreal can flip green on import (Flip Green Channel). That setting is in binary .uasset files and was not checked.")
}
