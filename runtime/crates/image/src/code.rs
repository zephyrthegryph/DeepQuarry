//! Constants, variable accessors and instructions.
//!
//! Opcode numbers are exactly BYOND's (`tools/dmb/src/opcodes.txt`). The operand
//! shapes mirror `byond_dmb::bytecode::Operand`, `byond_dmb::operands::Value`
//! and `byond_dmb::operands::Variable`, with every table index replaced by an
//! image id and every word-offset branch target replaced by an instruction
//! index into the same procedure's [`Insn`] vector.

use serde::{Deserialize, Serialize};

use crate::ids::{GlobalId, InstId, ProcId, ResId, StrId, TypeId};

/// A constant: what a BYOND tagged value (`byond_dmb::operands::Value` tag
/// plus 24-bit payload, or a variable record's `(kind, value)` pair) means,
/// with the payload resolved to a symbol.
///
/// The tag numbers quoted below are the `.dmb` value tags.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum Const {
    /// Tag 0, `null`.
    Null,
    /// Tag 42. The IEEE-754 single-precision bit pattern (BYOND numbers are
    /// 32-bit floats). The runtime uses `f32::from_bits`.
    Number(u32),
    /// Tag 6, a string constant (payload: string table).
    Str(StrId),
    /// Tag 12, a cache resource (payload: resource table), e.g. an icon or sound.
    Resource(ResId),
    /// A type path value. `tag` is the `.dmb` tag that selects the root
    /// category: 8 mob, 9 movable, 10 atom, 11 area, 32 datum, 36 savefile,
    /// 39 file, 40 list, 59 client, 63 image, 89 builtin path (`/alist`,
    /// `/vector`, `/callee`). The payload names a type. A mob path (8) names
    /// its mob-table class in the `.dmb`; here it is the class itself.
    Type { tag: u8, ty: TypeId },
    /// A native primitive type with no class row (`/list` tag 40, `/savefile`
    /// tag 36, `/file` tag 39, `/client` tag 59): the tag with payload 0.
    Primitive(u8),
    /// Tag 38, a proc path value (`/proc/foo` as a value).
    Proc(ProcId),
    /// Tag 41, a map-style instance of a type (type plus an initializer proc
    /// that applies variable overrides), see [`crate::Instance`].
    Instance(InstId),
    /// Tag 62, a value built at runtime by the owner's initializer proc. The
    /// token only identifies equal initializer expressions (`initial()` copies
    /// it, equality compares it); it is not an object identity.
    Hidden(u32),
    /// Tag 82, the global `vars` list. The payload is kept as the `.dmb` has it.
    GlobalVars(u32),
}

/// A constant operand of an instruction: a [`Const`] plus the high bits of
/// the two wire words that the `.dmb` keeps verbatim (zero in everything
/// observed). The runtime ignores the high bits; the linker back to `.dmb`
/// words and the round-trip check use them for exactness.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Value {
    /// The constant.
    pub constant: Const,
    /// `tag_word >> 16` of the wire value.
    pub tag_hi: u16,
    /// `data_word >> 16` of the wire value (always zero for a number, whose
    /// data word carries half of the float).
    pub data_hi: u16,
}

impl Value {
    /// A value with no high bits.
    pub fn new(constant: Const) -> Self {
        Self { constant, tag_hi: 0, data_hi: 0 }
    }
}

/// A variable accessor (BYOND's compound `v` operand), mirroring
/// `byond_dmb::operands::Variable`.
///
/// `Cache` and `SetCache` are BYOND's receiver register: `SetCache(a, b)`
/// evaluates `a`, makes it the cache, then `b` reads from it (`a.b`).
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum VarRef {
    /// A named member of the receiver (`.dmb`: a string id below `0xffcd`
    /// or above `0xfff1`). Instance vars, builtin vars (`name`, `icon`...).
    Field(StrId),
    /// `usr`.
    Usr,
    /// `src`.
    Src,
    /// `args`.
    Args,
    /// `.` (the proc's return slot).
    Dot,
    /// The receiver register itself.
    Cache,
    /// The key of the current associative-list iteration.
    CacheKey,
    /// The index of the current list iteration.
    CacheIndex,
    /// `world`.
    World,
    /// `caller`.
    Caller,
    /// `callee`.
    Callee,
    /// The null reference (reads null, discards writes).
    Null,
    /// Parameter `n` of the running proc (index into [`crate::ProcDef::params`]).
    Arg(u32),
    /// Local `n` of the running proc (index into [`crate::ProcDef::locals`]).
    Local(u32),
    /// A global or static variable.
    Global(GlobalId),
    /// `a.b` where the receiver is the value of `a` ([`VarRef::SetCache`]).
    SetCache(Box<VarRef>, Box<VarRef>),
    /// `initial(x)`.
    Initial(Box<VarRef>),
    /// `issaved(x)`.
    IsSaved(Box<VarRef>),
    /// A proc looked up by name on the receiver at run time.
    DynamicProc(StrId),
    /// A verb looked up by name on the receiver at run time.
    DynamicVerb(StrId),
    /// A proc named statically by id (`.dmb`: a ProcID).
    StaticProc(ProcId),
    /// A verb named statically by id.
    StaticVerb(ProcId),
}

/// One operand of an instruction. Which variants an opcode takes is given by
/// its shape string in `opcodes.txt` (`u` word, `v` variable, `V` value,
/// `S`/`P`/`R`/`Q` case tables); a `u` word is [`Operand::Target`] when it is
/// the branch destination of a branch opcode, [`Operand::Str`] for the string
/// words of `Format`, `OutputFormat` and `DbgFile`, [`Operand::Proc`] for the
/// proc word of `CallGlob` and `CallGlobalArgList`, otherwise [`Operand::Word`].
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum Operand {
    /// A scalar word: an argument count, a mode, a filter mask, a source line.
    Word(u32),
    /// A string word (`Format`'s format string, `DbgFile`'s file name).
    Str(StrId),
    /// A proc word (`CallGlob`, `CallGlobalArgList`).
    Proc(ProcId),
    /// A branch destination: an index into the same procedure's `code`
    /// (`code.len()` means falling off the end).
    Target(u32),
    /// A constant (`V`).
    Value(Value),
    /// A variable accessor (`v`).
    Var(VarRef),
    /// `Switch` (`S`): `(value, target)` cases then the default target.
    Switch { cases: Vec<(Value, u32)>, default: u32 },
    /// Probability switch (`P`): `(cumulative threshold, target)` then the default.
    PickSwitch { cases: Vec<(u32, u32)>, default: u32 },
    /// Range switch (`R`): inclusive ranges, exact values, then the default.
    RangeSwitch {
        ranges: Vec<(Value, Value, u32)>,
        exact: Vec<(Value, u32)>,
        default: u32,
    },
    /// `pick()` probability targets (`Q`): one target per alternative.
    PickProb(Vec<u32>),
}

/// One BYOND instruction. `opcode` is BYOND's number; `operands` follow the
/// opcode's shape.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Insn {
    /// The BYOND opcode number (see `tools/dmb/src/opcodes.txt`).
    pub opcode: u32,
    /// The decoded operands, in wire order.
    pub operands: Vec<Operand>,
}
