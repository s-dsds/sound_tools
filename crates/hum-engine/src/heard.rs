//! The beat that is heard while another one is made: what goes to the card waits in its buffer first.

/// The beat that is heard at the moment for which `beat` is worked out, `ahead` beats before it. `begun` is where the song was
/// told to play from, if that was only just now, and `round` the loop it goes round in.
pub(crate) fn heard(beat: f64, ahead: f64, begun: Option<f64>, round: Option<(f64, f64)>) -> f64 {
    let earlier = beat - ahead;
    match (begun, round) {
        // Whoever plays along from the first beat on is early for it, not late for what lies before.
        (Some(from), _) => earlier.max(from.min(beat)),
        (None, Some((start, end))) if (start..end).contains(&beat) && earlier < start => (earlier + end - start).max(start),
        _ => earlier.max(0.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_heard_is_as_much_earlier_as_the_buffer_is_long() {
        assert_eq!(heard(4.0, 0.25, None, None), 3.75);
        assert_eq!(heard(0.125, 0.25, None, None), 0.0);
        assert_eq!(heard(4.0, 0.0, None, Some((4.0, 8.0))), 4.0);
    }

    #[test]
    fn right_after_a_jump_of_the_loop_its_end_is_still_heard() {
        assert_eq!(heard(4.125, 0.25, None, Some((4.0, 8.0))), 7.875);
        assert_eq!(heard(5.0, 0.25, None, Some((4.0, 8.0))), 4.75);
        assert_eq!(heard(8.125, 0.25, None, Some((4.0, 8.0))), 7.875, "beyond the loop it does not go round");
        assert_eq!(heard(4.125, 9.0, None, Some((4.0, 8.0))), 4.0, "a loop shorter than the buffer");
    }

    #[test]
    fn nothing_was_heard_before_the_beat_from_which_the_song_was_started() {
        assert_eq!(heard(4.125, 0.25, Some(4.0), Some((4.0, 8.0))), 4.0);
        assert_eq!(heard(4.5, 0.25, Some(4.0), None), 4.25);
        assert_eq!(heard(1.0, 0.25, Some(6.0), None), 1.0, "it went round already");
    }
}
