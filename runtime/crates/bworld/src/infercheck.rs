//! The test-only store check of the type inference (`runtime/docs/type_inference.md` section 9). With the `infer-check`
//! feature and `BVM_INFER_CHECK=<image>` set, `Runner::new` installs type-infer's checker, and [`finish`] writes the
//! violations to `BVM_INFER_CHECK_OUT` (default `infer-check.tsv`). With `BVM_INFER_CHECK_TABLE=<table>` the checker checks
//! that table (`type-infer --table`, what the generator reads) instead of solving the image in process. Without the feature both are no-ops: a normal or
//! production build checks nothing.

/// Install the checker when the feature is on and `BVM_INFER_CHECK` names the image.
#[cfg(feature = "infer-check")]
pub fn install() {
    let Some(path) = std::env::var_os("BVM_INFER_CHECK") else { return };
    let out = std::env::var_os("BVM_INFER_CHECK_OUT").map(std::path::PathBuf::from).unwrap_or_else(|| "infer-check.tsv".into());
    match rustydream_image::open::open(std::path::Path::new(&path)) {
        Ok((image, _)) => {
            let image: &'static rustydream_image::ProgramImage = Box::leak(Box::new(image));
            rustydream_bvm::infercheck::install(Box::new(rustydream_type_infer::check::Checker::new(image, out)));
        }
        Err(e) => eprintln!("[infer-check] {}: {e}", std::path::Path::new(&path).display()),
    }
}

#[cfg(not(feature = "infer-check"))]
pub fn install() {}

/// Write the check's findings (no-op without the feature or without an installed check).
#[cfg(feature = "infer-check")]
pub fn finish() {
    rustydream_bvm::infercheck::finish();
}

#[cfg(not(feature = "infer-check"))]
pub fn finish() {}
