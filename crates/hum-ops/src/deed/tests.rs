//! The deeds as a view asks for them.

mod samplers;

use crate::pool::stage::{drums, frames_of, sine, stage, workspace, Folder, RATE};
use crate::pool;
use crate::{perform, Deed, RenderTo, RenderWhat, Station, Workspace};
use hum_link::Point;
use hum_song::{ClipContent, LaneId, MachineId, SampleId, TrackSpec};
use sample_kit::raw::RawFormat;
use sample_kit::{Loop, LoopKind, Marker, Marks};
use sample_ops::Sound;
use std::fs;
use std::path::{Path, PathBuf};

fn act(ws: &mut Workspace, deed: Deed) -> Result<String, String> {
    perform(ws, deed, &mut |_| true)
}

fn load(ws: &mut Workspace, path: &Path) -> SampleId {
    act(ws, Deed::ImportSound { path: path.to_owned(), raw: None, replace: None, place: None }).unwrap();
    ws.song().samples.last().unwrap().id
}

fn file_of(ws: &Workspace, id: SampleId) -> PathBuf {
    PathBuf::from(&ws.song().sample(id).unwrap().file)
}

fn machine(ws: &mut Workspace, id: &str, name: &str) -> MachineId {
    let template = ws.link().template("clap", id).unwrap();
    ws.edit("Add", |song| {
        let machine = song.add_plugin(name, template.plugin, template.ports, template.params, (0, 0))?;
        song.connect_audio(machine, song.master_id())?;
        Ok(machine)
    })
    .unwrap()
}

#[test]
fn a_sound_file_is_copied_into_the_session_and_becomes_a_sample_with_its_marks() {
    let folder = Folder::new();
    let mut ws = workspace(&folder);
    let mut sound = drums("x.o.", 120.0);
    sound.marks = Marks {
        loops: vec![Loop { start: 100, end: 20_000, kind: LoopKind::PingPong }],
        markers: vec![Marker { frame: 0, name: String::new() }, Marker { frame: 12_000, name: "two".into() }],
        root: 45.0,
    };
    let path = folder.wav("Break.wav", &sound);
    let line = act(&mut ws, Deed::ImportSound { path: path.clone(), raw: None, replace: None, place: None }).unwrap();
    assert_eq!(line, "Sample \"Break\", 0.50 s, with 2 slices, a loop.");
    let sample = ws.song().samples[0].clone();
    assert_eq!((sample.frames, sample.rate, sample.channels, sample.root), (24_000, 48_000, 2, 45));
    assert_eq!(sample.slices, [12_000], "the slice at 0 is not listed");
    assert_eq!(sample.looping.unwrap().end, 20_000);
    assert!(Path::new(&sample.file).starts_with(folder.join("cache")), "{}", sample.file);
    fs::remove_file(path).unwrap();
    assert_eq!(pool::open(&mut ws, sample.id).unwrap().1.channels, sound.channels, "the song has a copy of its own");
    ws.undo();
    assert!(ws.song().samples.is_empty());
    assert!(Path::new(&sample.file).is_file(), "an undone import leaves its file");
}

#[test]
fn any_file_is_sound_when_read_raw_and_only_then() {
    let folder = Folder::new();
    let mut ws = workspace(&folder);
    let path = folder.join("notes.txt");
    fs::write(&path, "all work and no play").unwrap();
    let deed = |raw| Deed::ImportSound { path: path.clone(), raw, replace: None, place: None };
    let why = act(&mut ws, deed(None)).unwrap_err();
    assert!(why.contains("raw"), "{why}");
    assert!(ws.song().samples.is_empty() && ws.undo_label().is_none());
    let line = act(&mut ws, deed(Some(RawFormat::default()))).unwrap();
    assert!(line.contains("raw bytes"), "{line}");
    let sample = ws.song().samples[0].clone();
    assert_eq!((sample.frames, sample.rate, sample.channels), (20, 8363, 1));
    let sound = pool::open(&mut ws, sample.id).unwrap().1;
    assert_eq!(sound.channels[0][0], f32::from(b'a') / 128.0, "the file in the pool holds the bytes as they were");
}

