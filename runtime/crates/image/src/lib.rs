//! `ProgramImage`: the program the BYOND-instruction runtime executes.
//!
//! Everything is symbolic. Types are named by path, procs by owner and name,
//! variables by name, strings by value, resources by content hash and path.
//! No field is a `.dmb` table offset: ids ([`ids`]) are indices into this
//! image's own tables, and each table entry carries the symbol that identifies
//! it. Instructions are BYOND's (opcode numbers and operand shapes of
//! `tools/dmb/src/opcodes.txt`, [`code`]).
//!
//! Two producers are planned: `from_dmb` (reads a linked `.dmb`) and
//! `from_units` (reads dmbc's pre-link symbolic units). Both fill this model;
//! see `runtime/docs/image.md`.
//!
//! Each field's rustdoc says where it comes from in the `.dmb` and what the
//! runtime uses it for.

pub mod canon;
pub mod code;
pub mod decode;
pub mod ids;
pub mod layout;
pub mod from_dmb;
pub mod model;
pub mod open;

use std::collections::HashMap;
use std::io::{Read, Write};

use serde::{Deserialize, Serialize};

pub use code::{Const, Insn, Operand, Value, VarRef};
pub use ids::{ContentsId, GlobalId, InstId, ProcId, ResId, StrId, TypeId};
pub use model::*;

impl ProgramImage {
    /// A hash of the program's stored data apart from its code: types, globals, map instances and strings, as encoded (aot-5:
    /// part of the program fingerprint a generated body with direct field sites is pinned to, `runtime/docs/aot.md`).
    pub fn data_fingerprint(&self) -> u64 {
        use std::hash::Hasher;
        let mut h = std::hash::DefaultHasher::new();
        for part in [
            bincode::serialize(&self.types).unwrap_or_default(),
            bincode::serialize(&self.globals).unwrap_or_default(),
            bincode::serialize(&self.instances).unwrap_or_default(),
            bincode::serialize(&self.strings).unwrap_or_default(),
        ] {
            h.write_usize(part.len());
            h.write(&part);
        }
        h.finish()
    }
}

/// Version of the image layout and of its binary encoding. Bumped on any
/// change to a serialized type; [`ProgramImage::load`] refuses other versions.
pub const IMAGE_VERSION: u32 = 1;

/// Magic bytes that start a saved image.
pub const IMAGE_MAGIC: &[u8; 8] = b"RDIMAGE\0";

/// A whole program.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct ProgramImage {
    /// Layout version this image was produced with ([`IMAGE_VERSION`]).
    pub version: u32,
    /// Compiler-level header settings (`.dmb` header lines and flag words).
    pub header: ImageHeader,
    /// Interned byte strings, unique by content. DM strings are raw bytes
    /// (formatting uses non-text control codes), not UTF-8. `.dmb`: the string
    /// table. Runtime: every name, text constant and format string.
    pub strings: Vec<Vec<u8>>,
    /// All types in `.dmb` class-table order (the order is observable through
    /// `typesof()`). `.dmb`: the class table (plus the mob table).
    pub types: Vec<TypeDef>,
    /// All procs. `.dmb`: the proc table, minus the reserved null slot.
    /// Generated procs (instance initializers, argument-expression procs, the
    /// global initializer) are included with [`ProcOwner::Generated`].
    pub procs: Vec<ProcDef>,
    /// Global and static variables. Runtime: the
    /// global variable store. Order is the producer's (from_dmb: footer order, then first use).
    pub globals: Vec<GlobalDef>,
    /// Cache resources the program references. `.dmb`: resource table.
    pub resources: Vec<ResourceDef>,
    /// Map-style instances ("pop" records): a type plus an initializer proc
    /// that applies that placement's variable overrides. `.dmb`: instance
    /// table. Runtime: world load creates map atoms from these.
    pub instances: Vec<Instance>,
    /// World settings. `.dmb`: world record.
    pub world: WorldSettings,
    /// The compiled map. `.dmb`: grid, content lists, map-object table.
    pub map: MapGrid,
}

/// A fatal problem loading a saved image.
#[derive(Debug)]
pub enum LoadError {
    /// The magic bytes are wrong: not an image file.
    BadMagic,
    /// The file was written with another [`IMAGE_VERSION`].
    Version { found: u32, expected: u32 },
    /// The body does not decode.
    Corrupt(String),
    /// A read failed.
    Io(std::io::Error),
}

