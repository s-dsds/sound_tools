use crate::common::{point, small, target, Small};
use hum_song::*;

/// A song at 120 with a second of sound, which is two beats.
fn with_sound() -> (Song, LaneId, SampleId, ClipId) {
    let mut b = Builder::new("", 120.0);
    let sample = b.sample("Loop", "/s/loop.wav", 48_000);
    let lane = b.lane("Audio");
    let clip = b.audio(lane, sample, 4.0);
    (b.build(), lane, sample, clip)
}

fn audio(song: &Song, id: ClipId) -> AudioClip {
    match &song.clip(id).unwrap().1.content {
        ClipContent::Audio(audio) => audio.clone(),
        ClipContent::Pattern { .. } => panic!("a pattern"),
    }
}

fn first_row(song: &Song, id: ClipId) -> u32 {
    match song.clip(id).unwrap().1.content {
        ClipContent::Pattern { first_row, .. } => first_row,
        ClipContent::Audio(_) => panic!("audio"),
    }
}

fn times(song: &Song, id: ClipId) -> (f64, f64) {
    let clip = song.clip(id).unwrap().1;
    (clip.start, clip.length)
}

#[test]
fn a_pattern_clip_is_as_long_as_its_pattern() {
    let Small { mut song, pattern, lane, clip, .. } = small();
    assert_eq!(times(&song, clip), (0.0, 4.0));
    song.edit_pattern(pattern, |pattern| {
        pattern.lpb = 8;
        Ok(())
    })
    .unwrap();
    let short = song.add_pattern_clip(lane, pattern, 4.0).unwrap();
    assert_eq!(times(&song, short), (4.0, 2.0));
}

#[test]
fn the_first_audio_clip_of_a_lane_brings_a_tape_machine_cabled_to_the_master() {
    let Small { mut song, lane, .. } = small();
    assert_eq!(song.lane(lane).unwrap().tape, None, "a lane of patterns has none");
    let sample = song.add_sample("Hit", "/s/hit.wav", 24_000, 48_000, 1).unwrap();
    let machines = song.machines.len();
    let clip = song.add_audio_clip(lane, sample, 1.0).unwrap();
    assert_eq!(times(&song, clip), (1.0, 1.0), "half a second at 120");
    let tape = song.lane(lane).unwrap().tape.unwrap();
    assert_eq!(song.machine(tape).unwrap().kind, MachineKind::Tape);
    let to: Vec<_> = song.cables_out_of(tape).map(|cable| cable.to).collect();
    assert_eq!(to, [song.master_id()]);
    song.add_audio_clip(lane, sample, 2.0).unwrap();
    assert_eq!(song.machines.len(), machines + 1, "the second clip uses the same one");
    let other = song.add_lane("");
    song.move_clip(clip, other, 0.0).unwrap();
    assert!(song.lane(other).unwrap().tape.is_some_and(|other| other != tape), "a lane that gets one by a move, too");
    assert_eq!(song.validate(), []);
}

#[test]
fn clips_need_a_place_a_length_and_something_to_play() {
    let Small { mut song, pattern, lane, .. } = small();
    let empty = song.add_sample("Nothing", "/s/none.wav", 0, 48_000, 1).unwrap();
    let before = song.clone();
    let content = ClipContent::Pattern { pattern, first_row: 0 };
    let bad = |edit: Edit<ClipId>| matches!(edit, Err(EditError::BadValue(_)));
    assert!(bad(song.add_clip(lane, -1.0, 4.0, content.clone())));
    assert!(bad(song.add_clip(lane, 0.0, 0.0, content.clone())));
    assert!(bad(song.add_clip(lane, f64::NAN, 1.0, content.clone())));
    assert!(bad(song.add_clip(lane, 0.0, f64::INFINITY, content.clone())));
    assert!(bad(song.add_audio_clip(lane, empty, 0.0)));
    assert_eq!(song.add_clip(LaneId(99), 0.0, 1.0, content), Err(EditError::NoLane(LaneId(99))));
    let late = ClipContent::Pattern { pattern, first_row: 16 };
    assert_eq!(song.add_clip(lane, 0.0, 1.0, late), Err(EditError::NoRow { row: 16, rows: 16 }));
    assert_eq!(song.add_pattern_clip(lane, PatternId(99), 0.0), Err(EditError::NoPattern(PatternId(99))));
    let gone = ClipContent::Audio(AudioClip::whole(SampleId(99)));
    assert_eq!(song.add_clip(lane, 0.0, 1.0, gone), Err(EditError::NoSample(SampleId(99))));
    assert_eq!(song, before);
}

