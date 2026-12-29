//! Models: which of their pictures are normal maps, and copies of the models with other pictures.

use crate::picture::LARGEST_FILE;
use base64::Engine as _;
use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

pub struct Model {
    pub json: Value,
    /// The part of a GLB after the text
    bin: Option<Vec<u8>>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Place {
    /// A file next to the model
    File(PathBuf),
    /// Within the model, with the name that it has there
    Inside(String),
    /// Not looked at, and why
    Not(String),
}

/// A picture that materials use as a normal map
#[derive(Clone, Debug)]
pub struct Slot {
    pub image: usize,
    pub materials: Vec<String>,
    pub place: Place,
}

const GLB: u32 = 0x4654_6c67;
const JSON: u32 = 0x4e4f_534a;
const BIN: u32 = 0x004e_4942;

pub fn is_model(p: &Path) -> bool {
    p.extension().is_some_and(|e| e.eq_ignore_ascii_case("gltf") || e.eq_ignore_ascii_case("glb"))
}

/// Reads a file that is not larger than anything this program can use.
pub fn load(p: &Path) -> Result<Vec<u8>, String> {
    let told = |e: std::io::Error| format!("cannot be read: {e}");
    let len = std::fs::metadata(p).map_err(told)?.len();
    if len > LARGEST_FILE {
        return Err("larger than 2 GB".into());
    }
    std::fs::read(p).map_err(told)
}

fn list<'a>(v: &'a Value, name: &str) -> &'a [Value] {
    v.get(name).and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

fn number(v: &Value, name: &str) -> Option<usize> {
    v.get(name).and_then(Value::as_u64).and_then(|n| usize::try_from(n).ok())
}

impl Model {
    pub fn read(bytes: &[u8]) -> Result<Self, String> {
        let n = |at: usize| bytes.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
        if n(0) != Some(GLB) {
            let json = serde_json::from_slice(bytes).map_err(|e| format!("damaged glTF: {e}"))?;
            return Ok(Self { json, bin: None });
        }
        if n(4) != Some(2) {
            return Err("only GLB version 2 is supported".into());
        }
        let cut = "damaged GLB: it ends within a part";
        let (mut at, mut json, mut bin) = (12, None, None);
        while let (Some(len), Some(kind)) = (n(at), n(at + 4)) {
            let data = at.checked_add(8 + len as usize).and_then(|end| bytes.get(at + 8..end)).ok_or(cut)?;
            match kind {
                JSON if json.is_none() => json = Some(serde_json::from_slice(data).map_err(|e| format!("damaged GLB: {e}"))?),
                BIN if bin.is_none() => bin = Some(data.to_vec()),
                _ => {}
            }
            at += 8 + len as usize;
        }
        Ok(Self { json: json.ok_or("damaged GLB: it has no content")?, bin })
    }

    /// The pictures behind everything in a material that is called a normal texture
    pub fn normal_maps(&self, folder: &Path) -> Vec<Slot> {
        let (textures, images) = (list(&self.json, "textures"), list(&self.json, "images"));
        let mut out: Vec<Slot> = Vec::new();
        for (i, m) in list(&self.json, "materials").iter().enumerate() {
            let name = m.get("name").and_then(Value::as_str).map_or_else(|| format!("material {i}"), str::to_string);
            let mut found = Vec::new();
            normal_textures(m, 0, &mut found);
            for t in found.iter().filter_map(|t| textures.get(*t)) {
                // Formats of extensions stand next to the plain one, which is preferred here.
                let more = t.get("extensions").and_then(Value::as_object).into_iter().flat_map(|e| e.values()).find_map(|e| number(e, "source"));
                let Some(k) = number(t, "source").or(more).filter(|k| *k < images.len()) else { continue };
                match out.iter_mut().find(|s| s.image == k) {
                    Some(s) if s.materials.contains(&name) => {}
                    Some(s) => s.materials.push(name.clone()),
                    None => out.push(Slot { image: k, materials: vec![name.clone()], place: self.place(k, folder) }),
                }
            }
        }
        out
    }

