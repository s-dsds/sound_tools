//! What slices can become: samples, a sampler machine, a pattern.

use super::sampler;
use crate::pool;
use crate::Workspace;
use hum_song::{Note, NoteCell, PatternId, Place, Sample, SampleId, Song, TrackSpec, MAX_ROWS};
use sample_ops::slices::cut_up;

/// Rows in a beat are doubled up to this many when two slices would fall on one row.
const FINEST: u8 = 32;
/// Note columns for slices that share a row even so.
const COLUMNS: usize = 4;
/// Seconds that a slice may be off its row before the pattern delays it: slices begin a little before their hit.
const ON_THE_ROW: f64 = 0.004;

pub(crate) struct Cut {
    pub from: String,
    pub names: Vec<String>,
}

impl Cut {
    pub fn line(&self) -> String {
        let last = self.names.last().cloned().unwrap_or_default();
        format!("{} slices of \"{}\" are samples now: \"{}\" to \"{last}\".", self.names.len(), self.from, self.names[0])
    }
}

/// Where the slices begin, the first one at 0 among them.
pub(crate) fn starts(sample: &Sample) -> Vec<u64> {
    std::iter::once(0).chain(sample.slices.iter().copied()).collect()
}

fn check(sample: &Sample) -> Result<(), String> {
    if sample.slices.is_empty() {
        return Err(format!("Sample \"{}\" has no slices yet: cut it at its hits, in equal parts or in beats first.", sample.name));
    }
    Ok(())
}

pub(crate) fn to_samples(ws: &mut Workspace, id: SampleId) -> Result<Cut, String> {
    let (sample, sound) = pool::open(ws, id)?;
    check(&sample)?;
    let cuts: Vec<usize> = starts(&sample).into_iter().map(|at| at as usize).collect();
    let digits = if cuts.len() > 99 { 3 } else { 2 };
    let mut made = Vec::new();
    for (piece, number) in cut_up(&sound, sound.all(), &cuts).into_iter().zip(1..) {
        let name = format!("{} {number:0digits$}", sample.name);
        let file = pool::text_of(&pool::write(ws, &piece, &name)?)?;
        let blank = Sample { name, file, looping: None, slices: Vec::new(), ..sample.clone() };
        made.push(pool::record(&blank, &piece));
    }
    let names = ws.edit("Slices to samples", |song| {
        let ids: Vec<SampleId> = made.into_iter().map(|sample| pool::add_sample(song, sample)).collect();
        Ok(ids.iter().filter_map(|id| song.sample(*id)).map(|sample| sample.name.clone()).collect())
    })?;
    Ok(Cut { from: sample.name, names })
}

pub(crate) struct Player {
    pub sample: String,
    pub made: sampler::Made,
}

impl Player {
    pub fn line(&self, song: &Song) -> String {
        let machine = song.machine(self.made.machine).map_or("?", |machine| &machine.name);
        let number = self.made.instrument;
        let keys = sampler::keys_words(&self.made.keys);
        match self.made.keys.len() {
            1 => format!("Instrument {number:02X} \"{machine}\" plays \"{}\" on all keys, as it was recorded on {keys}.", self.sample),
            slices => format!("Instrument {number:02X} \"{machine}\" plays the {slices} slices of \"{}\" on {keys}.", self.sample),
        }
    }
}

/// One undo step.
pub(crate) fn to_sampler(ws: &mut Workspace, id: SampleId) -> Result<Player, String> {
    check(&found(ws, id)?)?;
    to_instrument(ws, id)
}

/// The same for a sample with or without slices.
pub(crate) fn to_instrument(ws: &mut Workspace, id: SampleId) -> Result<Player, String> {
    let sample = found(ws, id)?;
    let machine = sampler::prepare(ws, &sample)?;
    let label = if sample.slices.is_empty() { "Sample to sampler" } else { "Slices to sampler" };
    let made = ws.edit(label, |song| sampler::add(song, machine))?;
    Ok(Player { sample: sample.name, made })
}

fn found(ws: &Workspace, id: SampleId) -> Result<Sample, String> {
    ws.song().sample(id).cloned().ok_or("That sample is not in the song any more.".to_owned())
}

