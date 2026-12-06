fn main() {
    let path = std::env::args().nth(1).unwrap();
    let opts = rustydream_bworld::boot::BootOptions { input: path.into(), ..Default::default() };
    if let Err(e) = rustydream_bworld::boot::run(&opts) {
        eprintln!("FAILED: {e}");
        std::process::exit(1);
    }
}
