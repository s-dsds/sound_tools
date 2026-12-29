//! The panel at the right: parameters, rules, curves and pictures.

mod common;

use common::{param, small, Small};
use hum_link::Point;
use hum_screen::input::{Key, KeyEvent, Mods, MouseEvent, Physical};
use hum_song::{Blob, CableId, CableKind, MachineId, NoteRule, ParamTarget, Song, Transfer};
use hum_ui::Harness;
use hum_view_machines::MachinesView;

const CTRL_SHIFT: Mods = Mods { ctrl: true, shift: true, alt: false, meta: false };

/// With the keys in the panel of a machine or of a cable.
fn on_machine(song: Song, machine: MachineId) -> Harness<MachinesView> {
    let mut h = Harness::new(MachinesView::new()).with_song(song);
    h.session.machine = Some(machine);
    h.draw();
    h.press(Key::Tab);
    h.draw();
    h
}

fn on_cable(song: Song, cable: CableId) -> Harness<MachinesView> {
    let mut h = Harness::new(MachinesView::new()).with_song(song);
    h.session.cable = Some(cable);
    h.draw();
    h.press(Key::Tab);
    h.draw();
    h
}

/// Goes down to the line with this label.
fn go(h: &mut Harness<MachinesView>, label: &str) {
    for _ in 0..40 {
        let accent = h.theme.accent;
        let screen = h.draw();
        let on = screen.runs().iter().any(|run| run.x > 1100 && run.y > 40 && run.fg == accent && run.text.starts_with(label));
        if on {
            return;
        }
        h.press(Key::Down);
    }
    panic!("no line {label}:\n{}", h.text());
}

fn kind(h: &Harness<MachinesView>, id: CableId) -> CableKind {
    h.song().cables.iter().find(|c| c.id == id).unwrap().kind.clone()
}

fn rule(h: &Harness<MachinesView>, id: CableId) -> NoteRule {
    let CableKind::Notes { rule, .. } = kind(h, id) else { panic!("no notes") };
    rule
}

fn curve(h: &Harness<MachinesView>, id: CableId) -> Transfer {
    let CableKind::Control { transfer, .. } = kind(h, id) else { panic!("no control") };
    transfer
}

fn value(h: &Harness<MachinesView>, machine: MachineId, id: u32) -> f64 {
    h.song().machine(machine).unwrap().params.iter().find(|p| p.id == id).unwrap().value
}

#[test]
fn letters_find_a_parameter_and_arrows_change_it_for_the_engine_and_the_song() {
    let Small { song, synth, .. } = small();
    let mut h = on_machine(song, synth);
    h.type_text("ton");
    assert!(h.shows("Find ton"));
    h.press(Key::Right);
    assert_eq!(value(&h, synth, 1), 0.51);
    assert!(h.fake().calls.iter().any(|c| c.starts_with(&format!("set_param {} 1 0.51", synth.0))));
    h.press_with(Mods::SHIFT, Key::Left);
    assert!((value(&h, synth, 1) - 0.509).abs() < 1e-9, "with Shift a tenth of a step");
    h.press(Key::PageUp);
    h.press(Key::PageUp);
    h.press(Key::End);
    assert_eq!(value(&h, synth, 1), 1.0);
    h.press(Key::Delete);
    assert_eq!(value(&h, synth, 1), 0.5, "back to its default");
    assert_eq!(h.ws.undo().as_deref(), Some("Synth Tone"));
    assert_eq!(value(&h, synth, 1), 0.5);
    assert_eq!(h.ws.undo(), None, "one step for all of it");
}

