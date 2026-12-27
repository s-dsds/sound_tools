//! The lines of the song text that say something about the whole song, and those for instrument numbers.

use super::cable::read_transpose;
use super::find;
use super::names::{setting, short, unquote, words};
use super::units::{read_instrument, read_time};
use super::value::{Scale, Voice};
use hum_song::{ParamTarget, Song, MASTER_TEMPO, MASTER_VOLUME};

/// A whole number of 1 to 255 from a setting.
pub fn small(what: &str, text: &str) -> Result<u8, String> {
    text.trim().parse::<u8>().ok().filter(|&number| number > 0).ok_or_else(|| format!("{what} is a whole number from 1 to 255, not \"{}\".", short(text, 20)))
}

/// Title, tempo and time of the song from the words behind `song`.
pub fn read_song_line(song: &mut Song, voice: &mut dyn Voice, text: &str) -> Result<(), String> {
    let words = words(text);
    let title = words.iter().take_while(|word| setting(word).is_none()).count();
    if title > 0 {
        song.title = unquote(&words[..title].join(" "));
    }
    for word in &words[title..] {
        let Some(setting) = setting(word) else {
            return Err(format!("\"{}\" is not understood: song \"Title\" bpm=172 lpb=4.", short(word, 40)));
        };
        set_song(song, voice, &setting.key, &setting.value)?;
    }
    Ok(())
}

/// One setting of the song; answers what it is now.
pub fn set_song(song: &mut Song, voice: &mut dyn Voice, key: &str, value: &str) -> Result<String, String> {
    let master = song.master_id();
    let mut param = |param: u32, value: &str| {
        let target = ParamTarget { machine: master, param };
        let mut scale = Scale::new(song, voice, target)?;
        let plain = scale.read(value)?;
        let words = scale.show(plain);
        song.set_param(target, plain)?;
        Ok::<_, String>(words)
    };
    Ok(match key.to_lowercase().as_str() {
        "title" => {
            song.title = value.to_owned();
            format!("title \"{value}\"")
        }
        "author" => {
            song.author = value.to_owned();
            format!("author \"{value}\"")
        }
        "message" => {
            song.message = value.to_owned();
            "message".into()
        }
        "bpm" | "tempo" => format!("tempo {}", param(MASTER_TEMPO, value)?),
        "volume" => format!("volume {}", param(MASTER_VOLUME, value)?),
        "lpb" => {
            song.lpb = small("lpb (rows in a beat)", value)?;
            format!("{} rows in a beat", song.lpb)
        }
        "tpl" => {
            song.tpl = small("tpl (ticks in a row)", value)?;
            format!("{} ticks in a row", song.tpl)
        }
        "beats_per_bar" => {
            song.beats_per_bar = small("beats_per_bar", value)?;
            format!("{} beats in a bar", song.beats_per_bar)
        }
        _ => return Err(format!("\"{}\" is not a setting of the song: title, author, bpm, lpb, tpl, beats_per_bar, volume.", short(key, 30))),
    })
}

/// `b5 b21 on`, `off`
pub fn read_loop(song: &mut Song, text: &str) -> Result<(), String> {
    let words = words(text);
    let (last, times) = match words.split_last() {
        Some((last, times)) if ["on", "off"].contains(&last.to_lowercase().as_str()) => (*last, times),
        _ => ("on", &words[..]),
    };
    match times {
        [] => {}
        [from, to] => {
            let (from, to) = (read_time(song, from)?, read_time(song, to)?);
            if to <= from {
                return Err("The loop ends before it begins: loop b5 b9 repeats bars 5 to 8.".into());
            }
            (song.loop_start, song.loop_end) = (from, to);
        }
        _ => return Err("Write a loop as: loop b5 b9 on (bars 5 to 8 again and again), or: loop off".into()),
    }
    song.loop_on = last.eq_ignore_ascii_case("on");
    Ok(())
}

/// `b17 "The Drop"`; `b17 remove` takes one away. A marker of that name moves.
pub fn read_marker(song: &mut Song, text: &str, is_new: bool) -> Result<(), String> {
    let all = words(text);
    let (time, name) = all.split_first().ok_or("write a marker as: marker b17 \"Drop\"")?;
    let (at, name) = (read_time(song, time)?, name.join(" "));
    if name.eq_ignore_ascii_case("remove") {
        let index = song.markers.iter().position(|marker| marker.at == at).ok_or_else(|| format!("There is no marker at {time}."))?;
        song.remove_marker(index)?;
        return Ok(());
    }
    let name = unquote(&name);
    if !is_new {
        song.markers.retain(|marker| marker.name.is_empty() || !marker.name.eq_ignore_ascii_case(&name));
    }
    song.add_marker(at, &name)?;
    Ok(())
}

/// `03 Bass name="Bass up" transpose=+12 offset=Offset z=Room.Mix`
pub fn put_instrument(song: &mut Song, text: &str) -> Result<(), String> {
    let words = words(text);
    let number = read_instrument(words.first().ok_or("an instrument has a number and a machine: instrument 03 Bass transpose=+12")?)?;
    let name = words[1..].iter().take_while(|word| setting(word).is_none()).count();
    let machine = find::machine(song, &words[1..1 + name].join(" "))?;
    let settings: Vec<_> = words[1 + name..].iter().filter_map(|word| setting(word)).collect();
    if settings.len() + name + 1 < words.len() {
        return Err("write an instrument as: instrument 03 Bass name=\"Bass up\" transpose=+12".into());
    }
    match song.instrument(number).map(|there| there.machine == machine) {
        Some(true) => {}
        Some(false) => return Err(format!("Instrument {number:02X} belongs to another machine already.")),
        None => _ = song.add_instrument(machine, Some(number), "")?,
    }
    for setting in settings {
        let none = setting.value.eq_ignore_ascii_case("none");
        let owner = song.machine(machine).ok_or("the machine is gone")?;
        match setting.key.to_lowercase().as_str() {
            "name" => instrument(song, number)?.name = setting.value,
            "transpose" => instrument(song, number)?.transpose = read_transpose(&setting.value)?,
            "offset" => {
                let param = if none { None } else { Some(find::param(song, owner, &setting.value)?) };
                instrument(song, number)?.offset_param = param;
            }
            "z" => {
                // The quotes around its parts are gone, so it may name a machine with blanks as it is.
                let target = if none { None } else { Some(find::target(song, &setting.value)?) };
                instrument(song, number)?.z_param = target;
            }
            other => return Err(format!("\"{}\" is not a setting of an instrument: name, transpose, offset (what Oxx sets), z (what Zxx sets).", short(other, 30))),
        }
    }
    Ok(())
}

fn instrument(song: &mut Song, number: u8) -> Result<&mut hum_song::Instrument, String> {
    song.instrument_mut(number).ok_or_else(|| format!("There is no instrument {number:02X}."))
}
