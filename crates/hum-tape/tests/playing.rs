//! What a clip sounds like, and when.

mod common;

use common::*;
use hum_tape::{turned_offset, Clip, CLIPS_AT_ONCE};

fn frame_of(beat: f64, tempo: f64) -> usize {
    (beat * 60.0 / tempo * SR).round() as usize
}

#[test]
fn a_clip_sounds_from_its_first_to_its_last_frame_as_the_beats_say() {
    for tempo in [120.0, 93.7, 128.0, 174.0, 171.3] {
        let mut player = Player::playing(vec![Clip::new(1.25, 2.5, numbers(200_000))], tempo);
        let (first, end) = (frame_of(1.25, tempo), frame_of(3.75, tempo));
        let out = &player.until(end + 500, 512, &[]).left;
        let expected = |i| if (first..end).contains(&i) { (i - first + 1) as f32 } else { 0.0 };
        let expected: Vec<f32> = (0..out.len()).map(expected).collect();
        assert_eq!(largest_difference(out, &expected), 0.0, "at tempo {tempo}");
    }
}

#[test]
fn clips_that_touch_in_beats_touch_in_frames() {
    let clips = (0..40).map(|i| Clip::new(f64::from(i) / 7.0, 1.0 / 7.0, ones(50_000))).collect();
    let mut player = Player::playing(clips, 133.3);
    let end = frame_of(40.0 / 7.0, 133.3);
    let out = &player.until(end + 10, 480, &[]).left;
    assert!(out[..end].iter().all(|x| *x == 1.0));
    assert!(out[end..].iter().all(|x| *x == 0.0));
}

#[test]
fn offset_and_gain_and_channels_are_as_given() {
    let stereo = sound(SR, vec![(0..9600).map(|i| i as f32).collect(), (0..9600).map(|i| -(i as f32)).collect()]);
    let mut player = Player::playing(vec![Clip { offset: 0.1, gain: 0.5, ..Clip::new(0.0, 4.0, stereo) }], 120.0);
    player.until(6000, 256, &[]);
    for i in [0, 1, 4799] {
        assert_eq!(player.left[i], (4800 + i) as f32 * 0.5);
        assert_eq!(player.right[i], -player.left[i]);
    }
    assert!(player.left[4800..].iter().all(|x| *x == 0.0), "the sound is over before the clip");
    // One channel goes to both sides.
    let mut player = Player::playing(vec![Clip::new(0.0, 1.0, numbers(100))], 120.0);
    player.until(100, 100, &[]);
    assert_eq!(player.left, player.right);
}

#[test]
fn an_offset_before_the_sound_begins_with_silence() {
    let mut player = Player::playing(vec![Clip { offset: -0.01, ..Clip::new(0.0, 4.0, numbers(1000)) }], 120.0);
    let out = &player.until(600, 256, &[]).left;
    assert_eq!((out[479], out[480], out[599]), (0.0, 1.0, 120.0));
}

#[test]
fn fades_are_straight_lines_and_two_of_them_add_up_to_one() {
    let clip = |start| Clip { fade_in: 0.01, fade_out: 0.02, ..Clip::new(start, 0.5, ones(50_000)) };
    let mut player = Player::playing(vec![clip(0.0)], 120.0);
    let out = &player.until(13_000, 1000, &[]).left;
    for (i, x) in out[..12_000].iter().enumerate() {
        let up = ((i as f64 + 0.5) / 480.0).min(1.0);
        let down = ((12_000 - i) as f64 - 0.5) / 960.0;
        assert_eq!(*x, up as f32 * down.min(1.0) as f32, "frame {i}");
    }
    assert!(out[12_000..].iter().all(|x| *x == 0.0));

    // 0.04 beats are 960 frames.
    let first = Clip { fade_in: 0.0, ..clip(0.0) };
    let second = Clip { fade_in: 0.02, fade_out: 0.0, ..clip(0.46) };
    let mut player = Player::playing(vec![first, second], 120.0);
    let out = &player.until(20_000, 512, &[]).left;
    assert!(out.iter().all(|x| (x - 1.0).abs() < 1e-6));
}

