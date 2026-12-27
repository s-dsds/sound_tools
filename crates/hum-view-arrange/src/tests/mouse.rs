//! Pressing, pulling and letting go.

use super::*;
use crate::layout::Slot;
use hum_screen::input::{Mods, MouseButton, MouseEvent, MouseKind};
use hum_screen::Rect;
use hum_ui::{Action, Which};

fn slot(bench: &Bench, lane: LaneId) -> Slot {
    *layout(bench).slot(lane).unwrap()
}

fn place(bench: &Bench, id: ClipId) -> Rect {
    let (at, clip) = edit::find_clip(bench.song(), id).unwrap();
    let layout = layout(bench);
    layout.box_of(layout.slot(bench.song().lanes[at].id).unwrap(), clip.start, clip.length)
}

/// Pulls from one pixel to another with modifiers held from the first move on, or from the press on.
fn pull(bench: &mut Bench, from: (i32, i32), to: (i32, i32), at_press: Mods, then: Mods) {
    bench.mouse(MouseEvent::down(from.0, from.1).with(at_press));
    for i in 1..=4 {
        bench.mouse(MouseEvent::moved(from.0 + (to.0 - from.0) * i / 4, from.1 + (to.1 - from.1) * i / 4).with(then));
        bench.draw();
    }
    bench.mouse(MouseEvent::up(to.0, to.1).with(then));
}

fn drag(bench: &mut Bench, from: (i32, i32), to: (i32, i32)) {
    pull(bench, from, to, Mods::NONE, Mods::NONE);
}

#[test]
fn a_click_puts_the_cursor_on_the_lane_and_the_row() {
    let mut bench = across();
    let (x, y) = (layout(&bench).px_of(9.0), layout(&bench).px(slot(&bench, BASS).clips).center().1);
    bench.mouse(MouseEvent::down(x, y));
    bench.mouse(MouseEvent::up(x, y));
    assert_eq!((bench.session.lane, bench.session.beat), (Some(BASS), 8.0));
    assert_eq!(bench.view.clicked, Some(C3));
    assert_eq!(bench.ws.undo_label(), None, "looking at a clip is no change");
    let mut bench = down();
    let (cell, body) = (slot(&bench, BASS).clips, layout(&bench).body);
    bench.click(cell.col + 3, body.row + 5);
    assert_eq!((bench.session.lane, bench.session.beat), (Some(BASS), 20.0));
}

#[test]
fn a_clip_is_dragged_in_time_and_to_another_lane_in_one_step() {
    let mut bench = across();
    let from = place(&bench, C2).center();
    // Three bars and a bit: it comes to lie on the grid.
    let to = (from.0 + 16 * 12 + 9, layout(&bench).px(slot(&bench, BASS).clips).center().1);
    drag(&mut bench, from, to);
    assert_eq!(clips(&bench, BASS), [(8.0, 8.0), (28.0, 8.0)]);
    assert_eq!(bench.ws.undo().as_deref(), Some("Move clips"));
    assert_eq!(clips(&bench, DRUMS), [(0.0, 16.0), (16.0, 8.0)]);
    let mut bench = down();
    let from = place(&bench, C2).center();
    let to = (slot(&bench, BASS).clips.col * 8 + 20, from.1 + 3 * 16);
    drag(&mut bench, from, to);
    assert_eq!(clips(&bench, BASS), [(8.0, 8.0), (28.0, 8.0)]);
}

#[test]
fn shift_leaves_the_grid_and_control_drags_a_copy() {
    let mut bench = across();
    let from = place(&bench, C2).center();
    pull(&mut bench, from, (from.0 + 40, from.1), Mods::NONE, Mods::SHIFT);
    assert_eq!(clips(&bench, DRUMS), [(0.0, 16.0), (18.5, 8.0)]);
    let from = place(&bench, C3).center();
    pull(&mut bench, from, (from.0 + 128, from.1), Mods::CTRL, Mods::CTRL);
    assert_eq!(clips(&bench, BASS), [(8.0, 8.0), (16.0, 8.0)]);
}

#[test]
fn shift_clicks_pick_several_clips_and_they_are_dragged_together() {
    let mut bench = across();
    for id in [C2, C3] {
        let (x, y) = place(&bench, id).center();
        bench.mouse(MouseEvent::down(x, y).with(Mods::SHIFT));
        bench.mouse(MouseEvent::up(x, y).with(Mods::SHIFT));
    }
    assert_eq!(bench.view.picks, [C2, C3]);
    let from = place(&bench, C3).center();
    drag(&mut bench, from, (from.0 + 64, from.1));
    assert_eq!((clips(&bench, DRUMS)[1], clips(&bench, BASS)[0]), ((20.0, 8.0), (12.0, 8.0)));
}

