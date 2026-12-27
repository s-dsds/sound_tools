//! A song with everything in it, whose tempo changes in every way and whose frames do not come out even.

use super::*;

/// Every command, in cells that also carry volumes, pans, delays and notes. 16 rows, two columns.
fn commands() -> Vec<Column> {
    let first = [
        "C-5 D04 E10",
        "D00 H84",
        "E-5 G08 F02",
        "L02 v40",
        "C-6 i2 J47 Q23",
        "K03 J00",
        "F#5 O80 I21",
        "R48 Y83",
        "C-5 M30 d40 SD2",
        "N80 U4F",
        "Q00 P04",
        "C-4 XFF SC4",
        "A-4 p10 Z40 W02",
        "V60 FF8 d99",
        "~~~ D0F",
        "C-5 T0F EE4",
    ];
    let second = ["C-3 i2", "", "T85", "T12 H42", "===", "D-3 QF1", "", "^^^", "G-3 O10 T00", "D20", "", "TA0", "C-3", "J37", "I23", "dFF E-3"];
    [first, second].iter().map(|cells| notes(16, &cells.iter().copied().enumerate().collect::<Vec<_>>())).collect()
}

/// The tempo is moved by commands, a parameter column, an envelope that slopes and a knob on a control cable. Clips
/// touch, overlap and lie at odd places, and it loops from 1.3 to 14.7.
pub fn song() -> Song {
    let mut song = super::song();
    song.tpl = 7;
    let tempo = at(MASTER, MASTER_TEMPO);
    let all = add_pattern(&mut song, 16, vec![track(1, commands())]);
    let values = vec![
        values(at(LEAD, CUTOFF), 12, &[(0, 0, true), (5, 0xFFFF, true), (7, 0x1234, false)]),
        values(at(KNOBS, 2), 12, &[(1, 0x2000, true), (4, 0x3000, false), (9, 0x2800, false)]),
        notes(12, &[(0, "C-4 d10"), (3, "C-4 d33"), (6, "C-4 d55"), (9, "C-4 d77")]),
    ];
    let lines = add_pattern(&mut song, 12, vec![track(2, values)]);
    let given = [(0.5, 0.1, Shape::Smooth), (3.3, 0.9, Shape::Line), (7.7, 0.2, Shape::Hold), (11.0, 0.6, Shape::Line)];
    let pattern = Arc::make_mut(&mut song.patterns[1]);
    pattern.lpb = 3;
    pattern.curves.push(Curve { target: at(LEAD, WIDTH), points: points(&given) });

    add_lane(&mut song, &[(all, 0.0, 4.0, 0), (all, 4.0, 5.5, 3), (lines, 9.5, 3.21, 5), (all, 13.0, 8.0, 0)]);
    add_lane(&mut song, &[(lines, 0.37, 7.0, 0), (lines, 5.1, 6.0, 2), (all, 11.1, 3.3, 9)]);
    add_envelope(&mut song, EnvTarget::Param(at(BASS, WIDTH)), &[(0.0, 0.0, Shape::Smooth), (6.6, 1.0, Shape::Line), (15.0, 0.3, Shape::Line)]);
    add_envelope(&mut song, EnvTarget::CableGain(CableId(5)), &[(2.0, 0.0, Shape::Line), (3.0, 1.0, Shape::Hold), (9.0, 0.5, Shape::Line)]);
    // From 111 to 180 and back within a beat and a half.
    let slope = [(6.0, 0.093, Shape::Line), (7.0, 0.163, Shape::Smooth), (7.5, 0.12, Shape::Hold)];
    add_envelope(&mut song, EnvTarget::Param(tempo), &slope);
    add_control(&mut song, at(KNOBS, 2), at(KNOBS, 3), Transfer::range(1.0, 0.0));
    add_control(&mut song, at(KNOBS, 3), tempo, Transfer::range(0.0, 0.2));
    (song.loop_on, song.loop_start, song.loop_end) = (true, 1.3, 14.7);
    song
}
