//! `open` loads a saved image or a `.dmb` by what the file starts with.

use rustydream_image::open::{is_image, open, Source};
use rustydream_image::ProgramImage;

#[test]
fn a_saved_image_opens_as_an_image_and_a_dmb_as_a_dmb() {
    let dir = std::env::temp_dir().join(format!("rd-open-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let image_path = dir.join("empty.img");
    let image = ProgramImage::new();
    std::fs::write(&image_path, image.to_bytes()).unwrap();
    assert!(is_image(&image_path).unwrap());
    let (opened, source) = open(&image_path).unwrap();
    assert_eq!(source, Source::Image);
    assert!(opened == image);

    let fixtures = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures");
    let dmb = fixtures.join("byond-516/animation_image_owner_probe.dmb");
    assert!(!is_image(&dmb).unwrap());
    let (_, source) = open(&dmb).unwrap();
    assert_eq!(source, Source::Dmb);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_missing_file_is_an_error_naming_it() {
    let error = open(std::path::Path::new("definitely/not/here.dmb")).unwrap_err();
    assert!(error.0.contains("here.dmb"), "{error}");
}
