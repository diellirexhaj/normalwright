//! Finds everything that could be a normal map: by the material of a model, by the settings of an
//! engine, by its name, and as a last resort by looking at its pixels.

use crate::gltf::{self, Model, Place};
use crate::names::{Role, role};
use crate::project::{self, Import, Project};
use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum How {
    /// A material of a model uses it as one.
    Material,
    /// The engine imports it as one.
    Import,
    Name,
    /// The name could mean it. The pixels have to agree.
    Hint,
    /// Nothing says so but its pixels
    Pixels,
}

impl How {
    pub fn words(self) -> &'static str {
        match self {
            How::Material => "a material uses it as a normal map",
            How::Import => "the engine imports it as a normal map",
            How::Name | How::Hint => "its name says so",
            How::Pixels => "its pixels look like one",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Source {
    File(PathBuf),
    /// A picture within a model, by its number there
    Inside(PathBuf, usize),
}

impl Source {
    pub fn file(&self) -> &Path {
        match self {
            Source::File(p) | Source::Inside(p, _) => p,
        }
    }
}

/// A picture that may be a normal map
#[derive(Clone, Debug)]
pub struct Candidate {
    pub source: Source,
    /// File name, or the name within the model
    pub name: String,
    /// The path to show, from the folder that was opened
    pub path: String,
    pub how: How,
    /// Materials that use it
    pub materials: Vec<String>,
    /// Models that point to this file, and its number in them
    pub models: Vec<(PathBuf, usize)>,
    pub import: Option<Import>,
}

#[derive(Clone, Debug, Default)]
pub struct Found {
    /// The folder that all outputs are named after
    pub root: PathBuf,
    pub maps: Vec<Candidate>,
    /// Projects in the folder or above it, the closest first
    pub projects: Vec<Project>,
    /// Files that say they are normal maps, or models, that were not looked at, and why
    pub skipped: Vec<(PathBuf, String)>,
}

#[derive(Clone, Debug)]
pub struct Options {
    /// Also look at pictures that nothing says anything about
    pub pixels: bool,
    /// Patterns of paths that are left out
    pub ignore: globset::GlobSet,
}

impl Default for Options {
    fn default() -> Self {
        Self { pixels: true, ignore: globset::GlobSet::empty() }
    }
}

/// Folders where engines and tools keep what they made themselves
const MADE: [&str; 9] = ["node_modules", "target", "Library", "Temp", "Intermediate", "Saved", "DerivedDataCache", "Binaries", "__pycache__"];
const READ: [&str; 8] = ["png", "jpg", "jpeg", "tga", "bmp", "webp", "tif", "tiff"];
const NOT_READ: [&str; 8] = ["dds", "ktx", "ktx2", "exr", "hdr", "psd", "vtf", "paa"];

/// Takes ".." out of a path without asking the disk.
pub fn plain(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf()).components() {
        match c {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            c => out.push(c),
        }
    }
    out
}

/// A path with / on all systems, from the root on
pub fn shown(p: &Path, root: &Path) -> String {
    p.strip_prefix(root).unwrap_or(p).to_string_lossy().replace('\\', "/")
}

fn ending(p: &Path) -> String {
    p.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default()
}

fn file_name(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// The deepest folder that holds all paths
fn root_of(paths: &[PathBuf]) -> PathBuf {
    let folder = |p: &PathBuf| if p.is_dir() { p.clone() } else { p.parent().map(Path::to_path_buf).unwrap_or_default() };
    let mut all = paths.iter().map(folder);
    let mut root = all.next().unwrap_or_default();
    for p in all {
        while !p.starts_with(&root) && root.pop() {}
    }
    root
}

/// Looks through folders and single files. A file that was named is always taken.
pub fn find(paths: &[PathBuf], o: &Options) -> Found {
    let paths: Vec<PathBuf> = paths.iter().map(|p| plain(p)).collect();
    let mut found = Found { root: root_of(&paths), ..Found::default() };
    let mut at: HashMap<Source, usize> = HashMap::new();
    let mut models = Vec::new();
    let mut pictures: Vec<(PathBuf, bool)> = Vec::new();
    for p in &paths {
        if !p.is_dir() {
            if gltf::is_model(p) {
                models.push(p.clone())
            } else {
                pictures.push((p.clone(), true))
            }
            continue;
        }
        let keep = |e: &walkdir::DirEntry| {
            let name = e.file_name().to_string_lossy();
            let path = shown(e.path(), &found.root);
            e.depth() == 0 || !(name.starts_with('.') || e.file_type().is_dir() && MADE.contains(&name.as_ref()) || o.ignore.is_match(&path))
        };
        for e in walkdir::WalkDir::new(p).sort_by_file_name().into_iter().filter_entry(keep) {
            let Ok(e) = e else { continue };
            if e.file_type().is_dir() {
                // A folder within a project does not need to be asked again, engines do not nest.
                found.projects.extend(project::in_folder(e.path()));
                continue;
            }
            let (path, end) = (e.path(), ending(e.path()));
            if gltf::is_model(path) {
                models.push(path.to_path_buf());
            } else if READ.contains(&end.as_str()) {
                pictures.push((path.to_path_buf(), false));
            } else if NOT_READ.contains(&end.as_str()) && role(&file_name(path)) == Role::Normal {
                found.skipped.push((path.to_path_buf(), format!("{} files are not read", end.to_ascii_uppercase())));
            }
        }
    }
    if let Some(p) = project::above(&found.root).filter(|p| !found.projects.contains(p)) {
        found.projects.push(p);
    }

    for m in models {
        let model = match gltf::load(&m).and_then(|b| Model::read(&b)) {
            Ok(model) => model,
            Err(e) => {
                found.skipped.push((m, e));
                continue;
            }
        };
        for slot in model.normal_maps(m.parent().unwrap_or(Path::new(""))) {
            let (source, name) = match slot.place {
                Place::File(p) => (Source::File(plain(&p)), file_name(&p)),
                Place::Inside(name) => (Source::Inside(m.clone(), slot.image), name),
                Place::Not(why) => {
                    found.skipped.push((m.clone(), why));
                    continue;
                }
            };
            if let Source::File(p) = &source
                && !READ.contains(&ending(p).as_str())
            {
                found.skipped.push((p.clone(), format!("{} files are not read", ending(p).to_ascii_uppercase())));
                continue;
            }
            let i = *at.entry(source.clone()).or_insert_with(|| {
                let path = match &source {
                    Source::File(p) => shown(p, &found.root),
                    Source::Inside(p, _) => format!("{} > {name}", shown(p, &found.root)),
                };
                let import = if let Source::File(p) = &source { project::import(p) } else { None };
                found.maps.push(Candidate { source, name, path, how: How::Material, materials: Vec::new(), models: Vec::new(), import });
                found.maps.len() - 1
            });
            let c = &mut found.maps[i];
            c.materials.extend(slot.materials.into_iter().filter(|m| !c.materials.contains(m)).collect::<Vec<_>>());
            if matches!(c.source, Source::File(_)) {
                c.models.push((m.clone(), slot.image));
            }
        }
    }
    for (p, named) in pictures {
        let source = Source::File(p.clone());
        if at.contains_key(&source) {
            continue;
        }
        let name = file_name(&p);
        let import = project::import(&p);
        let how = match role(&name) {
            _ if import.as_ref().is_some_and(|i| i.makes_normal) => continue,
            _ if import.as_ref().is_some_and(|i| i.normal) => How::Import,
            Role::Normal => How::Name,
            // Who names a file wants to know about it.
            _ if named => How::Name,
            Role::MaybeNormal => How::Hint,
            Role::Unknown if o.pixels => How::Pixels,
            _ => continue,
        };
        at.insert(source.clone(), found.maps.len());
        let path = shown(&p, &found.root);
        found.maps.push(Candidate { source, name, path, how, materials: Vec::new(), models: Vec::new(), import });
    }
    found.maps.sort_by_cached_key(|c| c.path.to_lowercase());
    found
}
