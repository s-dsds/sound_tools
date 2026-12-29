//! `sequence_write` and `automation_write`: what plays when, and what moves meanwhile.

use super::args::{change, changes, Args, Done};
use super::read::length_in_words;
use crate::measure::held_too_long;
use crate::text::find::{self, lane_name, machine_name};
use crate::text::names::{list, short, unquote, without_comment, words};
use crate::text::pattern::{lines, Line};
use crate::text::points;
use crate::text::sequence::{envelope_line, envelope_name, envelope_target, read_head, read_share, show_lane, write_lane, Fill, LaneHead, LanePart};
use crate::text::units::{bar_in_words, count, read_time};
use crate::toolbox::{Effect, Reply, Tool};
use crate::Workspace;
use hum_song::{Clip, EnvTarget, EnvelopeId, LaneId, Song};
use serde_json::{json, Value};

const MODES: [&str; 4] = ["replace", "append", "insert", "all"];

pub fn write_tool() -> Tool {
    Tool {
        name: "sequence_write",
        title: "Say what plays when",
        description: "Place patterns and audio clips on lanes. Several lanes play at once; in a lane one thing follows the other. Text, as in the song text:\n\
                      lane Drums: Intro x4, Beat x8, Fill, Beat x7\n\
                      lane Bass\n\
                        rest 4 bars\n\
                        Riff x8\n\
                        at b25 \"Riff 2\" x4\n\
                      end\n\
                      Beat x8 plays it eight times, len=6 plays 6 beats, from=20 begins at row 20 (hex), rest 4 is 4 beats, at b17 begins at bar 17 \
                      (counted from 1), audio Vocals gain=-3dB plays a sample. Text without \"lane\" goes on the first lane. mode=replace: the lanes in the \
                      text play just this, other lanes stay; append: behind what they have; insert: at the time \"at\", what is there moves back; all: these \
                      are all the lanes there are. Envelopes of a lane stay unless the text draws them anew."
            .into(),
        schema: changes(
            json!({
                "text": {"type": "string", "description": "Lanes with what they play"},
                "mode": {"type": "string", "enum": MODES, "default": "replace"},
                "at": {"type": "string", "description": "For insert: a time like b17, b17+2, 64 or a marker's name"},
                "remove": {"type": "array", "items": {"type": "string"}, "description": "Lanes to take away"}
            }),
            &[],
        ),
        effect: Effect::Changes,
        idempotent: false,
        run: run_write,
    }
}

/// The lanes of a text. What stands before the first `lane` belongs to a lane without a name.
fn read_lanes(text: &str) -> Result<Vec<(LaneHead<'_>, Vec<Line<'_>>)>, String> {
    let mut lanes: Vec<(LaneHead, Vec<Line>)> = Vec::new();
    let mut is_open = false;
    for (number, line) in lines(text) {
        let line = without_comment(line);
        let first = words(line).first().map(|word| word.to_lowercase()).unwrap_or_default();
        if line.is_empty() || line.starts_with("```") || first == "sequence" {
            continue;
        }
        if first == "end" {
            is_open = false;
        } else if first == "lane" {
            lanes.push((read_head(line[4..].trim()).map_err(|why| format!("Line {number}: {why}"))?, Vec::new()));
            is_open = true;
        } else {
            if !is_open && lanes.is_empty() {
                lanes.push((LaneHead::default(), Vec::new()));
                is_open = true;
            }
            match lanes.last_mut().filter(|_| is_open) {
                Some(lane) => lane.1.push((number, line)),
                None => return Err(format!("Line {number}: \"{}\" stands in no lane: begin with lane NAME.", short(line, 40))),
            }
        }
    }
    Ok(lanes)
}

/// Makes room in a lane: what begins at a beat or later goes back, and a clip that lies across it is cut.
fn open_gap(song: &mut Song, lane: LaneId, at: f64, length: f64) -> Result<(), String> {
    let across = song.lane(lane).into_iter().flat_map(|lane| &lane.clips).filter(|clip| clip.start < at && clip.end() > at).map(|clip| clip.id);
    for clip in across.collect::<Vec<_>>() {
        song.split_clip(clip, at)?;
    }
    let lane = song.lane_mut(lane).ok_or("the lane is gone")?;
    lane.clips.iter_mut().filter(|clip| clip.start >= at).for_each(|clip| clip.start += length);
    let points = lane.envelopes.iter_mut().flat_map(|envelope| &mut envelope.points);
    points.filter(|point| point.at >= at).for_each(|point| point.at += length);
    Ok(())
}

