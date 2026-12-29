//! Prints what the detection says about every normal map in some folders, one line for each, to
//! measure how often it is right. Only reads.
//!
//!     cargo run --release -p normalwright-engine --example measure -- FOLDER...

use normalwright_engine::*;

fn main() {
    let paths: Vec<_> = std::env::args().skip(1).map(Into::into).collect();
    let begun = std::time::Instant::now();
    let found = find(&paths, &Options::default());
    let n = found.maps.len();
    let all = check(found.maps, &Watch::default(), |_, _| {});
    println!("answer\tsure\tname\thow\tscore\tagree\tstrength\tbalance\tlive\tlevels\tsize\tfile\tfindings");
    for c in &all {
        match &c.report {
            Err(e) => println!("error\t{e}\t{}", c.map.path),
            Ok(r) => {
                let e = &r.evidence;
                let (a, s) = match r.answer {
                    None => ("-", format!("{:?}", r.facts.kind)),
                    Some(Answer::Is(c, s)) => (c.name(), format!("{s:?}")),
                    Some(Answer::Unsure(w)) => ("unsure", format!("{w:?}")),
                };
                let f: Vec<String> = r.findings.iter().map(|f| format!("{}: {}", f.rule.name(), f.text)).collect();
                println!(
                    "{a}\t{s}\t{}\t{:?}\t{:.3}\t{:.2}\t{:.1}\t{:.2}\t{}\t{:.2?}\t{}x{}\t{}\t{}",
                    r.claim.map_or("-", Convention::name),
                    c.map.how,
                    e.score,
                    e.agree,
                    e.strength,
                    e.balance,
                    e.live,
                    e.levels,
                    r.width,
                    r.height,
                    c.map.path,
                    f.join("; ")
                );
            }
        }
    }
    eprintln!("{n} candidates, {} maps, {:.2} s", all.len(), begun.elapsed().as_secs_f64());
}