/// One undo step.
pub(crate) fn to_layer(ws: &mut Workspace, id: SampleId, number: u8) -> Result<String, String> {
    let sample = found(ws, id)?;
    // What was changed in the plugin's own window stays.
    ws.capture_quietly();
    let machine = ws.song().instrument(number).and_then(|instrument| ws.song().machine(instrument.machine));
    let machine = machine.ok_or(format!("There is no instrument {number:02X}: make one of the sample first."))?;
    let (target, name) = (machine.id, machine.name.clone());
    if !sampler::is_sampler(machine) {
        return Err(format!("Instrument {number:02X} \"{name}\" is no sampler: choose one that is, or make one of the sample."));
    }
    let mut state = sampler::read(machine)?;
    let layer = sampler::layer(ws, &sample)?;
    let count = state.instrument.layers.len() + 1;
    sampler::check_count(count)?;
    state.instrument.layers.push(layer);
    ws.edit("Sample to layer", |song| sampler::write(song, target, state))?;
    Ok(format!("\"{}\" is layer {count} of instrument {number:02X} \"{name}\". Its keys and envelopes are set in the plugin's window.", sample.name))
}

pub(crate) struct Played {
    pub player: Player,
    pub pattern: PatternId,
    /// Beats that the sample was taken to be, and what tempo that means for it.
    pub beats: f64,
    pub own_tempo: f64,
}

impl Played {
    pub fn line(&self, song: &Song) -> String {
        let pattern = song.pattern(self.pattern);
        let (name, rows) = pattern.map_or(("?", 0), |pattern| (&pattern.name, pattern.rows));
        format!(
            "Pattern \"{name}\" ({rows} rows) plays them in order. The sample counts as {} beats, which is {:.1} beats per minute \
             by itself; here it runs at {:.1}. {}",
            self.beats, self.own_tempo, song.tempo(), self.player.line(song)
        )
    }
}

/// A new pattern with a note for each slice, where the slice lies in the sample's own beats, so that a break of
/// another tempo runs at the song's. `beats` is how long the sample is, if it is known. One undo step.
pub(crate) fn to_pattern(ws: &mut Workspace, id: SampleId, beats: Option<f64>) -> Result<Played, String> {
    let sample = ws.song().sample(id).cloned().ok_or("That sample is not in the song any more.")?;
    check(&sample)?;
    let seconds = sample.frames as f64 / f64::from(sample.rate.max(1));
    let (tempo, bar) = (ws.song().tempo(), f64::from(ws.song().beats_per_bar.max(1)));
    let beats = match beats {
        Some(beats) if beats > 0.0 && beats.is_finite() => beats,
        Some(beats) => return Err(format!("A sample cannot be {beats} beats long.")),
        None => own_beats(seconds, tempo, bar),
    };
    let places: Vec<f64> = starts(&sample).iter().map(|&at| at as f64 / sample.frames.max(1) as f64 * beats).collect();
    let plan = plan(&places, beats, ws.song().lpb.max(1), ON_THE_ROW * tempo / 60.0)?;
    let machine = sampler::prepare(ws, &sample)?;
    let (made, pattern) = ws.edit("Slices to pattern", |song| {
        let made = sampler::add(song, machine)?;
        let track = TrackSpec::notes(&sample.name, made.instrument, plan.columns);
        let pattern = song.add_pattern(&format!("{} slices", sample.name), plan.rows, &[track])?;
        let lpb = if plan.lpb == song.lpb { 0 } else { plan.lpb };
        song.edit_pattern(pattern, |pattern| {
            pattern.lpb = lpb;
            for (hit, &key) in plan.hits.iter().zip(&made.keys) {
                let cell = NoteCell { note: Note::Key(key), delay: hit.delay, ..NoteCell::default() };
                pattern.set_note(Place { track: 0, column: hit.column, row: hit.row }, cell)?;
            }
            Ok(())
        })?;
        Ok((made, pattern))
    })?;
    let player = Player { sample: sample.name, made };
    Ok(Played { player, pattern, beats, own_tempo: beats * 60.0 / seconds.max(1e-9) })
}

