//! Tries to decode each file given and prints what happened. For diagnosing load failures.
fn main() {
    for path in std::env::args().skip(1) {
        match scratch_engine::loader::load(std::path::Path::new(&path)) {
            Ok(s) => println!("ok    {:>7.1} s  {} ch  {:>6} Hz  {path}", s.duration(), s.channels().len(), s.sample_rate()),
            Err(e) => println!("FAIL  {e}  {path}"),
        }
    }
}
