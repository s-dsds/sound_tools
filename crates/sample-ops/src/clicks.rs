//! Finding clicks and repairing them all.
//!
//! A click is what neither the samples before it nor the ones after it lead one to expect. Both
//! predictions are made (see `linear`); each alone also stumbles over the samples beside a click, but
//! only the click itself surprises both. How large a surprise has to be depends on what is usual close
//! by, on both sides: the start of a drum hit is a surprise too, but what follows it is no quieter.

use crate::repair::redraw;
use crate::{linear, share, Cancelled, Channels, Progress, Sound};
use std::ops::Range;

/// Neighbours a sample is predicted from.
const ORDER: usize = 32;
/// Frames looked at together, and how far it is looked beyond them.
const BLOCK: usize = 4096;
const BEYOND: usize = 512;
/// Frames on each side that say what is usual.
const USUAL: usize = 200;
/// How many times the usual a click must be, at no and at full sensitivity.
const LEAST: f64 = 30.0;
const MOST: f64 = 6.0;
/// Surprises this close together are one click.
const JOIN: usize = 6;
/// A click ends where the surprise falls to this share of its strongest.
const TRACE: f64 = 0.03;
/// A change of level this large from one side to the other is a start or an end, not a click.
const START: f64 = 8.0;
/// Clicks too quiet to hear are left: a level, and a share of the level around.
const QUIET: f64 = 1e-4;
const MASKED: f64 = 1e-3;
/// This many others alike within this time on each side: a buzzing wave, not clicks.
const ALIKE: usize = 4;
const ALIKE_SECONDS: f64 = 0.1;

#[derive(Clone, Debug, PartialEq)]
pub struct Click {
    pub channel: usize,
    /// The frames to redraw.
    pub range: Range<usize>,
    /// How many times larger than usual the surprise is.
    pub strength: f64,
}

/// Lists the clicks in the range, in order. `sensitivity` goes from 0 (only the crudest) to 1 (some may
/// be part of the sound); `longest` is the length in frames from which it is no longer a click (a
/// millisecond or two).
pub fn find_clicks(
    sound: &Sound,
    range: Range<usize>,
    channels: Channels,
    sensitivity: f64,
    longest: usize,
    progress: Progress,
) -> Result<Vec<Click>, Cancelled> {
    let range = sound.clamp(range);
    let s = if sensitivity.is_finite() { sensitivity.clamp(0.0, 1.0) } else { 0.5 };
    let bar = LEAST * (MOST / LEAST).powf(s);
    let chosen: Vec<usize> = (0..sound.channels.len()).filter(|c| channels.has(*c)).collect();
    let mut all = Vec::new();
    for (done, &c) in chosen.iter().enumerate() {
        let x = &sound.channels[c];
        let mut blocks: Vec<Vec<Click>> = vec![Vec::new(); range.len().div_ceil(BLOCK)];
        let work = |b: usize, out: &mut [Vec<Click>]| {
            let from = range.start + b * BLOCK;
            out[0] = in_block(x, from..(from + BLOCK).min(range.end), c, bar, longest);
        };
        share::fill(&mut blocks, 1, &work, &|p| progress((done as f64 + p) / chosen.len() as f64))?;
        let mut clicks: Vec<Click> = Vec::new();
        for click in blocks.into_iter().flatten() {
            match clicks.last_mut() {
                // Found from two blocks.
                Some(last) if click.range.start < last.range.end => {
                    last.range.end = last.range.end.max(click.range.end);
                    last.strength = last.strength.max(click.strength);
                }
                _ => clicks.push(click),
            }
        }
        all.extend(without_buzz(clicks, (ALIKE_SECONDS * sound.sample_rate) as usize));
    }
    all.sort_by_key(|c| (c.range.start, c.channel));
    // At the ends of the range, only what is in it.
    for click in &mut all {
        click.range = click.range.start.max(range.start)..click.range.end.min(range.end);
    }
    Ok(all)
}

/// Redraws the clicks of a list from what surrounds them.
pub fn repair_clicks(sound: &mut Sound, clicks: &[Click]) {
    // Twice: the first time, clicks that are not repaired yet are among the surroundings of others.
    for click in clicks.iter().chain(clicks) {
        let range = sound.clamp(click.range.clone());
        if let Some(channel) = sound.channels.get_mut(click.channel) {
            redraw(channel, range);
        }
    }
}

