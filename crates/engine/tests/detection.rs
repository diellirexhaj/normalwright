//! What the pixels say, on made-up surfaces for which the right answer is known.

use normalwright_engine::check::judge;
use normalwright_engine::find::{Candidate, How, Source};
use normalwright_engine::picture::read;
use normalwright_engine::{Answer, Convention, Kind, Report, Rule, Sure, Why};
use normalwright_sample::{STRAIGHT, SURFACES, Vectors, made, png};

fn report_as(bytes: &[u8], name: &str) -> Report {
    let p = read(bytes, name).unwrap();
    let source = Source::File(name.into());
    let map = Candidate { source, name: name.into(), path: name.into(), how: How::Name, materials: vec![], models: vec![], import: None };
    judge(&p, &map, bytes.len())
}

fn report(bytes: &[u8]) -> Report {
    report_as(bytes, "surface_normal.png")
}

fn rules(r: &Report) -> Vec<Rule> {
    r.findings.iter().map(|f| f.rule).collect()
}

const CLEAR_GL: Option<Answer> = Some(Answer::Is(Convention::OpenGl, Sure::Clear));
const CLEAR_DX: Option<Answer> = Some(Answer::Is(Convention::DirectX, Sure::Clear));

fn curved() -> impl Iterator<Item = &'static str> {
    SURFACES.into_iter().filter(|s| !STRAIGHT.contains(s))
}

#[test]
fn exact_maps_are_read_in_both_conventions_without_other_findings() {
    for name in curved() {
        let v = made(name, 512, 512, 77);
        for (bytes, want) in [(v.png8(), CLEAR_GL), (v.png16(), CLEAR_GL), (v.clone().directx().png8(), CLEAR_DX), (v.directx().png16(), CLEAR_DX)] {
            let r = report(&bytes);
            assert_eq!(r.answer, want, "{name}: {:?}", r.evidence.levels);
            assert_eq!(rules(&r), [], "{name}");
        }
    }
}

#[test]
fn grain_and_jpeg_do_not_turn_the_answer_around() {
    for name in curved() {
        let v = made(name, 512, 512, 78).directx();
        for bytes in [v.clone().grainy(0.02, 1).png8(), v.clone().grainy(0.1, 1).png8(), v.jpeg(90), v.jpeg(50)] {
            let r = report(&bytes);
            assert_ne!(r.answer.and_then(Answer::convention), Some(Convention::OpenGl), "{name}: {:.2}", r.evidence.score);
        }
    }
}

#[test]
fn islands_of_a_model_are_read() {
    for name in ["cobbles", "bricks", "rock", "dents"] {
        for black in [false, true] {
            let (v, _) = made(name, 1024, 1024, 5).atlas(black, 9);
            let r = report(&v.png8());
            assert_eq!(r.answer.and_then(Answer::convention), Some(Convention::OpenGl), "{name}, black {black}: {:.2}", r.evidence.score);
        }
    }
}

#[test]
fn straight_patterns_are_not_guessed() {
    for v in [made("grooves", 512, 512, 0), made("grooves", 512, 512, 0).directx()] {
        let r = report(&v.png8());
        assert_eq!(r.answer, Some(Answer::Unsure(Why::Straight)));
        assert_eq!(rules(&r), [Rule::DeadChannel, Rule::NotSure]);
    }
}

/// The limit that the program has to admit: this reads the same as a right one.
#[test]
fn red_and_green_flipped_together_cannot_be_seen() {
    let r = report(&made("bricks", 512, 512, 3).both_flipped().png8());
    assert_eq!(r.answer, CLEAR_GL);
}

#[test]
fn turning_green_turns_the_score_exactly() {
    for v in [made("rock", 512, 256, 3).grainy(0.05, 2), made("scales", 300, 700, 4)] {
        for bytes in [v.png8(), v.png16()] {
            let turned = normalwright_engine::flip::flip(&bytes, "x.png").unwrap().bytes;
            let (a, b) = (report(&bytes).evidence, report(&turned).evidence);
            assert!((a.score + b.score).abs() < 1e-4, "{} {}", a.score, b.score);
            assert!((a.agree - b.agree).abs() < 1e-6);
        }
    }
}

#[test]
fn small_pictures_are_never_called_clear() {
    for size in [1, 2, 3, 7, 16, 31, 64, 100] {
        for name in SURFACES {
            let r = report(&made(name, size, size, 1).png8());
            assert!(!matches!(r.answer, Some(Answer::Is(_, Sure::Clear))), "{size} {name}");
        }
    }
    for (w, h) in [(1, 4096), (4096, 1), (4096, 2), (3, 2000)] {
        report(&made("rock", w, h, 1).png8());
    }
}

#[test]
fn two_conventions_in_one_picture_are_said() {
    let v = made("cobbles", 1024, 1024, 6);
    let mut rgb = v.rgb8();
    for y in 0..1024 {
        for x in 512..1024 {
            let i = 3 * (y * 1024 + x) + 1;
            rgb[i] = !rgb[i];
        }
    }
    let r = report(&png(1024, 1024, normalwright_sample::ColorType::Rgb, normalwright_sample::BitDepth::Eight, &rgb));
    assert_eq!(r.answer, Some(Answer::Unsure(Why::Mixed)));
    assert_eq!(rules(&r), [Rule::MixedConventions]);
}

fn rgb(w: usize, h: usize, f: impl Fn(usize) -> [u8; 3]) -> Vec<u8> {
    let data: Vec<u8> = (0..w * h).flat_map(f).collect();
    png(w, h, normalwright_sample::ColorType::Rgb, normalwright_sample::BitDepth::Eight, &data)
}

