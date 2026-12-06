//! Runtime handles. Image ids (types, procs, strings) live in `rustydream_image`.

/// An object owned by the [`crate::Host`].
#[derive(Clone, Copy, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct ObjId(pub u32);

/// A list in the [`crate::ListStore`].
#[derive(Clone, Copy, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct ListId(pub u32);