#[test]
fn a_value_is_typed_plainly_or_as_a_share() {
    let Small { mut song, synth, .. } = small();
    let tone = &mut song.machine_mut(synth).unwrap().params[1];
    (tone.min, tone.max, tone.value) = (20.0, 220.0, 100.0);
    let mut h = on_machine(song, synth);
    h.type_text("tone");
    h.press(Key::Enter);
    h.type_text("40,5");
    h.press(Key::Enter);
    assert_eq!(value(&h, synth, 1), 40.5);
    h.press(Key::Enter);
    h.type_text("75%");
    h.press(Key::Enter);
    assert_eq!(value(&h, synth, 1), 170.0);
    h.press(Key::Enter);
    h.type_text("loud");
    h.press(Key::Enter);
    assert_eq!(h.said().len(), 1);
    assert!(h.shows("20 to 220"), "the prompt stays open");
    assert_eq!(value(&h, synth, 1), 170.0);
}

#[test]
fn a_stepped_parameter_moves_by_whole_numbers() {
    let Small { mut song, synth, .. } = small();
    let tone = &mut song.machine_mut(synth).unwrap().params[1];
    (tone.min, tone.max, tone.value, tone.stepped) = (0.0, 3.0, 1.0, true);
    let mut h = on_machine(song, synth);
    h.type_text("tone");
    h.press(Key::Right);
    assert_eq!(value(&h, synth, 1), 2.0);
    h.press_with(Mods::SHIFT, Key::Left);
    assert_eq!(value(&h, synth, 1), 1.0, "a fine step is a whole one too");
}

#[test]
fn a_parameter_that_is_automated_shows_what_it_is_at_now() {
    let Small { song, synth, .. } = small();
    let mut h = on_machine(song, synth);
    assert!(!h.shows("0.87"));
    h.fake().live.insert(ParamTarget { machine: synth, param: 0 }, 0.87);
    let live = h.theme.live;
    let runs = h.draw().runs();
    assert!(runs.iter().any(|run| run.text == "0.87" && run.fg == live), "in the colour of what moves");
}

#[test]
fn groups_of_parameters_have_headings_and_hidden_ones_are_not_listed() {
    let Small { mut song, synth, .. } = small();
    let params = &mut song.machine_mut(synth).unwrap().params;
    *params = vec![param(0, "Filter", "Cutoff", 0.5), param(1, "Filter", "Q", 0.5), param(2, "Amp", "Gain", 0.5), param(3, "Amp", "Secret", 0.5)];
    params[3].hidden = true;
    let mut h = on_machine(song, synth);
    let text = h.text();
    let row = |what: &str| text.lines().position(|line| line.contains(what)).unwrap_or_else(|| panic!("{what}"));
    assert!(row("Filter") < row("Cutoff") && row("Cutoff") < row("Amp") && row("Amp") < row("Gain"));
    assert!(!text.contains("Secret"));
}

#[test]
fn a_sound_of_the_plugin_is_chosen_from_a_list_and_comes_into_the_song() {
    let Small { song, synth, .. } = small();
    let mut h = on_machine(song, synth);
    h.press_with(Mods::ALT, Key::Char('l'));
    assert!(h.shows("A sound for Synth"));
    h.type_text("sec");
    h.fake().states.insert(synth, Blob::from_bytes(vec![1]));
    h.press(Key::Enter);
    assert!(h.fake().called(&format!("load_sound {} 1", synth.0)));
    assert_eq!(h.ws.undo_label(), Some("Sound Second"));
    assert!(h.shows("Second"));
}

#[test]
fn the_gain_of_a_cable_is_stepped_and_typed_in_decibels() {
    let Small { song, synth_echo, .. } = small();
    let mut h = on_cable(song, synth_echo);
    go(&mut h, "Gain");
    h.press(Key::Left);
    let gain = |h: &Harness<MachinesView>| if let CableKind::Audio { gain, .. } = kind(h, synth_echo) { gain } else { 0.0 };
    assert!((20.0 * gain(&h).log10() + 0.5).abs() < 0.01, "half a decibel");
    assert!(h.shows("-0.5 dB"));
    h.press(Key::Enter);
    h.type_text("-6");
    h.press(Key::Enter);
    assert!((gain(&h) - 0.501).abs() < 0.001);
    h.press(Key::Home);
    assert_eq!(gain(&h), 0.0);
    assert!(h.shows("silent"));
    h.press(Key::Delete);
    assert!((gain(&h) - 1.0).abs() < 1e-5);
}

