//! What the name of a file says about it.

use crate::signal::Convention;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// Says plainly that it is a normal map
    Normal,
    /// Ends in "_n", which can also mean something else
    MaybeNormal,
    /// Says plainly that it is something else
    Other,
    Unknown,
}

/// Small words of a name: "T_WoodFloor_NormalGL_2k.png" has t, wood, floor, normal, gl and 2k.
fn words(stem: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut word = String::new();
    let mut before = ' ';
    for c in stem.chars() {
        let new = !c.is_alphanumeric() || c.is_uppercase() && (before.is_lowercase() || before.is_ascii_digit());
        if new && !word.is_empty() {
            out.push(std::mem::take(&mut word));
        }
        if c.is_alphanumeric() {
            word.extend(c.to_lowercase());
        }
        before = c;
    }
    if !word.is_empty() {
        out.push(word);
    }
    out
}

fn stem(name: &str) -> &str {
    name.rsplit_once('.').map_or(name, |n| n.0)
}

const NORMAL: [&str; 14] = ["normal", "normals", "normalmap", "normalgl", "normaldx", "normalogl", "nrm", "nrml", "nor", "norm", "nmap", "nml", "nohq", "ddn"];
const OTHER: [&str; 52] = [
    "albedo",
    "diffuse",
    "diff",
    "diffuseoriginal",
    "basecolor",
    "basecolour",
    "color",
    "colour",
    "col",
    "rough",
    "roughness",
    "metal",
    "metallic",
    "metalness",
    "ao",
    "occlusion",
    "arm",
    "orm",
    "rma",
    "mra",
    "height",
    "disp",
    "displacement",
    "bump",
    "mask",
    "maskmap",
    "emissive",
    "emission",
    "opacity",
    "alpha",
    "specular",
    "spec",
    "gloss",
    "glossiness",
    "smoothness",
    "thickness",
    "translucency",
    "lightmap",
    "icon",
    "logo",
    "font",
    "sprite",
    "sky",
    "hdri",
    "screenshot",
    "thumbnail",
    "thumb",
    "preview",
    "cubemap",
    "lut",
    "splat",
    "splatmap",
];

/// Words at the end that say nothing about the kind of picture
fn filler(w: &str) -> bool {
    let number = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    number(w)
        || w.strip_suffix('k').is_some_and(number)
        || w.strip_suffix("bit").is_some_and(number)
        || w.strip_prefix('v').is_some_and(number)
        || matches!(w, "gl" | "dx" | "ogl" | "opengl" | "directx" | "png" | "jpg" | "tga" | "tex" | "texture" | "map" | "copy" | "final" | "tile" | "tileable")
}

pub fn role(name: &str) -> Role {
    let words = words(stem(name));
    if words.iter().any(|w| NORMAL.contains(&w.as_str())) {
        return Role::Normal;
    }
    let mut last = words.iter().rev().skip_while(|w| filler(w));
    if words.len() > 1 && last.next().is_some_and(|w| w == "n" || w == "nm") {
        return Role::MaybeNormal;
    }
    if words.iter().any(|w| OTHER.contains(&w.as_str())) { Role::Other } else { Role::Unknown }
}

/// The convention that the name of a normal map claims
pub fn claim(name: &str) -> Option<Convention> {
    let words = words(stem(name));
    let has = |all: &[&str]| words.iter().any(|w| all.contains(&w.as_str())) || words.windows(2).any(|w| all.contains(&format!("{}{}", w[0], w[1]).as_str()));
    let gl = has(&["gl", "ogl", "opengl", "normalgl", "normalogl", "nrmgl", "norgl"]);
    let dx = has(&["dx", "d3d", "directx", "normaldx", "nrmdx", "nordx", "nohq"]);
    match (gl, dx) {
        (true, false) => Some(Convention::OpenGl),
        (false, true) => Some(Convention::DirectX),
        _ => None,
    }
}

