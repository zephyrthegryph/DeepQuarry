//! `explore <game.dmb|img>`: boot the program and print every stage and every distinct runtime error site.
//! Environment: `BWORLD_PARAMS` (`a=b&c=d`, the world params), `BWORLD_TIMEOUT` (seconds of real time to run), `BWORLD_RSC` (the `.rsc`).
fn main() {
    let path = std::env::args().nth(1).unwrap();
    let opts = rustydream_bworld::boot::BootOptions {
        input: path.into(),
        world_params: std::env::var("BWORLD_PARAMS").ok(),
        stage_timeout_seconds: std::env::var("BWORLD_TIMEOUT").ok().and_then(|s| s.parse().ok()),
        ..Default::default()
    };
    if let Err(e) = rustydream_bworld::boot::run(&opts) {
        eprintln!("FAILED: {e}");
        std::process::exit(1);
    }
}
