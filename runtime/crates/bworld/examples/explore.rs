//! `explore <game.dmb|img>`: boot the program and print every stage and every distinct runtime error site.
//! Environment: `BWORLD_PARAMS` (`a=b&c=d`, the world params), `BWORLD_TIMEOUT` (seconds of real time to run; 600 at most, the default), `BWORLD_MAX_TICK` (stop when world.time passes it), `BWORLD_RSC` (the `.rsc`).
fn main() {
    let path = std::env::args().nth(1).unwrap();
    let opts = rustydream_bworld::boot::BootOptions {
        input: path.into(),
        world_params: std::env::var("BWORLD_PARAMS").ok(),
        max_tick: std::env::var("BWORLD_MAX_TICK").ok().and_then(|s| s.parse().ok()),
        stage_timeout_seconds: std::env::var("BWORLD_TIMEOUT").ok().and_then(|s| s.parse().ok()),
        ..Default::default()
    };
    if let Err(e) = rustydream_bworld::boot::run(&opts) {
        eprintln!("FAILED: {e}");
        std::process::exit(1);
    }
}
