//! Numbers as words and as pictures made of letters.

/// Marks for eight levels, quiet to loud.
const MARKS: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];

/// Levels as a line of marks: `top` and above is the full block, each mark below it stands for `step` dB less, and
/// what is quieter than eight steps, or not there, is a dot.
pub fn chart(levels: &[Option<f64>], top: f64, step: f64) -> String {
    let mark = |level: &Option<f64>| match level.filter(|l| l.is_finite()).map(|level| ((top - level) / step).floor().max(0.0)) {
        Some(below) if below < 8.0 => MARKS[7 - below as usize],
        _ => '·',
    };
    levels.iter().map(mark).collect()
}

/// `-12.3`, and `silent` for next to nothing.
pub fn db(level: f64) -> String {
    // Adding zero makes a plain zero of -0.
    if level < -100.0 { "silent".to_owned() } else { format!("{:.1}", (level * 10.0).round() / 10.0 + 0.0) }
}

pub fn lufs(loudness: Option<f64>) -> String {
    loudness.map_or("silent".to_owned(), db)
}

/// `2:05.3`, or `0.35 s` below a minute.
pub fn time(seconds: f64) -> String {
    if seconds < 60.0 {
        return format!("{seconds:.2} s");
    }
    let tenths = (seconds * 10.0).round() as u64;
    format!("{}:{:02}.{}", tenths / 600, tenths % 600 / 10, tenths % 10)
}

/// A wave as lines of text: `rows` high, a mark for the loudest sample of each of the columns, growing up from the
/// ground. Loud means a full column.
pub fn wave(channels: &[Vec<f32>], columns: usize, rows: usize) -> Vec<String> {
    let frames = channels.iter().map(Vec::len).min().unwrap_or(0);
    let columns = columns.min(frames);
    let peak = |column: usize| {
        let range = column * frames / columns..((column + 1) * frames / columns).max(column * frames / columns + 1);
        channels.iter().flat_map(|channel| &channel[range.clone()]).fold(0.0f32, |peak, v| peak.max(v.abs())).min(1.0)
    };
    let heights: Vec<usize> = (0..columns).map(|column| (peak(column) * (rows * 8) as f32).ceil() as usize).collect();
    let line = |row: usize| heights.iter().map(move |height| match height.saturating_sub(row * 8) {
        0 if row == 0 => '·',
        0 => ' ',
        eighths => MARKS[eighths.min(8) - 1],
    });
    (0..rows).rev().map(|row| line(row).collect::<String>().trim_end().to_owned()).collect()
}

/// `a`, `a and b`, `a, b and c`.
pub fn list(words: &[String]) -> String {
    match words {
        [] => String::new(),
        [one] => one.clone(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_become_marks_from_dots_to_full_blocks() {
        let levels = [Some(-8.0), Some(-3.0), Some(-11.5), Some(-31.0), Some(-32.1), None, Some(f64::NAN)];
        assert_eq!(chart(&levels, -8.0, 3.0), "██▇▁···");
    }

    #[test]
    fn times_and_levels_read_well() {
        assert_eq!((time(0.351), time(59.0), time(125.34), time(119.97)), ("0.35 s".into(), "59.00 s".into(), "2:05.3".into(), "2:00.0".into()));
        assert_eq!((db(-12.34), db(-0.04), lufs(None)), ("-12.3".into(), "0.0".into(), "silent".into()));
        assert_eq!(list(&["a".into(), "b".into(), "c".into()]), "a, b and c");
    }

    #[test]
    fn a_wave_is_drawn_from_the_ground_up() {
        let channel = vec![vec![1.0, -1.0, 0.5, 0.5, 0.1, 0.0, 0.0, 0.0]];
        assert_eq!(wave(&channel, 4, 2), ["█", "██▂·"]);
        assert!(wave(&[], 40, 2).iter().all(String::is_empty));
        assert_eq!(wave(&[vec![0.5; 3]], 40, 1), ["▄▄▄"]);
    }
}
