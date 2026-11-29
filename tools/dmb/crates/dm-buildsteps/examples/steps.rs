//! `cargo run -p dm-buildsteps --example steps -- <step> ...`: the steps without building the whole compiler (development and
//! the parity tests; the build tool runs `dmbc steps`).
fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("steps") {
        args.remove(0);
    }
    std::process::exit(dm_buildsteps::cli::main(&args));
}