/// How many beats a loop of this length is. If it fits the song's tempo it is that many; otherwise it is taken for a
/// loop of another tempo, with 1, 2, 4, 8, ... bars (or a half or a quarter of one), whichever is nearest.
pub(crate) fn own_beats(seconds: f64, tempo: f64, bar: f64) -> f64 {
    let here = seconds * tempo / 60.0;
    if here.round() >= 1.0 && (here - here.round()).abs() < 0.02 {
        return here.round();
    }
    if !(here > 0.0) {
        return bar;
    }
    (-2..12).map(|power| bar * 2f64.powi(power)).min_by(|a, b| (a / here).ln().abs().total_cmp(&(b / here).ln().abs())).unwrap_or(bar)
}

struct Hit {
    column: usize,
    row: u32,
    delay: u8,
}

struct Plan {
    rows: u32,
    lpb: u8,
    columns: usize,
    hits: Vec<Hit>,
}

/// Puts places in beats, which are in order, on rows. Places less than `near` beats from a row are on it.
fn plan(places: &[f64], beats: f64, lpb: u8, near: f64) -> Result<Plan, String> {
    let mut lpb = lpb;
    loop {
        let rows = (beats * f64::from(lpb) - 1e-6).ceil().max(1.0);
        if rows > f64::from(MAX_ROWS) {
            return Err(format!("{beats} beats are too long for one pattern of at most {MAX_ROWS} rows."));
        }
        let rows = rows as u32;
        let mut hits: Vec<Hit> = Vec::new();
        for place in places {
            let at = place * f64::from(lpb);
            let near = (near * f64::from(lpb)).min(0.25);
            let at = if (at - at.round()).abs() <= near { at.round() } else { at };
            let steps = ((at * 256.0).round() as u32).min(rows * 256 - 1);
            let (row, delay) = (steps / 256, (steps % 256) as u8);
            let column = hits.iter().rev().take_while(|hit| hit.row == row).count();
            hits.push(Hit { column, row, delay });
        }
        let columns = hits.iter().map(|hit| hit.column + 1).max().unwrap_or(1);
        let finer = lpb.checked_mul(2).filter(|&finer| finer <= FINEST && f64::from(rows) * 2.0 <= f64::from(MAX_ROWS));
        match finer {
            Some(finer) if columns > 1 => lpb = finer,
            _ => {
                // More at once than there are columns is noise anyway; the first ones stay.
                hits.iter_mut().for_each(|hit| hit.column = hit.column.min(COLUMNS - 1));
                return Ok(Plan { rows, lpb, columns: columns.min(COLUMNS), hits });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_loop_of_another_tempo_counts_as_whole_bars() {
        assert_eq!(own_beats(8.0 * 60.0 / 165.0, 165.0, 4.0), 8.0);
        assert_eq!(own_beats(8.0 * 60.0 / 137.0, 165.0, 4.0), 8.0, "two bars at 137 stay two bars at 165");
        assert_eq!(own_beats(12.0 * 60.0 / 165.0, 165.0, 4.0), 12.0, "three bars of this tempo are three bars");
        assert_eq!(own_beats(0.0, 165.0, 4.0), 4.0);
    }

    #[test]
    fn places_go_on_rows_and_between_them_by_delay() {
        let plan = plan(&[0.0, 0.249, 0.625, 1.0], 2.0, 4, 0.004).unwrap();
        let hits: Vec<_> = plan.hits.iter().map(|hit| (hit.column, hit.row, hit.delay)).collect();
        assert_eq!((plan.rows, plan.lpb, plan.columns), (8, 4, 1));
        assert_eq!(hits, [(0, 0, 0), (0, 1, 0), (0, 2, 128), (0, 4, 0)]);
    }

    #[test]
    fn rows_get_finer_where_two_places_would_share_one() {
        let two = plan(&[0.0, 0.125], 1.0, 4, 0.0).unwrap();
        assert_eq!((two.lpb, two.rows, two.columns), (8, 8, 1));
        let close = plan(&[0.0, 0.001, 0.002, 0.003, 0.004, 0.005], 1.0, 4, 0.0).unwrap();
        assert_eq!((close.lpb, close.columns), (32, COLUMNS), "no finer than that; the rest goes side by side");
        assert!(plan(&[0.0], 1e9, 4, 0.0).is_err());
    }
}
