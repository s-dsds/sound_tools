//! How many threads make the sound of the machines.

/// Without `HUM_THREADS`: the audio thread alone. Whoever raises this has compared whole songs before.
pub(crate) const THREADS: usize = 1;

/// More than this does not make a song any faster.
const MOST_BY_ITSELF: usize = 4;

/// What `HUM_THREADS` says, a number or `auto`; if it says nothing that can be read, [`THREADS`].
pub(crate) fn threads() -> usize {
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    asked(std::env::var("HUM_THREADS").ok().as_deref(), cores)
}

/// `auto` is half of what the machine has, but four at most and one at least.
fn asked(said: Option<&str>, cores: usize) -> usize {
    match said.map(str::trim) {
        Some("auto") => (cores / 2).clamp(1, MOST_BY_ITSELF),
        Some(number) => number.parse().map_or(THREADS, |threads: usize| threads.max(1)),
        None => THREADS,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_a_word_it_is_the_one_number_that_says_the_default() {
        assert_eq!(asked(None, 12), THREADS);
        assert_eq!(asked(Some(""), 12), THREADS);
        assert_eq!(asked(Some("many"), 12), THREADS);
        assert_eq!(asked(Some("-2"), 12), THREADS);
    }

    #[test]
    fn a_number_is_taken_as_it_is_but_never_less_than_one() {
        assert_eq!([asked(Some("1"), 12), asked(Some(" 3 "), 12), asked(Some("16"), 2)], [1, 3, 16]);
        assert_eq!(asked(Some("0"), 12), 1);
    }

    #[test]
    fn auto_is_half_of_the_machine_up_to_four_and_never_less_than_one() {
        let auto = |cores| asked(Some("auto"), cores);
        assert_eq!([auto(1), auto(2), auto(3), auto(4), auto(6), auto(8), auto(12), auto(64)], [1, 1, 1, 2, 3, 4, 4, 4]);
    }
}
