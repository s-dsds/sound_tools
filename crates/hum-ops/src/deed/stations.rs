//! The effects that a sample can be sent through: machines of the song, and every other effect plugin there is.

use crate::text::find;
use crate::text::machine::{self, MachineLine, Number};
use crate::text::names::quote;
use crate::text::song_in::{self, Part};
use crate::Workspace;
use hum_link::PluginChoice;
use hum_song::{Machine, MachineId};

/// So many may stand in a row.
pub const MOST_STATIONS: usize = 8;

/// One effect on the way of a sample.
#[derive(Clone, Debug, PartialEq)]
pub enum Station {
    /// A machine of the song as it is set now, whatever is before and behind it there.
    Machine(MachineId),
    /// A plugin that need not be in the song and does not get into it: `sound` is one of its sounds, as "Name" or
    /// "Group/Name", and `params` are set on top of that. Without either it is as it comes.
    Plugin { id: String, sound: Option<String>, params: Vec<(String, String)> },
}

impl Station {
    pub fn plugin(id: &str, sound: Option<&str>) -> Self {
        Self::Plugin { id: id.to_owned(), sound: sound.map(str::to_owned), params: Vec::new() }
    }

    /// The machine with all that it is set to, and what to call it.
    pub(super) fn machine(&self, ws: &mut Workspace) -> Result<(Machine, String), String> {
        let (machine, name) = match self {
            Self::Machine(id) => {
                let machine = ws.song().machine(*id).ok_or("That machine is not in the song any more.")?.clone();
                let name = machine.name.clone();
                (machine, name)
            }
            Self::Plugin { id, sound, params } => ready(ws, id, sound.as_deref(), params)?,
        };
        if machine.ports.audio_in.is_empty() || machine.ports.audio_out.is_empty() {
            return Err(format!("\"{}\" does not take sound in and give it out again; choose an effect.", machine.name));
        }
        Ok((machine, name))
    }
}

/// The sounds (presets) of a plugin that need not be in the song, as (group, name).
pub fn sounds_of(ws: &mut Workspace, plugin: &str) -> Result<Vec<(String, String)>, String> {
    let plugin = find_plugin(ws, plugin)?;
    let line = line_for(ws, &plugin, None, &[]);
    borrowed(ws, line, |ws, id| Ok(ws.link().sounds(id)))
}

fn find_plugin(ws: &mut Workspace, id: &str) -> Result<PluginChoice, String> {
    ws.link().plugins().into_iter().find(|plugin| plugin.id == id).ok_or_else(|| format!("The plugin \"{id}\" is not there."))
}

fn line_for(ws: &Workspace, plugin: &PluginChoice, sound: Option<&str>, params: &[(String, String)]) -> MachineLine {
    MachineLine {
        name: quote(&ws.song().free_machine_name(&plugin.name)),
        kind: Some(plugin.id.clone()),
        number: Number::None,
        sound: sound.map(str::to_owned),
        params: params.to_vec(),
        ..MachineLine::default()
    }
}

fn ready(ws: &mut Workspace, id: &str, sound: Option<&str>, params: &[(String, String)]) -> Result<(Machine, String), String> {
    let plugin = find_plugin(ws, id)?;
    let line = line_for(ws, &plugin, sound, params);
    let called = |mut machine: Machine, name: String| {
        machine.name.clone_from(&plugin.name);
        (machine, name)
    };
    if sound.is_none() && params.is_empty() {
        // As it comes, nobody has to load it to know how it is set.
        let mut song = (**ws.song()).clone();
        let id = machine::add(&mut song, ws.link(), &line, None)?;
        let machine = song.machine(id).ok_or("the machine is gone")?.clone();
        return Ok(called(machine, plugin.name.clone()));
    }
    let (machine, sound) = borrowed(ws, line, |ws, id| {
        let sound = match sound {
            Some(sound) => {
                let sounds = ws.link().sounds(id);
                Some(sounds[machine::find_sound(&sounds, sound, &plugin.name)?].1.clone())
            }
            None => None,
        };
        Ok((ws.song().machine(id).ok_or("the machine is gone")?.clone(), sound))
    })?;
    let name = sound.map_or(plugin.name.clone(), |sound| format!("{} \"{sound}\"", plugin.name));
    Ok(called(machine, name))
}

