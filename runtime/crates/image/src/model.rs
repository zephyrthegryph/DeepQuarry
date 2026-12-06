//! The tables of a [`crate::ProgramImage`]: types, procs, globals, resources,
//! instances, world settings and the map.
//!
//! Each field's rustdoc says where it comes from in the `.dmb` and what the
//! runtime uses it for.

use serde::{Deserialize, Serialize};

use crate::code::{Const, Insn};
use crate::ids::{ContentsId, InstId, ProcId, ResId, StrId, TypeId};

/// The `.dmb` header: compiler version lines and flag words.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct ImageHeader {
    /// `#!` executor prefix line, if any. Provenance only.
    pub executor_line: Option<Vec<u8>>,
    /// First header text line (the BYOND version banner). Provenance only.
    pub version_line: Vec<u8>,
    /// Second header text line (minimum client compatibility). Runtime: the
    /// compatibility version selects version-gated behaviour.
    pub compatibility_line: Vec<u8>,
    /// Compiler flag word: `0x2` loop checks disabled, `0x20` sleep offline,
    /// `0x400` verb panel hidden, `0x2000` hidden from hub, `0x8000` hub
    /// auth disabled, `0x20000` debug markers, `0x40000000` 32-bit ids, ...
    /// (see `tools/dmb/FORMAT.md`). Runtime: world/client defaults.
    pub flags: u32,
    /// Second flag word (movement mode, client MouseMove/MouseWheel bits).
    pub extended_flags: Option<u32>,
}

/// One type (`.dmb` class record).
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct TypeDef {
    /// Full path, e.g. `/obj/machinery/foo`. `.dmb`: class `initial_ids[0]`.
    /// Runtime: `type`, `typesof()`, path lookups.
    pub path: StrId,
    /// Parent type. `.dmb`: `initial_ids[1]`. Runtime: inheritance and
    /// `istype()`. `None` only for the roots.
    pub parent: Option<TypeId>,
    /// Builtin `name` default. `.dmb`: `initial_ids[2]`.
    pub name: Option<StrId>,
    /// Builtin `desc` default. `.dmb`: `initial_ids[3]`.
    pub desc: Option<StrId>,
    /// Builtin `icon` default. `.dmb`: `initial_ids[4]` (resource table).
    pub icon: Option<ResId>,
    /// Builtin `icon_state` default. `.dmb`: `initial_ids[5]`.
    pub icon_state: Option<StrId>,
    /// Builtin `text` default. `.dmb`: class `text`.
    pub text: Option<StrId>,
    /// Builtin `maptext` default. `.dmb`: class `maptext`.
    pub maptext: Option<StrId>,
    /// `maptext_x/y/width/height`. `.dmb`: class `maptext_geometry`.
    pub maptext_geometry: [u16; 4],
    /// Builtin `suffix` default. `.dmb`: class `suffix`.
    pub suffix: Option<StrId>,
    /// Builtin `dir` default (2 = SOUTH when unset). `.dmb`: class `direction`.
    pub dir: u8,
    /// Native interface discriminator (1 ordinary, 15 native with extension).
    /// `.dmb`: class `interface`.
    pub interface: u8,
    /// Native interface code when `interface == 15` (65 `/image`, 545
    /// `/sound`, 769 `/icon`, 1025 `/matrix`, ...). `.dmb`: `extended_interface`.
    pub interface_ext: Option<u32>,
    /// Packed builtin flags: opacity, density, visibility, luminosity, gender,
    /// mouse opacity, animate_movement, mouse-handler presence, appearance
    /// flags (bits 21+). `.dmb`: class `flags`. Runtime: atom defaults.
    pub flags: u64,
    /// Packed `layer` default. `.dmb`: class `layer_bits`.
    pub layer_bits: u32,
    /// `transform_flag` byte as stored. `.dmb`: class `transform_flag`.
    pub transform_flag: u8,
    /// Default `transform` matrix (six float bit patterns). `.dmb`: `transform`.
    pub transform: Option<[u32; 6]>,
    /// `color_matrix_flag` byte as stored. `.dmb`: class `color_matrix_flag`.
    pub color_matrix_flag: u8,
    /// Default `color` matrix (twenty float bit patterns). `.dmb`: `color_matrix`.
    pub color_matrix: Option<[u32; 20]>,
    /// Procs this type defines or overrides, in definition order. `.dmb`:
    /// class proc list. Runtime: proc lookup by name up the parent chain.
    pub procs: Vec<ProcId>,
    /// Verbs this type defines or overrides. `.dmb`: class verb list.
    pub verbs: Vec<ProcId>,
    /// Generated initializer that builds this type's non-constant variable
    /// defaults (lists, `new` expressions). `.dmb`: class `lists_and_procs[2]`.
    /// Runtime: run on instance creation before `New()`.
    pub initializer: Option<ProcId>,
    /// Variables this type itself declares, with flags. `.dmb`: class
    /// declaring-variable list. Runtime: the instance variable layout.
    pub var_decls: Vec<VarDecl>,
    /// Defaults this type assigns to variables (declared here or inherited):
    /// `(variable name, value)`. `.dmb`: class initialized-variable list.
    pub var_defaults: Vec<(StrId, Const)>,
    /// Defaults for builtin variables that have no dedicated field above
    /// (`glide_size`, `plane`, ...). `.dmb`: class overriding list.
    pub builtin_overrides: Vec<(StrId, Const)>,
    /// Mob-table data when this type is a mob type. `.dmb`: mob record.
    pub mob: Option<MobInfo>,
}

