//! Names: the image's string table plus strings made at run time.
//!
//! The image interns every string once. The world needs a few names the
//! program may never mention (`name`, `icon`, ...) and, once code runs, new
//! strings. `Names` finds the builtin names in the image table with one scan
//! and gives anything else an id past the end of the image table.

use std::collections::HashMap;
use std::sync::Arc;

use rustydream_image::{ProgramImage, StrId};

/// Builtin variable names the world fills from a type's dedicated fields.
pub const BUILTIN_NAMES: &[&str] = &[
    "name", "desc", "icon", "icon_state", "text", "maptext", "suffix", "dir", "opacity",
    "density", "luminosity", "gender", "mouse_opacity", "animate_movement", "mouse_drop_zone",
    "appearance_flags", "layer", "maptext_x", "maptext_y", "maptext_width", "maptext_height",
    "key", "sight", "see_in_dark", "see_invisible", "loc", "x", "y", "z", "contents", "type",
    "parent_type", "tag", "vars", "verbs", "New", "Del", "Destroy",
];

/// Ids of the builtin names, resolved once.
#[derive(Clone, Copy, Debug)]
pub struct Builtin {
    pub name: StrId,
    pub desc: StrId,
    pub icon: StrId,
    pub icon_state: StrId,
    pub text: StrId,
    pub maptext: StrId,
    pub suffix: StrId,
    pub dir: StrId,
    pub opacity: StrId,
    pub density: StrId,
    pub luminosity: StrId,
    pub gender: StrId,
    pub mouse_opacity: StrId,
    pub animate_movement: StrId,
    pub mouse_drop_zone: StrId,
    pub appearance_flags: StrId,
    pub layer: StrId,
    pub maptext_x: StrId,
    pub maptext_y: StrId,
    pub maptext_width: StrId,
    pub maptext_height: StrId,
    pub key: StrId,
    pub sight: StrId,
    pub see_in_dark: StrId,
    pub see_invisible: StrId,
    pub loc: StrId,
    pub x: StrId,
    pub y: StrId,
    pub z: StrId,
    pub contents: StrId,
    pub type_: StrId,
    pub parent_type: StrId,
    pub tag: StrId,
    pub vars: StrId,
    pub new: StrId,
    pub del: StrId,
    pub destroy: StrId,
}

/// The string table of a running world.
pub struct Names {
    image: Arc<ProgramImage>,
    /// Strings made after load; id = `image.strings.len() + index`.
    extra: Vec<Vec<u8>>,
    /// Content to id for the extra strings and, once built, the image strings.
    index: Option<HashMap<Vec<u8>, StrId>>,
    pub builtin: Builtin,
}

impl Names {
    pub fn new(image: Arc<ProgramImage>) -> Self {
        // One scan of the image table for the builtin names.
        let mut found: HashMap<&'static str, StrId> = HashMap::new();
        let wanted: HashMap<&[u8], &'static str> =
            BUILTIN_NAMES.iter().map(|n| (n.as_bytes(), *n)).collect();
        for (i, s) in image.strings.iter().enumerate() {
            if let Some(n) = wanted.get(s.as_slice()) {
                found.entry(n).or_insert(StrId(i as u32));
            }
        }
        let mut extra: Vec<Vec<u8>> = Vec::new();
        let base = image.strings.len() as u32;
        let mut get = |n: &'static str| -> StrId {
            if let Some(id) = found.get(n) {
                return *id;
            }
            let id = StrId(base + extra.len() as u32);
            extra.push(n.as_bytes().to_vec());
            found.insert(n, id);
            id
        };
        let builtin = Builtin {
            name: get("name"),
            desc: get("desc"),
            icon: get("icon"),
            icon_state: get("icon_state"),
            text: get("text"),
            maptext: get("maptext"),
            suffix: get("suffix"),
            dir: get("dir"),
            opacity: get("opacity"),
            density: get("density"),
            luminosity: get("luminosity"),
            gender: get("gender"),
            mouse_opacity: get("mouse_opacity"),
            animate_movement: get("animate_movement"),
            mouse_drop_zone: get("mouse_drop_zone"),
            appearance_flags: get("appearance_flags"),
            layer: get("layer"),
            maptext_x: get("maptext_x"),
            maptext_y: get("maptext_y"),
            maptext_width: get("maptext_width"),
            maptext_height: get("maptext_height"),
            key: get("key"),
            sight: get("sight"),
            see_in_dark: get("see_in_dark"),
            see_invisible: get("see_invisible"),
            loc: get("loc"),
            x: get("x"),
            y: get("y"),
            z: get("z"),
            contents: get("contents"),
            type_: get("type"),
            parent_type: get("parent_type"),
            tag: get("tag"),
            vars: get("vars"),
            new: get("New"),
            del: get("Del"),
            destroy: get("Destroy"),
        };
        Self { image, extra, index: None, builtin }
    }

    pub fn bytes(&self, id: StrId) -> &[u8] {
        let n = self.image.strings.len();
        if id.index() < n { &self.image.strings[id.index()] } else { &self.extra[id.index() - n] }
    }

    pub fn text(&self, id: StrId) -> String {
        String::from_utf8_lossy(self.bytes(id)).into_owned()
    }

    /// The id of `bytes`, adding a new string when the image has none equal to it.
    pub fn intern(&mut self, bytes: &[u8]) -> StrId {
        if self.index.is_none() {
            let mut map = HashMap::with_capacity(self.image.strings.len() + self.extra.len());
            for (i, s) in self.image.strings.iter().enumerate() {
                map.entry(s.clone()).or_insert(StrId(i as u32));
            }
            let base = self.image.strings.len();
            for (i, s) in self.extra.iter().enumerate() {
                map.entry(s.clone()).or_insert(StrId((base + i) as u32));
            }
            self.index = Some(map);
        }
        let index = self.index.as_mut().expect("built above");
        if let Some(id) = index.get(bytes) {
            return *id;
        }
        let id = StrId((self.image.strings.len() + self.extra.len()) as u32);
        self.extra.push(bytes.to_vec());
        index.insert(bytes.to_vec(), id);
        id
    }

    /// Number of strings made after load.
    pub fn runtime_strings(&self) -> usize {
        self.extra.len()
    }
}
