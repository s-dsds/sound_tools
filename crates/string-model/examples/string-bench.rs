//! How much of one processor core the strings take, at 48 kHz.
//!
//! `cargo run -p string-model --release --example string-bench`

use std::time::Instant;
use string_model::*;

const RATE: f64 = 48_000.0;
const BLOCK: usize = 128;

/// Best of a few runs of four seconds: percent of a core.
fn percent(mut make: impl FnMut() -> Box<dyn FnMut(usize)>) -> f64 {
    let blocks = (4.0 * RATE) as usize / BLOCK;
    (0..5)
        .map(|_| {
            let mut play = make();
            let start = Instant::now();
            for i in 0..blocks {
                play(i);
            }
            start.elapsed().as_secs_f64() / 4.0 * 100.0
        })
        .fold(f64::MAX, f64::min)
}

/// Plucks `strings` again every half second, and renders.
fn rig(specs: Vec<StringSpec>, support: Support, strings: usize, growl: f64, angle: f64) -> Box<dyn FnMut(usize)> {
    let mut rig = Rig::new(&specs, &support, RATE);
    rig.set_sympathy(0.0);
    for s in 0..strings {
        rig.string(s).set(&StringSettings { growl, ..Default::default() });
        rig.string(s).stop(3.0);
    }
    let (mut a, mut b) = ([0.0; BLOCK], [0.0; BLOCK]);
    Box::new(move |i| {
        if i % 188 == 0 {
            for s in 0..strings {
                rig.string(s).pluck(&Pluck { strength: 0.9, angle, ..Default::default() });
            }
        }
        rig.process(&mut a, &mut b);
    })
}

fn main() {
    let bass = || (0..4).map(|s| StringSpec::for_bass(1, s)).collect::<Vec<_>>();
    let guitar = || (0..6).map(|s| StringSpec::for_guitar(0, s)).collect::<Vec<_>>();
    println!("a bass string, clean                 {:.2} %", percent(|| rig(bass(), Support::SOLID_BASS, 1, 0.0, 0.2)));
    println!("a bass string on the frets           {:.2} %", percent(|| rig(bass(), Support::SOLID_BASS, 1, 0.8, 1.2)));
    println!("four bass strings, clean             {:.2} %", percent(|| rig(bass(), Support::SOLID_BASS, 4, 0.0, 0.2)));
    println!("six guitar strings, clean            {:.2} %", percent(|| rig(guitar(), Support::SOLID_GUITAR, 6, 0.3, 0.2)));
    println!("six guitar strings on the frets      {:.2} %", percent(|| rig(guitar(), Support::SOLID_GUITAR, 6, 0.8, 1.2)));
    println!("a bowed string                       {:.2} %", percent(|| {
        let mut rig = Rig::new(&[StringSpec::for_upright(0, 0)], &Support::UPRIGHT, RATE);
        rig.string(0).bow(Some(Bow { place: 0.11, speed: 0.25, press: 0.5, hiss: 0.3 }));
        let (mut a, mut b) = ([0.0; BLOCK], [0.0; BLOCK]);
        Box::new(move |_| rig.process(&mut a, &mut b))
    }));
    println!("the double bass body                 {:.2} %", percent(|| {
        let mut body = Body::upright(RATE);
        let mut b = [[0.0; BLOCK]; 4];
        Box::new(move |i| {
            b[0][0] = (i % 3) as f32;
            let [x, l, r, p] = &mut b;
            body.process(x, l, r, p);
        })
    }));
    println!("a rig at rest                        {:.3} %", percent(|| rig(bass(), Support::SOLID_BASS, 0, 0.0, 0.2)));
}