#[test]
fn a_clip_moves_in_time_and_to_another_lane() {
    let Small { mut song, lane, clip, .. } = small();
    let other = song.add_lane("Other");
    song.move_clip(clip, lane, 2.5).unwrap();
    assert_eq!((song.clip(clip).unwrap().0, times(&song, clip)), (lane, (2.5, 4.0)));
    song.move_clip(clip, other, 3.0).unwrap();
    assert_eq!((song.clip(clip).unwrap().0, times(&song, clip)), (other, (3.0, 4.0)));
    assert!(song.lane(lane).unwrap().clips.is_empty());
    assert!(song.move_clip(clip, other, -0.1).is_err());
    assert_eq!(song.move_clip(clip, LaneId(99), 0.0), Err(EditError::NoLane(LaneId(99))));
    assert_eq!(song.remove_clip(clip).unwrap().id, clip);
    assert_eq!(song.remove_clip(clip), Err(EditError::NoClip(clip)));
}

#[test]
fn a_pattern_clip_is_split_on_a_row_and_goes_on_from_there() {
    let Small { mut song, clip, lane, .. } = small();
    song.resize_clip(clip, 12.0).unwrap();
    let second = song.split_clip(clip, 5.25).unwrap();
    assert_eq!((times(&song, clip), times(&song, second)), ((0.0, 5.25), (5.25, 6.75)));
    assert_eq!((first_row(&song, clip), first_row(&song, second)), (0, 5), "21 rows on, in a pattern of 16");
    let third = song.split_clip(second, 8.0).unwrap();
    assert_eq!(first_row(&song, third), 0, "11 rows on from row 5");
    assert_eq!(song.lane(lane).unwrap().clips.iter().map(|clip| clip.id).collect::<Vec<_>>(), [clip, second, third]);
    let before = song.clone();
    assert_eq!(song.split_clip(clip, 1.1), Err(EditError::BetweenRows { nearest: 1.0 }));
    for outside in [0.0, 5.25, 6.0, -1.0] {
        assert!(matches!(song.split_clip(clip, outside), Err(EditError::BadValue(_))), "{outside}");
    }
    assert_eq!(song, before);
}

#[test]
fn an_audio_clip_is_split_anywhere_and_the_sound_goes_on() {
    let (mut song, _, _, clip) = with_sound();
    if let ClipContent::Audio(audio) = &mut song.clip_mut(clip).unwrap().content {
        (audio.offset, audio.fade_in, audio.fade_out, audio.pitch) = (0.25, 0.1, 0.2, 12.0);
    }
    let second = song.split_clip(clip, 4.6).unwrap();
    let (left, right) = (audio(&song, clip), audio(&song, second));
    assert!((right.offset - (0.25 + 0.6)).abs() < 1e-9, "0.3 s at twice the speed: {}", right.offset);
    assert_eq!((left.offset, left.fade_in, left.fade_out), (0.25, 0.1, 0.0));
    assert_eq!((right.fade_in, right.fade_out), (0.0, 0.2), "no fade where the sound goes on");
    let third = song.split_clip_after(second, 5.0, 0.05).unwrap();
    assert!((audio(&song, third).offset - (0.85 + 0.1)).abs() < 1e-9, "the caller's time counts");
}

#[test]
fn a_clip_is_trimmed_from_the_left_without_moving_what_it_plays() {
    let (mut song, _, _, clip) = with_sound();
    song.trim_clip(clip, 5.0).unwrap();
    assert_eq!(times(&song, clip), (5.0, 1.0));
    assert!((audio(&song, clip).offset - 0.5).abs() < 1e-12);
    song.trim_clip(clip, 4.0).unwrap();
    assert_eq!((times(&song, clip), audio(&song, clip).offset), ((4.0, 2.0), 0.0));
    let before = song.clone();
    assert!(song.trim_clip(clip, 3.0).is_err(), "there is no sound before the sample");
    assert!(song.trim_clip(clip, 6.0).is_err(), "nothing would be left");
    assert_eq!(song, before);

    let Small { mut song, clip, .. } = small();
    song.move_clip(clip, song.clip(clip).unwrap().0, 4.0).unwrap();
    song.trim_clip(clip, 3.5).unwrap();
    assert_eq!((times(&song, clip), first_row(&song, clip)), ((3.5, 4.5), 14), "the end of the pattern comes in");
}