#[test]
fn pan_and_mute_of_a_cable_change_the_song() {
    let Small { song, synth_echo, .. } = small();
    let mut h = on_cable(song, synth_echo);
    go(&mut h, "Pan");
    h.press(Key::Right);
    h.press(Key::Right);
    assert!(matches!(kind(&h, synth_echo), CableKind::Audio { pan, .. } if (pan - 0.1).abs() < 1e-6));
    assert!(h.shows("10 right"));
    go(&mut h, "Muted");
    h.press(Key::Enter);
    assert!(h.song().cables[0].muted);
}

#[test]
fn the_keys_of_a_note_cable_are_typed_on_the_piano_keys_and_as_names() {
    let Small { song, hub_synth, .. } = small();
    let mut h = on_cable(song, hub_synth);
    h.session.octave = 3;
    go(&mut h, "Lowest key");
    h.tap(Physical::KeyC);
    assert_eq!(rule(&h, hub_synth).key_low, 40, "by the place of the key: E-3");
    assert!(h.shows("E-3"));
    go(&mut h, "Highest key");
    h.press(Key::Enter);
    h.type_text("b5");
    h.press(Key::Enter);
    assert_eq!(rule(&h, hub_synth).key_high, 71);
    h.press(Key::PageDown);
    assert_eq!(rule(&h, hub_synth).key_high, 59, "a large step is an octave");
    assert!(!h.fake().calls.iter().any(|c| c.starts_with("note_on")), "the key that sets a range does not sound");
}

#[test]
fn transpose_and_channel_of_a_note_cable_change_the_song() {
    let Small { song, hub_synth, .. } = small();
    let mut h = on_cable(song, hub_synth);
    go(&mut h, "Transpose");
    h.press(Key::PageDown);
    assert_eq!(rule(&h, hub_synth).transpose, -12);
    go(&mut h, "Channel");
    h.press(Key::Right);
    assert_eq!(rule(&h, hub_synth).channel, Some(0));
    h.press(Key::Left);
    assert_eq!(rule(&h, hub_synth).channel, None);
}

#[test]
fn the_points_of_a_curve_are_chosen_moved_added_and_removed_by_keys() {
    let Small { song, knob_echo, .. } = small();
    let mut h = on_cable(song, knob_echo);
    for _ in 0..3 {
        h.press(Key::Down);
    }
    h.press(Key::Right);
    h.press_with(Mods::CTRL, Key::Up);
    h.press_with(CTRL_SHIFT, Key::Left);
    assert_eq!(curve(&h, knob_echo).points, [(0.0, 0.0), (0.74, 0.38), (1.0, 1.0)]);
    h.press(Key::Insert);
    assert_eq!(curve(&h, knob_echo).points.len(), 4);
    assert_eq!(curve(&h, knob_echo).points[2], (0.87, 0.69), "in the middle of the line behind it");
    h.press(Key::Enter);
    h.type_text("90 10");
    h.press(Key::Enter);
    assert_eq!(curve(&h, knob_echo).points[2], (0.9, 0.1));
    h.press(Key::Delete);
    h.press(Key::Delete);
    assert_eq!(curve(&h, knob_echo).points.len(), 2);
    h.press(Key::Delete);
    assert_eq!(curve(&h, knob_echo).points.len(), 2);
    assert_eq!(h.said(), ["a curve keeps at least two points"]);
}