/// Clicks whose strongest frame is in `own`.
fn in_block(x: &[f32], own: Range<usize>, channel: usize, bar: f64, longest: usize) -> Vec<Click> {
    let from = own.start.saturating_sub(BEYOND);
    let near: Vec<f64> = x[from..(own.end + BEYOND).min(x.len())].iter().map(|v| f64::from(*v)).collect();
    if near.len() < 4 * ORDER {
        return Vec::new();
    }
    let a = linear::weights(&[&near], ORDER);
    let p = a.len() - 1;
    // How far each sample is from what came before leads to expect, and from what comes after.
    let n = near.len();
    let mut ahead = vec![0.0f64; n];
    let mut back = vec![0.0f64; n];
    for i in p..n {
        ahead[i] = a.iter().zip(near[i - p..=i].iter().rev()).map(|(a, v)| a * v).sum::<f64>().abs();
        back[i - p] = a.iter().zip(&near[i - p..=i]).map(|(a, v)| a * v).sum::<f64>().abs();
    }
    // A step lies between two samples: the one before it surprises backwards, the one after forwards.
    let surprise = |i: usize| ahead[i].min(back[i].max(if i > 0 { back[i - 1] } else { 0.0 }));
    let mut sorted: Vec<f64> = ahead[p..].to_vec();
    let block_usual = middle(&mut sorted);
    let first_bar = (bar * block_usual * 0.5).max(QUIET);

    let mut clicks = Vec::new();
    let mut i = 1;
    while i < n {
        if surprise(i) <= first_bar {
            i += 1;
            continue;
        }
        // From here on as long as the surprises follow each other.
        let start = i;
        let (mut end, mut top, mut top_at) = (i + 1, surprise(i), i);
        while i < n && i < end + JOIN {
            let v = surprise(i);
            if v > (first_bar / 3.0).max(TRACE * top) {
                end = i + 1;
                if v > top {
                    (top, top_at) = (v, i);
                }
            }
            i += 1;
        }
        i = i.max(end);
        if end - start > longest || !own.contains(&(from + top_at)) {
            continue;
        }
        let left = start.saturating_sub(JOIN + USUAL).max(p)..start.saturating_sub(JOIN).max(p);
        // Looking forwards, the click still disturbs the samples after it.
        let right = (end + p).min(n)..(end + p + USUAL).min(n);
        let usual = middle(&mut ahead[left].to_vec()).max(middle(&mut ahead[right].to_vec()));
        let level = |r: Range<usize>| (near[r.clone()].iter().map(|v| v * v).sum::<f64>() / r.len().max(1) as f64).sqrt();
        let before = level(start.saturating_sub(JOIN + USUAL)..start.saturating_sub(JOIN));
        let after = level((end + JOIN).min(n)..(end + JOIN + USUAL).min(n));
        let (low, high) = (before.min(after), before.max(after));
        let least = (bar * usual).max(QUIET).max(MASKED * high);
        if top <= least || high > START * low + 10.0 * QUIET {
            continue;
        }
        clicks.push(Click {
            channel,
            range: from + start.saturating_sub(1)..(from + end + 1).min(x.len()),
            strength: top / usual.max(QUIET / bar),
        });
    }
    clicks
}

fn middle(v: &mut [f64]) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    let at = v.len() / 2;
    *v.select_nth_unstable_by(at, f64::total_cmp).1
}