#[test]
fn a_duplicate_follows_right_behind_and_a_copy_goes_anywhere() {
    let Small { mut song, clip, .. } = small();
    song.clip_mut(clip).unwrap().muted = true;
    let second = song.duplicate_clip(clip).unwrap();
    assert_eq!(times(&song, second), (4.0, 4.0));
    let lane = song.add_lane("");
    let third = song.copy_clip(clip, lane, 1.0).unwrap();
    assert_eq!((song.clip(third).unwrap().0, times(&song, third)), (lane, (1.0, 4.0)));
    assert!(song.clip(third).unwrap().1.muted);
    assert_eq!(song.length(), 8.0);
}

#[test]
fn only_clips_that_are_heard_sound_at_a_beat() {
    let Small { mut song, pattern, lane, clip, .. } = small();
    let other = song.add_lane("Other");
    let second = song.add_pattern_clip(other, pattern, 2.0).unwrap();
    let at = |song: &Song, beat| song.clips_at(beat).iter().map(|(_, clip)| clip.id).collect::<Vec<_>>();
    assert_eq!(at(&song, 0.0), [clip]);
    assert_eq!(at(&song, 2.0), [clip, second]);
    assert_eq!(at(&song, 4.0), [second], "a clip does not sound at its end");
    assert_eq!(at(&song, 6.0), []);
    let mut muted = song.clone();
    muted.clip_mut(second).unwrap().muted = true;
    assert_eq!(at(&muted, 2.0), [clip]);
    song.lane_mut(lane).unwrap().solo = true;
    assert_eq!(at(&song, 2.0), [clip], "the other lane is not solo");
    song.lane_mut(lane).unwrap().muted = true;
    assert_eq!(at(&song, 2.0), []);
}

#[test]
fn an_empty_song_has_no_length_and_a_full_one_ends_with_its_last_clip() {
    let Small { mut song, clip, .. } = small();
    assert_eq!(Song::new().length(), 0.0);
    song.move_clip(clip, song.clip(clip).unwrap().0, 100.5).unwrap();
    assert_eq!(song.length(), 104.5);
}

#[test]
fn lanes_are_named_ordered_and_removed() {
    let mut song = Song::new();
    let lanes = ["", "Two", "Three"].map(|name| song.add_lane(name));
    assert_eq!(song.lane(lanes[0]).unwrap().name, "Lane 1");
    song.move_lane(lanes[0], 2).unwrap();
    assert_eq!(song.lanes.iter().map(|lane| lane.id).collect::<Vec<_>>(), [lanes[1], lanes[2], lanes[0]]);
    assert!(song.move_lane(lanes[0], 3).is_err());
    song.rename_lane(lanes[0], "One").unwrap();
    assert_eq!(song.lane(lanes[0]).unwrap().name, "One");
    song.remove_lane(lanes[1]).unwrap();
    assert_eq!(song.remove_lane(lanes[1]), Err(EditError::NoLane(lanes[1])));
    assert_eq!(song.lanes.len(), 2);
}