/// Puts the machine into the song, looks at it and takes it out again, without a trace: only a plugin that is loaded
/// knows its sounds, what one of them sets, and the words of its parameters.
fn borrowed<T>(
    ws: &mut Workspace,
    line: MachineLine,
    look: impl FnOnce(&mut Workspace, MachineId) -> Result<T, String>,
) -> Result<T, String> {
    let name = line.name.clone();
    let mut found = None;
    let result: Result<(), String> = ws.together("Look", |ws| {
        song_in::build_parts(ws, &[(0, Part::Machine(line))], false)?;
        let id = find::machine(ws.song(), &name)?;
        found = Some(look(ws, id)?);
        Err("only a look".into())
    });
    // Nobody wrote the line that a refusal names.
    found.ok_or_else(|| result.err().unwrap_or_default().replace("Line 0: ", ""))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pool::stage::{frames_of, stage, workspace, Folder, RATE};
    use crate::pool;
    use crate::{perform, Deed};
    use hum_link::Point;
    use hum_song::SampleId;
    use sample_ops::Sound;

    /// A quiet second, and an engine that plays it back doubled and lets it ring for `rings` frames.
    fn with_a_sound(folder: &Folder, rings: usize) -> (Workspace, SampleId) {
        let mut ws = workspace(folder);
        let path = folder.wav("a.wav", &Sound::new(vec![vec![0.25; 48_000]], RATE));
        perform(&mut ws, Deed::ImportSound { path, raw: None, replace: None, place: None }, &mut |_| true).unwrap();
        stage(&mut ws).player = Some(Box::new(move |render| {
            let input = pool::read_file(std::path::Path::new(&render.song.samples[0].file)).unwrap();
            let mut wave: Vec<f32> = input.channels[0].iter().map(|v| v * 2.0).collect();
            wave.extend(vec![0.1; rings]);
            wave.resize(frames_of(render), 0.0);
            Sound::new(vec![wave.clone(), wave], RATE)
        }));
        let id = ws.song().samples[0].id;
        (ws, id)
    }

    fn through(ws: &mut Workspace, sample: SampleId, chain: Vec<Station>, tail: f64) -> Result<String, String> {
        perform(ws, Deed::Through { sample, frames: 0..48_000, chain, tail }, &mut |_| true)
    }

    #[test]
    fn a_sample_goes_through_a_plugin_that_is_no_machine_of_the_song_and_does_not_become_one() {
        let folder = Folder::new();
        let (mut ws, id) = with_a_sound(&folder, 0);
        let (before, steps) = (ws.song().clone(), ws.undo_steps().len());
        let line = through(&mut ws, id, vec![Station::plugin("test.echo", Some("Test/Second"))], 0.0).unwrap();
        assert_eq!(line, "Sample \"a\" went through Test Echo \"Second\".");
        assert!(stage(&mut ws).fake.calls.iter().any(|call| call.starts_with("load_sound ") && call.ends_with(" 1")));
        assert_eq!(ws.song().machines, before.machines);
        assert_eq!(ws.song().cables, before.cables);
        assert_eq!((ws.undo_steps().len(), ws.undo_label()), (steps + 1, Some("Sample through Test Echo \"Second\"")));
        assert_eq!(pool::open(&mut ws, id).unwrap().1.channels[0][10], 0.5);
        ws.undo();
        assert_eq!(**ws.song(), *before);
    }

    #[test]
    fn effects_stand_in_a_row_in_the_order_they_were_given() {
        let folder = Folder::new();
        let (mut ws, id) = with_a_sound(&folder, 0);
        let template = ws.link().template("clap", "test.echo").unwrap();
        let mine = ws.edit("Add", |song| Ok(song.add_plugin("Mine", template.plugin, template.ports, template.params, (0, 0))?)).unwrap();
        let set = Station::Plugin { id: "test.echo".into(), sound: None, params: vec![("Tone".into(), "0.9".into())] };
        let line = through(&mut ws, id, vec![Station::Machine(mine), set, Station::Machine(mine)], 0.0).unwrap();
        assert_eq!(line, "Sample \"a\" went through Mine, Test Echo, Mine.");
        let render = stage(&mut ws).rendered.remove(0);
        let song = &render.song;
        assert!(song.validate().is_empty(), "{:?}", song.validate());
        let next = |id: MachineId| song.cables.iter().find(|cable| cable.from == id).map(|cable| cable.to).unwrap();
        let tape = song.lanes[0].tape;
        let first = song.cables.iter().find(|cable| Some(cable.from) == tape && cable.to != song.master_id()).unwrap().to;
        let (second, third) = (next(first), next(next(first)));
        assert_eq!(song.machine(second).unwrap().param(1).unwrap().value, 0.9);
        assert_eq!(render.point, Point::Machine { machine: third, port: 0 });
        assert_eq!(next(third), song.master_id());
        assert_eq!(ws.undo_label(), Some("Sample through Mine, Test Echo, Mine"));
    }

    #[test]
    fn what_rings_on_makes_the_sample_longer_and_never_ends_in_a_step() {
        let folder = Folder::new();
        let (mut ws, id) = with_a_sound(&folder, 4_800);
        let echo = || vec![Station::plugin("test.echo", None)];
        let line = through(&mut ws, id, echo(), 0.0).unwrap();
        assert_eq!((line.as_str(), ws.song().sample(id).unwrap().frames), ("Sample \"a\" went through Test Echo.", 48_000));
        ws.undo();
        let line = through(&mut ws, id, echo(), 2.0).unwrap();
        assert_eq!(line, "Sample \"a\" went through Test Echo and rings on for 0.10 s.");
        assert_eq!(ws.song().sample(id).unwrap().frames, 52_800);
        ws.undo();
        // It still rings where the longest tail ends: there it is faded out.
        stage(&mut ws).player = Some(Box::new(|render| Sound::new(vec![vec![0.1; frames_of(render)]; 2], RATE)));
        through(&mut ws, id, echo(), 1.0).unwrap();
        let wave = pool::open(&mut ws, id).unwrap().1.channels.remove(0);
        // Its very last frames are as good as silent and left out.
        assert!((95_990..=96_000).contains(&wave.len()) && wave[90_000] == 0.1, "{}", wave.len());
        assert!(wave[wave.len() - 1].abs() < 1e-3 && wave[94_800] < 0.06, "{}", wave[94_800]);
    }

    #[test]
    fn what_cannot_be_done_is_said_and_changes_nothing() {
        let folder = Folder::new();
        let (mut ws, id) = with_a_sound(&folder, 0);
        let (before, steps) = (ws.song().clone(), ws.undo_steps().len());
        let mut why = |chain| through(&mut ws, id, chain, 0.0).unwrap_err();
        let third = why(vec![Station::plugin("test.echo", Some("Third"))]);
        assert!(third.contains("Test Echo\" has no sound \"Third\""), "{third}");
        assert!(why(vec![Station::plugin("test.synth", None)]).contains("choose an effect"));
        assert!(why(vec![Station::plugin("gone", None)]).contains("\"gone\" is not there"));
        assert!(why(vec![Station::Machine(MachineId(999))]).contains("not in the song any more"));
        assert!(why(Vec::new()).contains("Choose an effect"));
        assert!(why(vec![Station::plugin("test.echo", None); 9]).contains("At most 8"));
        assert_eq!((ws.song(), ws.undo_steps().len()), (&before, steps));
    }

    #[test]
    fn the_sounds_of_a_plugin_are_known_without_adding_it() {
        let folder = Folder::new();
        let mut ws = workspace(&folder);
        let revision = ws.revision();
        let sounds = sounds_of(&mut ws, "test.echo").unwrap();
        assert_eq!(sounds[1], ("Test".to_owned(), "Second".to_owned()));
        assert_eq!((ws.song().machines.len(), ws.revision(), ws.is_dirty()), (1, revision, false));
        assert!(sounds_of(&mut ws, "gone").is_err());
    }
}