#[test]
fn the_points_of_a_curve_are_dragged_added_and_removed_by_the_mouse() {
    let Small { mut song, knob_echo, .. } = small();
    if let CableKind::Control { transfer, .. } = &mut song.cables.iter_mut().find(|c| c.id == knob_echo).unwrap().kind {
        *transfer = Transfer::identity();
    }
    let mut h = on_cable(song, knob_echo);
    // The square begins below its heading.
    let (col, row) = h.screen.find("Curve").unwrap();
    let (x, y) = (col * 8 + 6, (row + 1) * 16 + 6);
    let side = {
        let accent = h.theme.text;
        // The last point is drawn as a small square at the upper right corner.
        (100..400).rev().find(|dx| h.screen.get(x + dx, y + 4) == Some(accent)).unwrap() - 4
    };
    let at = |a: f32, b: f32| (x + (a * side as f32) as i32, y + ((1.0 - b) * side as f32) as i32);
    let (px, py) = at(0.75, 0.33);
    h.mouse(MouseEvent::down(px, py));
    h.mouse(MouseEvent::up(px, py));
    let points = curve(&h, knob_echo).points;
    assert_eq!(points.len(), 3);
    assert!((points[1].0 - 0.75).abs() < 0.01 && (points[1].1 - 0.33).abs() < 0.01, "{points:?}");
    let (qx, qy) = at(0.5, 0.9);
    h.mouse(MouseEvent::down(px, py));
    h.mouse(MouseEvent::moved(qx, qy));
    h.mouse(MouseEvent::up(qx, qy));
    let points = curve(&h, knob_echo).points;
    assert!((points[1].0 - 0.5).abs() < 0.01 && (points[1].1 - 0.9).abs() < 0.01, "{points:?}");
    h.mouse(MouseEvent::down(qx, qy).clicked(2));
    assert_eq!(curve(&h, knob_echo).points.len(), 2);
}

#[test]
fn a_control_cable_says_what_goes_in_and_what_comes_out() {
    let Small { song, knob_echo, .. } = small();
    let mut h = on_cable(song, knob_echo);
    assert!(h.shows("75 % here is 33 % there"));
}

#[test]
fn the_knob_and_the_target_of_a_control_cable_can_be_chosen_again() {
    let Small { song, knob_echo, .. } = small();
    let mut h = on_cable(song, knob_echo);
    h.press(Key::Enter);
    h.type_text("knob 2");
    h.press(Key::Enter);
    h.press(Key::Down);
    h.press(Key::Enter);
    h.type_text("level");
    h.press(Key::Enter);
    assert!(matches!(kind(&h, knob_echo), CableKind::Control { knob: 1, param: 0, .. }));
}

#[test]
fn a_control_cable_names_what_else_its_knob_moves() {
    let Small { mut song, synth, knobs, knob_echo, .. } = small();
    let other = common::cable(&mut song, knobs, synth, common::control(0, 1, &[(0.0, 0.0), (1.0, 1.0)]));
    common::cable(&mut song, knobs, synth, common::control(1, 0, &[(0.0, 0.0), (1.0, 1.0)]));
    let mut h = on_cable(song, knob_echo);
    assert!(h.shows("75 % here is 33 % there") && h.shows("The same knob moves"));
    let text = h.text();
    assert!(text.lines().any(|line| line.contains("→ Synth Tone") && line.contains("75 %")));
    assert!(!text.contains("→ Synth Level"), "that is another knob's");
    go(&mut h, "→ Synth Tone");
    h.press(Key::Enter);
    assert_eq!(h.session.cable, Some(other));
}

#[test]
fn the_values_of_a_control_cable_are_drawn_over_time() {
    let Small { song, knobs, knob_echo, .. } = small();
    let mut h = on_cable(song, knob_echo);
    let control = h.theme.control;
    // The height of the line at the right edge, from the lower edge of the picture.
    let height = |h: &mut Harness<MachinesView>| {
        let screen = h.draw();
        let (_, top) = screen.find_px("Values").unwrap();
        (top + 16..top + 192).find(|y| screen.get(1588, *y) == Some(control)).map(|y| top + 192 - y)
    };
    for (value, at) in [(0.75, 0.33), (1.0, 1.0), (0.0, 0.0)] {
        h.now += 3.0;
        h.fake().live.insert(ParamTarget { machine: knobs, param: 0 }, value);
        h.draw();
        h.now += 1.0;
        let there = height(&mut h).expect("a line") as f32 / 176.0;
        assert!((there - at).abs() < 0.04, "{value} comes out as {at}, drawn at {there}");
    }
}

