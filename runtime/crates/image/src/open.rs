//! The one loader of a program: a saved image, or a `.dmb` (read through `from_dmb`).
//!
//! The boot path calls [`open`] with whatever the build produced. A file that starts with the image magic
//! is a [`ProgramImage`] saved by a producer (`dmbc compile --emit-image`, `rustydream image-from-dmb --out`);
//! anything else is read as a `.dmb` (and its sibling `.rsc` for resource names). A boot therefore needs no
//! `.dmb` when it has an emitted image.

use std::io::Read;
use std::path::Path;

use crate::from_dmb::{from_dmb, ImageError};
use crate::{ProgramImage, IMAGE_MAGIC};

/// Where an opened program came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// A saved image (`RDIMAGE\0`).
    Image,
    /// A `.dmb` read through `from_dmb`.
    Dmb,
}

/// True when `path` starts with the image magic.
pub fn is_image(path: &Path) -> Result<bool, ImageError> {
    let mut file = std::fs::File::open(path).map_err(|e| ImageError(format!("{}: {e}", path.display())))?;
    let mut magic = [0u8; 8];
    match file.read_exact(&mut magic) {
        Ok(()) => Ok(&magic == IMAGE_MAGIC),
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => Ok(false),
        Err(e) => Err(ImageError(format!("{}: {e}", path.display()))),
    }
}

/// Load the program at `path`, an image or a `.dmb`.
pub fn open(path: &Path) -> Result<(ProgramImage, Source), ImageError> {
    if is_image(path)? {
        let file = std::fs::File::open(path).map_err(|e| ImageError(format!("{}: {e}", path.display())))?;
        let image = ProgramImage::load(std::io::BufReader::with_capacity(1 << 20, file))
            .map_err(|e| ImageError(format!("{}: {e}", path.display())))?;
        Ok((image, Source::Image))
    } else {
        Ok((from_dmb(path)?, Source::Dmb))
    }
}
