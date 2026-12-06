//! `mkimg <game.dmb|img> <out.img>`: decode the program once and save it (loads in about 2 s instead of decoding the `.dmb`).
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let image = rustydream_bworld::boot::load_image(std::path::Path::new(&a[1])).unwrap();
    let out = std::io::BufWriter::new(std::fs::File::create(&a[2]).unwrap());
    image.save(out).unwrap();
}