/// Clips of one lane that begin while the one before still plays.
fn overlaps(song: &Song, lane: LaneId) -> Option<String> {
    let mut clips: Vec<&Clip> = song.lane(lane)?.clips.iter().collect();
    clips.sort_by(|a, b| a.start.total_cmp(&b.start));
    let pair = clips.windows(2).find(|pair| pair[1].start < pair[0].end() - 1e-9)?;
    let (at, end) = (bar_in_words(song, pair[1].start), bar_in_words(song, pair[0].end()));
    Some(format!("in lane {} something begins at {at} while what is before it plays until {end}: both are heard.", lane_name(song, lane)))
}

fn run_write(ws: &mut Workspace, value: &Value) -> Result<Reply, String> {
    let args = Args::new(value, &["text", "mode", "at", "remove"])?;
    let text = args.text("text")?.unwrap_or_default();
    let mode = args.choice("mode", &MODES, "replace")?;
    let (at, remove) = (args.text("at")?, args.list("remove")?);
    if text.trim().is_empty() && remove.is_empty() {
        return Err("Say what plays: lane Drums: Intro x4, Beat x8".into());
    }
    if at.is_some() != (mode == "insert") {
        return Err("at goes with mode=insert, and insert needs it: at=b17. In other modes write the time in the text: at b17 Beat x4.".into());
    }
    change(ws, &args, "Write the sequence", |ws| {
        let mut written = Vec::new();
        let mut done = ws.edit_linked("Sequence", |song, mut link| {
            let mut lanes = read_lanes(&text)?;
            let at = at.as_deref().map(|at| read_time(song, at)).transpose()?;
            for name in &remove {
                let id = find::lane(song, name)?;
                song.remove_lane(id)?;
            }
            for (head, _) in lanes.iter_mut().filter(|(head, _)| head.name.is_empty()) {
                head.name = song.lanes.first().map_or("Lane".to_owned(), |lane| lane_name(song, lane.id));
            }
            let (mut ids, mut warnings) = (Vec::new(), Vec::new());
            for (head, body) in &lanes {
                let fill = match (mode, at) {
                    ("append", _) => Fill::Behind,
                    ("insert", Some(at)) => {
                        // Written on a copy first, to know how long it is.
                        let (_, end) = write_lane(&mut song.clone(), &mut link, head, body, Fill::From(at), false)?;
                        if let Ok(id) = find::lane(song, &head.name) {
                            open_gap(song, id, at, end - at)?;
                        }
                        Fill::From(at)
                    }
                    _ => Fill::Replace,
                };
                let (id, _) = write_lane(song, &mut link, head, body, fill, false)?;
                warnings.extend(overlaps(song, id));
                ids.push(id);
            }
            if mode == "all" {
                let others: Vec<_> = song.lanes.iter().map(|lane| lane.id).filter(|id| !ids.contains(id)).collect();
                others.into_iter().try_for_each(|id| song.remove_lane(id))?;
            }
            let names: Vec<_> = ids.iter().map(|&id| lane_name(song, id)).collect();
            let gone = if remove.is_empty() { String::new() } else { format!(" Removed {}.", list(&remove)) };
            let wrote = if names.is_empty() { String::new() } else { format!("Wrote {}.", list(&names)) };
            let what = format!("{wrote}{gone} The song is now {} long.", length_in_words(song));
            let state = song.lanes.iter().filter(|lane| ids.contains(&lane.id)).map(|lane| show_lane(song, &mut link, lane, LanePart::Clips));
            let state = state.collect::<Vec<_>>().join("\n");
            written = ids;
            Ok(Done { what: what.trim_start().to_owned(), warnings, state })
        })?;
        let song = ws.song().clone();
        let ours: Vec<_> = song.lanes.iter().filter(|lane| written.contains(&lane.id)).flat_map(|lane| &lane.clips).map(|clip| clip.id).collect();
        done.warnings.extend(held_too_long(ws, &song, (0.0, f64::INFINITY), |one| ours.contains(&one.clip)));
        Ok(done)
    })
}

pub fn automation_tool() -> Tool {
    Tool {
        name: "automation_write",
        title: "Draw a parameter over time",
        description: "Draw how a parameter or the gain of a cable moves over the time of the song. target is Machine.Parameter or a cable, Drums -> Echo; \
                      points are TIME=VALUE in the parameter's own unit, with hold (stays, then jumps) or smooth behind one that does not go straight to \
                      the next. An echo throw: target=\"Drums -> Echo\" points=\"b8=off hold b8+3=-3dB hold b9=off\". A filter that opens: \
                      target=Bass.Cutoff points=\"b1=200Hz b17=8kHz smooth\". With from and to only that stretch is drawn anew. It needs no lane, but one \
                      can be named. remove=true takes the envelope away."
            .into(),
        schema: changes(
            json!({
                "target": {"type": "string", "description": "Machine.Parameter, or From -> To for the gain of a cable"},
                "points": {"type": "string", "description": "\"b1=20% b9=80% smooth b17=35%\"; a time is b17 (bar), b17+2 (beats behind it), 64 (beat) or a marker"},
                "from": {"type": "string", "description": "Draw only from this time on; points before it stay"},
                "to": {"type": "string", "description": "Draw only up to this time; points behind it stay"},
                "lane": {"type": "string", "description": "The lane that keeps it. Found by itself if left out"},
                "remove": {"type": "boolean", "default": false, "description": "Take the envelope away, or its points between from and to"}
            }),
            &["target"],
        ),
        effect: Effect::Changes,
        idempotent: true,
        run: run_automation,
    }
}

