use crate::Seen;
use normalwright_engine::check::{RULES, needed};
use normalwright_engine::fix::{Plan, What};
use normalwright_engine::*;
use serde_json::{Value, json};
use std::io::{IsTerminal, Result, Write};
use std::path::{Path, PathBuf};

/// Colour only where somebody looks at it
fn paint(text: &str, code: &str) -> String {
    let on = std::io::stdout().is_terminal() && std::env::var_os("NO_COLOR").is_none();
    if on { format!("\x1b[{code}m{text}\x1b[0m") } else { text.to_string() }
}

fn level(l: Level) -> String {
    let code = match l {
        Level::Error => "1;31",
        Level::Warning => "33",
        Level::Info => "36",
    };
    paint(&format!("{:<7}", l.name()), code)
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// What the pixels say about one map, in one line
pub fn reads(c: &Checked) -> String {
    let Ok(r) = &c.report else { return "not read".into() };
    match r.answer {
        None => match r.facts.kind {
            Kind::Flat => "flat".into(),
            Kind::Normal => "cannot be judged".into(),
            _ => "not a normal map of this kind".into(),
        },
        Some(Answer::Is(c, s)) => {
            let sure = if s == Sure::Clear { "" } else { "probably " };
            format!("{sure}{}, score {:+.2}, {:.0} % of the tiles agree", c.name(), r.evidence.score, r.evidence.agree * 100.0)
        }
        Some(Answer::Unsure(_)) => format!("not sure, score {:+.2}", r.evidence.score),
    }
}

fn head(out: &mut impl Write, s: &Seen) -> Result<()> {
    writeln!(out, "{}", find::shown(&s.root, Path::new("")))?;
    match &s.suggested {
        Some(why) => writeln!(out, "Needed: {} (a suggestion: {why}. Change it with --target)", s.target.name())?,
        None => writeln!(out, "Needed: {}", s.target.name())?,
    }
    if let Some(note) = s.note {
        writeln!(out, "Note: {note}")?;
    }
    writeln!(out)
}

pub fn text(out: &mut impl Write, s: &Seen, all: bool) -> Result<()> {
    head(out, s)?;
    let mut fine = 0;
    let (mut errors, mut warnings, mut infos) = (0, 0, 0);
    for c in &s.maps {
        let findings = s.findings(c);
        if let Err(e) = &c.report {
            writeln!(out, "{}\n  {} could not be read: {e}\n", paint(&c.map.path, "1"), level(Level::Error))?;
            continue;
        }
        fine += findings.iter().all(|f| f.level == Level::Info) as usize;
        for f in &findings {
            match f.level {
                Level::Error => errors += 1,
                Level::Warning => warnings += 1,
                Level::Info => infos += 1,
            }
        }
        if !all && findings.iter().all(|f| f.level == Level::Info) {
            continue;
        }
        writeln!(out, "{}\n          {}", paint(&c.map.path, "1"), reads(c))?;
        for f in &findings {
            writeln!(out, "  {} {}: {}", level(f.level), f.rule.name(), f.text)?;
        }
        writeln!(out)?;
    }
    for (path, why) in &s.skipped {
        writeln!(out, "Not looked at: {path} ({why})")?;
    }
    let count = |v: fn(Verdict) -> bool| s.maps.iter().filter(|c| c.report.is_ok() && v(c.verdict(s.target))).count();
    writeln!(
        out,
        "{}: {} right, {} wrong, {} where the pixels cannot say, {} where it does not apply",
        plural(s.maps.len(), "map", "maps"),
        count(|v| matches!(v, Verdict::Fits(_))),
        count(|v| matches!(v, Verdict::Wrong(_))),
        count(|v| matches!(v, Verdict::Unsure | Verdict::ByName(_))),
        count(|v| matches!(v, Verdict::Nothing)),
    )?;
    let hint = if !all && infos > 0 { " (--all shows them)" } else { "" };
    writeln!(
        out,
        "{}, {}, {}{hint}. {fine} without errors or warnings.",
        plural(errors, "error", "errors"),
        plural(warnings, "warning", "warnings"),
        plural(infos, "note", "notes")
    )
}

/// Text in GitHub's commands must not end the line or the field.
fn escaped(s: &str, field: bool) -> String {
    let s = s.replace('%', "%25").replace('\r', "%0D").replace('\n', "%0A");
    if field { s.replace(':', "%3A").replace(',', "%2C") } else { s }
}

pub fn github(out: &mut impl Write, s: &Seen) -> Result<()> {
    let base = std::env::var_os("GITHUB_WORKSPACE").map(PathBuf::from).unwrap_or_else(|| s.root.clone());
    let (base, real) = (find::plain(&base), base.canonicalize().ok());
    let path = |c: &Checked| {
        let file = c.map.source.file();
        // The same folder can have two names, one of them a link: on macOS /var is /private/var.
        let linked = || {
            let there = file.parent()?.canonicalize().ok()?.join(file.file_name()?);
            Some(there.strip_prefix(real.as_ref()?).ok()?.to_path_buf())
        };
        let inside = if file.starts_with(&base) { None } else { linked() };
        escaped(&find::shown(inside.as_deref().unwrap_or(file), &base), true)
    };
    for c in &s.maps {
        if let Err(e) = &c.report {
            writeln!(out, "::error file={},title=unreadable::{}", path(c), escaped(&format!("{}: {e}", c.map.path), false))?;
        }
        for f in s.findings(c) {
            let word = if f.level == Level::Info { "notice" } else { f.level.name() };
            writeln!(out, "::{word} file={},title={}::{}", path(c), f.rule.name(), escaped(&format!("{}: {}", c.map.path, f.text), false))?;
        }
    }
    Ok(())
}

fn number(v: f32) -> Value {
    json!((v as f64 * 1000.0).round() / 1000.0)
}

fn verdict(v: Verdict) -> &'static str {
    match v {
        Verdict::Fits(_) => "right",
        Verdict::Wrong(_) => "wrong",
        Verdict::ByName(true) => "right-by-name",
        Verdict::ByName(false) => "wrong-by-name",
        Verdict::Unsure => "not-sure",
        Verdict::Nothing => "does-not-apply",
    }
}