#[test]
fn a_reversed_clip_plays_from_the_end_of_the_sound() {
    let clip = Clip { reverse: true, ..Clip::new(0.0, 1.0, numbers(20_000)) };
    let out = |clip| Player::playing(vec![clip], 120.0).until(24_000, 512, &[]).left.clone();
    let whole = out(clip.clone());
    assert_eq!((whole[0], whole[1], whole[19_999], whole[20_000]), (20_000.0, 19_999.0, 1.0, 0.0));
    let later = out(Clip { offset: 0.1, ..clip.clone() });
    assert_eq!(later[0], 15_200.0);
    // Turned round in place: the same frames in the other order.
    let there = Clip { offset: 0.1, length: 0.25, reverse: false, ..clip.clone() };
    let back = Clip { offset: turned_offset(0.1, 0.125, 0.0, 20_000.0 / SR), reverse: true, ..there.clone() };
    let (there, mut back) = (out(there), out(back));
    back[..6000].reverse();
    assert_eq!((there[0], there[5999]), (4801.0, 10_800.0));
    assert_eq!(back[..6000], there[..6000]);
}

#[test]
fn pitch_and_other_rates_change_the_speed_by_their_ratio() {
    let cases = [(48_000.0, 12.0, false), (44_100.0, 0.0, false), (96_000.0, -7.0, false), (44_100.0, 5.0, true)];
    for (rate, pitch, reverse) in cases {
        let ratio = (f64::from(pitch) / 12.0).exp2();
        // At its own speed the sound would be a sine of 1000 Hz.
        let sound = sound(rate, vec![sine(1000.0, rate, 200_000)]);
        let last = (sound.frames() - 1) as f64 / rate;
        let clip = Clip { pitch, reverse, offset: 0.5, ..Clip::new(0.0, 1.0, sound) };
        let out = &Player::playing(vec![clip], 120.0).until(24_000, 512, &[]).left.clone();
        for (i, x) in out.iter().enumerate() {
            let along = 0.5 + i as f64 / SR * ratio;
            let seconds = if reverse { last - along } else { along };
            let expected = (std::f64::consts::TAU * 1000.0 * seconds).sin();
            assert!((f64::from(*x) - expected).abs() < 3e-6, "rate {rate}, pitch {pitch}, frame {i}: {x} for {expected}");
        }
    }
}

#[test]
fn clips_that_overlap_add_up() {
    let (a, b) = (Clip::new(0.0, 1.0, numbers(50_000)), Clip { gain: 2.0, ..Clip::new(0.5, 1.0, numbers(50_000)) });
    let out = Player::playing(vec![b, a], 120.0).until(40_000, 512, &[]).left.clone();
    assert_eq!(out[11_999], 12_000.0);
    assert_eq!(out[12_000], 12_001.0 + 2.0);
    assert_eq!(out[23_999], 24_000.0 + 24_000.0);
    assert_eq!(out[24_000], 24_002.0);
}

#[test]
fn a_clip_cut_in_two_sounds_as_one() {
    // At this tempo the cut is between two frames. Copied frames have to match exactly, others nearly.
    for (rate, limit) in [(48_000.0, 0.0), (44_100.0, 1e-6)] {
        for (reverse, cut) in [(false, 0.77), (false, 1.013), (true, 0.77)] {
            let mut noise = Noise(7);
            let sound = sound(rate, vec![(0..100_000).map(|_| noise.sample()).collect()]);
            let whole = Clip { offset: 0.123, reverse, ..Clip::new(0.3, 2.0, sound) };
            let first = Clip { length: cut, ..whole.clone() };
            let offset = whole.offset + cut * 60.0 / 141.7;
            let second = Clip { start: 0.3 + cut, length: 2.0 - cut, offset, ..whole.clone() };
            let out = |clips| Player::playing(clips, 141.7).until(50_000, 512, &[]).left.clone();
            let difference = largest_difference(&out(vec![whole]), &out(vec![first, second]));
            assert!(difference <= limit, "rate {rate}, cut at {cut}: {difference}");
        }
    }
}