/// A variable declared by a type.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct VarDecl {
    /// Variable name. `.dmb`: variable record `name`.
    pub name: StrId,
    /// Declaration flags: 1 global, 2 const, 4 tmp. `.dmb`: declaration pair flag.
    pub flags: u32,
    /// The declared default. `.dmb`: variable record `(kind, value)`.
    pub default: Const,
}

/// Mob-only record data.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct MobInfo {
    /// Default `key`. `.dmb`: mob record `key`.
    pub key: Option<StrId>,
    /// `sight` mask low byte (`0x80` = extended record follows). `.dmb`: `sight`.
    pub sight: u8,
    /// Extended `(sight mask, see_in_dark, see_invisible)`. `.dmb`: `extended_sight`.
    pub extended_sight: Option<(u32, u8, u8)>,
}

/// Where a proc lives.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum ProcOwner {
    /// A global proc (listed by the world proc list).
    Global,
    /// A proc of a type.
    Type(TypeId),
    /// Not listed anywhere: a generated proc (initializer, instance
    /// initializer, argument-expression proc, global initializer).
    Generated,
}

/// A proc or verb.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ProcDef {
    /// Where it is listed. `.dmb`: derived from the class/world proc and verb lists.
    pub owner: ProcOwner,
    /// True for a verb (listed in a verb list). `.dmb`: derived.
    pub is_verb: bool,
    /// Full path including owner, e.g. `/obj/foo/bar`; `None` for generated
    /// procs. `.dmb`: proc `strings[0]`. Several procs can share one path
    /// (overrides): the owner tells them apart.
    pub path: Option<StrId>,
    /// Display name. `.dmb`: proc `strings[1]`. Runtime: proc name lookup.
    pub name: Option<StrId>,
    /// Verb description (`set desc`). `.dmb`: `strings[2]`.
    pub desc: Option<StrId>,
    /// Verb category. `.dmb`: `strings[3]`.
    pub category: Option<StrId>,
    /// `set src` form (0 default, 1 in view, 2 in oview, 3 = usr.loc, 5 in
    /// range, 8 in usr, 32 = usr). `.dmb`: `source_kind`.
    pub src_kind: u8,
    /// Radius byte of `set src`. `.dmb`: `source_parameter`.
    pub src_param: u8,
    /// Compact flag byte exactly as stored. `.dmb`: `flags`.
    pub flags_compact: u8,
    /// Extended `(flag word, invisibility level)` when present. `.dmb`:
    /// `extended_flags`. Flags: `0x1` hidden, `0x4` waitfor, `0x100`
    /// background, `0x200` instant, ... Runtime: scheduling and verb listing.
    pub flags_extended: Option<(u32, u8)>,
    /// Parameters in declaration order. `.dmb`: the proc's argument list.
    pub params: Vec<ParamDef>,
    /// Locals in slot order (`VarRef::Local` indexes this). `.dmb`: the
    /// proc's locals list (VarIDs resolved to name and default).
    pub locals: Vec<LocalDef>,
    /// First debug source marker seen in the code, if the world was compiled
    /// with debug info. `.dmb`: `DbgFile`/`DbgLine` instructions.
    pub source: Option<SourceLoc>,
    /// The code. `.dmb`: the proc's code list, decoded.
    pub code: Vec<Insn>,
}