#[test]
fn notes_that_pass_a_cable_are_named_on_it_and_drawn_in_the_panel() {
    let Small { song, hub_synth, .. } = small();
    let mut h = common::with_notes(1600, 1000, song);
    h.session.cable = Some(hub_synth);
    h.draw();
    let count = |h: &mut Harness<MachinesView>| {
        let live = h.theme.live;
        let screen = h.draw();
        (1130..1590).filter(|x| screen.get(*x, 970) == Some(live)).count()
    };
    assert_eq!(count(&mut h), 0, "no key is down");
    common::passes(hub_synth, 63, 0.5);
    assert!(count(&mut h) >= 6, "its key is down");
    assert!(h.shows("D#5 50 %"));
    assert!(h.draw().runs().iter().any(|run| run.text == "D#5" && run.x < 1100), "the note stands at the cable");
    common::passes(hub_synth, 63, 0.0);
    assert_eq!(count(&mut h), 0, "and up again");
}

#[test]
fn a_macro_lists_under_each_knob_what_it_moves_and_how_far() {
    let Small { song, knobs, knob_echo, .. } = small();
    let mut h = on_machine(song, knobs);
    let text = h.text();
    let line = text.lines().position(|line| line.contains("→ Echo Tone")).expect("the cable is listed");
    assert!(text.lines().nth(line).unwrap().contains("33 %"));
    assert!(text.lines().nth(line - 1).unwrap().contains("Knob 1"));
    go(&mut h, "→ Echo Tone");
    h.press(Key::Enter);
    assert_eq!(h.session.cable, Some(knob_echo));
}

#[test]
fn the_cables_of_a_box_are_a_small_mixer() {
    let Small { song, master, echo_master, .. } = small();
    let mut h = on_machine(song, master);
    go(&mut h, "← Echo");
    h.press(Key::Right);
    let CableKind::Audio { gain, .. } = kind(&h, echo_master) else { unreachable!() };
    assert!((20.0 * (gain / 0.5).log10() - 0.5).abs() < 0.01);
}

/// The drawn cable of a sine of 1000 Hz at half level.
fn with_sine() -> Harness<MachinesView> {
    let Small { song, synth_echo, .. } = small();
    let mut h = on_cable(song, synth_echo);
    h.fake().wave = (0..8192).map(|i| [(i as f32 * 1000.0 / 48_000.0 * std::f32::consts::TAU).sin() * 0.5; 2]).collect();
    h.draw();
    h
}

#[test]
fn a_sine_shows_one_peak_of_the_spectrum_at_its_frequency() {
    let mut h = with_sine();
    assert!(matches!(h.fake().watched[0], Some(Point::Cable(_))));
    let audio = h.theme.audio;
    let screen = h.draw();
    let words = screen.runs().into_iter().find(|run| run.text.starts_with("peak")).expect("the peak is named").text;
    let hertz = if let Some(k) = words.strip_suffix(" kHz") { k[5..].parse::<f32>().unwrap() * 1000.0 } else { words[5..words.len() - 3].parse().unwrap() };
    assert!((hertz - 1000.0).abs() < 60.0, "{words}");
    // The highest bar stands over the mark of 1k.
    let (mark, below) = screen.find_px("1k").unwrap();
    let (_, top) = screen.find_px("Spectrum").unwrap();
    let left = screen.find_px("Spectrum").unwrap().0;
    let height = |x: i32| (top + 16..below).find(|y| screen.get(x, *y) == Some(audio)).map_or(0, |y| below - y);
    let highest = (left..1590).max_by_key(|x| height(*x)).unwrap();
    assert!((highest - (mark - 3)).abs() <= 9, "the peak is at {highest}, 1 kHz at {}", mark - 3);
    let far = (left..1590).filter(|x| (x - highest).abs() > 60).map(height).max().unwrap();
    assert!(far < height(highest) / 2, "nothing else as high: {far} of {}", height(highest));
}