#[test]
fn a_jump_into_a_clip_finds_the_place_that_the_tempo_now_says_and_fades_in() {
    let clip = Clip { fade_in: 0.5, gain: 0.5, ..Clip::new(1.0, 8.0, ones(400_000)) };
    let numbered = Clip::new(1.0, 8.0, numbers(400_000));
    let mut player = Player::playing(vec![clip], 120.0);
    player.until(20_000, 512, &[(1000, Change::Tempo(100.0)), (1000, Change::Play(1.5))]);
    // Half a beat at tempo 100 is 14400 frames.
    let level = |i: usize| (14_400.0 + i as f32 + 0.5) / 24_000.0 * 0.5;
    assert!(player.left[..1000].iter().all(|x| *x == 0.0));
    assert!((player.left[1000 + 240] - level(240)).abs() < 1e-6, "the clip's own fade goes on where it would be");
    assert!((player.left[1000 + 120] - level(120) * 120.5 / 240.0).abs() < 1e-6, "a short fade");

    let mut player = Player::playing(vec![numbered], 120.0);
    let changes = [(1000, Change::Tempo(100.0)), (1000, Change::Play(1.5)), (30_300, Change::Play(1.0))];
    player.until(40_000, 512, &changes);
    assert_eq!(player.left[1240], 14_400.0 + 240.0 + 1.0);
    assert_eq!(player.left[1240 + 5000], 14_400.0 + 5240.0 + 1.0);
    assert_eq!(player.left[30_300 + 240], 241.0, "back at its start, over what faded out");
}

#[test]
fn a_change_of_tempo_moves_the_end_of_a_clip_but_not_its_speed() {
    let mut player = Player::playing(vec![Clip::new(0.0, 4.0, numbers(400_000)), Clip::new(4.0, 1.0, ones(100))], 120.0);
    // Two beats are left at 48000, which now take 24000 frames in place of 48000.
    let out = &player.until(80_000, 512, &[(48_000, Change::Tempo(240.0))]).left;
    assert!(out[..72_000].iter().enumerate().all(|(i, x)| *x == (i + 1) as f32));
    assert!(out[72_000..72_100].iter().all(|x| *x == 1.0));
    assert!(out[72_100..].iter().all(|x| *x == 0.0));
}

#[test]
fn a_tempo_that_moves_an_end_into_a_fade_does_not_click() {
    // A tenth of a second of fade, in the middle of which the tempo halves or doubles.
    for tempo in [30.0, 60.0, 240.0, 900.0] {
        for at in [21_600, 23_900, 18_000] {
            let clip = Clip { fade_out: 0.1, ..Clip::new(0.0, 1.0, ones(400_000)) };
            let out = Player::playing(vec![clip], 120.0).until(100_000, 512, &[(at, Change::Tempo(tempo))]).left.clone();
            assert_eq!(out[0], 1.0);
            let step = steepest(&out);
            assert!(step < 1.0 / 200.0, "tempo {tempo} at {at}: {step}");
            assert_eq!(*out.last().unwrap(), 0.0);
        }
    }
}

/// The steepest step of a sine at 100 Hz, and of a short fade on top.
const SMOOTH: f32 = 0.0132 + 1.0 / 230.0;

#[test]
fn stops_and_jumps_end_softly_and_then_there_is_silence() {
    let clip = Clip::new(0.0, 16.0, sound(SR, vec![sine(100.0, SR, 400_000)]));
    let jumps = [(20_000, Change::Play(3.3)), (30_100, Change::Play(9.123)), (40_020, Change::Play(20.0))];
    let changes = [&[(10_100, Change::Stop)], &jumps[..]].concat();
    let out = Player::playing(vec![clip], 120.0).until(50_000, 512, &changes).left.clone();
    assert!(steepest(&out) < SMOOTH, "{}", steepest(&out));
    assert!(out[10_100..10_300].iter().any(|x| x.abs() > 0.1), "it is a fade, not a cut");
    assert!(out[10_340..20_000].iter().all(|x| *x == 0.0));
    assert!(out[40_260..].iter().all(|x| *x == 0.0));
}