#[test]
fn a_sample_can_get_other_sound_and_a_place_on_a_lane_in_one_step() {
    let folder = Folder::new();
    let mut ws = workspace(&folder);
    let id = load(&mut ws, &folder.wav("a.wav", &sine(440.0, -6.0, 0.5)));
    let lane = ws.edit("Lane", |song| Ok(song.add_lane("Voice"))).unwrap();
    let path = folder.wav("b.wav", &sine(440.0, -6.0, 2.0));
    let place = Some((lane, 8.0));
    act(&mut ws, Deed::ImportSound { path: path.clone(), raw: None, replace: Some(id), place }).unwrap();
    let song = ws.song().clone();
    assert_eq!((song.samples.len(), song.samples[0].name.as_str(), song.samples[0].frames), (1, "a", 96_000));
    let clip = &song.lane(lane).unwrap().clips[0];
    assert_eq!((clip.start, clip.length.round()), (8.0, 4.0));
    ws.undo();
    assert_eq!((ws.song().samples[0].frames, ws.song().lane(lane).unwrap().clips.len()), (24_000, 0));
    let nowhere = Some((LaneId(999), 0.0));
    assert!(act(&mut ws, Deed::ImportSound { path, raw: None, replace: None, place: nowhere }).is_err());
    assert_eq!(ws.song().samples.len(), 1, "all or nothing");
}

#[test]
fn an_import_can_be_stopped() {
    let folder = Folder::new();
    let mut ws = workspace(&folder);
    let path = folder.wav("long.wav", &sine(100.0, -6.0, 5.0));
    let deed = Deed::ImportSound { path, raw: None, replace: None, place: None };
    assert!(perform(&mut ws, deed, &mut |_| false).unwrap_err().starts_with("Stopped"));
    assert!(ws.song().samples.is_empty());
}

#[test]
fn without_a_cache_an_unsaved_song_takes_no_sounds_and_says_why() {
    let folder = Folder::new();
    let mut ws = workspace(&folder);
    ws.places = Default::default();
    let path = folder.wav("a.wav", &sine(440.0, -6.0, 0.1));
    let why = act(&mut ws, Deed::ImportSound { path, raw: None, replace: None, place: None }).unwrap_err();
    assert!(why.contains("Save it first"), "{why}");
}

#[test]
fn an_edit_is_a_new_file_and_undo_points_back_at_the_old_one() {
    let folder = Folder::new();
    let mut ws = workspace(&folder);
    let id = load(&mut ws, &folder.wav("Kick.wav", &sine(50.0, -12.0, 0.2)));
    let (old, sample) = (file_of(&ws, id), ws.song().samples[0].clone());
    let loud = std::sync::Arc::new(sample_kit::SampleData::new(vec![vec![1.0; 500]], 44_100.0));
    let mut sample = hum_song::Sample::clone(&sample);
    sample.slices = vec![400, 100, 9000];
    act(&mut ws, Deed::StoreSound { sound: loud, sample, replace: Some(id), label: "Gain".into() }).unwrap();
    let new = ws.song().sample(id).unwrap().clone();
    assert_eq!((new.frames, new.rate, new.channels, new.slices.as_slice()), (500, 44_100, 1, &[100, 400][..]));
    assert_ne!(PathBuf::from(&new.file), old);
    assert_eq!(pool::read_file(Path::new(&new.file)).unwrap().marks.markers.len(), 2, "the file says it too");
    assert_eq!(ws.undo().as_deref(), Some("Gain"));
    assert_eq!(file_of(&ws, id), old);
    assert!(old.is_file());
}