#[test]
fn the_scope_draws_the_wave_as_high_as_it_is() {
    let mut h = with_sine();
    let audio = h.theme.audio;
    let screen = h.draw();
    let (left, top) = screen.find_px("Wave").unwrap();
    let (_, bottom) = screen.find_px("Spectrum").unwrap();
    let rows: Vec<i32> = (top + 16..bottom - 4).filter(|y| (left..1590).any(|x| screen.get(x, *y) == Some(audio))).collect();
    let (whole, wave) = (bottom - top - 20, rows.last().unwrap() - rows[0]);
    assert!((wave as f32 / whole as f32 - 0.5).abs() < 0.03, "half the height: {wave} of {whole}");
}

#[test]
fn the_level_is_told_and_held() {
    let mut h = with_sine();
    assert!(h.shows("now -6.0 dB   held -6.0 dB"));
    h.fake().wave = vec![[0.0; 2]; 4096];
    assert!(h.shows("now silent   held -6.0 dB"));
}

#[test]
fn the_master_and_every_sound_cable_say_how_loud_they_are_since_play_began() {
    let Small { song, master, synth, synth_echo, .. } = small();
    let mut h = on_machine(song, master);
    assert_eq!(h.fake().watched[0], Some(Point::Master));
    h.fake().wave.clear();
    assert!(h.shows("3 s - LUFS  all -  true peak -  sides -"), "{}", h.text());
    h.fake().status.playing = true;
    // One side alone: half of it is in the sides, and it is 3 dB less loud than two.
    h.fake().wave = (0..48_000).map(|i| [(i as f32 * 997.0 / 48_000.0 * std::f32::consts::TAU).sin() * 0.1, 0.0]).collect();
    assert!(h.shows("3 s -23.0 LUFS  all -23.0  true peak -20.0  sides 50%"), "{}", h.text());
    h.session.cable = Some(synth_echo);
    h.draw();
    assert_eq!(h.fake().watched[0], Some(Point::Cable(synth_echo)));
    assert!(h.shows("all -23.0"), "{}", h.text());
    h.fake().lost = 9;
    assert!(h.shows("3 s -23.0 LUFS  true peak -20.0"), "what was lost is not in \"all\": {}", h.text());
    (h.session.machine, h.session.cable) = (Some(synth), None);
    h.draw();
    assert_eq!(h.fake().watched[0], None);
    assert!(!h.shows("LUFS"));
}

#[test]
fn a_bar_is_pulled_with_the_mouse_as_one_undo_step() {
    let Small { song, synth, .. } = small();
    let mut h = on_machine(song, synth);
    let (col, row) = h.screen.find("Tone").unwrap();
    // The bar begins behind the label.
    let start = (col + 22, row);
    h.drag(start, (start.0 + 10, row));
    let changed = value(&h, synth, 1);
    assert!(changed > 0.2 && changed < 0.6, "{changed}");
    h.ws.undo();
    assert_eq!(value(&h, synth, 1), 0.5);
}

#[test]
fn a_held_key_goes_on_changing_the_value() {
    let Small { song, synth, .. } = small();
    let mut h = on_machine(song, synth);
    h.type_text("tone");
    for _ in 0..5 {
        h.key(KeyEvent { repeat: true, ..KeyEvent::press(Key::Right) });
    }
    assert!((value(&h, synth, 1) - 0.55).abs() < 1e-9);
}