#[test]
fn a_new_list_while_playing_does_not_click_and_leaves_alone_what_is_the_same() {
    let long = sound(SR, vec![sine(100.0, SR, 400_000)]);
    let clip = Clip::new(0.0, 16.0, long.clone());
    let quiet = Clip { gain: 0.3, ..clip.clone() };
    let lists: [(&str, Vec<Clip>); 8] = [
        ("removed", vec![]),
        ("the same", vec![clip.clone()]),
        ("quieter", vec![quiet]),
        ("moved", vec![Clip { start: 0.123, ..clip.clone() }]),
        ("shorter, and over", vec![Clip { length: 0.1, ..clip.clone() }]),
        ("backwards", vec![Clip { reverse: true, ..clip.clone() }]),
        ("another pitch", vec![Clip { pitch: 3.0, ..clip.clone() }]),
        ("one more", vec![clip.clone(), Clip { start: 0.1, gain: 0.0, ..clip.clone() }]),
    ];
    let plain = Player::playing(vec![clip.clone()], 120.0).until(20_000, 100, &[]).left.clone();
    for (name, list) in lists {
        let mut player = Player::playing(vec![clip.clone()], 120.0);
        player.until(10_100, 100, &[]).handle.set_clips(list);
        let out = &player.until(20_000, 100, &[]).left;
        assert!(steepest(out) < SMOOTH, "{name}: {}", steepest(out));
        let after = &out[10_400..];
        match name {
            "removed" | "shorter, and over" => assert!(after.iter().all(|x| *x == 0.0), "{name}"),
            "the same" | "one more" => assert_eq!(*out, plain, "{name}"),
            "quieter" => assert!(after.iter().zip(&plain[10_400..]).all(|(a, b)| (a - b * 0.3).abs() < 1e-6)),
            _ => assert!(largest_difference(after, &plain[10_400..]) > 0.1, "{name}"),
        }
    }
}

#[test]
fn a_changed_gain_keeps_the_place_in_the_sound_after_a_change_of_tempo() {
    let clip = Clip::new(0.0, 100.0, numbers(400_000));
    let mut player = Player::playing(vec![clip.clone()], 120.0);
    player.until(50_000, 500, &[(20_000, Change::Tempo(77.0))]).handle.set_clips(vec![Clip { gain: 0.5, ..clip }]);
    let out = &player.until(60_000, 500, &[]).left;
    assert_eq!(out[55_000], 55_001.0 * 0.5);
}

#[test]
fn lists_that_come_faster_than_fades_end_up_with_the_last_one() {
    let clip = Clip::new(0.0, 16.0, sound(SR, vec![sine(100.0, SR, 400_000)]));
    let mut player = Player::playing(vec![clip.clone()], 120.0);
    for i in 1..=100 {
        player.block(37, &[]);
        player.handle.set_clips(vec![Clip { gain: 1.0 - i as f32 / 200.0, ..clip.clone() }]);
    }
    player.until(10_000, 37, &[]);
    assert!(steepest(&player.left) < SMOOTH);
    let plain = sine(100.0, SR, 10_000);
    assert!(player.left[5000..].iter().zip(&plain[5000..]).all(|(a, b)| (a - b * 0.5).abs() < 1e-6));
}

#[test]
fn what_is_too_much_is_left_out_and_counted() {
    let clips = (0..CLIPS_AT_ONCE + 6).map(|_| Clip::new(0.0, 1.0, ones(50_000))).collect();
    let mut player = Player::playing(clips, 120.0);
    let out = player.until(1000, 100, &[]).left.clone();
    assert!(out.iter().all(|x| *x == CLIPS_AT_ONCE as f32));
    assert_eq!(player.handle.refused_clips(), 6);
    assert!(CLIPS_AT_ONCE >= 32);
}