    fn place(&self, k: usize, folder: &Path) -> Place {
        let image = &list(&self.json, "images")[k];
        let name = image.get("name").and_then(Value::as_str).filter(|n| !n.is_empty()).map_or_else(|| format!("image {k}"), str::to_string);
        match image.get("uri").and_then(Value::as_str) {
            Some(u) if u.starts_with("data:") => Place::Inside(name),
            Some(u) => match local(u) {
                Some(p) => Place::File(folder.join(p)),
                // A model must not be able to make this program open a server or another drive.
                None => Place::Not(format!("{u}: only files next to the model are opened")),
            },
            None if number(image, "bufferView").is_some() => Place::Inside(name),
            None => Place::Not(format!("{name}: the model does not say where the picture is")),
        }
    }

    /// The bytes of a picture within the model
    pub fn image(&self, k: usize) -> Result<Vec<u8>, String> {
        let image = list(&self.json, "images").get(k).ok_or("there is no such picture")?;
        if let Some(u) = image.get("uri").and_then(Value::as_str) {
            let data = u.strip_prefix("data:").and_then(|u| u.split_once(";base64,")).ok_or("a picture in an unknown form")?.1;
            return STANDARD.decode(data).or_else(|_| STANDARD_NO_PAD.decode(data)).map_err(|_| "damaged glTF: a picture is not valid base64".into());
        }
        let (at, len) = self.view(number(image, "bufferView").ok_or("the model does not say where the picture is")?)?;
        Ok(self.bin.as_ref().and_then(|b| b.get(at..at + len)).ok_or("damaged GLB: a picture lies outside of the file")?.to_vec())
    }

    fn view(&self, n: usize) -> Result<(usize, usize), String> {
        let v = list(&self.json, "bufferViews").get(n).ok_or("damaged glTF: a part is missing")?;
        if number(v, "buffer") != Some(0) || self.bin.is_none() {
            return Err("the picture lies in a separate .bin file, which is not supported".into());
        }
        let (at, len) = (number(v, "byteOffset").unwrap_or(0), number(v, "byteLength").ok_or("damaged glTF: a part has no length")?);
        at.checked_add(len).ok_or("damaged glTF: a part is too long")?;
        Ok((at, len))
    }

    /// Whether only an extension can show this picture, so that it cannot become a PNG
    pub fn needs_extension(&self, k: usize) -> bool {
        !list(&self.json, "textures").iter().any(|t| number(t, "source") == Some(k))
    }

    /// Puts another picture in the place of one.
    pub fn replace(&mut self, k: usize, bytes: &[u8], mime: &str) -> Result<(), String> {
        let image = list(&self.json, "images").get(k).ok_or("there is no such picture")?;
        if image.get("uri").is_some() {
            let image = &mut self.json["images"][k];
            image["uri"] = json!(format!("data:{mime};base64,{}", STANDARD.encode(bytes)));
            if image.get("mimeType").is_some() {
                image["mimeType"] = json!(mime);
            }
            return Ok(());
        }
        let n = number(image, "bufferView").ok_or("the model does not say where the picture is")?;
        let (at, len) = self.view(n)?;
        let bin = self.bin.as_mut().ok_or("the model has no data")?;
        if at + len > bin.len() {
            return Err("damaged GLB: a picture lies outside of the file".into());
        }
        // Everything behind the picture moves by a number that keeps numbers of 8 bytes in their place.
        // Where parts overlap or an extension has places of its own, the picture goes to the end instead.
        let end = at + len;
        let views = list(&self.json, "bufferViews");
        let simple = views.iter().enumerate().all(|(i, v)| {
            let (a, l) = (number(v, "byteOffset").unwrap_or(0), number(v, "byteLength").unwrap_or(0));
            v.get("extensions").is_none() && (i == n || number(v, "buffer") != Some(0) || a + l <= at || a >= end)
        });
        let next = views.iter().filter_map(|v| number(v, "byteOffset")).filter(|a| *a >= end).min().unwrap_or(bin.len()).min(bin.len());
        if simple {
            let old = next - at;
            let new = bytes.len() + (old as i64 - bytes.len() as i64).rem_euclid(8) as usize;
            let mut part = bytes.to_vec();
            part.resize(new, 0);
            bin.splice(at..next, part);
            for v in self.json["bufferViews"].as_array_mut().ok_or("damaged glTF: no parts")? {
                if let Some(a) = number(v, "byteOffset").filter(|a| *a >= end && number(v, "buffer") == Some(0)) {
                    v["byteOffset"] = json!(a - old + new);
                }
            }
        } else {
            bin.resize(bin.len().next_multiple_of(8), 0);
            let to = bin.len();
            bin.extend(bytes);
            self.json["bufferViews"][n]["byteOffset"] = json!(to);
        }
        bin.resize(bin.len().next_multiple_of(4), 0);
        let all = bin.len();
        self.json["bufferViews"][n]["byteLength"] = json!(bytes.len());
        self.json["buffers"][0]["byteLength"] = json!(all);
        self.json["images"][k]["mimeType"] = json!(mime);
        Ok(())
    }