#[test]
fn a_part_of_a_sample_is_written_as_a_wav_file() {
    let folder = Folder::new();
    let mut ws = workspace(&folder);
    let id = load(&mut ws, &folder.wav("a.wav", &sine(440.0, -6.0, 0.5)));
    let path = folder.join("out.wav");
    let line = act(&mut ws, Deed::ExportSound { sample: id, frames: Some(1000..3000), path: path.clone() }).unwrap();
    assert!(line.contains("24 bit"), "{line}");
    assert_eq!(pool::read_file(&path).unwrap().frames(), 2000);
    let steps = ws.undo_label().map(str::to_owned);
    assert_eq!(steps.as_deref(), Some("Load sample"), "writing a file is no step");
    assert!(act(&mut ws, Deed::ExportSound { sample: id, frames: Some(5..5), path }).is_err());
}

#[test]
fn slices_become_samples_of_their_own() {
    let folder = Folder::new();
    let mut ws = workspace(&folder);
    let mut sound = drums("x.o.", 120.0);
    let id = load(&mut ws, &folder.wav("Break.wav", &sound));
    assert!(act(&mut ws, Deed::SlicesToSamples(id)).unwrap_err().contains("no slices"));
    sound.marks.markers = vec![Marker { frame: 6000, name: String::new() }, Marker { frame: 12_000, name: String::new() }];
    let id = load(&mut ws, &folder.wav("Cut.wav", &sound));
    let line = act(&mut ws, Deed::SlicesToSamples(id)).unwrap();
    assert_eq!(line, "3 slices of \"Cut\" are samples now: \"Cut 01\" to \"Cut 03\".");
    let made: Vec<_> = ws.song().samples[2..].iter().map(|sample| (sample.name.clone(), sample.frames, sample.slices.len())).collect();
    assert_eq!(made, [("Cut 01".into(), 6000, 0), ("Cut 02".into(), 6000, 0), ("Cut 03".into(), 12_000, 0)]);
    ws.undo();
    assert_eq!(ws.song().samples.len(), 2, "one step for all of them");
}

#[test]
fn a_saved_song_has_its_sounds_next_to_it_and_opens_the_same() {
    let folder = Folder::new();
    let mut ws = workspace(&folder);
    let id = load(&mut ws, &folder.wav("Break.wav", &drums("x.o.", 120.0)));
    ws.edit("Title", |song| Ok(song.title = "First Light".into())).unwrap();
    let path = folder.join("songs/first.hum");
    let line = act(&mut ws, Deed::SaveSong(Some(folder.join("songs/first")))).unwrap();
    assert!(line.contains("1 sound copied"), "{line}");
    assert_eq!((ws.path.as_deref(), ws.is_dirty()), (Some(path.as_path()), false));
    assert_eq!(file_of(&ws, id), folder.join("songs/first-samples/Break.wav"));
    assert!(fs::read_to_string(&path).unwrap().contains("\"first-samples/Break.wav\""), "relative in the file");
    let before = ws.song().clone();
    assert!(!act(&mut ws, Deed::SaveSong(None)).unwrap().contains("copied"));

    act(&mut ws, Deed::NewSong).unwrap();
    assert!(ws.song().samples.is_empty() && ws.path.is_none());
    assert_eq!(act(&mut ws, Deed::OpenSong(path)).unwrap(), "Opened \"First Light\".");
    assert_eq!(*ws.song(), before);
    assert!(!ws.is_dirty() && ws.undo_label().is_none());
}

#[test]
fn saving_elsewhere_brings_the_sounds_along_and_leaves_the_old_song_whole() {
    let folder = Folder::new();
    let mut ws = workspace(&folder);
    load(&mut ws, &folder.wav("Break.wav", &drums("x.o.", 120.0)));
    act(&mut ws, Deed::SaveSong(Some(folder.join("one.hum")))).unwrap();
    act(&mut ws, Deed::SaveSong(Some(folder.join("two.hum")))).unwrap();
    assert_eq!(file_of(&ws, ws.song().samples[0].id), folder.join("two-samples/Break.wav"));
    fs::create_dir(folder.join("Three")).unwrap();
    act(&mut ws, Deed::SaveSong(Some(folder.join("Three")))).unwrap();
    assert!(folder.join("Three/song.hum").is_file() && folder.join("Three/samples/Break.wav").is_file());
    assert!(act(&mut ws, Deed::OpenSong(folder.join("one.hum"))).unwrap().ends_with("\"one.hum\"."), "nothing is missing");
}