#[test]
fn time_follows_the_tempo_that_an_envelope_draws() {
    let Small { mut song, lane, .. } = small();
    assert_eq!(song.seconds_between(2.0, 6.0), 2.0);
    assert_eq!(song.seconds_between(6.0, 2.0), -2.0);
    let tempo = target(song.master_id(), MASTER_TEMPO);
    let value = |bpm: f64| song.target(tempo).unwrap().normalized(bpm) as f32;
    let (slow, fast) = (value(60.0), value(240.0));
    let id = song.add_envelope(lane, EnvTarget::Param(tempo)).unwrap();
    song.add_envelope_point(id, point(0.0, slow, Shape::Hold)).unwrap();
    song.add_envelope_point(id, point(4.0, fast, Shape::Hold)).unwrap();
    assert!((song.seconds_between(0.0, 8.0) - 5.0).abs() < 1e-4, "4 beats at 60, 4 at 240");
    let sample = song.add_sample("", "/s/a.wav", 48_000 * 5, 48_000, 1).unwrap();
    let clip = song.add_audio_clip(lane, sample, 0.0).unwrap();
    assert!((times(&song, clip).1 - 8.0).abs() < 1e-3);
    let ramp = [(0.0, slow), (4.0, fast)];
    song.remove_envelope(id).unwrap();
    let id = song.add_envelope(lane, EnvTarget::Param(tempo)).unwrap();
    ramp.iter().for_each(|&(at, value)| _ = song.add_envelope_point(id, point(at, value, Shape::Line)).unwrap());
    // The integral of 60 / (60 + 45 b) over 4 beats.
    let exact = 60.0 / 45.0 * 4f64.ln();
    assert!((song.seconds_between(0.0, 4.0) - exact).abs() < 1e-4);
}

#[test]
fn an_envelope_needs_a_target_that_exists() {
    let Small { mut song, bass, lane, .. } = small();
    let audio = song.cables[0].id;
    let knob = song.connect_control(target(bass, 0), target(bass, 1), Transfer::identity()).unwrap();
    assert!(song.add_envelope(lane, EnvTarget::CableGain(audio)).is_ok());
    let wrong = EditError::WrongCable { cable: knob, wanted: "audio" };
    assert_eq!(song.add_envelope(lane, EnvTarget::CableGain(knob)), Err(wrong));
    assert_eq!(song.add_envelope(lane, EnvTarget::CableGain(CableId(99))), Err(EditError::NoCable(CableId(99))));
    let missing = EditError::NoParam { machine: "Bass".into(), param: 9 };
    assert_eq!(song.add_envelope(lane, EnvTarget::Param(target(bass, 9))), Err(missing));
    assert_eq!(song.add_envelope(LaneId(99), EnvTarget::CableGain(audio)), Err(EditError::NoLane(LaneId(99))));
}

#[test]
fn a_sample_in_use_stays_unless_its_clips_may_go_as_well() {
    let (mut song, lane, sample, clip) = with_sound();
    song.duplicate_clip(clip).unwrap();
    let before = song.clone();
    assert_eq!(song.remove_sample(sample, false), Err(EditError::SampleInUse { name: "Loop".into(), clips: 2 }));
    assert_eq!(song, before);
    song.remove_sample(sample, true).unwrap();
    assert!(song.samples.is_empty() && song.lane(lane).unwrap().clips.is_empty());
    assert_eq!(song.remove_sample(sample, true), Err(EditError::NoSample(sample)));
}

#[test]
fn a_sample_is_named_after_its_file_and_can_be_renamed() {
    let mut song = Song::new();
    let id = song.add_sample("", "samples/Kick 01.wav", 10, 44_100, 2).unwrap();
    let sample = song.sample(id).unwrap();
    assert_eq!((sample.name.as_str(), sample.root, sample.rate), ("Kick 01", 60, 44_100));
    song.rename_sample(id, "Kick").unwrap();
    assert_eq!(song.sample(id).unwrap().name, "Kick");
    assert!(song.add_sample("a", "", 10, 44_100, 2).is_err());
    assert!(song.add_sample("a", "a.wav", 10, 0, 2).is_err());
}

#[test]
fn markers_stay_in_the_order_of_their_time() {
    let mut song = Song::new();
    assert_eq!(song.add_marker(8.0, "b"), Ok(0));
    assert_eq!(song.add_marker(4.0, "a"), Ok(0));
    assert_eq!(song.add_marker(16.0, "c"), Ok(2));
    assert_eq!(song.move_marker(0, 9.0), Ok(1));
    song.rename_marker(1, "z").unwrap();
    assert_eq!(song.markers.iter().map(|m| m.name.as_str()).collect::<String>(), "bzc");
    assert_eq!(song.remove_marker(1).unwrap().at, 9.0);
    assert_eq!(song.remove_marker(2), Err(EditError::NoMarker(2)));
    assert_eq!(song.move_marker(7, 1.0), Err(EditError::NoMarker(7)));
    assert!(song.add_marker(-1.0, "").is_err());
}