#[test]
fn ends_are_dragged_to_trim_sound_and_to_repeat_a_pattern() {
    let mut bench = across();
    let voice = place(&bench, SUNG);
    let y = voice.y + 40;
    drag(&mut bench, (voice.x + 1, y), (voice.x + 1 + 64, y));
    assert_eq!(clips(&bench, VOICE), [(8.0, 4.0)]);
    assert_eq!(audio(&bench, SUNG).offset, 2.0, "what is heard stays where it was");
    drag(&mut bench, (voice.right() - 2, y), (voice.right() - 2 - 32, y));
    assert_eq!(clips(&bench, VOICE), [(8.0, 4.0)], "half a bar goes back to the bar");
    pull(&mut bench, (voice.right() - 2, y), (voice.right() - 2 - 32, y), Mods::NONE, Mods::SHIFT);
    assert_eq!(clips(&bench, VOICE), [(8.0, 2.0)]);
    let fill = place(&bench, C2);
    drag(&mut bench, (fill.right() - 2, y - 128), (fill.right() - 2 + 128, y - 128));
    assert_eq!(clips(&bench, DRUMS)[1], (16.0, 16.0));
}

#[test]
fn the_top_of_a_sound_is_its_gain_and_the_corners_are_its_fades() {
    let mut bench = across();
    let voice = place(&bench, SUNG);
    let top = voice.y + 1;
    drag(&mut bench, (voice.center().0, top), (voice.center().0, top - 10));
    assert!((audio(&bench, SUNG).gain - 1.2589).abs() < 0.001, "ten pixels are 2 dB: {}", audio(&bench, SUNG).gain);
    drag(&mut bench, (voice.x + 1, top), (voice.x + 32, top));
    assert!((audio(&bench, SUNG).fade_in - 1.0).abs() < 0.01, "{}", audio(&bench, SUNG).fade_in);
    drag(&mut bench, (voice.right() - 1, top), (voice.right() - 16, top));
    assert!((audio(&bench, SUNG).fade_out - 0.5).abs() < 0.01);
    let fade = layout(&bench).px_of(6.0);
    drag(&mut bench, (fade, top), (fade - 16, top));
    assert!((audio(&bench, SUNG).fade_in - 0.5).abs() < 0.01, "a fade is taken hold of where it ends");
}

#[test]
fn dragging_in_the_ruler_sets_the_loop() {
    for mut bench in both() {
        let layout = layout(&bench);
        let ruler = layout.px(layout.ruler);
        let spot = |beat| if layout.across { (layout.px_of(beat), ruler.y + 20) } else { (ruler.x + 20, layout.px_of(beat)) };
        drag(&mut bench, spot(8.1), spot(15.9));
        assert_eq!((bench.song().loop_on, bench.song().loop_start, bench.song().loop_end), (true, 8.0, 16.0));
        let at = spot(20.0);
        bench.mouse(MouseEvent::down(at.0, at.1));
        bench.mouse(MouseEvent::up(at.0, at.1));
        assert_eq!((bench.session.beat, bench.song().loop_start), (20.0, 8.0), "a click only moves the cursor");
    }
}

#[test]
fn an_empty_place_is_dragged_into_a_block() {
    let mut bench = across();
    let y = |lane| layout(&bench).px(slot(&bench, lane).clips).center().1;
    let (from, to) = ((layout(&bench).px_of(25.0), y(DRUMS)), (layout(&bench).px_of(9.0), y(BASS)));
    drag(&mut bench, from, to);
    let mark = bench.view.mark.unwrap();
    assert_eq!((mark.from, mark.to, mark.lanes), (8.0, 28.0, (DRUMS, BASS)));
    let chosen = bench.view.chosen(bench.song(), &bench.session);
    assert_eq!(chosen, [C1, C2, C3]);
}

#[test]
fn a_double_click_opens_the_pattern_or_the_sample() {
    for mut bench in both() {
        for (id, which) in [(C3, Which::Pattern), (SUNG, Which::Samples)] {
            let (x, y) = place(&bench, id).center();
            bench.mouse(MouseEvent::down(x, y));
            bench.mouse(MouseEvent::up(x, y));
            bench.mouse(MouseEvent::down(x, y).clicked(2));
            assert!(matches!(bench.take_actions()[..], [Action::Show(shown)] if shown == which));
        }
        assert_eq!((bench.session.pattern, bench.session.sample), (Some(LINE), Some(TAKE)));
    }
}