#[test]
fn whoever_saves_hears_whose_sound_is_not_in_the_file() {
    let folder = Folder::new();
    let mut ws = workspace(&folder);
    let bass = machine(&mut ws, "test.synth", "Bass");
    stage(&mut ws).fake.not_captured = vec![bass];
    let line = act(&mut ws, Deed::SaveSong(Some(folder.join("one.hum")))).unwrap();
    assert!(line.starts_with("Saved as ") && line.ends_with("could not save their sound, so the file has the one from before: Bass."), "{line}");
    stage(&mut ws).fake.not_captured.clear();
    assert!(!act(&mut ws, Deed::SaveSong(None)).unwrap().contains("Bass"));
}

#[test]
fn a_rescued_copy_says_what_it_is_and_where_it_came_from() {
    let folder = Folder::new();
    let mut ws = workspace(&folder);
    act(&mut ws, Deed::SaveSong(Some(folder.join("rescued/song.hum")))).unwrap();
    crate::mark_rescued(&folder.join("rescued"), Some("/songs/dub.hum".as_ref())).unwrap();
    let told = "Opened \"song.hum\". This is the copy that was rescued when the window was lost; it came from /songs/dub.hum.";
    assert_eq!(act(&mut ws, Deed::OpenSong(folder.join("rescued"))).unwrap(), told);
    crate::mark_rescued(&folder.join("rescued"), None).unwrap();
    assert!(act(&mut ws, Deed::OpenSong(folder.join("rescued"))).unwrap().ends_with("; it was never saved before."));
    // Saved somewhere else it is a song like any other.
    act(&mut ws, Deed::SaveSong(Some(folder.join("dub.hum")))).unwrap();
    assert_eq!(act(&mut ws, Deed::OpenSong(folder.join("dub.hum"))).unwrap(), "Opened \"dub.hum\".");
}

#[test]
fn a_song_that_is_not_understood_in_all_opens_and_its_file_is_kept_at_the_first_save() {
    let folder = Folder::new();
    let mut ws = workspace(&folder);
    let file = folder.join("dub.hum");
    act(&mut ws, Deed::SaveSong(Some(file.clone()))).unwrap();
    let text = fs::read_to_string(&file).unwrap().replacen('{', "{\"swing\": 3, \"shade\": [1, 2],", 1);
    fs::write(&file, &text).unwrap();
    let line = act(&mut ws, Deed::OpenSong(file.clone())).unwrap();
    assert!(line.contains("2 keys") && line.contains("\"swing\"") && line.contains("keeps this file"), "{line}");
    assert!(!ws.is_dirty(), "nobody is asked about it");
    // Under another name nothing is lost, and the old file is as it was.
    let line = act(&mut ws, Deed::SaveSong(Some(folder.join("other.hum")))).unwrap();
    assert!(!line.contains("as it was"), "{line}");
    assert_eq!(fs::read_to_string(&file).unwrap(), text);
    // Over the file: once, and never over a copy that is there.
    fs::write(folder.join("dub as it was.hum"), "mine").unwrap();
    let line = act(&mut ws, Deed::SaveSong(Some(file.clone()))).unwrap();
    let kept: Vec<_> = fs::read_dir(&*folder).unwrap().map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
    let copy = kept.iter().find(|name| name.starts_with("dub as it was") && *name != "dub as it was.hum").unwrap();
    assert!(line.contains(copy.as_str()), "{line}");
    assert_eq!(fs::read_to_string(folder.join(copy)).unwrap(), text);
    assert_eq!(fs::read_to_string(folder.join("dub as it was.hum")).unwrap(), "mine");
    assert!(!act(&mut ws, Deed::SaveSong(None)).unwrap().contains("as it was"), "only the first time");
    assert_eq!(act(&mut ws, Deed::OpenSong(file)).unwrap(), "Opened \"dub.hum\".");
}