/// Leaves out the ones that come again and again: the edges of a saw or square wave.
fn without_buzz(clicks: Vec<Click>, near: usize) -> Vec<Click> {
    let keep: Vec<bool> = clicks
        .iter()
        .enumerate()
        .map(|(i, click)| {
            let close = |other: &&Click| other.range.start.abs_diff(click.range.start) <= near;
            let alike = |other: &&Click| other.strength > 0.5 * click.strength;
            let count = clicks[..i].iter().rev().take_while(close).filter(alike).take(ALIKE).count()
                + clicks[i + 1..].iter().take_while(close).filter(alike).take(ALIKE).count();
            count < ALIKE
        })
        .collect();
    clicks.into_iter().zip(keep).filter(|(_, keep)| *keep).map(|(click, _)| click).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::signals::*;

    fn find(s: &Sound, sensitivity: f64) -> Vec<Click> {
        find_clicks(s, s.all(), Channels::ALL, sensitivity, 60, &|_| true).unwrap()
    }

    /// Puts spikes and ticks in and checks that exactly these are found, and gone after the repair.
    fn check(clean: Vec<f32>, size: f32, allowed: f64) {
        let mut s = Sound::new(vec![clean.clone(), clean.clone()], SR);
        let places = [3000usize, 4094, 9000, 20_001, 20_500, 38_000];
        for (k, &at) in places.iter().enumerate() {
            // Single samples and ticks of a few that alternate and die away.
            for j in 0..[1, 5, 12][k % 3] {
                s.channels[1][at + j] += size * [1.0, -0.7, 0.5][j % 3] * 0.9f32.powi(j as i32);
            }
        }
        let clicks = find(&s, 0.5);
        assert_eq!(clicks.len(), places.len(), "{clicks:?}");
        for (click, &at) in clicks.iter().zip(&places) {
            assert!(click.channel == 1 && click.range.contains(&at) && click.range.len() < 40, "{click:?} for {at}");
        }
        repair_clicks(&mut s, &clicks);
        assert_eq!(s.channels[0], clean);
        let error: Vec<f32> = s.channels[1].iter().zip(&clean).map(|(a, b)| a - b).collect();
        let worst = error.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!(f64::from(worst) < allowed, "off by {worst}");
        assert!(find(&s, 0.5).is_empty());
    }

    #[test]
    fn spikes_in_a_sine_are_found_and_repaired() {
        check(sine(440.0, 0.5, 44_100), 0.3, 0.005);
        check(sine(440.0, 0.5, 44_100), 0.02, 0.005);
    }

    #[test]
    fn spikes_in_music_are_found_and_repaired() {
        for seed in 1..5 {
            check(music(seed, 44_100), 0.3, 0.03);
        }
    }

    #[test]
    fn a_bad_splice_is_found() {
        let mut x = sine(200.0, 0.5, 20_000);
        x.drain(10_000..10_037);
        let clicks = find(&mono(x), 0.5);
        assert_eq!(clicks.len(), 1, "{clicks:?}");
        assert!(clicks[0].range.contains(&10_000));
    }

    #[test]
    fn drums_clean_music_noise_and_buzzing_waves_have_no_clicks() {
        let mut noise = Noise(5);
        let mut drums = vec![0.0f32; 44_100];
        for (k, at) in (1000..40_000).step_by(6000).enumerate() {
            for i in 0..5000 {
                let t = i as f64 / SR;
                drums[at + i] += if k % 2 == 0 {
                    (0.9 * (std::f64::consts::TAU * (50.0 * t + 4.0 * (1.0 - (-t / 0.02).exp()))).cos() * (-t / 0.05).exp()) as f32
                } else {
                    (0.6 * noise.next() * (-t / 0.03).exp()) as f32
                };
            }
        }
        let saw: Vec<f32> = (0..44_100).map(|i| (i % 401) as f32 / 401.0 - 0.5).collect();
        let hiss: Vec<f32> = (0..200_000).map(|_| 0.3 * noise.next() as f32).collect();
        for (name, x) in [("drums", drums), ("music", music(8, 100_000)), ("noise", hiss), ("saw", saw), ("silence", vec![0.0; 9000])] {
            let clicks = find(&mono(x), 0.5);
            assert!(clicks.is_empty(), "{name}: {clicks:?}");
        }
    }

    #[test]
    fn only_the_range_and_channel_asked_for_are_searched_and_any_length_is_fine() {
        let mut s = Sound::new(vec![music(1, 20_000), music(2, 20_000)], SR);
        for at in [5000, 10_000, 15_000] {
            s.channels[0][at] += 0.5;
            s.channels[1][at] += 0.5;
        }
        let found = find_clicks(&s, 6000..12_000, Channels::RIGHT, 0.5, 60, &|_| true).unwrap();
        assert_eq!(found.iter().map(|c| c.channel).collect::<Vec<_>>(), [1]);
        assert!(found[0].range.contains(&10_000));
        assert_eq!(find_clicks(&s, s.all(), Channels::ALL, 0.5, 60, &|_| false), Err(Cancelled));
        for n in [0, 1, 50, 200, 4096, 4097] {
            find(&mono(music(3, n)), 1.0);
        }
        assert!(find_clicks(&s, 7..7, Channels::ALL, 0.5, 60, &|_| true).unwrap().is_empty());
        // A list from another sound does no harm.
        repair_clicks(&mut mono(vec![0.0; 9]), &[Click { channel: 4, range: 0..5, strength: 1.0 }, Click { channel: 0, range: 5..500, strength: 1.0 }]);
    }
}
