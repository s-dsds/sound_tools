//! `measure` with `without`: the same sound once more, with some parameters at 0 or Off, and what they add to it.

use super::args::shown;
use super::listen::Listen;
use crate::measure::{words, Added, Report};
use crate::text::find;
use crate::text::value::Scale;
use crate::Workspace;
use hum_song::{CableKind, Column, EnvTarget, ParamTarget, Song};
use sample_ops::Sound;
use serde_json::Value;
use std::cell::{Cell, RefCell};
use std::sync::Arc;

/// So much new sound in a band is heard as dirt where the music is meant to be clean, in dB. Believed, not listened to.
const DIRTY: f64 = -14.0;
const CLEAN: f64 = -25.0;

/// The song with those parameters out of the way. The open song never sees it.
pub(super) struct Without {
    song: Arc<Song>,
    /// `Desk."Colour On" Off (is On)`
    changes: Vec<String>,
}

impl Without {
    pub fn parse(ws: &mut Workspace, song: &Arc<Song>, targets: &[Value]) -> Result<Self, String> {
        if targets.is_empty() {
            return Err("\"without\" names parameters, like [\"Desk.Colour On\", \"Drums.Grit\"].".to_owned());
        }
        let mut quiet = Song::clone(song);
        let mut changes = Vec::new();
        for target in targets {
            let text = target.as_str().ok_or_else(|| format!("\"without\" is a list of names like \"Drums.Grit\", not {}.", shown(target)))?;
            let target = find::target(song, text)?;
            let name = find::target_name(song, target);
            let plain = nothing(ws, song, target)?;
            let mut link = ws.link();
            let mut scale = Scale::new(song, &mut link, target)?;
            let (now, before) = (scale.show(plain), scale.show(song.target(target)?.value));
            let moved = let_go(&mut quiet, target);
            quiet.set_param(target, plain)?;
            let was = if moved { "is moved by the song".to_owned() } else { format!("is {before}") };
            changes.push(format!("{name} {now} ({was})"));
        }
        if quiet == **song {
            return Err(format!("There is nothing to compare: {} already.", changes.join(", ")));
        }
        Ok(Self { song: Arc::new(quiet), changes })
    }

    /// The lines that say what the parameters add.
    pub fn compare(self, ws: &mut Workspace, listen: &Listen, with: &Sound) -> Result<Vec<String>, String> {
        let song = self.song;
        let quiet = Listen { song, what: listen.what.clone(), note: None, keys: listen.keys.clone(), began: Cell::default(), lost: RefCell::default(), ..*listen };
        let without = quiet.sound(ws)?;
        let mut lines = vec![format!("without   {}", self.changes.join(", "))];
        let level = |sound: &Sound| {
            let report = Report::of(sound);
            let plr = report.crest().map_or("silent".to_owned(), words::db);
            format!("{} LUFS, true peak {}, PLR {plr}", words::lufs(report.loudness.integrated()), words::db(report.peaks.true_peak_db()))
        };
        lines.push(format!("  with it {}; without it {}", level(with), level(&without)));
        let Some(added) = Added::of(with, &without) else {
            lines.push("  there is too little sound to compare".to_owned());
            return Ok(lines);
        };
        lines.push(format!("  adds    {}: new sound against all that is in the band", added.words()));
        let words = match added.most().map(|(band, share)| (band, share.round() + 0.0)) {
            _ if added.all < -90.0 => "nothing is new: it changes levels or balance at most".to_owned(),
            Some((band, share)) if share > DIRTY => {
                format!("dirty at {band} ({share:.0} dB): right for a sound that is meant to be driven, too much for a bus, a master or a played kit")
            }
            Some((band, share)) if share > CLEAN => format!("some colour, most at {band} ({share:.0} dB); band music wants less than {CLEAN:.0} on buses and master"),
            _ => format!("clean: less than {CLEAN:.0} dB in every band"),
        };
        lines.push(format!("  {words}"));
        lines.push("  gain that moves faster than a third of a second counts as new; so does chance in instruments that draw other random numbers, \
                    and an echo or a room of more than a tenth of a second. A filter, a split into bands and a wider image are not new".to_owned());
        Ok(lines)
    }
}

/// The value that switches a parameter off: Off if it has such a word, else 0.
fn nothing(ws: &mut Workspace, song: &Song, target: ParamTarget) -> Result<f64, String> {
    let param = song.target(target)?;
    let mut link = ws.link();
    let mut scale = Scale::new(song, &mut link, target)?;
    let words = scale.show(param.min).to_lowercase();
    if param.stepped && (words == "off" || words == "none") {
        return Ok(param.min);
    }
    if (param.min..=param.max).contains(&0.0) {
        return Ok(0.0);
    }
    let (name, range) = (find::target_name(song, target), scale.range());
    Err(format!("{name} goes from {range} and has no 0 and no Off: name what switches the stage off, or its amount."))
}

/// Takes away all that moves a parameter in the song. True if there was anything.
fn let_go(song: &mut Song, target: ParamTarget) -> bool {
    let mut moved = false;
    let lanes: Vec<_> = song.lanes.iter().filter(|lane| lane.envelopes.iter().any(|one| one.target == EnvTarget::Param(target))).map(|lane| lane.id).collect();
    for lane in lanes {
        if let Some(lane) = song.lane_mut(lane) {
            lane.envelopes.retain(|one| one.target != EnvTarget::Param(target));
            moved = true;
        }
    }
    let plays = |column: &Column| matches!(column, Column::Param(column) if column.target == target && column.cells.iter().any(|cell| cell.value.is_some()));
    let patterns: Vec<_> = song.patterns.iter().filter(|pattern| {
        pattern.curves.iter().any(|curve| curve.target == target) || pattern.tracks.iter().flat_map(|track| &track.columns).any(plays)
    }).map(|pattern| pattern.id).collect();
    for pattern in patterns {
        let Some(pattern) = song.pattern_mut(pattern) else { continue };
        pattern.curves.retain(|curve| curve.target != target);
        for column in pattern.tracks.iter_mut().flat_map(|track| &mut track.columns) {
            if let Column::Param(column) = column {
                if column.target == target {
                    column.cells.iter_mut().for_each(|cell| *cell = Default::default());
                }
            }
        }
        moved = true;
    }
    let ties = |kind: &CableKind| matches!(kind, CableKind::Control { param, .. } if *param == target.param);
    let ties: Vec<_> = song.cables_into(target.machine).filter(|cable| ties(&cable.kind)).map(|cable| cable.id).collect();
    for cable in ties {
        moved |= song.disconnect(cable).is_ok();
    }
    moved
}