#[test]
fn a_file_that_cannot_be_kept_is_not_written_over() {
    use std::os::unix::fs::PermissionsExt;
    let folder = Folder::new();
    let mut ws = workspace(&folder);
    let file = folder.join("dub.hum");
    fs::write(&file, "{\"format\": 1, \"swing\": 3}").unwrap();
    act(&mut ws, Deed::OpenSong(file.clone())).unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o000)).unwrap();
    let why = act(&mut ws, Deed::SaveSong(None));
    fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
    assert!(why.unwrap_err().contains("Not saved"));
    assert_eq!(fs::read_to_string(&file).unwrap(), "{\"format\": 1, \"swing\": 3}");
}

#[test]
fn a_song_that_cannot_be_written_stays_as_it_was() {
    let folder = Folder::new();
    let mut ws = workspace(&folder);
    assert!(act(&mut ws, Deed::SaveSong(None)).unwrap_err().contains("where to save"));
    fs::write(folder.join("file"), "x").unwrap();
    ws.edit("Title", |song| Ok(song.title = "One".into())).unwrap();
    assert!(act(&mut ws, Deed::SaveSong(Some(folder.join("file/song.hum")))).is_err());
    assert!(ws.is_dirty() && ws.path.is_none());
}

#[test]
fn what_a_song_misses_is_told_when_it_is_opened() {
    let folder = Folder::new();
    let mut ws = workspace(&folder);
    let id = load(&mut ws, &folder.wav("Break.wav", &drums("x.o.", 120.0)));
    machine(&mut ws, "test.synth", "Bass");
    act(&mut ws, Deed::SaveSong(Some(folder.join("one.hum")))).unwrap();
    fs::remove_file(file_of(&ws, id)).unwrap();
    stage(&mut ws).fake.choices.clear();
    let line = act(&mut ws, Deed::OpenSong(folder.join("one.hum"))).unwrap();
    assert_eq!(line, "Opened \"one.hum\", 1 sound file missing, 1 plugin missing.");
    assert_eq!(ws.song().samples.len(), 1, "the sample stays in the song");
    for (name, text) in [("no.hum", "hello"), ("new.hum", "{\"format\": 99, \"lpb\": \"x\"}"), ("half.hum", "{\"format\": 1, \"machines\"")] {
        fs::write(folder.join(name), text).unwrap();
        assert!(act(&mut ws, Deed::OpenSong(folder.join(name))).is_err());
        assert_eq!(ws.song().samples.len(), 1, "the open song stays when {name} cannot be read");
    }
}

#[test]
fn unsaved_songs_do_not_share_a_folder() {
    let folder = Folder::new();
    let mut ws = workspace(&folder);
    let path = folder.wav("a.wav", &sine(440.0, -6.0, 0.1));
    let first = load(&mut ws, &path);
    let first = file_of(&ws, first);
    let again = load(&mut ws, &path);
    assert_eq!(file_of(&ws, again).parent(), first.parent());
    act(&mut ws, Deed::NewSong).unwrap();
    let other = load(&mut ws, &path);
    assert_ne!(file_of(&ws, other).parent(), first.parent());
    assert_eq!(ws.places.samples.len(), 1, "the other places stay");
}

#[test]
fn two_workspaces_side_by_side_have_places_of_their_own() {
    let folder = Folder::new();
    let path = folder.wav("a.wav", &sine(440.0, -6.0, 0.1));
    let (mut one, mut two) = (workspace(&folder), workspace(&folder));
    let (first, second) = (load(&mut one, &path), load(&mut two, &path));
    assert_ne!(file_of(&one, first).parent(), file_of(&two, second).parent());
    two.places.samples.clear();
    assert_eq!(one.places.samples.len(), 1);
}

fn with_a_pattern(ws: &mut Workspace) -> hum_song::PatternId {
    ws.edit("Pattern", |song| {
        let pattern = song.add_pattern("Beat", 32, &[TrackSpec::notes("Drums", 0, 1)])?;
        let lane = song.add_lane("Song");
        song.add_pattern_clip(lane, pattern, 4.0)?;
        Ok(pattern)
    })
    .unwrap()
}