    /// Lets a picture point to a file with another name in the same folder.
    pub fn point_to(&mut self, k: usize, name: &str) -> Result<(), String> {
        let image = self.json.get_mut("images").and_then(|i| i.get_mut(k)).ok_or("there is no such picture")?;
        let old = image.get("uri").and_then(Value::as_str).ok_or("the picture has no file")?;
        let folder = old.rsplit_once('/').map_or(String::new(), |o| format!("{}/", o.0));
        // Everything that could mean something else in an address
        let name: String =
            name.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
        image["uri"] = json!(format!("{folder}{name}"));
        if image.get("mimeType").is_some() && name.ends_with(".png") {
            image["mimeType"] = json!("image/png");
        }
        Ok(())
    }

    pub fn write(&self) -> Result<Vec<u8>, String> {
        let told = |e: serde_json::Error| format!("the model could not be written: {e}");
        let Some(bin) = &self.bin else { return serde_json::to_vec_pretty(&self.json).map_err(told) };
        let mut text = serde_json::to_vec(&self.json).map_err(told)?;
        text.resize(text.len().next_multiple_of(4), b' ');
        let all = u32::try_from(28 + text.len() + bin.len()).map_err(|_| "the model would be larger than a GLB can be")?;
        let mut out = Vec::with_capacity(all as usize);
        for n in [GLB, 2, all, text.len() as u32, JSON] {
            out.extend(n.to_le_bytes());
        }
        out.extend(text);
        for n in [bin.len() as u32, BIN] {
            out.extend(n.to_le_bytes());
        }
        out.extend(bin);
        Ok(out)
    }
}

/// Numbers of the textures behind every key that ends in "normalTexture", also within extensions
fn normal_textures(v: &Value, depth: usize, out: &mut Vec<usize>) {
    let Some(all) = v.as_object().filter(|_| depth < 8) else { return };
    for (name, v) in all {
        if name.to_ascii_lowercase().ends_with("normaltexture") {
            out.extend(number(v, "index"));
        } else {
            normal_textures(v, depth + 1, out);
        }
    }
}

/// The path in an address, if it stays on this drive.
fn local(uri: &str) -> Option<PathBuf> {
    let mut bytes = Vec::with_capacity(uri.len());
    let mut rest = uri.as_bytes();
    while let Some((c, more)) = rest.split_first() {
        let hex = |b: u8| (b as char).to_digit(16);
        match (c, more) {
            (b'%', [a, b, more @ ..]) if hex(*a).is_some() && hex(*b).is_some() => {
                bytes.push((hex(*a)? * 16 + hex(*b)?) as u8);
                rest = more;
            }
            _ => {
                bytes.push(*c);
                rest = more;
            }
        }
    }
    let text = String::from_utf8(bytes).ok()?.replace('\\', "/");
    (!text.is_empty() && !text.starts_with('/') && !text.contains([':', '\0'])).then(|| text.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_stay_on_this_drive() {
        assert_eq!(local("textures/a%20b.png"), Some("textures/a b.png".into()));
        assert_eq!(local("../maps/n.png"), Some("../maps/n.png".into()));
        for u in
            ["//server/share/x.png", "%5C%5Cserver%5Cshare%5Cx.png", "\\\\server\\x.png", "file:///c:/x.png", "https://x.y/z.png", "C:/x.png", "/etc/x.png", ""]
        {
            assert_eq!(local(u), None, "{u}");
        }
    }
}