/// The lane for a new envelope: the one that is called like the machine, or one for all that has no better place.
fn lane_for(song: &mut Song, target: EnvTarget) -> LaneId {
    let machine = match target {
        EnvTarget::Param(target) => Some(target.machine),
        EnvTarget::CableGain(cable) => song.cable(cable).map(|cable| cable.from),
    };
    let name = machine.map(|id| machine_name(song, id));
    let named = |name: &str| song.lanes.iter().find(|lane| lane.name.eq_ignore_ascii_case(name)).map(|lane| lane.id);
    let there = name.and_then(|name| named(&unquote(&name))).or_else(|| named("Automation"));
    there.unwrap_or_else(|| song.add_lane("Automation"))
}

fn run_automation(ws: &mut Workspace, value: &Value) -> Result<Reply, String> {
    let args = Args::new(value, &["target", "points", "from", "to", "lane", "remove"])?;
    let raw = args.need("target", "Bass.Cutoff")?;
    let text = args.text("points")?.unwrap_or_default();
    let remove = args.flag("remove")?.unwrap_or(false);
    let has_range = args.has("from") || args.has("to");
    if text.trim().is_empty() && !remove {
        return Err("Say how it moves: points=\"b1=20% b9=80%\". remove=true takes the envelope away.".into());
    }
    change(ws, &args, &format!("Draw {}", short(&raw, 40)), |ws| {
        ws.edit_linked("Draw", |song, mut link| {
            let target = envelope_target(song, &raw)?;
            let name = envelope_name(song, target);
            let is_it = |envelope: &&hum_song::Envelope| envelope.target == target;
            let lane = args.text("lane")?.map(|lane| find::lane(song, &lane)).transpose()?;
            let there = song.lanes.iter().filter(|known| lane.is_none_or(|lane| known.id == lane));
            let there: Option<(LaneId, EnvelopeId)> = there.flat_map(|lane| lane.envelopes.iter().filter(is_it).map(|e| (lane.id, e.id))).next();
            if remove && !has_range {
                let (_, id) = there.ok_or_else(|| format!("There is no envelope for {name}."))?;
                song.remove_envelope(id)?;
                return Ok(Done { what: format!("Removed the envelope of {name}."), ..Done::default() });
            }
            let time = |key: &str, other: f64| args.text(key)?.map_or(Ok(other), |text| read_time(song, &text));
            let (from, to) = (time("from", 0.0)?, time("to", f64::INFINITY)?);
            let all: Vec<&str> = text.lines().flat_map(|line| words(without_comment(line))).collect();
            let mut new = points::read(&all, hum_song::Shape::Line, |text| read_time(song, text), |text| read_share(song, &mut link, target, text))?;
            if let Some(outside) = new.iter().find(|point| point.at < from || point.at > to) {
                return Err(format!("The point at {} is not between from and to.", bar_in_words(song, outside.at)));
            }
            let id = match there {
                Some((_, id)) => id,
                None => {
                    let lane = lane.unwrap_or_else(|| lane_for(song, target));
                    song.add_envelope(lane, target)?
                }
            };
            let lane = song.envelope(id).map(|(lane, _)| lane).ok_or("the envelope is gone")?;
            let drawn = new.len();
            let known = song.lane_mut(lane).and_then(|lane| lane.envelopes.iter_mut().find(|envelope| envelope.id == id)).ok_or("the envelope is gone")?;
            if has_range {
                new.extend(known.points.iter().filter(|point| point.at < from || point.at > to));
                new.sort_by(|a, b| a.at.total_cmp(&b.at));
            }
            known.points = new;
            let envelope = known.clone();
            let is_twice = song.lanes.iter().flat_map(|lane| &lane.envelopes).filter(is_it).count() > 1;
            let mut warnings = Vec::new();
            if is_twice {
                warnings.push(format!("{name} has envelopes in several lanes, which pull at it in turn: song_read part=automation shows them."));
            }
            let what = format!("Drew {} for {name} in lane {}.", count(drawn, "point"), lane_name(song, lane));
            Ok(Done { what, warnings, state: envelope_line(song, &mut link, &envelope) })
        })
    })
}
