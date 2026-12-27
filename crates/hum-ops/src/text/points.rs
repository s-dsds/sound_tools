//! Points of a curve as words: `0=20% 64=80% smooth 96=35%`. A shape behind a point says how the curve goes on from it.

use super::names::{setting, short};
use super::units::{read_gain, shortest, split_exact};
use hum_song::{Point, Shape};

fn shape_named(word: &str) -> Option<Shape> {
    match word.to_lowercase().as_str() {
        "line" | "linear" => Some(Shape::Line),
        "hold" | "step" => Some(Shape::Hold),
        "smooth" | "curve" => Some(Shape::Smooth),
        _ => None,
    }
}

pub fn read_shape(word: &str) -> Result<Shape, String> {
    let wrong = || format!("\"{}\" is not a shape: line (straight to the next point), hold (stays, then jumps) or smooth.", short(word, 30));
    shape_named(word).ok_or_else(wrong)
}

pub fn show(points: &[Point], mut at: impl FnMut(f64) -> String, mut value: impl FnMut(f32) -> String) -> String {
    let word = |point: &Point| {
        let shape = match point.shape {
            Shape::Line => "",
            Shape::Hold => " hold",
            Shape::Smooth => " smooth",
        };
        format!("{}={}{shape}", at(point.at), value(point.value))
    };
    points.iter().map(word).collect::<Vec<_>>().join(" ")
}

/// `usual` is the shape of points that name none. The points come out in the order of their time.
pub fn read(
    words: &[&str],
    usual: Shape,
    mut at: impl FnMut(&str) -> Result<f64, String>,
    mut value: impl FnMut(&str) -> Result<f32, String>,
) -> Result<Vec<Point>, String> {
    let mut points: Vec<Point> = Vec::new();
    for word in words {
        match (setting(word), points.last_mut(), shape_named(word)) {
            (Some(setting), ..) => points.push(Point { at: at(&setting.key)?, value: value(&setting.value)?, shape: usual }),
            (None, Some(point), Some(shape)) => point.shape = shape,
            _ => {
                return Err(format!(
                    "\"{}\" is not a point: write TIME=VALUE, with hold or smooth behind it if the curve does not go straight on, \
                     like 0=20% 64=80% smooth 96=35%.",
                    short(word, 40)
                ))
            }
        }
    }
    points.sort_by(|a, b| a.at.total_cmp(&b.at));
    Ok(points)
}

/// An envelope on a cable's gain keeps 0 for silence, 0.5 for unity and 1 for four times (+12 dB).
fn gain_of(share: f32) -> f64 {
    4.0 * f64::from(share) * f64::from(share)
}

fn share_of(gain: f64) -> f32 {
    (gain.max(0.0) / 4.0).sqrt() as f32
}

pub fn read_gain_share(text: &str) -> Result<f32, String> {
    let words = split_exact(text).filter(|(words, exact)| *words == words_of(*exact)).map(|(_, exact)| exact);
    let gain = words.map_or_else(|| read_gain(text).map(f64::from), Ok)?;
    if gain > 4.001 {
        return Err("A drawn gain goes up to +12dB. Raise the machine's other cables less, or the sound itself.".to_owned());
    }
    Ok(share_of(gain).min(1.0))
}

fn words_of(gain: f64) -> String {
    match gain {
        0.0 => "off".to_owned(),
        gain => format!("{}dB", super::units::number(20.0 * gain.log10(), 1)),
    }
}

pub fn show_gain_share(share: f32) -> String {
    let words = words_of(gain_of(share));
    if read_gain_share(&words) == Ok(share) {
        return words;
    }
    // Rounded shorter it could get other words, and would then not count.
    let exact = shortest(gain_of(share), |gain| share_of(gain) == share && words_of(gain) == words);
    format!("{words}@{exact}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::units::parse_number;

    fn number(text: &str) -> Result<f64, String> {
        parse_number(text).ok_or_else(|| "no number".into())
    }

    fn points(text: &str) -> Result<Vec<Point>, String> {
        read(&crate::text::names::words(text), Shape::Line, number, |text| number(text).map(|value| value as f32))
    }

    #[test]
    fn points_read_back_as_they_were_written_and_come_in_order() {
        let text = "0=0.25 4=1 hold 16=0.5 smooth 32=0";
        let read = points(text).unwrap();
        assert_eq!(read[1], Point { at: 4.0, value: 1.0, shape: Shape::Hold });
        assert_eq!(show(&read, |at| at.to_string(), |value| value.to_string()), text);
        assert_eq!(points("8=1 0=0").unwrap()[0].at, 0.0);
    }

    #[test]
    fn what_is_no_point_is_refused_with_an_example() {
        for text in ["smooth", "0=1 wavy", "0", "=1", "0="] {
            assert!(points(text).is_err(), "{text}");
        }
        assert!(points("4 1").unwrap_err().contains("TIME=VALUE"));
    }

    #[test]
    fn drawn_gains_read_back_exactly_and_unity_is_in_the_middle() {
        assert_eq!((read_gain_share("0dB"), read_gain_share("off")), (Ok(0.5), Ok(0.0)));
        assert_eq!(read_gain_share("+12dB").unwrap(), share_of(10f64.powf(0.6)));
        for share in [0.0f32, 0.1, 0.333_333, 0.5, 0.707, 0.999, 1.0] {
            let text = show_gain_share(share);
            assert_eq!(read_gain_share(&text), Ok(share), "{text}");
        }
        assert!(read_gain_share("+20dB").is_err());
    }
}