impl std::fmt::Display for LoadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::BadMagic => write!(f, "not a ProgramImage file (bad magic)"),
            Self::Version { found, expected } => {
                write!(f, "image version {found}, this build reads {expected}")
            }
            Self::Corrupt(why) => write!(f, "corrupt image: {why}"),
            Self::Io(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for LoadError {}

impl ProgramImage {
    /// An empty image of the current version.
    pub fn new() -> Self {
        Self { version: IMAGE_VERSION, ..Self::default() }
    }

    /// The bytes of a string.
    pub fn string(&self, id: StrId) -> &[u8] {
        &self.strings[id.index()]
    }

    /// The string as text with invalid UTF-8 replaced (diagnostics only).
    pub fn text(&self, id: StrId) -> String {
        String::from_utf8_lossy(self.string(id)).into_owned()
    }

    /// Each global's key in a type inference table (`runtime/docs/type_inference.md` section 8), by global index: its name, or
    /// `<name>#<n>` when several globals share the name (the statics of several procs), n its ordinal among them in image order
    /// (as a proc row's ordinal). The table's writer and every reader key by it, so same-named globals keep their own rows.
    pub fn global_keys(&self) -> Vec<String> {
        let mut count: std::collections::HashMap<u32, u32> = std::collections::HashMap::new();
        for g in &self.globals {
            *count.entry(g.name.0).or_insert(0) += 1;
        }
        let mut seen: std::collections::HashMap<u32, u32> = std::collections::HashMap::new();
        self.globals
            .iter()
            .map(|g| {
                let name = self.text(g.name);
                if count[&g.name.0] == 1 {
                    return name;
                }
                let o = seen.entry(g.name.0).or_insert(0);
                let k = *o;
                *o += 1;
                format!("{name}#{k}")
            })
            .collect()
    }

    /// Total instruction count over all procs.
    pub fn instruction_count(&self) -> usize {
        self.procs.iter().map(|p| p.code.len()).sum()
    }

    /// Write the image: magic, version, then a bincode body.
    pub fn save(&self, mut out: impl Write) -> std::io::Result<()> {
        out.write_all(IMAGE_MAGIC)?;
        out.write_all(&self.version.to_le_bytes())?;
        bincode::serialize_into(&mut out, self).map_err(|e| std::io::Error::other(e.to_string()))
    }

    /// Read an image written by [`ProgramImage::save`].
    pub fn load(mut input: impl Read) -> Result<Self, LoadError> {
        let mut magic = [0u8; 8];
        input.read_exact(&mut magic).map_err(LoadError::Io)?;
        if &magic != IMAGE_MAGIC {
            return Err(LoadError::BadMagic);
        }
        let mut version = [0u8; 4];
        input.read_exact(&mut version).map_err(LoadError::Io)?;
        let found = u32::from_le_bytes(version);
        if found != IMAGE_VERSION {
            return Err(LoadError::Version { found, expected: IMAGE_VERSION });
        }
        let image: Self =
            bincode::deserialize_from(input).map_err(|e| LoadError::Corrupt(e.to_string()))?;
        if image.version != found {
            return Err(LoadError::Corrupt("body version differs from header".into()));
        }
        Ok(image)
    }

    /// [`ProgramImage::save`] into a vector.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::new();
        self.save(&mut bytes).expect("writing to a vector cannot fail");
        bytes
    }

    /// [`ProgramImage::load`] from a slice.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, LoadError> {
        Self::load(bytes)
    }
}

/// Interns byte strings into [`ProgramImage::strings`]. Producers use it so
/// equal strings share one [`StrId`].
#[derive(Debug, Default)]
pub struct StringInterner {
    strings: Vec<Vec<u8>>,
    index: HashMap<Vec<u8>, StrId>,
}

impl StringInterner {
    /// An empty interner.
    pub fn new() -> Self {
        Self::default()
    }

    /// The id of `bytes`, adding it on first use.
    pub fn intern(&mut self, bytes: &[u8]) -> StrId {
        if let Some(&id) = self.index.get(bytes) {
            return id;
        }
        let id = StrId(u32::try_from(self.strings.len()).expect("string table exceeds u32"));
        self.strings.push(bytes.to_vec());
        self.index.insert(bytes.to_vec(), id);
        id
    }

    /// Hand the table to an image.
    /// Continue interning on an existing table (`strings` must hold no equal pair).
    pub fn from_strings(strings: Vec<Vec<u8>>) -> Self {
        let index = strings
            .iter()
            .enumerate()
            .map(|(i, s)| (s.clone(), StrId(i as u32)))
            .collect();
        Self { strings, index }
    }

    pub fn finish(self) -> Vec<Vec<u8>> {
        self.strings
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> ProgramImage {
        let mut strings = StringInterner::new();
        let obj = strings.intern(b"/obj");
        assert_eq!(obj, strings.intern(b"/obj"));
        let hello = strings.intern(b"hello \xff\x01");
        let mut image = ProgramImage::new();
        image.types.push(TypeDef { path: obj, ..TypeDef::default() });
        image.procs.push(ProcDef {
            owner: ProcOwner::Type(TypeId(0)),
            is_verb: false,
            path: None,
            name: Some(obj),
            desc: None,
            category: None,
            src_kind: 0,
            src_param: 255,
            flags_compact: 4,
            flags_extended: None,
            params: vec![],
            locals: vec![LocalDef { name: obj, default: Const::Null }],
            source: None,
            code: vec![
                Insn {
                    opcode: 0x60,
                    operands: vec![Operand::Value(Value::new(Const::Str(hello)))],
                },
                Insn { opcode: 0xf, operands: vec![Operand::Target(2)] },
                Insn { opcode: 0x12, operands: vec![] },
            ],
        });
        image.strings = strings.finish();
        image
    }

    #[test]
    fn save_load_round_trips() {
        let image = sample();
        let bytes = image.to_bytes();
        assert_eq!(ProgramImage::from_bytes(&bytes).unwrap(), image);
    }

    #[test]
    fn bad_magic_and_version_are_refused() {
        let mut bytes = sample().to_bytes();
        let mut wrong = bytes.clone();
        wrong[0] = b'X';
        assert!(matches!(ProgramImage::from_bytes(&wrong), Err(LoadError::BadMagic)));
        bytes[8] = 99;
        assert!(matches!(
            ProgramImage::from_bytes(&bytes),
            Err(LoadError::Version { found: 99, .. })
        ));
    }

    #[test]
    fn strings_resolve() {
        let image = sample();
        assert_eq!(image.string(StrId(0)), b"/obj");
        assert_eq!(image.instruction_count(), 3);
    }
}
