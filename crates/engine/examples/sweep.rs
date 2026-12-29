//! Measures the detection on made-up surfaces, for which the right answer is known: many patterns,
//! sizes, strengths, with grain, JPEG, baking errors and islands.
//!
//!     cargo run --release -p normalwright-engine --example sweep
//!
//! `seed=900` takes other surfaces of the same patterns than those that the limits were set with.

use normalwright_engine::find::{Candidate, How, Source};
use normalwright_engine::{Answer, Convention, Report, Sure, check::judge, picture::read};
use normalwright_sample::{STRAIGHT, SURFACES, Vectors, strength, surface, vectors};
use rayon::prelude::*;
use std::collections::BTreeMap;

const HARM: [&str; 13] = [
    "four times finer",
    "exact",
    "16 bit",
    "grain 2 %",
    "grain 10 %",
    "JPEG 90",
    "JPEG 60",
    "JPEG 30",
    "baked",
    "islands",
    "islands, black",
    "islands, baked, JPEG",
    "flat (a tenth)",
];

fn harmed(v: Vectors, how: &str, seed: u64) -> Vec<u8> {
    match how {
        "16 bit" => v.png16(),
        "grain 2 %" => v.grainy(0.02, seed).png8(),
        "grain 10 %" => v.grainy(0.1, seed).png8(),
        "JPEG 90" => v.jpeg(90),
        "JPEG 60" => v.jpeg(60),
        "JPEG 30" => v.jpeg(30),
        "baked" => v.baked(0.4, seed).png8(),
        "islands" => v.atlas(false, seed).0.png8(),
        "islands, black" => v.atlas(true, seed).0.png8(),
        "islands, baked, JPEG" => v.baked(0.4, seed).atlas(false, seed).0.jpeg(85),
        _ => v.png8(),
    }
}

fn report(bytes: &[u8]) -> Report {
    let p = read(bytes, "x.png").expect("a picture");
    let source = Source::File("x_normal.png".into());
    let map = Candidate { source, name: "x_normal.png".into(), path: String::new(), how: How::Name, materials: vec![], models: vec![], import: None };
    judge(&p, &map, bytes.len())
}

fn main() {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let base: u64 = words.iter().find_map(|w| w.strip_prefix("seed=")?.parse().ok()).unwrap_or(40);
    let mut jobs = Vec::new();
    for size in [32usize, 64, 128, 256, 512, 1024] {
        for name in SURFACES {
            for seed in 0..2u64 {
                jobs.push((size, name, seed));
            }
        }
    }
    let one = |&(size, name, seed): &(usize, &'static str, u64)| {
        // Every second one is DirectX.
        let truth = if seed == 0 { Convention::OpenGl } else { Convention::DirectX };
        let height = surface(name, base + seed);
        let v = vectors(size, size, strength(name), &height);
        HARM.map(|how| {
            let v = if how == "four times finer" {
                let same = surface(name, base + seed);
                vectors(size, size, 0.25 * strength(name), &(Box::new(move |u, v| same(4.0 * u, 4.0 * v)) as normalwright_sample::Height))
            } else if how.starts_with("flat") {
                vectors(size, size, 0.1 * strength(name), &height)
            } else {
                v.clone()
            };
            // The islands turn vectors with the picture, which has to happen before green is flipped.
            let bytes = match seed {
                0 => harmed(v, how, seed),
                _ if how.starts_with("islands") => harmed(v, how, seed).flipped(),
                _ => harmed(v.directx(), how, seed),
            };
            (size, name, how, truth, report(&bytes))
        })
    };
    let all: Vec<_> = jobs.par_iter().with_max_len(1).flat_map_iter(one).collect();
    let show = |title: &str, key: &dyn Fn(usize) -> String| {
        let mut t: BTreeMap<String, [u32; 5]> = BTreeMap::new();
        for i in 0..all.len() {
            if STRAIGHT.contains(&all[i].1) && title != "surface" {
                continue;
            }
            let k = t.entry(key(i)).or_default();
            k[match all[i].4.answer {
                Some(Answer::Is(c, s)) => (if s == Sure::Clear { 0 } else { 2 }) + (c != all[i].3) as usize,
                _ => 4,
            }] += 1;
        }
        println!("\n{title:24} clear right, wrong | likely right, wrong | not sure");
        t.iter().for_each(|(n, k)| println!("{n:24} {:11} {:6} | {:12} {:6} | {:8}", k[0], k[1], k[2], k[3], k[4]));
    };
    show("size", &|i| format!("{:5}", all[i].0));
    show("surface", &|i| all[i].1.into());
    show("harm", &|i| all[i].2.into());
    show("all", &|_| "all".into());
    if words.iter().any(|w| w == "rough") {
        for (size, name, how, truth, r) in all.iter().filter(|a| a.4.evidence.rough > 1.3) {
            println!("ROUGH {:.2} {} {size} {name}, {how}", r.evidence.rough, r.evidence.score * if *truth == Convention::OpenGl { 1.0 } else { -1.0 });
        }
    }
    println!("\nwrong answers and other findings:");
    for (size, name, how, truth, r) in &all {
        if matches!(r.answer, Some(Answer::Is(c, _)) if c != *truth) {
            let e = &r.evidence;
            println!(
                "  WRONG {size} {name}, {how}: {:.2} agree {:.2} strength {:.1} balance {:.1} rough {:.2} {:?}",
                e.score, e.agree, e.strength, e.balance, e.rough, e.levels
            );
        }
    }
    let mut t: BTreeMap<String, u32> = BTreeMap::new();
    for (size, name, how, _, r) in &all {
        for f in r.findings.iter().filter(|f| f.rule.name() != "not-sure") {
            *t.entry(format!("{} | {how} | {}", f.rule.name(), if *size < 128 { "small" } else { "large" })).or_default() += 1;
            if words.iter().any(|a| a == f.rule.name()) {
                println!("  {} {size} {name}, {how}: {}", f.rule.name(), f.text);
            }
        }
    }
    t.iter().for_each(|(k, n)| println!("{n:5}  {k}"));
}

trait Flipped {
    fn flipped(self) -> Self;
}

impl Flipped for Vec<u8> {
    fn flipped(self) -> Self {
        normalwright_engine::flip::flip(&self, "x.png").expect("a picture").bytes
    }
}
