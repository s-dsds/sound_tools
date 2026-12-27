use crate::common::point;
use hum_song::*;

fn curve(points: &[(f64, f32, Shape)]) -> Vec<Point> {
    points.iter().map(|&(at, value, shape)| point(at, value, shape)).collect()
}

#[test]
fn each_shape_goes_its_own_way_to_the_next_point() {
    for (shape, quarter, half) in [(Shape::Line, 0.25, 0.5), (Shape::Hold, 0.0, 0.0), (Shape::Smooth, 0.15625, 0.5)] {
        let points = curve(&[(2.0, 0.0, shape), (6.0, 1.0, Shape::Line)]);
        assert_eq!(value_at(&points, 3.0), Some(quarter), "{shape:?}");
        assert_eq!(value_at(&points, 4.0), Some(half), "{shape:?}");
        assert_eq!(value_at(&points, 0.0), Some(0.0), "the first value holds before it");
        assert_eq!(value_at(&points, 6.0), Some(1.0));
        assert_eq!(value_at(&points, 99.0), Some(1.0));
    }
    assert_eq!(value_at(&[], 1.0), None);
}

#[test]
fn two_points_at_one_place_are_a_jump_to_the_later_one() {
    let points = curve(&[(0.0, 0.0, Shape::Line), (2.0, 1.0, Shape::Line), (2.0, 0.2, Shape::Line), (4.0, 0.2, Shape::Line)]);
    assert_eq!(value_at(&points, 1.0), Some(0.5));
    assert_eq!(value_at(&points, 2.0), Some(0.2));
}

#[test]
fn points_stay_in_order_however_they_are_added_and_moved() {
    let mut points = Vec::new();
    for (at, index) in [(4.0, 0), (1.0, 0), (2.0, 1), (2.0, 2)] {
        assert_eq!(add_point(&mut points, point(at, at as f32 / 10.0, Shape::Line)), Ok(index));
    }
    assert_eq!(move_point(&mut points, 0, point(3.0, 0.9, Shape::Hold)), Ok(2));
    assert_eq!(points.iter().map(|point| point.at).collect::<Vec<_>>(), [2.0, 2.0, 3.0, 4.0]);
    assert_eq!((points[2].value, points[2].shape), (0.9, Shape::Hold));
    assert_eq!(move_point(&mut points, 0, point(2.0, 0.5, Shape::Line)), Ok(0), "in place it keeps its index");
    assert_eq!(points[0].value, 0.5);
    assert_eq!(remove_point(&mut points, 3).unwrap().at, 4.0);
    assert_eq!(points.len(), 3);
}

#[test]
fn points_that_cannot_be_are_refused() {
    let mut points = curve(&[(1.0, 0.5, Shape::Line)]);
    for (at, value) in [(-1.0, 0.5), (f64::NAN, 0.5), (1.0, 1.1), (1.0, -0.1), (1.0, f32::NAN)] {
        assert!(matches!(add_point(&mut points, point(at, value, Shape::Line)), Err(EditError::BadValue(_))));
        assert!(matches!(move_point(&mut points, 0, point(at, value, Shape::Line)), Err(EditError::BadValue(_))));
    }
    assert_eq!(remove_point(&mut points, 1), Err(EditError::NoPoint(1)));
    assert_eq!(move_point(&mut points, 1, point(0.0, 0.0, Shape::Line)), Err(EditError::NoPoint(1)));
    assert_eq!(points, curve(&[(1.0, 0.5, Shape::Line)]));
}

#[test]
fn simplifying_a_straight_line_leaves_its_ends() {
    let mut points: Vec<_> = (0..=100).map(|i| point(f64::from(i), i as f32 / 100.0, Shape::Line)).collect();
    simplify(&mut points, 1e-5);
    assert_eq!(points, curve(&[(0.0, 0.0, Shape::Line), (100.0, 1.0, Shape::Line)]));
}

#[test]
fn simplifying_changes_the_curve_by_no_more_than_was_allowed() {
    let shapes = [Shape::Line, Shape::Line, Shape::Line, Shape::Line, Shape::Hold, Shape::Hold, Shape::Smooth];
    let points: Vec<_> = (0..2_000)
        .map(|i| {
            // Drawn by hand: a slow wave with a tremble, a few jumps, and stretches of other shapes.
            let x = f64::from(i) / 40.0;
            let value = 0.5 + 0.4 * (x * 0.9).sin() + 0.01 * (x * 31.0).sin();
            let at = if i % 97 == 0 && i > 0 { f64::from(i - 1) / 40.0 } else { x };
            point(at, value as f32, shapes[i as usize / 100 % shapes.len()])
        })
        .collect();
    for (tolerance, most) in [(0.002, 1_500), (0.02, 700), (0.1, 500)] {
        let mut simple = points.clone();
        simplify(&mut simple, tolerance);
        assert!(simple.len() < most, "{tolerance}: {} points are left", simple.len());
        let far = (0..50_000).map(|i| f64::from(i) / 1_000.0).map(|at| {
            (value_at(&points, at).unwrap() - value_at(&simple, at).unwrap()).abs()
        });
        let far = far.fold(0.0, f32::max);
        assert!(far <= tolerance + 1e-5, "{tolerance}: off by {far}");
    }
}

#[test]
fn simplifying_keeps_steps_that_are_steps() {
    let mut points = curve(&[
        (0.0, 0.5, Shape::Hold),
        (1.0, 0.5, Shape::Hold),
        (2.0, 0.9, Shape::Hold),
        (3.0, 0.9, Shape::Hold),
        (4.0, 0.1, Shape::Hold),
    ]);
    simplify(&mut points, 0.01);
    assert_eq!(points, curve(&[(0.0, 0.5, Shape::Hold), (2.0, 0.9, Shape::Hold), (4.0, 0.1, Shape::Hold)]));
    for few in [vec![], curve(&[(0.0, 1.0, Shape::Line)])] {
        let mut same = few.clone();
        simplify(&mut same, 1.0);
        assert_eq!(same, few);
    }
}
