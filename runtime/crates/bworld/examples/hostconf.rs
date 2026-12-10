//! `hostconf build <out-dir> [corpus]` | `run <conf.dmb> <out.txt>`: a world-host conformance corpus (`runtime/conformance/host`, or
//! `sight`) on this world.
use std::path::Path;

fn main() {
    // The generated native bodies (`runtime/docs/aot.md`): `Runner::new` installs what is registered.
    #[cfg(feature = "aot")]
    rustydream_bworld::aot::register(rustydream_game_aot::world_entries);
    let a: Vec<String> = std::env::args().skip(1).collect();
    match a.first().map(String::as_str) {
        Some("build") => {
            let corpus = a.get(2).map_or("host", String::as_str);
            let dmb = rustydream_bvm::conformance::build(&rustydream_bvm::conformance::conformance_dir().join(corpus), Path::new(&a[1])).unwrap_or_else(|e| panic!("{e}"));
            println!("{}", dmb.display());
        }
        Some("run") => {
            let lines = rustydream_bworld::conformance::run_world(Path::new(&a[1])).unwrap_or_else(|e| panic!("{e}"));
            std::fs::write(&a[2], lines.join("\n") + "\n").unwrap();
        }
        _ => eprintln!("usage: hostconf build <out-dir> [host|sight] | run <conf.dmb> <out.txt>"),
    }
}