#[test]
fn points_are_added_on_the_line_dragged_and_removed() {
    for mut bench in both() {
        let id = bench.ws.edit("Envelope", |song| edit::add_envelope(song, BASS, EnvTarget::CableGain(CableId(60)))).unwrap();
        bench.draw();
        let shown = layout(&bench);
        let slot = slot(&bench, BASS);
        let points = |bench: &Bench| edit::envelope(bench.song(), id).unwrap().1.points.clone();
        let on_line = shown.point(&slot, 16.0, 0.5);
        bench.mouse(MouseEvent::down(on_line.0, on_line.1));
        bench.mouse(MouseEvent::up(on_line.0, on_line.1));
        assert_eq!(points(&bench).iter().map(|point| (point.at, point.value)).collect::<Vec<_>>(), [(0.0, 0.5), (16.0, 0.5)]);
        let higher = shown.point(&slot, 20.0, 1.0);
        drag(&mut bench, on_line, higher);
        let moved = points(&bench)[1];
        assert_eq!(moved.at, 20.0);
        assert!(moved.value > 0.97, "{}", moved.value);
        bench.mouse(MouseEvent { kind: MouseKind::Down(MouseButton::Right), ..MouseEvent::down(higher.0, higher.1) });
        assert_eq!(points(&bench).len(), 1);
        assert!(!bench.view.ask.is_some(), "no menu opens over it");
    }
}

/// An envelope with these points on the lane of the bass, drawn.
fn curve(bench: &mut Bench, points: &[(f64, f32, Shape)]) -> EnvelopeId {
    let add = |song: &mut Song| {
        let id = edit::add_envelope(song, BASS, EnvTarget::CableGain(CableId(60)))?;
        edit::envelope_mut(song, id)?.points = points.iter().map(|&(at, value, shape)| Point { at, value, shape }).collect();
        Ok(id)
    };
    let id = bench.ws.edit("Envelope", add).unwrap();
    bench.draw();
    id
}

fn click(bench: &mut Bench, at: (i32, i32)) {
    bench.mouse(MouseEvent::down(at.0, at.1));
    bench.mouse(MouseEvent::up(at.0, at.1));
}

#[test]
fn a_click_on_a_steep_part_of_the_line_makes_a_point_there() {
    for mut bench in both() {
        for shape in [Shape::Line, Shape::Hold, Shape::Smooth] {
            let corners = [(0.0, 0.5, Shape::Line), (16.0, 0.1, shape), (16.25, 0.9, Shape::Line)];
            let id = curve(&mut bench, &corners);
            let shown = layout(&bench);
            let (start, end) = (shown.point(&slot(&bench, BASS), 16.0, 0.5), shown.point(&slot(&bench, BASS), 16.25, 0.5));
            // Where a value is held, the line goes straight up at the end.
            let on_line = if shape == Shape::Hold { end } else { ((start.0 + end.0) / 2, (start.1 + end.1) / 2) };
            click(&mut bench, (on_line.0 - 2, on_line.1 + 2));
            let points = edit::envelope(bench.song(), id).unwrap().1.points.clone();
            assert_eq!(points.len(), 4, "{shape:?}: {points:?}");
            assert!(points[2].at > 16.0 && points[2].at < 16.25, "between the two and not on one of them: {points:?}");
            assert_eq!((points[1].value, points[3].value), (0.1, 0.9));
            bench.ws.undo();
            bench.ws.undo();
        }
    }
}

#[test]
fn the_cursor_goes_along_with_a_point_that_is_dragged_or_made() {
    for mut bench in both() {
        let id = curve(&mut bench, &[(0.0, 0.5, Shape::Line), (16.0, 0.5, Shape::Line), (40.0, 0.5, Shape::Line)]);
        let shown = layout(&bench);
        let slot = slot(&bench, BASS);
        drag(&mut bench, shown.point(&slot, 16.0, 0.5), shown.point(&slot, 20.0, 0.5));
        assert_eq!(bench.session.beat, 20.0);
        assert_eq!(bench.view.envelope, Some(id));
        bench.draw();
        drag(&mut bench, shown.point(&slot, 28.0, 0.5), shown.point(&slot, 32.0, 0.9));
        assert_eq!(bench.session.beat, 32.0, "a point that was made and pulled in one go");
        assert_eq!(edit::envelope(bench.song(), id).unwrap().1.points.len(), 4);
    }
}