/// A source location from a debug marker.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct SourceLoc {
    /// File name (`DbgFile` operand).
    pub file: StrId,
    /// Line (`DbgLine` operand).
    pub line: u32,
}

/// A proc parameter.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ParamDef {
    /// Name. `.dmb`: the argument's variable record name.
    pub name: StrId,
    /// Declared default. `.dmb`: variable record `(kind, value)`.
    pub default: Const,
    /// `as` type mask (`MOB=1 OBJ=2 TEXT=4 NUM=8 FILE=16 TURF=32 NULL=128
    /// AREA=256 ICON=512 SOUND=1024 MESSAGE=2048 ANYTHING=4096`). `.dmb`:
    /// argument `type_flags`. Runtime: verb argument prompts.
    pub type_flags: u32,
    /// Packed `in` source (low byte kind, next byte radius or expression
    /// index). `.dmb`: argument `value_source`.
    pub value_source: u32,
    /// For `in <expression>` (kind `0x40`), the generated proc that builds the
    /// list. `.dmb`: proc-reference table entry the source indexes.
    pub source_proc: Option<ProcId>,
}

/// A proc local.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct LocalDef {
    /// Name. `.dmb`: variable record `name`.
    pub name: StrId,
    /// Initial value. `.dmb`: variable record `(kind, value)`.
    pub default: Const,
}

/// A global or static variable.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct GlobalDef {
    /// Name (static locals share names with other statics; the id tells them
    /// apart). `.dmb`: variable record `name`.
    pub name: StrId,
    /// Footer flags: 1 global, 2 const; 0 when the footer does not list it
    /// (a static local). `.dmb`: variable footer.
    pub flags: u32,
    /// Initial constant; `Const::Hidden` when the global initializer proc
    /// builds it. `.dmb`: variable record `(kind, value)`.
    pub default: Const,
}

/// A cache resource.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ResourceDef {
    /// Content id (the `.rsc` NQCRC of the bytes). `.dmb`: resource table `id`.
    pub id: u32,
    /// Resource kind (0 generic, 1 midi/tracker, 2 sound, 3 dmi, 6 png, 13 gif,
    /// 14 font). `.dmb`: resource table `kind`.
    pub kind: u8,
    /// File path as authored, when the `.rsc` was supplied. `.rsc`: the named
    /// entry with this id and kind. Runtime: loading the bytes, `fcopy_rsc`.
    pub path: Option<StrId>,
}

/// A map instance ("pop" record).
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Instance {
    /// The value tag of the placed thing (8 mob, 9 movable, 10 atom, 11 area
    /// ...). `.dmb`: instance `kind`.
    pub kind: u8,
    /// The type placed. `.dmb`: instance `class` (through the mob table for a mob).
    pub ty: TypeId,
    /// Proc that applies this placement's variable overrides to the new atom.
    /// `.dmb`: instance `initializer`. Runtime: run right after creation.
    pub init: Option<ProcId>,
}