#[test]
fn a_pattern_rendered_to_a_sample_is_exactly_as_long_as_it_plays() {
    let folder = Folder::new();
    let mut ws = workspace(&folder);
    let pattern = with_a_pattern(&mut ws);
    let synth = machine(&mut ws, "test.synth", "Drums");
    ws.edit("Mute", |song| Ok(song.machine_mut(synth).unwrap().muted = true)).unwrap();
    stage(&mut ws).player = Some(Box::new(|render| Sound::new(vec![vec![0.5; frames_of(render)]; 2], RATE)));
    let point = Point::Machine { machine: synth, port: 0 };
    let to = RenderTo::Sample("Break".into());
    let line = act(&mut ws, Deed::Render { what: RenderWhat::Pattern(pattern), point, to, tail: 0.0 }).unwrap();
    assert_eq!(line, "Rendered 3.84 s of Drums into sample \"Break\".");
    assert_eq!(ws.song().samples[0].frames, 184_320, "eight beats at 125");
    let render = stage(&mut ws).rendered.remove(0);
    assert_eq!((render.pattern, render.from, render.to, render.point), (Some(pattern), 0.0, 8.0, point));
    assert!(!render.song.machine(synth).unwrap().muted, "a machine that is asked for is heard");
    assert!(ws.song().machine(synth).unwrap().muted, "and stays muted in the song");
    assert!(stage(&mut ws).fake.called("capture"), "with the sound its plugin has now");
}

#[test]
fn a_pattern_alone_plays_at_the_set_tempo_and_one_from_a_place_in_the_song_at_the_tempo_there() {
    let folder = Folder::new();
    let mut ws = workspace(&folder);
    let pattern = with_a_pattern(&mut ws);
    ws.edit("Tempo", |song| {
        let tempo = hum_song::ParamTarget { machine: song.master_id(), param: hum_song::MASTER_TEMPO };
        let param = song.target(tempo)?;
        let share = |bpm: f64| ((bpm - param.min) / (param.max - param.min)) as f32;
        let points = [(0.0, share(125.0)), (4.0, share(250.0))];
        let line = song.add_envelope(song.lanes[0].id, hum_song::EnvTarget::Param(tempo))?;
        for (at, value) in points {
            song.add_envelope_point(line, hum_song::Point { at, value, shape: hum_song::Shape::Hold })?;
        }
        Ok(())
    }).unwrap();
    stage(&mut ws).player = Some(Box::new(|render| Sound::new(vec![vec![0.5; frames_of(render)]; 2], RATE)));
    let mut seconds = |what| {
        act(&mut ws, Deed::Render { what, point: Point::Master, to: RenderTo::Sample("One".into()), tail: 0.0 }).unwrap();
        let render = stage(&mut ws).rendered.remove(0);
        assert_eq!((render.pattern, render.from, render.to), (Some(pattern), 0.0, 8.0));
        frames_of(&render) as f64 / RATE
    };
    assert!((seconds(RenderWhat::Pattern(pattern)) - 3.84).abs() < 1e-3);
    assert!((seconds(RenderWhat::PatternAt { pattern, beat: 4.0 }) - 1.92).abs() < 1e-3);
    assert_eq!(ws.song().tempo(), 125.0);
}

#[test]
fn a_solo_is_in_the_render_of_the_song_and_said_but_not_in_that_of_another_machine() {
    let folder = Folder::new();
    let mut ws = workspace(&folder);
    let pattern = with_a_pattern(&mut ws);
    let (synth, other) = (machine(&mut ws, "test.synth", "Drums"), machine(&mut ws, "test.synth", "Bass"));
    ws.edit("Solo", |song| Ok(song.machine_mut(other).unwrap().solo = true)).unwrap();
    stage(&mut ws).player = Some(Box::new(|render| Sound::new(vec![vec![0.5; frames_of(render)]; 2], RATE)));
    let mut render = |point| {
        let deed = Deed::Render { what: RenderWhat::Pattern(pattern), point, to: RenderTo::Sample("One".into()), tail: 0.0 };
        (act(&mut ws, deed).unwrap(), stage(&mut ws).rendered.remove(0).song.solo_names().len())
    };
    let (line, solo) = render(Point::Master);
    assert!(solo == 1 && line.ends_with("\"One\". In it, only what passes through Bass is heard: solo is on there."), "{line}");
    let (line, solo) = render(Point::Machine { machine: synth, port: 0 });
    assert!(solo == 0 && !line.contains("solo"), "{line}");
}