fn target(s: &Seen) -> Value {
    json!({"convention": s.target, "suggested": s.suggested.is_some(), "why": s.suggested, "note": s.note})
}

pub fn json(s: &Seen) -> Value {
    let maps: Vec<Value> = s
        .maps
        .iter()
        .map(|c| {
            let mut m = json!({
                "path": c.map.path,
                "file": c.map.source.file().to_string_lossy(),
                "inModel": matches!(c.map.source, Source::Inside(..)),
                "foundBy": c.map.how,
                "materials": c.map.materials,
            });
            let r = match &c.report {
                Ok(r) => r,
                Err(e) => {
                    m["error"] = json!(e);
                    return m;
                }
            };
            let (is, sure, why) = match r.answer {
                Some(Answer::Is(c, s)) => (Some(c), Some(s), None),
                Some(Answer::Unsure(w)) => (None, None, Some(w)),
                None => (None, None, None),
            };
            let more = json!({
                "width": r.width, "height": r.height, "format": r.format.name(), "bits": r.depth, "channels": r.channels, "bytes": r.bytes,
                "kind": r.facts.kind,
                "verdict": verdict(c.verdict(s.target)),
                "needed": needed(&c.map, s.target).0,
                "pixels": is, "sure": sure, "unsureBecause": why,
                "name": r.claim,
                "score": number(r.evidence.score), "agree": number(r.evidence.agree), "strength": number(r.evidence.strength),
                "findings": s.findings(c),
            });
            if let (Value::Object(m), Value::Object(more)) = (&mut m, more) {
                m.extend(more);
            }
            m
        })
        .collect();
    let skipped: Vec<Value> = s.skipped.iter().map(|(p, w)| json!({"path": p, "why": w})).collect();
    json!({"version": 1, "folder": s.root.to_string_lossy(), "target": target(s), "maps": maps, "notLookedAt": skipped})
}

pub fn plan(out: &mut impl Write, s: &Seen, p: &Plan, folder: &Path, done: Option<&[std::result::Result<PathBuf, String>]>) -> Result<()> {
    head(out, s)?;
    for c in &s.maps {
        if let Err(e) = &c.report {
            writeln!(out, "  {} {} could not be read: {e}", level(Level::Error), c.map.path)?;
        }
    }
    for (i, o) in p.outputs.iter().enumerate() {
        match done.map(|d| &d[i]) {
            Some(Err(e)) => writeln!(out, "  {} {}: {e}", paint("failed ", "1;31"), o.to)?,
            d => {
                let word = if d.is_some() { paint("written", "32") } else { "would write".into() };
                let notes = if o.notes.is_empty() { String::new() } else { format!("  ({})", o.notes.join("; ")) };
                writeln!(out, "  {word} {}{notes}", o.to)?;
            }
        }
    }
    for (path, why) in &p.not {
        writeln!(out, "  {} {path}: {why}", paint("not done", "33"))?;
    }
    let n = done.map_or(p.outputs.len(), |d| d.iter().filter(|r| r.is_ok()).count());
    let word = if done.is_some() { "written to" } else { "would be written to" };
    if p.outputs.is_empty() && p.not.is_empty() {
        writeln!(out, "Nothing to correct.")?;
    } else {
        writeln!(out, "\n{} {word} {}. No original was changed.", plural(n, "file", "files"), find::shown(folder, Path::new("")))?;
    }
    let unsure = s.maps.iter().filter(|c| c.report.is_ok() && matches!(c.verdict(s.target), Verdict::Unsure | Verdict::ByName(false))).count();
    if unsure > 0 {
        writeln!(out, "{} where the pixels cannot say it: see `nwright check --all`, and turn them with --flip or --names.", plural(unsure, "map", "maps"))?;
    }
    Ok(())
}

pub fn json_plan(s: &Seen, p: &Plan, folder: &Path, done: Option<&[std::result::Result<PathBuf, String>]>) -> Value {
    let files: Vec<Value> = p
        .outputs
        .iter()
        .enumerate()
        .map(|(i, o)| {
            let maps = if let What::Model { turn, .. } = &o.what { turn.len() } else { 1 };
            let result = done.map(|d| &d[i]);
            json!({
                "to": o.to, "from": o.what.from().to_string_lossy(), "corrected": maps, "notes": o.notes,
                "written": result.is_some_and(|r| r.is_ok()), "error": result.and_then(|r| r.as_ref().err()),
            })
        })
        .collect();
    let not: Vec<Value> = p.not.iter().map(|(p, w)| json!({"path": p, "why": w})).collect();
    json!({"version": 1, "folder": s.root.to_string_lossy(), "out": folder.to_string_lossy(), "dryRun": done.is_none(), "target": target(s), "files": files, "notDone": not})
}

pub fn rules(out: &mut impl Write) -> Result<()> {
    for r in RULES {
        writeln!(out, "{:<18} {} {}", r.name(), level(r.level()), r.title())?;
    }
    Ok(())
}
