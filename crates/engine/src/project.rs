//! Which convention a project needs, from the files of its engine. Always a suggestion.

use crate::signal::Convention;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Engine {
    Godot,
    Unity,
    Unreal,
}

impl Engine {
    pub fn name(self) -> &'static str {
        match self {
            Engine::Godot => "Godot",
            Engine::Unity => "Unity",
            Engine::Unreal => "Unreal",
        }
    }

    pub fn wants(self) -> Convention {
        match self {
            Engine::Unreal => Convention::DirectX,
            _ => Convention::OpenGl,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Project {
    pub engine: Engine,
    /// The file that says so
    pub file: PathBuf,
}

/// The project that a folder itself is, if any
pub fn in_folder(folder: &Path) -> Option<Project> {
    let has = |name: &str| Some(folder.join(name)).filter(|p| p.is_file());
    if let Some(file) = has("project.godot") {
        return Some(Project { engine: Engine::Godot, file });
    }
    if let Some(file) = has("ProjectSettings/ProjectVersion.txt") {
        return Some(Project { engine: Engine::Unity, file });
    }
    let mut files = std::fs::read_dir(folder).ok()?.flatten().map(|e| e.path());
    let file = files.find(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("uproject")))?;
    Some(Project { engine: Engine::Unreal, file })
}

/// The project that a folder lies in
pub fn above(folder: &Path) -> Option<Project> {
    folder.ancestors().take(12).find_map(in_folder)
}

/// What the engine does with a picture when it loads it
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Import {
    /// The engine turns green around on its own.
    pub flips: bool,
    /// The engine takes it as a normal map.
    pub normal: bool,
    /// The engine makes a normal map from it, so it is a height map.
    pub makes_normal: bool,
    /// The file that says so
    pub file: PathBuf,
}

/// Reads the settings that Godot and Unity keep next to a picture as text. Unreal keeps them in a
/// binary form that is not read.
pub fn import(picture: &Path) -> Option<Import> {
    let beside = |ending: &str| {
        let mut p = picture.as_os_str().to_owned();
        p.push(ending);
        let p = PathBuf::from(p);
        let small = std::fs::metadata(&p).is_ok_and(|m| m.is_file() && m.len() < 1 << 20);
        small.then(|| std::fs::read_to_string(&p).ok()).flatten().map(|t| (p, t))
    };
    if let Some((file, text)) = beside(".import") {
        let is = |key: &str, value: &str| text.lines().any(|l| l.trim().split_once('=').is_some_and(|(k, v)| k.trim() == key && v.trim() == value));
        return Some(Import { flips: is("process/normal_map_invert_y", "true"), normal: is("compress/normal_map", "1"), makes_normal: false, file });
    }
    let (file, text) = beside(".meta")?;
    if !text.contains("TextureImporter:") {
        return None;
    }
    let is = |key: &str| text.lines().any(|l| l.trim().split_once(':').is_some_and(|(k, v)| k == key && v.trim() == "1"));
    let makes = is("convertToNormalMap");
    Some(Import { flips: is("flipGreenChannel"), normal: is("textureType") && !makes, makes_normal: makes, file })
}