/// The bytes of a map, changed pixel by pixel
fn changed(v: &Vectors, f: impl Fn([u8; 3]) -> [u8; 3]) -> Vec<u8> {
    let data = v.rgb8();
    rgb(v.w, v.h, |i| f([data[3 * i], data[3 * i + 1], data[3 * i + 2]]))
}

#[test]
fn other_pictures_are_not_normal_maps() {
    let v = made("rock", 512, 512, 8);
    let kind = |b: &[u8]| report(b).facts.kind;
    assert_eq!(kind(&changed(&v, |p| [p[0]; 3])), Kind::Grey);
    assert_eq!(kind(&changed(&v, |p| [p[0], p[0] / 2 + 40, p[1] / 3 + 10])), Kind::Colour);
    assert_eq!(kind(&rgb(256, 256, |_| [128, 128, 255])), Kind::Flat);
    assert_eq!(rules(&report(&rgb(256, 256, |_| [128, 128, 255]))), [Rule::Flat]);
    let swapped = report(&changed(&v, |p| [p[2], p[1], p[0]]));
    assert_eq!(rules(&swapped), [Rule::SwappedChannels]);
    // A ball that covers all directions
    let ball = |i: usize| {
        let (a, b) = ((i % 256) as f64 / 256.0 * std::f64::consts::TAU, (i / 256) as f64 / 256.0 * std::f64::consts::PI);
        [a.cos() * b.sin(), b.cos(), a.sin() * b.sin()].map(|v| ((v + 1.0) * 127.5) as u8)
    };
    assert_eq!(kind(&rgb(256, 256, ball)), Kind::ObjectSpace);
}

#[test]
fn damage_to_the_vectors_is_found() {
    let v = made("rock", 512, 512, 9);
    let srgb = |v: u8| ((v as f64 / 255.0).powf(2.2) * 255.0).round() as u8;
    assert_eq!(rules(&report(&changed(&v, |p| p.map(srgb)))), [Rule::ColourCurve]);
    let short = |p: [u8; 3]| p.map(|v| (127.5 + (v as f64 - 127.5) * 0.6) as u8);
    assert_eq!(rules(&report(&changed(&v, short))), [Rule::NotNormalised]);
}

#[test]
fn empty_blue_is_worked_out_from_the_rest() {
    let v = made("rock", 512, 512, 9).directx();
    for blue in [0, 255] {
        let r = report(&changed(&v, |p| [p[0], p[1], blue]));
        assert_eq!(r.answer, CLEAR_DX, "blue {blue}");
        assert_eq!(rules(&r), [Rule::EmptyBlue], "blue {blue}");
    }
}

#[test]
fn few_steps_and_blocks_are_found_and_not_made_up() {
    let v = made("dents", 1024, 1024, 9);
    let r = report(&changed(&v, |p| p.map(|v| v / 8 * 8 + 4)));
    assert!(rules(&r).contains(&Rule::FewSteps), "{:?}", r.findings);
    let r = report(&v.jpeg(20));
    assert!(rules(&r).contains(&Rule::Blocks), "{:?}", r.findings);
    for name in SURFACES {
        for size in [128, 256, 512] {
            let r = rules(&report(&made(name, size, size, 3).png8()));
            assert!(!r.contains(&Rule::FewSteps) && !r.contains(&Rule::Blocks), "{name} {size}: {r:?}");
        }
    }
}

#[test]
fn only_a_name_that_promises_it_is_checked_for_seams() {
    let v = made("sand", 640, 640, 15);
    let cut = Vectors { w: 512, h: 512, v: v.v.as_chunks::<640>().0.iter().take(512).flat_map(|r| r[..512].to_vec()).collect() };
    let whole = made("sand", 512, 512, 15);
    let has = |v: &Vectors, name: &str| rules(&report_as(&v.png8(), name)).contains(&Rule::Seam);
    assert!(has(&cut, "sand_seamless_normal.png"));
    assert!(!has(&cut, "sand_normal.png"));
    assert!(!has(&whole, "sand_seamless_normal.png"));
}

#[test]
fn sixteen_bits_that_hold_eight_and_idle_alpha_are_said() {
    use normalwright_sample::{BitDepth, ColorType};
    let v = made("rock", 256, 256, 9);
    let wide: Vec<u8> = v.rgb8().iter().flat_map(|b| [*b, *b]).collect();
    assert_eq!(rules(&report(&png(256, 256, ColorType::Rgb, BitDepth::Sixteen, &wide))), [Rule::Hollow16Bit]);
    let alpha = |a: fn(usize) -> u8| {
        let data: Vec<u8> = v.rgb8().as_chunks::<3>().0.iter().enumerate().flat_map(|(i, p)| [p[0], p[1], p[2], a(i)]).collect();
        rules(&report(&png(256, 256, ColorType::Rgba, BitDepth::Eight, &data)))
    };
    assert_eq!(alpha(|_| 255), [Rule::IdleAlpha]);
    assert_eq!(alpha(|i| if i % 256 < 100 { 200 } else { 255 }), []);
}

#[test]
fn a_name_that_lies_is_said() {
    let v = made("bricks", 512, 512, 2);
    let r = report_as(&v.png8(), "wall_nor_dx_2k.png");
    assert_eq!((r.answer, r.claim), (CLEAR_GL, Some(Convention::DirectX)));
    assert_eq!(rules(&r), [Rule::NameConflict]);
    assert_eq!(rules(&report_as(&v.png8(), "wall_nor_gl_2k.png")), []);
}
