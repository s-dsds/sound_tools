fn main() -> std::process::ExitCode {
    hum::main(std::env::args_os().skip(1).collect())
}