#[test]
fn muted_clips_and_nonsense_are_silent() {
    let clip = Clip::new(0.0, 1.0, ones(50_000));
    let silent = vec![
        Clip { muted: true, ..clip.clone() },
        Clip { length: 0.0, ..clip.clone() },
        Clip { length: -1.0, ..clip.clone() },
        Clip { start: f64::NAN, ..clip.clone() },
        Clip { offset: f64::INFINITY, ..clip.clone() },
        Clip { gain: f32::NAN, ..clip.clone() },
        Clip { offset: 1e300, ..clip.clone() },
        Clip { offset: -1e300, pitch: 1.0, ..clip.clone() },
        Clip { sound: hum_tape::silent(), pitch: 1.0, reverse: true, ..clip.clone() },
    ];
    let odd = vec![
        Clip { pitch: 1e30, ..clip.clone() },
        Clip { pitch: -1e30, ..clip.clone() },
        Clip { start: -1e300, length: 1e300, ..clip.clone() },
        Clip { fade_in: 1e300, fade_out: f64::NAN, ..clip.clone() },
        Clip { fade_in: -1.0, fade_out: f64::INFINITY, ..clip.clone() },
    ];
    let out = Player::playing(silent, 120.0).until(5000, 512, &[]).left.clone();
    assert!(out.iter().all(|x| *x == 0.0));
    let changes = [
        (100, Change::Tempo(f64::NAN)),
        (900, Change::Tempo(0.0)),
        (1800, Change::Tempo(-5.0)),
        (2700, Change::Tempo(1e-9)),
        (3000, Change::Tempo(1e12)),
        (3500, Change::Play(f64::NAN)),
        (4000, Change::Tempo(120.0)),
        (4100, Change::Play(0.0)),
    ];
    let out = Player::playing(odd, 120.0).until(6000, 512, &changes).left.clone();
    assert!(out.iter().all(|x| x.is_finite()));
}

#[test]
fn reset_forgets_what_sounds_and_a_song_that_plays_on_comes_back_in() {
    use plugin_host::Device;
    let mut player = Player::playing(vec![Clip::new(0.0, 4.0, ones(100_000))], 120.0);
    player.until(1000, 100, &[]).tape.reset();
    let out = &player.until(2000, 100, &[]).left;
    assert!(out[1000] < 0.01 && out[1240] == 1.0);
    player.change(Change::Stop);
    player.tape.reset();
    assert!(player.until(3000, 100, &[]).left[2000..].iter().all(|x| *x == 0.0));
}

#[test]
fn blocks_of_any_size_give_the_same_samples() {
    let mut noise = Noise(99);
    let mut clips = Vec::new();
    for i in 0..60 {
        let rate = [48_000.0, 44_100.0, 96_000.0, 22_050.0][i % 4];
        let channels = (0..1 + i % 2).map(|_| (0..60_000).map(|_| noise.sample()).collect()).collect();
        let mut part = |of: f64| f64::from(noise.sample().abs()) * of;
        clips.push(Clip {
            offset: part(0.2),
            gain: part(1.0) as f32,
            fade_in: part(0.05),
            fade_out: part(0.05),
            pitch: if i % 3 == 0 { 0.0 } else { part(12.0) as f32 - 6.0 },
            reverse: i % 5 == 0,
            ..Clip::new(part(8.0), part(2.0) + 0.01, sound(rate, channels))
        });
    }
    let changes = [
        (9_001, Change::Tempo(140.3)),
        (30_011, Change::Tempo(97.1)),
        (50_000, Change::Play(1.234)),
        (70_707, Change::Stop),
        (75_001, Change::Play(4.0)),
        (75_100, Change::Tempo(180.0)),
        (75_100, Change::Play(5.0)),
    ];
    let render = |block| {
        let mut player = Player::playing(clips.clone(), 125.7);
        player.until(120_000, block, &changes);
        (std::mem::take(&mut player.left), std::mem::take(&mut player.right))
    };
    let expected = render(256);
    assert!(expected.0.iter().any(|x| x.abs() > 1.0));
    for block in [64, 1000, 7, 4096] {
        assert!(render(block) == expected, "blocks of {block}");
    }
}
