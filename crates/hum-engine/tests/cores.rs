//! More threads make the same sound. Alone in its file: it changes the environment, which is that of the whole process.

mod common;

use common::*;

#[test]
fn a_song_with_plugins_side_by_side_is_the_same_to_the_last_bit_with_one_thread_and_with_four() {
    let mut engine = engine();
    let song = side_by_side(&mut engine, 1);

    std::env::remove_var("HUM_THREADS");
    let alone = hear(&mut engine, &everything(&song));
    assert!(peak(&alone[0]) > 0.01 && alone[0].len() > 3 * RATE as usize);
    // With 1 it says whether a second render is the same at all; the others, whether more threads change it.
    for threads in ["1", "4"] {
        std::env::set_var("HUM_THREADS", threads);
        let shared = hear(&mut engine, &everything(&song));
        for (a, b) in alone.iter().zip(&shared) {
            let differs = (0..a.len()).find(|at| a[*at].to_bits() != b[*at].to_bits());
            assert_eq!(differs, None, "with HUM_THREADS={threads}: the first frame that differs, of {}", a.len());
        }
    }
    std::env::remove_var("HUM_THREADS");
}