#[test]
fn of_a_long_place_the_name_of_what_is_moved_is_never_cut() {
    let Small { mut song, echo, knobs, knob_echo, .. } = small();
    song.rename_machine(echo, "Dubwise").unwrap();
    let machine = song.machine_mut(echo).unwrap();
    machine.params[1] = param(1, "Tape Echo with a long name", "Echo Time", 0.5);
    let mut h = on_cable(song.clone(), knob_echo);
    assert!(h.shows("Echo Time") && h.shows("Dubwise  Tape"), "{}", h.text());
    let mut other = on_machine(song.clone(), knobs);
    assert!(other.shows("→ Dubwise Echo Time"), "{}", other.text());
    song.rename_machine(echo, "Dubwise of the second kind").unwrap();
    let mut longer = on_machine(song, knobs);
    assert!(longer.shows("… Echo Time"), "{}", longer.text());
}

#[test]
fn a_cable_with_notes_says_by_how_much_it_transposes() {
    let Small { mut song, hub, hub_synth, .. } = small();
    let cable = song.cables.iter_mut().find(|c| c.id == hub_synth).unwrap();
    let CableKind::Notes { rule, .. } = &mut cable.kind else { panic!() };
    rule.transpose = 12;
    let mut h = on_machine(song, hub);
    assert!(h.shows(", +12"), "{}", h.text());
}

#[test]
fn in_a_narrow_window_the_map_keeps_half_and_a_key_hides_the_panel() {
    let Small { song, synth, .. } = small();
    let mut h = Harness::new(MachinesView::new()).with_song(song);
    h.session.machine = Some(synth);
    h.screen.resize(512, 300);
    h.draw();
    let ground = h.theme.panel;
    // The rule between the two stands in the middle.
    let line = |h: &mut Harness<MachinesView>, col: i32| (100..200).all(|y| h.draw().get(col * 8 + 1, y) == Some(ground));
    assert!(line(&mut h, 33) && !line(&mut h, 30));
    let text = h.text();
    assert!(text.contains("Tab: panel ▶") && text.contains("Esc all commands"), "{text}");
    assert!(text.contains("Muted"), "{text}");
    h.press_with(Mods::ALT, Key::Char('p'));
    let text = h.text();
    assert!(text.contains('◀') && !text.contains("Muted") && !line(&mut h, 33), "{text}");
    // Tab goes to it, so it opens.
    h.press(Key::Tab);
    assert!(h.shows("Tab: boxes ▶") && h.shows("Muted"));
    h.press_with(Mods::ALT, Key::Char('p'));
    assert!(!h.shows("Muted"));
    h.click(62, 5);
    assert!(h.shows("Muted"));
    let (x, y) = h.draw().find_px("▶ ").unwrap();
    h.mouse(MouseEvent::down(x + 2, y + 2));
    assert!(!h.shows("Muted"));
}

#[test]
fn with_square_letters_a_click_hits_the_line_it_is_on() {
    let Small { song, synth, .. } = small();
    let mut h = Harness::new(MachinesView::new()).with_song(song);
    h.session.machine = Some(synth);
    h.screen.set_font(hum_screen::Font::Dense);
    let (x, y) = h.draw().find_px("Muted").unwrap();
    let before = h.song().machine(synth).unwrap().muted;
    h.mouse(MouseEvent::down(x + 2, y + 2));
    assert_eq!(h.song().machine(synth).unwrap().muted, !before);
}

#[test]
fn a_list_uses_the_height_of_a_small_window() {
    let Small { song, .. } = small();
    let mut h = Harness::new(MachinesView::new()).with_song(song);
    h.screen.resize(512, 300);
    h.press_with(Mods::CTRL, Key::Char('f'));
    let text = h.text();
    let listed = |name: &str| text.lines().any(|line| line.contains('║') && line.contains(name));
    assert!(["Master", "Synth", "Echo", "Macro", "Hub"].into_iter().all(listed), "{text}");
}
