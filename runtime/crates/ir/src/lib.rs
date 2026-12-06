//! Stable, compiler-independent program representation consumed by RustyDream.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

pub mod analysis;
pub mod mir;
pub mod optimize;

/// Version of the serialized IR schema emitted by this crate.
pub const SCHEMA_VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Program {
    pub schema_version: u32,
    #[serde(default)]
    pub strings: Vec<String>,
    #[serde(default)]
    pub types: Vec<TypeDefinition>,
    #[serde(default)]
    pub procedures: Vec<Procedure>,
    #[serde(default)]
    pub globals: Vec<Global>,
    #[serde(default)]
    pub maps: Vec<Map>,
    /// OpenDream resource table. Bytecode resource operands index this array.
    #[serde(default)]
    pub resources: Vec<String>,
    /// Procedure ids exported as global procedures by OpenDream.
    #[serde(default)]
    pub global_procedures: Vec<u32>,
    pub global_init_procedure: Option<Procedure>,
    pub interface: Option<String>,
    pub compiler: Option<CompilerMetadata>,
    #[serde(default)]
    pub metadata: BTreeMap<String, serde_json::Value>,
}

impl Default for Program {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            strings: vec![],
            types: vec![],
            procedures: vec![],
            globals: vec![],
            maps: vec![],
            resources: vec![],
            global_procedures: vec![],
            global_init_procedure: None,
            interface: None,
            compiler: None,
            metadata: BTreeMap::new(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TypeDefinition {
    /// OpenDream's type id is its zero-based position in the Types array.
    pub id: Option<u32>,
    pub path: String,
    pub parent: Option<String>,
    pub parent_id: Option<u32>,
    pub init_procedure: Option<u32>,
    #[serde(default)]
    pub variables: BTreeMap<String, Constant>,
    #[serde(default)]
    pub procedures: BTreeMap<String, Vec<u32>>,
    /// OpenDream's procedure override chains, retaining the boundaries from
    /// each entry in the compiled type's `Procs` table. `procedures` remains
    /// as a convenient flattened compatibility view.
    #[serde(default)]
    pub procedure_chains: BTreeMap<String, Vec<Vec<u32>>>,
    #[serde(default)]
    pub verbs: Vec<String>,
    #[serde(default)]
    pub global_variables: BTreeMap<String, u32>,
    #[serde(default)]
    pub const_variables: Vec<String>,
    #[serde(default)]
    pub temporary_variables: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Procedure {
    pub id: u32,
    pub owner: Option<String>,
    pub name: String,
    #[serde(default)]
    pub parameters: Vec<String>,
    #[serde(default)]
    pub parameter_metadata: Vec<ProcedureParameter>,
    #[serde(default)]
    pub locals: Vec<String>,
    #[serde(default)]
    pub local_events: Vec<LocalVariableEvent>,
    #[serde(default)]
    pub instructions: Vec<Instruction>,
    pub source: Option<SourceLocation>,
    /// Original OpenDream bytecode. Kept intact until the opcode hash is recognized.
    #[serde(default)]
    pub bytecode: Vec<u8>,
    /// Set when raw compiler bytecode could not be completely lowered.
    /// In that case `instructions` is empty and `bytecode` remains authoritative.
    pub lowering_error: Option<String>,
    pub owning_type_id: Option<u32>,
    pub attributes: u32,
    pub max_variable_id: u32,
    pub max_stack_size: u32,
    #[serde(default)]
    pub source_map: Vec<SourceMapEntry>,
    pub verb: Option<VerbMetadata>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProcedureParameter {
    pub name: String,
    pub value_type: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LocalVariableEvent {
    pub offset: u32,
    pub remove: Option<u32>,
    pub add: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CompilerMetadata {
    pub name: String,
    pub revision: Option<String>,
    /// OpenDream's hash of the opcode enum. It is the bytecode compatibility key.
    pub bytecode_version: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SourceMapEntry {
    pub offset: u32,
    pub file_string_id: Option<u32>,
    pub line: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VerbMetadata {
    pub source: Option<u32>,
    pub name: Option<String>,
    pub category: Option<String>,
    pub description: Option<String>,
    pub invisibility: i8,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Instruction {
    pub opcode: String,
    #[serde(default)]
    pub operands: Vec<serde_json::Value>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SourceLocation {
    pub file: String,
    pub line: u32,
    pub column: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Global {
    pub id: Option<u32>,
    pub name: String,
    pub value: Constant,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Map {
    pub name: Option<String>,
    pub max_x: u32,
    pub max_y: u32,
    pub max_z: u32,
    #[serde(default)]
    pub cells: Vec<MapCell>,
    #[serde(default)]
    pub cell_definitions: BTreeMap<String, MapCellDefinition>,
    #[serde(default)]
    pub blocks: Vec<MapBlock>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MapCellDefinition {
    pub name: String,
    pub turf: Option<MapObject>,
    pub area: Option<MapObject>,
    #[serde(default)]
    pub objects: Vec<MapObject>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MapObject {
    pub type_id: u32,
    #[serde(default)]
    pub variable_overrides: BTreeMap<String, Constant>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MapBlock {
    pub x: u32,
    pub y: u32,
    pub z: u32,
    pub width: u32,
    pub height: u32,
    #[serde(default)]
    pub cells: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MapCell {
    pub x: u32,
    pub y: u32,
    pub z: u32,
    #[serde(default)]
    pub atoms: Vec<String>,
}

/// Constants are deliberately lossless for values whose OpenDream representation
/// is not understood yet. This lets format investigation proceed without dropping data.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum Constant {
    Null,
    Number(f64),
    String(String),
    TypePath(String),
    Resource(String),
    TypeId(u32),
    ProcedureId(u32),
    PositiveInfinity,
    NegativeInfinity,
    List(Vec<Constant>),
    AssociativeList(Vec<(Constant, Constant)>),
    Raw(serde_json::Value),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn program_round_trips() {
        let mut program = Program::default();
        program.globals.push(Global {
            id: Some(0),
            name: "answer".into(),
            value: Constant::Number(42.0),
        });
        let json = serde_json::to_string(&program).unwrap();
        assert_eq!(serde_json::from_str::<Program>(&json).unwrap(), program);
    }
}
