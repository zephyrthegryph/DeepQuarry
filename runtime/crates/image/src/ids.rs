//! Image-local symbolic ids.
//!
//! An id is a dense index into one table of the [`crate::ProgramImage`]. It is
//! never a `.dmb` table offset: every table entry carries its own symbol (a
//! path, a name, a content hash), and a producer is free to number entries in
//! any order. Ids are only meaningful together with the image that issued them.

use serde::{Deserialize, Serialize};

macro_rules! image_id {
    ($(#[$meta:meta])* $name:ident) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
        pub struct $name(pub u32);
        impl $name {
            /// The table index this id names.
            pub fn index(self) -> usize {
                self.0 as usize
            }
        }
    };
}

image_id!(
    /// Index into [`crate::ProgramImage::strings`] (interned byte strings).
    StrId
);
image_id!(
    /// Index into [`crate::ProgramImage::types`].
    TypeId
);
image_id!(
    /// Index into [`crate::ProgramImage::procs`].
    ProcId
);
image_id!(
    /// Index into [`crate::ProgramImage::globals`]: one global (or static) variable.
    GlobalId
);
image_id!(
    /// Index into [`crate::ProgramImage::resources`].
    ResId
);
image_id!(
    /// Index into [`crate::ProgramImage::instances`].
    InstId
);
image_id!(
    /// Index into [`crate::MapGrid::contents`]: one shared per-cell content list.
    ContentsId
);