#[test]
fn while_a_point_is_held_its_place_and_value_are_said_as_they_will_be() {
    let said = |bench: &mut Bench| bench.text().lines().rev().find(|line| line.contains("Value")).unwrap().to_string();
    for mut bench in both() {
        curve(&mut bench, &[(0.0, 0.5, Shape::Line), (16.0, 0.5, Shape::Line), (40.0, 0.5, Shape::Line)]);
        let shown = layout(&bench);
        let slot = slot(&bench, BASS);
        // One that is there, then one that is made by the same pull.
        for (from, to) in [((16.0, 0.5), (20.0, 0.7)), ((30.0, 0.6), (32.0, 0.9))] {
            let (from, to) = (shown.point(&slot, from.0, from.1), shown.point(&slot, to.0, to.1));
            bench.mouse(MouseEvent::down(from.0, from.1));
            bench.mouse(MouseEvent::moved(to.0, to.1));
            let held = said(&mut bench);
            bench.mouse(MouseEvent::up(to.0, to.1));
            assert_eq!(held, said(&mut bench));
        }
    }
}

#[test]
fn a_line_beside_a_lane_is_taken_hold_of_from_a_little_way_off() {
    let mut bench = down();
    let id = curve(&mut bench, &[(0.0, 0.5, Shape::Line)]);
    let near = layout(&bench).point(&slot(&bench, BASS), 16.0, 0.5);
    click(&mut bench, (near.0 + 8, near.1));
    assert_eq!(edit::envelope(bench.song(), id).unwrap().1.points.len(), 2);
}

#[test]
fn a_point_pulled_up_a_little_askew_keeps_its_time() {
    let mut bench = across();
    let id = bench.ws.edit("Envelope", |song| edit::add_envelope(song, BASS, EnvTarget::CableGain(CableId(60)))).unwrap();
    bench.ws.edit("Point", |song| edit::set_point(song, id, 9.3, 0.5)).unwrap();
    bench.draw();
    let shown = layout(&bench);
    let at = shown.point(&slot(&bench, BASS), 9.3, 0.5);
    drag(&mut bench, at, (at.0 + 3, at.1 - 10));
    let point = edit::envelope(bench.song(), id).unwrap().1.points[1];
    assert!(point.at == 9.3 && point.value > 0.6, "{point:?}");
}

#[test]
fn the_wheel_scrolls_and_with_control_zooms_around_the_pointer() {
    let mut bench = across();
    let (x, y) = layout(&bench).body_px().center();
    bench.mouse(MouseEvent::wheel(x, y, -2.0));
    let shown = layout(&bench);
    assert!(shown.from > 0.0);
    let under = shown.beat_at(x, y);
    bench.mouse(MouseEvent::wheel(x, y, 3.0).with(Mods::CTRL));
    let closer = layout(&bench);
    assert!(closer.px_per_beat > shown.px_per_beat * 1.5);
    assert!((closer.beat_at(x, y) - under).abs() < 0.05);
    let mut bench = down();
    bench.mouse(MouseEvent::wheel(400, 400, -1.0));
    assert_eq!(layout(&bench).from, 12.0);
    bench.mouse(MouseEvent::wheel(400, 400, -1.0).with(Mods::SHIFT));
    assert_eq!(layout(&bench).slots[0].id, BASS);
}

#[test]
fn lanes_are_muted_soloed_named_and_resized_by_their_heads() {
    for mut bench in both() {
        let shown = layout(&bench);
        let (mute, solo) = shown.switches(&slot(&bench, BASS));
        bench.click(mute.col, mute.row);
        bench.click(solo.col, solo.row);
        let lane = bench.song().lane(BASS).unwrap();
        assert!(lane.muted && lane.solo);
        let head = shown.px(slot(&bench, BASS).head);
        let from = if shown.across { (head.x + 90, head.bottom() - 2) } else { (head.right() - 2, head.y + 4) };
        drag(&mut bench, from, (from.0 + 48, from.1 + 48));
        let size = bench.view.sizes[&BASS];
        assert_eq!(if shown.across { size.rows } else { size.cols }, if shown.across { 7 } else { 24 });
    }
}

#[test]
fn escape_lets_a_drag_go_without_a_change() {
    let mut bench = across();
    let (x, y) = place(&bench, C2).center();
    bench.mouse(MouseEvent::down(x, y));
    bench.mouse(MouseEvent::moved(x + 100, y));
    bench.press(hum_screen::input::Key::Esc);
    bench.mouse(MouseEvent::up(x + 100, y));
    assert_eq!(clips(&bench, DRUMS), [(0.0, 16.0), (16.0, 8.0)]);
}