#[test]
fn a_song_a_range_and_a_clip_render_to_files() {
    let folder = Folder::new();
    let mut ws = workspace(&folder);
    let deed = |what, path: &str| {
        let to = RenderTo::File(folder.join(path));
        Deed::Render { what, point: Point::Master, to, tail: 2.0 }
    };
    stage(&mut ws).player = Some(Box::new(|render| Sound::new(vec![vec![1.5; frames_of(render)]; 2], RATE)));
    assert!(act(&mut ws, deed(RenderWhat::Song, "a.wav")).unwrap_err().contains("no clips"));
    with_a_pattern(&mut ws);
    let line = act(&mut ws, deed(RenderWhat::Song, "a.wav")).unwrap();
    assert!(line.contains("peak 3.5 dB: it clips"), "{line}");
    assert!(folder.join("a.wav").is_file());
    act(&mut ws, deed(RenderWhat::Range { from: 2.0, to: 3.0 }, "b.wav")).unwrap();
    let (lane, clip) = ws.song().lanes.iter().map(|lane| (lane.id, lane.clips[0].id)).next().unwrap();
    act(&mut ws, deed(RenderWhat::Clip { lane, clip }, "c.wav")).unwrap();
    let spans: Vec<_> = stage(&mut ws).rendered.iter().map(|render| (render.from, render.to)).collect();
    assert_eq!(spans, [(0.0, 12.0), (2.0, 3.0), (4.0, 12.0)]);
    assert!(act(&mut ws, deed(RenderWhat::Range { from: 3.0, to: f64::NAN }, "d.wav")).is_err());
}

#[test]
fn a_part_of_a_sample_goes_through_a_copy_of_an_effect_and_its_tail_into_what_follows() {
    let folder = Folder::new();
    let mut ws = workspace(&folder);
    let echo = machine(&mut ws, "test.echo", "Echo");
    ws.edit("Set", |song| Ok(song.set_param(hum_song::ParamTarget { machine: echo, param: 1 }, 0.9)?)).unwrap();
    let id = load(&mut ws, &folder.wav("a.wav", &Sound::new(vec![vec![0.25; 48_000]], RATE)));
    // An effect that doubles what the tape plays, and then rings for 100 frames.
    stage(&mut ws).player = Some(Box::new(|render| {
        let song = &render.song;
        let clip = &song.lanes[0].clips[0];
        let ClipContent::Audio(audio) = &clip.content else { panic!("the piece lies on a tape") };
        let input = pool::read_file(Path::new(&song.sample(audio.sample).unwrap().file)).unwrap();
        let effect = song.machines.iter().find(|machine| machine.name == "Echo").unwrap();
        assert_eq!(render.point, Point::Machine { machine: effect.id, port: 0 });
        assert_eq!(effect.param(1).unwrap().value, 0.9);
        assert!(song.cables.iter().any(|cable| cable.to == effect.id && cable.from == song.lanes[0].tape.unwrap()));
        assert!(song.validate().is_empty(), "{:?}", song.validate());
        let mut wave: Vec<f32> = input.channels[0].iter().map(|v| v * 2.0).collect();
        wave.extend([0.1; 100]);
        wave.resize(frames_of(render), 0.0);
        Sound::new(vec![wave.clone(), wave], RATE)
    }));
    let deed = |frames| Deed::Through { sample: id, frames, chain: vec![Station::Machine(echo)], tail: 0.5 };
    let line = act(&mut ws, deed(1000..2000)).unwrap();
    assert_eq!(line, "Sample \"a\" went through Echo.");
    let sound = pool::open(&mut ws, id).unwrap().1;
    let wave = &sound.channels[0];
    assert_eq!((sound.channels.len(), wave.len()), (1, 48_000), "still mono, still as long");
    assert_eq!((wave[999], wave[1000], wave[1999], wave[2000], wave[2099], wave[2100]), (0.25, 0.5, 0.5, 0.35, 0.35, 0.25));
    act(&mut ws, deed(47_000..99_999)).unwrap();
    assert_eq!(ws.song().sample(id).unwrap().frames, 48_100, "at the end the sample grows by what rings, not by the silence");
    ws.undo();
    assert_eq!(ws.song().sample(id).unwrap().frames, 48_000);
    let pool = file_of(&ws, id).parent().unwrap().to_owned();
    assert!(fs::read_dir(pool).unwrap().all(|file| !file.unwrap().file_name().to_string_lossy().contains("through")));
    let synth = machine(&mut ws, "test.synth", "Synth");
    let deed = Deed::Through { sample: id, frames: 0..10, chain: vec![Station::Machine(synth)], tail: 0.0 };
    assert!(act(&mut ws, deed).unwrap_err().contains("choose an effect"));
}