/// The name with the other convention in it, if it claims one that is not `to`
pub fn renamed(name: &str, to: Convention) -> Option<String> {
    if claim(name)? == to {
        return None;
    }
    let end = stem(name).len();
    let low = name[..end].to_ascii_lowercase();
    let pairs: &[(&str, &str)] = match to {
        Convention::OpenGl => &[("directx", "OpenGL"), ("dx", "GL"), ("d3d", "OGL")],
        Convention::DirectX => &[("opengl", "DirectX"), ("ogl", "DX"), ("gl", "DX")],
    };
    pairs.iter().find_map(|(old, new)| {
        let at = low.rfind(old)?;
        let was = &name[at..at + old.len()];
        let new = if was.bytes().all(|b| !b.is_ascii_uppercase()) { new.to_ascii_lowercase() } else { new.to_string() };
        let out = format!("{}{new}{}", &name[..at], &name[at + old.len()..]);
        (claim(&out) == Some(to)).then_some(out)
    })
}

/// Whether the name says that the picture repeats. "tiles" does not count, a floor can be made of them.
pub fn tiles(name: &str) -> bool {
    words(stem(name)).iter().any(|w| matches!(w.as_str(), "tiled" | "tileable" | "tiling" | "seamless" | "repeat"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_say_what_they_are() {
        for n in ["wood_nor_gl_2k.jpg", "T_Wood_Normal.png", "Rock035_2K_NormalDX.png", "wall-nrm.tga", "WoodNormal.png", "brick_normal-ogl.png", "x_nohq.png"]
        {
            assert_eq!(role(n), Role::Normal, "{n}");
        }
        for n in ["T_Snow_N.png", "wood_n_2k.png", "Crate_NM.tga", "T_Wall_N_v2.png"] {
            assert_eq!(role(n), Role::MaybeNormal, "{n}");
        }
        for n in ["wood_diff_2k.jpg", "T_Wood_BaseColor.png", "metal_rough.png", "wall_disp.png"] {
            assert_eq!(role(n), Role::Other, "{n}");
        }
        for n in ["paranormal.png", "north.png", "normandy.jpg", "n.png", "Tuscan.png"] {
            assert_eq!(role(n), Role::Unknown, "{n}");
        }
    }

    #[test]
    fn names_change_with_the_picture() {
        use Convention::*;
        for (a, to, b) in [
            ("wood_nor_gl_2k.jpg", DirectX, Some("wood_nor_dx_2k.jpg")),
            ("glass_nor_gl.png", DirectX, Some("glass_nor_dx.png")),
            ("Rock_NormalDX.png", OpenGl, Some("Rock_NormalGL.png")),
            ("Wall_Normal_DirectX.png", OpenGl, Some("Wall_Normal_OpenGL.png")),
            ("wood_nor_gl_2k.jpg", OpenGl, None),
            ("wood_normal.png", OpenGl, None),
            ("crate_nohq.png", OpenGl, None),
        ] {
            assert_eq!(renamed(a, to).as_deref(), b, "{a}");
        }
    }

    #[test]
    fn names_claim_a_convention() {
        use Convention::*;
        for (n, c) in [
            ("wood_nor_gl_2k.jpg", Some(OpenGl)),
            ("wood_nor_dx_2k.jpg", Some(DirectX)),
            ("Rock035_2K_NormalGL.png", Some(OpenGl)),
            ("Rock035_2K_NormalDX.png", Some(DirectX)),
            ("brick_normal-ogl.png", Some(OpenGl)),
            ("Wall_Normal_OpenGL.png", Some(OpenGl)),
            ("Wall_Normal_DirectX.png", Some(DirectX)),
            ("T_Wood_Normal.png", None),
            ("glass_normal.png", None),
            ("gl_to_dx_normal.png", None),
        ] {
            assert_eq!(claim(n), c, "{n}");
        }
    }
}