/// World settings and the global entry points.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct WorldSettings {
    /// `world.mob`. `.dmb`: world `ids[0]` (mob table, resolved to the class).
    pub default_mob: Option<TypeId>,
    /// `world.turf`. `.dmb`: `ids[1]`.
    pub default_turf: Option<TypeId>,
    /// `world.area`. `.dmb`: `ids[2]`.
    pub default_area: Option<TypeId>,
    /// Global procs. `.dmb`: world proc list `ids[3]`.
    pub global_procs: Vec<ProcId>,
    /// The proc that runs every global and static initializer, in order, once
    /// at world creation, before `world/New()`. `.dmb`: `ids[4]`.
    pub global_init: Option<ProcId>,
    /// `world.domain`. `.dmb`: `ids[5]`.
    pub domain: Option<StrId>,
    /// `world.name`. `.dmb`: `ids[6]`.
    pub name: Option<StrId>,
    /// `world.tick_lag` in milliseconds as stored. `.dmb`: `tick_lag`.
    /// The runtime derives `world.fps` from it.
    pub tick_lag_ms: u32,
    /// `/client` type override. `.dmb`: world `client`.
    pub client_type: Option<TypeId>,
    /// `/image` type override. `.dmb`: world `image`.
    pub image_type: Option<TypeId>,
    /// Initial `/savefile/byond_version`. `.dmb`: `savefile_byond_version`.
    pub savefile_byond_version: u32,
    /// Client default `eye` byte. `.dmb`: `eye`.
    pub eye: u8,
    /// Client default `dir` byte. `.dmb`: `direction`.
    pub direction: u8,
    /// Client `control_freak` word. `.dmb`: `control`.
    pub control: u16,
    /// Authored `client/Import` presence byte. `.dmb`: `unknown_byte`.
    pub import_handler: u8,
    /// Client script text. `.dmb`: `client_script`.
    pub client_script: Option<StrId>,
    /// Client script files. `.dmb`: `client_script_files` (resource table).
    pub client_script_files: Vec<ResId>,
    /// Packed `world.view` (radius, or width and height bytes). `.dmb`:
    /// `view_dimensions`.
    pub view_dimensions: u16,
    /// Hub password. `.dmb`: `hub_password`.
    pub hub_password: Option<StrId>,
    /// Server name. `.dmb`: `server_name`.
    pub server_name: Option<StrId>,
    /// `world.hub` number as stored. `.dmb`: `hub_number`.
    pub hub_number: u32,
    /// `world.version`. `.dmb`: `version`.
    pub version: u32,
    /// `world.cache_lifespan`. `.dmb`: `cache_lifespan`.
    pub cache_lifespan: u16,
    /// `client.command_text`. `.dmb`: `command_ids[0]`.
    pub command_text: Option<StrId>,
    /// `client.command_prompt`. `.dmb`: `command_ids[1]`.
    pub command_prompt: Option<StrId>,
    /// `world.hub`. `.dmb`: `hub_channel_skin[0]`.
    pub hub: Option<StrId>,
    /// `world.hub_channel`. `.dmb`: `hub_channel_skin[1]`.
    pub channel: Option<StrId>,
    /// The interface (skin, `.dmf`) resource, if the program names one.
    /// `.dmb`: `hub_channel_skin[2]`. The skin text itself is in the `.rsc`.
    pub skin: Option<ResId>,
    /// `(icon width, icon height, map format)`. `.dmb`: `icon_dimensions_format`.
    pub icon_dimensions_format: [u16; 3],
}

/// The compiled map: a run-length grid of cells plus objects placed on cells.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct MapGrid {
    /// `(x, y, z)` size. `.dmb`: grid dimensions. Cells run x fastest, then y, then z.
    pub dimensions: [u16; 3],
    /// Cell runs in order; each is `copies` identical consecutive cells.
    /// `.dmb`: grid runs.
    pub runs: Vec<GridRun>,
    /// Shared content lists the runs point at. `.dmb`: the list rows grid
    /// runs reference. Runtime: atoms that start inside the cell.
    pub contents: Vec<Vec<InstId>>,
    /// Extra objects placed on cells, in order, each at a cell delta from the
    /// previous one. `.dmb`: map-object table.
    pub objects: Vec<MapObject>,
}

/// A run of identical cells.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct GridRun {
    /// The turf instance. `.dmb`: run `turf`.
    pub turf: Option<InstId>,
    /// The area instance. `.dmb`: run `area`.
    pub area: Option<InstId>,
    /// Instances inside each cell. `.dmb`: run `contents` list.
    pub contents: Option<ContentsId>,
    /// Number of consecutive cells (1..=255). `.dmb`: run length byte.
    pub copies: u8,
}

/// An object placed on a cell.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct MapObject {
    /// Cells to advance from the previous object's cell. `.dmb`: `offset`.
    pub cell_delta: u16,
    /// The instance placed. `.dmb`: `instance`.
    pub instance: InstId,
}