#[test]
fn a_recording_becomes_a_sample_and_lies_muted_where_it_was_made() {
    let folder = Folder::new();
    let mut ws = workspace(&folder);
    let synth = machine(&mut ws, "test.synth", "Synth");
    assert!(act(&mut ws, Deed::RecordStop).unwrap_err().contains("No recording"));
    let point = Point::Machine { machine: synth, port: 0 };
    act(&mut ws, Deed::RecordStart(point)).unwrap();
    assert!(act(&mut ws, Deed::RecordStart(point)).is_err());
    stage(&mut ws).recorded = Some((sine(440.0, -6.0, 1.0), Some(6.0)));
    let line = act(&mut ws, Deed::RecordStop).unwrap();
    assert_eq!(line, "Recorded 1.0 s as sample \"Synth take\"; it lies muted on lane \"Recordings\" at beat 6.00.");
    let lane = ws.song().lanes[0].clone();
    assert_eq!((lane.name.as_str(), lane.clips[0].start, lane.clips[0].muted), ("Recordings", 6.0, true));
    ws.undo();
    assert!(ws.song().samples.is_empty() && ws.song().lanes.is_empty());

    act(&mut ws, Deed::RecordStart(Point::Master)).unwrap();
    stage(&mut ws).recorded = Some((sine(440.0, -6.0, 1.0), None));
    act(&mut ws, Deed::RecordStop).unwrap();
    assert!(ws.song().lanes.is_empty(), "it was played by hand, so it has no place in the song");
}

/// Beside a stranger's song anything may go by this name: a pipe would hold Hum for ever, a link tell what is in other
/// files, and a device never end.
#[test]
fn a_note_beside_a_song_is_read_only_if_it_is_an_ordinary_and_short_file() {
    let folder = Folder::new();
    let (note, song, far) = (folder.join("rescued-from.txt"), folder.join("song.hum"), folder.join("far.txt"));
    let told = || {
        let (send, heard) = std::sync::mpsc::channel();
        let song = song.clone();
        // On a thread of its own: whoever opens a pipe waits.
        std::thread::spawn(move || send.send(super::rescue::told(&song)));
        heard.recv_timeout(std::time::Duration::from_secs(5)).expect("it waits for a pipe")
    };
    std::fs::write(&note, "It came from: here\n").unwrap();
    assert!(told().is_some_and(|line| line.ends_with("it came from here.")));
    std::fs::write(&note, "x".repeat(100_000)).unwrap();
    assert_eq!(told(), None, "no note is as long");
    std::fs::remove_file(&note).unwrap();
    std::fs::write(&far, "It came from: made up private words\n").unwrap();
    for to in [far, folder.join("gone"), "/dev/null".into()] {
        std::os::unix::fs::symlink(to, &note).unwrap();
        assert_eq!(told(), None);
        std::fs::remove_file(&note).unwrap();
    }
    assert!(std::process::Command::new("mkfifo").arg(&note).status().unwrap().success());
    assert_eq!(told(), None);
}
