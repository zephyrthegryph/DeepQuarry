//! Adapter which invokes an OpenDream compiler and normalizes its JSON output.

use rustydream_ir::{
    CompilerMetadata, Constant, Global, LocalVariableEvent, Map, MapBlock, MapCellDefinition,
    MapObject, Procedure, ProcedureParameter, Program, SourceMapEntry, TypeDefinition,
    VerbMetadata, SCHEMA_VERSION,
};

pub mod mir_lowering;
pub mod opcodes;
pub use mir_lowering::decode as decode_mir_bytecode;
pub use mir_lowering::{
    DecodedInstruction as MirDecodedInstruction, DecodedOpcode as MirDecodedOpcode,
    MirLoweringError, ProcedureSpec as MirProcedureSpec,
};
use serde::Deserialize;
use serde_json::Value;
use std::{
    ffi::OsString,
    fmt, fs,
    path::{Path, PathBuf},
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Clone, Debug)]
pub struct Config {
    /// Executable (for example `dotnet`, or a native DMCompiler binary).
    pub executable: PathBuf,
    /// Arguments; `{input}` and `{output}` placeholders are expanded.
    pub arguments: Vec<OsString>,
}

impl Config {
    pub fn new(
        executable: impl Into<PathBuf>,
        arguments: impl IntoIterator<Item = impl Into<OsString>>,
    ) -> Self {
        Self {
            executable: executable.into(),
            arguments: arguments.into_iter().map(Into::into).collect(),
        }
    }
}

#[derive(Debug)]
pub enum Error {
    Io(std::io::Error),
    CompilerFailed { status: Option<i32>, stderr: String },
    InvalidJson(serde_json::Error),
    InvalidDocument(&'static str),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "OpenDream compiler I/O error: {e}"),
            Self::CompilerFailed { status, stderr } => {
                write!(f, "OpenDream compiler failed ({status:?}): {stderr}")
            }
            Self::InvalidJson(e) => write!(f, "invalid OpenDream JSON: {e}"),
            Self::InvalidDocument(message) => write!(f, "invalid OpenDream document: {message}"),
        }
    }
}
impl std::error::Error for Error {}
impl From<std::io::Error> for Error {
    fn from(value: std::io::Error) -> Self {
        Self::Io(value)
    }
}
impl From<serde_json::Error> for Error {
    fn from(value: serde_json::Error) -> Self {
        Self::InvalidJson(value)
    }
}

pub fn compile(config: &Config, project: impl AsRef<Path>) -> Result<Program, Error> {
    let output_path = temporary_json_path();
    let input = project.as_ref().as_os_str().to_string_lossy();
    let output = output_path.as_os_str().to_string_lossy();
    let args: Vec<OsString> = config
        .arguments
        .iter()
        .map(|arg| {
            let arg = arg.to_string_lossy();
            OsString::from(arg.replace("{input}", &input).replace("{output}", &output))
        })
        .collect();
    let result = Command::new(&config.executable).args(args).output()?;
    if !result.status.success() {
        let _ = fs::remove_file(&output_path);
        return Err(Error::CompilerFailed {
            status: result.status.code(),
            stderr: String::from_utf8_lossy(&result.stderr).into_owned(),
        });
    }
    let bytes = if output_path.exists() {
        fs::read(&output_path)?
    } else {
        result.stdout
    };
    let _ = fs::remove_file(&output_path);
    translate_slice(&bytes)
}

fn temporary_json_path() -> PathBuf {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    std::env::temp_dir().join(format!(
        "rustydream-opendream-{}-{nonce}.json",
        std::process::id()
    ))
}

pub fn translate_slice(json: &[u8]) -> Result<Program, Error> {
    translate(serde_json::from_slice(json)?)
}

/// Decode pinned OpenDream bytecode, reconstruct its control-flow graph, lift
/// the operand stack into block values, and verify the resulting MIR module.
pub fn translate_mir_slice(json: &[u8]) -> Result<rustydream_ir::mir::Module, MirLoweringError> {
    let compiled: CompiledJson = serde_json::from_slice(json)
        .map_err(|error| MirLoweringError::Document(error.to_string()))?;
    if compiled.metadata.version != OPENDREAM_BYTECODE_VERSION {
        return Err(MirLoweringError::Document(format!(
            "unsupported OpenDream bytecode version {}; expected {}",
            compiled.metadata.version, OPENDREAM_BYTECODE_VERSION
        )));
    }
    let procedure_count = compiled.procs.len() as u32;
    let global_count = compiled
        .globals
        .as_ref()
        .map_or(0, |globals| globals.names.len() as u32);
    let mut procedures = compiled
        .procs
        .iter()
        .enumerate()
        .map(|(id, procedure)| {
            mir_lowering::lower_procedure(
                &procedure.bytecode,
                &MirProcedureSpec {
                    id: id as u32,
                    name: procedure.name.clone(),
                    argument_count: procedure.arguments.len() as u16,
                    parameter_names: procedure
                        .arguments
                        .iter()
                        .map(|arg| arg.name.clone())
                        .collect(),
                    local_count: procedure.locals.len() as u16,
                    global_count,
                    procedure_count,
                },
            )
            .map_err(|error| {
                MirLoweringError::Document(format!(
                    "procedure #{id} {} failed MIR lowering: {error}",
                    procedure.name
                ))
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    if let Some(global_init) = &compiled.global_init_proc {
        let id = procedures.len() as u32;
        procedures.push(
            mir_lowering::lower_procedure(
                &global_init.bytecode,
                &MirProcedureSpec {
                    id,
                    name: rustydream_ir::mir::GLOBAL_INIT_PROCEDURE_NAME.into(),
                    argument_count: 0,
                    parameter_names: Vec::new(),
                    local_count: global_init.locals.len() as u16,
                    global_count,
                    procedure_count,
                },
            )
            .map_err(|error| {
                MirLoweringError::Document(format!(
                    "global initializer failed MIR lowering; boot cannot begin: {error}"
                ))
            })?,
        );
    }
    let module = rustydream_ir::mir::Module {
        strings: compiled.strings,
        global_count,
        type_count: compiled.types.len() as u32,
        resource_count: compiled
            .resources
            .as_ref()
            .map_or(0, |resources| resources.len() as u32),
        procedure_attributes: compiled
            .procs
            .iter()
            .enumerate()
            .map(|(id, procedure)| (id as u32, procedure.attributes))
            .collect(),
        procedures,
    };
    rustydream_ir::mir::verify_module(&module).map_err(MirLoweringError::Verification)?;
    Ok(module)
}

/// Translate the currently known, stable subset. OpenDream has not committed its
/// compiler JSON as a public API, so the untouched source document is retained
/// in metadata until individual structures have conformance coverage.
pub fn translate(document: Value) -> Result<Program, Error> {
    if !document.is_object() {
        return Err(Error::InvalidDocument("root must be an object"));
    }
    let compiled: CompiledJson = serde_json::from_value(document.clone())?;
    let mut program = Program {
        schema_version: SCHEMA_VERSION,
        ..Program::default()
    };
    program.strings = compiled.strings.clone();
    program.resources = compiled.resources.unwrap_or_default();
    program.global_procedures = compiled.global_procs.unwrap_or_default();
    program.interface = compiled.interface;
    let bytecode_version = compiled.metadata.version.clone();
    program.compiler = Some(CompilerMetadata {
        name: "OpenDream".into(),
        revision: Some(OPENDREAM_REVISION.into()),
        bytecode_version: bytecode_version.clone(),
    });
    let global_names = compiled
        .globals
        .as_ref()
        .map(|g| g.names.clone())
        .unwrap_or_default();
    if let Some(globals) = compiled.globals {
        program.globals = globals
            .names
            .into_iter()
            .enumerate()
            .map(|(id, name)| Global {
                id: Some(id as u32),
                name,
                value: globals
                    .values
                    .get(&(id as u32))
                    .map(constant)
                    .unwrap_or(Constant::Null),
            })
            .collect();
        program
            .metadata
            .insert("opendream_global_count".into(), globals.global_count.into());
    }
    let proc_names: Vec<String> = compiled
        .procs
        .iter()
        .map(|proc_| proc_.name.clone())
        .collect();
    program.types = compiled
        .types
        .into_iter()
        .enumerate()
        .map(|(id, ty)| {
            let procedure_chains = ty.procs.iter().fold(
                std::collections::BTreeMap::<String, Vec<Vec<u32>>>::new(),
                |mut chains, chain| {
                    if let Some(proc_id) = chain.first() {
                        let name = proc_names
                            .get(*proc_id as usize)
                            .cloned()
                            .unwrap_or_else(|| format!("<invalid:{proc_id}>"));
                        chains.entry(name).or_default().push(chain.clone());
                    }
                    chains
                },
            );
            TypeDefinition {
                id: Some(id as u32),
                path: ty.path,
                parent: None,
                parent_id: ty.parent,
                init_procedure: ty.init_proc,
                variables: ty
                    .variables
                    .into_iter()
                    .map(|(k, v)| (k, constant(&v)))
                    .collect(),
                procedures: ty.procs.into_iter().flatten().fold(
                    Default::default(),
                    |mut procedures, proc_id| {
                        let name = proc_names
                            .get(proc_id as usize)
                            .cloned()
                            .unwrap_or_else(|| format!("<invalid:{proc_id}>"));
                        procedures
                            .entry(name)
                            .or_insert_with(Vec::new)
                            .push(proc_id);
                        procedures
                    },
                ),
                procedure_chains,
                verbs: sorted(ty.verbs),
                global_variables: ty.global_variables,
                const_variables: sorted(ty.const_variables),
                temporary_variables: sorted(ty.tmp_variables),
            }
        })
        .collect();
    program.procedures = compiled
        .procs
        .into_iter()
        .enumerate()
        .map(|(id, proc_)| {
            lower_proc(
                id as u32,
                proc_,
                &program.strings,
                &global_names,
                &bytecode_version,
            )
        })
        .collect();
    program.global_init_procedure = compiled.global_init_proc.map(|proc_| {
        lower_proc(
            u32::MAX,
            proc_,
            &program.strings,
            &global_names,
            &bytecode_version,
        )
    });
    program.maps = compiled.maps.into_iter().map(lower_map).collect();
    program
        .metadata
        .insert("opendream_document".into(), document);
    Ok(program)
}

pub const OPENDREAM_REVISION: &str = "4155cf7f0fa55bc6d8d0eb827a13b64babf8a9ed";
pub const OPENDREAM_BYTECODE_VERSION: &str = "D1DA3EA63B1FC329D7C203D650F2128E";

fn sorted(values: Vec<String>) -> Vec<String> {
    let mut values = values;
    values.sort();
    values
}

fn lower_proc(
    id: u32,
    proc_: ProcJson,
    strings: &[String],
    globals: &[String],
    bytecode_version: &str,
) -> Procedure {
    let lowered = if proc_.bytecode.is_empty() || bytecode_version == OPENDREAM_BYTECODE_VERSION {
        lower_bytecode_named(&proc_.bytecode, strings, globals, Some(&proc_.name))
    } else {
        Err(lowering_error(
            0,
            None,
            format!(
                "unsupported OpenDream bytecode version {bytecode_version}; expected {OPENDREAM_BYTECODE_VERSION}"
            ),
        ))
    };
    let (instructions, lowering_error) = match lowered {
        Ok(instructions) => (instructions, None),
        Err(error) => (vec![], Some(error.to_string())),
    };
    Procedure {
        id,
        owner: None,
        name: proc_.name,
        parameters: proc_.arguments.iter().map(|arg| arg.name.clone()).collect(),
        parameter_metadata: proc_
            .arguments
            .iter()
            .map(|arg| ProcedureParameter {
                name: arg.name.clone(),
                value_type: arg.r#type,
            })
            .collect(),
        locals: proc_
            .locals
            .iter()
            .filter_map(|local| local.add.clone())
            .collect(),
        local_events: proc_
            .locals
            .iter()
            .map(|local| LocalVariableEvent {
                offset: local.offset,
                remove: local.remove,
                add: local.add.clone(),
            })
            .collect(),
        instructions,
        source: None,
        bytecode: proc_.bytecode,
        lowering_error,
        owning_type_id: Some(proc_.owning_type_id),
        attributes: proc_.attributes,
        max_variable_id: proc_.max_variable_id,
        max_stack_size: proc_.max_stack_size,
        source_map: proc_
            .source_info
            .into_iter()
            .map(|s| SourceMapEntry {
                offset: s.offset,
                file_string_id: s.file,
                line: s.line,
            })
            .collect(),
        verb: proc_.is_verb.then_some(VerbMetadata {
            source: proc_.verb_src,
            name: proc_.verb_name,
            category: proc_.verb_category,
            description: proc_.verb_desc,
            invisibility: proc_.invisibility,
        }),
    }
}

fn lower_map(map: MapJson) -> Map {
    Map {
        name: None,
        max_x: map.max_x,
        max_y: map.max_y,
        max_z: map.max_z,
        cells: vec![],
        cell_definitions: map
            .cell_definitions
            .into_iter()
            .map(|(key, cell)| {
                (
                    key,
                    MapCellDefinition {
                        name: cell.name,
                        turf: cell.turf.map(lower_map_object),
                        area: cell.area.map(lower_map_object),
                        objects: cell.objects.into_iter().map(lower_map_object).collect(),
                    },
                )
            })
            .collect(),
        blocks: map
            .blocks
            .into_iter()
            .map(|b| MapBlock {
                x: b.x,
                y: b.y,
                z: b.z,
                width: b.width,
                height: b.height,
                cells: b.cells,
            })
            .collect(),
    }
}
fn lower_map_object(object: MapObjectJson) -> MapObject {
    MapObject {
        type_id: object.type_id,
        variable_overrides: object
            .var_overrides
            .into_iter()
            .map(|(k, v)| (k, constant(&v)))
            .collect(),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct BytecodeLoweringError {
    pub offset: usize,
    pub opcode: Option<u8>,
    pub message: String,
}

impl fmt::Display for BytecodeLoweringError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.opcode {
            Some(opcode) => write!(
                f,
                "bytecode offset {} opcode 0x{opcode:02x}: {}",
                self.offset, self.message
            ),
            None => write!(f, "bytecode offset {}: {}", self.offset, self.message),
        }
    }
}

#[derive(Clone)]
struct DecodedInstruction {
    byte_offset: usize,
    instruction: rustydream_ir::Instruction,
    jump_target: Option<u32>,
}

fn emit_prefix(
    decoded: &mut Vec<DecodedInstruction>,
    byte_offset: usize,
    instruction: rustydream_ir::Instruction,
) {
    decoded.push(DecodedInstruction {
        byte_offset,
        instruction,
        jump_target: None,
    });
}

fn lower_bulk_constants<F>(
    reader: &mut BytecodeReader<'_>,
    start: usize,
    opcode: u8,
    decoded: &mut Vec<DecodedInstruction>,
    mut read: F,
) -> Result<rustydream_ir::Instruction, BytecodeLoweringError>
where
    F: FnMut(&mut BytecodeReader<'_>) -> Result<Constant, BytecodeLoweringError>,
{
    let count = reader.u32(start, opcode)?;
    if count == 0 {
        return Err(lowering_error(
            start,
            Some(opcode),
            "bulk push count must be non-zero",
        ));
    }
    let mut values = Vec::with_capacity(count as usize);
    for _ in 0..count {
        values.push(read(reader)?);
    }
    let last = values.pop().expect("non-empty bulk push");
    for value in values {
        emit_prefix(
            decoded,
            start,
            instruction("push_const", vec![constant_operand(value)]),
        );
    }
    Ok(instruction("push_const", vec![constant_operand(last)]))
}

fn lower_bulk_list_constants<F>(
    reader: &mut BytecodeReader<'_>,
    start: usize,
    opcode: u8,
    decoded: &mut Vec<DecodedInstruction>,
    mut read: F,
) -> Result<rustydream_ir::Instruction, BytecodeLoweringError>
where
    F: FnMut(&mut BytecodeReader<'_>) -> Result<Constant, BytecodeLoweringError>,
{
    let count = reader.u32(start, opcode)?;
    for _ in 0..count {
        let value = read(reader)?;
        emit_prefix(
            decoded,
            start,
            instruction("push_const", vec![constant_operand(value)]),
        );
    }
    Ok(instruction("list_new", vec![serde_json::json!(count)]))
}

fn lower_bulk_string_floats(
    reader: &mut BytecodeReader<'_>,
    strings: &[String],
    start: usize,
    opcode: u8,
    decoded: &mut Vec<DecodedInstruction>,
) -> Result<rustydream_ir::Instruction, BytecodeLoweringError> {
    let count = reader.u32(start, opcode)?;
    if count == 0 {
        return Err(lowering_error(
            start,
            Some(opcode),
            "bulk string/float count must be non-zero",
        ));
    }
    let mut pushes = Vec::with_capacity((count * 2) as usize);
    for _ in 0..count {
        pushes.push(instruction(
            "push_const",
            vec![constant_operand(Constant::String(
                reader.string(strings, start, opcode)?,
            ))],
        ));
        pushes.push(instruction(
            "push_const",
            vec![constant_operand(Constant::Number(
                reader.f32(start, opcode)? as f64,
            ))],
        ));
    }
    let last = pushes.pop().expect("non-empty string/float pushes");
    for push in pushes {
        emit_prefix(decoded, start, push);
    }
    Ok(last)
}

fn lower_bulk_references(
    reader: &mut BytecodeReader<'_>,
    strings: &[String],
    globals: &[String],
    start: usize,
    opcode: u8,
    decoded: &mut Vec<DecodedInstruction>,
) -> Result<rustydream_ir::Instruction, BytecodeLoweringError> {
    let count = reader.u32(start, opcode)?;
    if count == 0 {
        return Err(lowering_error(
            start,
            Some(opcode),
            "bulk reference count must be non-zero",
        ));
    }
    let mut loads = Vec::with_capacity(count as usize);
    for _ in 0..count {
        loads.push(lower_load_reference(
            reader, strings, globals, start, opcode,
        )?);
    }
    let last = loads.pop().expect("non-empty bulk references");
    for load in loads {
        emit_prefix(decoded, start, load);
    }
    Ok(last)
}

fn lower_bulk_reference_list(
    reader: &mut BytecodeReader<'_>,
    strings: &[String],
    globals: &[String],
    start: usize,
    opcode: u8,
    decoded: &mut Vec<DecodedInstruction>,
) -> Result<rustydream_ir::Instruction, BytecodeLoweringError> {
    let count = reader.u32(start, opcode)?;
    for _ in 0..count {
        let load = lower_load_reference(reader, strings, globals, start, opcode)?;
        emit_prefix(decoded, start, load);
    }
    Ok(instruction("list_new", vec![serde_json::json!(count)]))
}

fn lower_bulk_resources(
    reader: &mut BytecodeReader<'_>,
    start: usize,
    opcode: u8,
    decoded: &mut Vec<DecodedInstruction>,
    make_list: bool,
) -> Result<rustydream_ir::Instruction, BytecodeLoweringError> {
    let count = reader.u32(start, opcode)?;
    if count == 0 && !make_list {
        return Err(lowering_error(
            start,
            Some(opcode),
            "bulk resource count must be non-zero",
        ));
    }
    let mut pushes = Vec::with_capacity(count as usize);
    for _ in 0..count {
        pushes.push(instruction(
            "push_resource",
            vec![serde_json::json!(reader.u32(start, opcode)?)],
        ));
    }
    if make_list {
        for push in pushes {
            emit_prefix(decoded, start, push);
        }
        Ok(instruction("list_new", vec![serde_json::json!(count)]))
    } else {
        let last = pushes.pop().expect("non-empty bulk resources");
        for push in pushes {
            emit_prefix(decoded, start, push);
        }
        Ok(last)
    }
}

/// Lowers the deliberately small, validated subset of the pinned OpenDream
/// bytecode. Any unknown opcode makes the entire lowering fail; callers retain
/// the original bytes and expose the error on the procedure.
pub fn lower_bytecode(
    bytes: &[u8],
    strings: &[String],
    globals: &[String],
) -> Result<Vec<rustydream_ir::Instruction>, BytecodeLoweringError> {
    lower_bytecode_named(bytes, strings, globals, None)
}

fn lower_bytecode_named(
    bytes: &[u8],
    strings: &[String],
    globals: &[String],
    current_proc_name: Option<&str>,
) -> Result<Vec<rustydream_ir::Instruction>, BytecodeLoweringError> {
    let mut reader = BytecodeReader { bytes, offset: 0 };
    let mut decoded = Vec::new();
    while reader.offset < bytes.len() {
        let start = reader.offset;
        let opcode = reader
            .byte()
            .map_err(|message| lowering_error(start, None, message))?;
        let mut jump_target = None;
        let instruction = match opcode {
            0x01 => instruction("shift_left", vec![]),
            0x02 => instruction(
                "push_const",
                vec![constant_operand(Constant::TypeId(
                    reader.u32(start, opcode)?,
                ))],
            ),
            0x03 => instruction(
                "push_const",
                vec![constant_operand(Constant::String(
                    reader.string(strings, start, opcode)?,
                ))],
            ),
            0x05 => {
                jump_target = Some(reader.u32(start, opcode)?);
                instruction("switch_range", vec![])
            }
            0x06 => lower_load_reference(&mut reader, strings, globals, start, opcode)?,
            0x08 => instruction("add", vec![]),
            0x09 => {
                let store = lower_store_reference(&mut reader, strings, globals, start, opcode)?;
                decoded.push(DecodedInstruction {
                    byte_offset: start,
                    instruction: instruction("dup", vec![]),
                    jump_target: None,
                });
                store
            }
            0x0a => lower_call(&mut reader, strings, start, opcode, current_proc_name)?,
            0x0c => {
                jump_target = Some(reader.u32(start, opcode)?);
                instruction("jump_if_false", vec![])
            }
            0x0d => instruction(
                "list_new_assoc_strict",
                vec![serde_json::json!(reader.u32(start, opcode)?)],
            ),
            0x0e => {
                jump_target = Some(reader.u32(start, opcode)?);
                instruction("jump", vec![])
            }
            0x0f => instruction("eq", vec![]),
            0x10 => instruction("return", vec![]),
            0x11 => instruction("push_const", vec![constant_operand(Constant::Null)]),
            0x12 => instruction("sub", vec![]),
            0x13 => instruction("lt", vec![]),
            0x14 => instruction("gt", vec![]),
            0x15 => {
                jump_target = Some(reader.u32(start, opcode)?);
                instruction("boolean_and", vec![])
            }
            0x16 => instruction("not", vec![]),
            0x18 => instruction("neg", vec![]),
            0x19 => instruction("mod", vec![]),
            0x1a => lower_reference_mutation(
                &mut reader,
                strings,
                globals,
                start,
                opcode,
                "list_append",
            )?,
            0x1b => instruction(
                "enumerator_create_range",
                vec![serde_json::json!(reader.u32(start, opcode)?)],
            ),
            0x1d => instruction("le", vec![]),
            0x1e => instruction(
                "list_new_assoc",
                vec![serde_json::json!(reader.u32(start, opcode)?)],
            ),
            0x1f => lower_reference_mutation(
                &mut reader,
                strings,
                globals,
                start,
                opcode,
                "list_remove",
            )?,
            0x20 => instruction("delete_object", vec![]),
            0x21 => instruction(
                "push_resource",
                vec![serde_json::json!(reader.u32(start, opcode)?)],
            ),
            0x22 => instruction(
                "list_new",
                vec![serde_json::json!(reader.u32(start, opcode)?)],
            ),
            0x24 => instruction("bit_and", vec![]),
            0x25 => instruction("ne", vec![]),
            0x27 => instruction("div", vec![]),
            0x28 => instruction("mul", vec![]),
            0x2a => instruction("bit_xor", vec![]),
            0x2b => instruction("bit_or", vec![]),
            0x2c => instruction("bit_not", vec![]),
            0x2e => lower_stack_call(&mut reader, start, opcode, "new_object_dynamic", vec![])?,
            0x2f => {
                jump_target = Some(reader.u32(start, opcode)?);
                instruction("boolean_or", vec![])
            }
            0x31 => instruction("ge", vec![]),
            0x32 => {
                jump_target = Some(reader.u32(start, opcode)?);
                instruction("switch_case", vec![])
            }
            0x38 => instruction(
                "push_const",
                vec![constant_operand(Constant::Number(
                    reader.f32(start, opcode)? as f64,
                ))],
            ),
            0x3a => instruction(
                "enumerator_create_list",
                vec![serde_json::json!(reader.u32(start, opcode)?)],
            ),
            0x3b => lower_enumerate(
                &mut reader,
                strings,
                globals,
                start,
                opcode,
                false,
                &mut jump_target,
            )?,
            0x3c => instruction(
                "enumerator_destroy",
                vec![serde_json::json!(reader.u32(start, opcode)?)],
            ),
            0x3d => instruction(
                "host_call",
                vec![serde_json::json!("browse"), serde_json::json!(3)],
            ),
            0x3e => instruction(
                "host_call",
                vec![serde_json::json!("browse_resource"), serde_json::json!(3)],
            ),
            0x3f => instruction(
                "host_call",
                vec![serde_json::json!("output_control"), serde_json::json!(3)],
            ),
            0x40 => instruction("shift_right", vec![]),
            0x42 => instruction("pow", vec![]),
            0x43 => lower_enumerate(
                &mut reader,
                strings,
                globals,
                start,
                opcode,
                true,
                &mut jump_target,
            )?,
            0x44 => instruction(
                "host_call",
                vec![serde_json::json!("link"), serde_json::json!(2)],
            ),
            0x45 => instruction(
                "host_call_typed",
                vec![
                    serde_json::json!("prompt"),
                    serde_json::json!(3),
                    serde_json::json!(reader.u32(start, opcode)?),
                ],
            ),
            0x46 => instruction(
                "host_call",
                vec![serde_json::json!("ftp"), serde_json::json!(3)],
            ),
            0x4a => instruction(
                "host_call",
                vec![serde_json::json!("locate_coord"), serde_json::json!(3)],
            ),
            0x4b => instruction(
                "host_call",
                vec![serde_json::json!("locate"), serde_json::json!(2)],
            ),
            0x4c => instruction("is_null", vec![]),
            0x4d => {
                jump_target = Some(reader.u32(start, opcode)?);
                instruction("spawn_block", vec![])
            }
            0x4f => instruction(
                "host_call",
                vec![serde_json::json!("output"), serde_json::json!(2)],
            ),
            0x51 => instruction("pop", vec![]),
            0x52 => instruction("prob", vec![]),
            0x5a => instruction("throw", vec![]),
            0x5d => instruction(
                "enumerator_create_type",
                vec![serde_json::json!(reader.u32(start, opcode)?)],
            ),
            0x5f => instruction("load_global_vars", vec![]),
            0x64 => {
                jump_target = Some(reader.u32(start, opcode)?);
                instruction("jump_if_null", vec![])
            }
            0x65 => {
                jump_target = Some(reader.u32(start, opcode)?);
                instruction("jump_if_null_keep", vec![])
            }
            0x68 => instruction(
                "load_field",
                vec![serde_json::json!(reader.string(strings, start, opcode)?)],
            ),
            0x69 => instruction("list_get", vec![]),
            0x6a => {
                let name = reader.string(strings, start, opcode)?;
                let mut call = lower_stack_call(
                    &mut reader,
                    start,
                    opcode,
                    "call_virtual",
                    vec![serde_json::json!(name)],
                )?;
                let count = call.operands[1].as_u64().ok_or_else(|| {
                    lowering_error(start, Some(opcode), "invalid dereference call stack delta")
                })?;
                if count == 0 {
                    return Err(lowering_error(
                        start,
                        Some(opcode),
                        "dereference call must include its owner",
                    ));
                }
                call.operands[1] = serde_json::json!(count - 1);
                call
            }
            0x6f => {
                jump_target = Some(reader.u32(start, opcode)?);
                let reference =
                    lower_reference_descriptor(&mut reader, strings, globals, start, opcode)?;
                if reference.get("kind").and_then(Value::as_str) != Some("local") {
                    return Err(lowering_error(
                        start,
                        Some(opcode),
                        "try exception target must be a local reference",
                    ));
                }
                instruction("try_begin", vec![reference["value"].clone()])
            }
            0x70 => {
                jump_target = Some(reader.u32(start, opcode)?);
                instruction("try_begin_no_value", vec![])
            }
            0x71 => instruction("try_end", vec![]),
            0x72 => {
                let id = reader.u32(start, opcode)?;
                jump_target = Some(reader.u32(start, opcode)?);
                instruction("enumerator_next", vec![serde_json::json!(id), Value::Null])
            }
            0x75 => instruction(
                "host_call",
                vec![serde_json::json!("get_step"), serde_json::json!(2)],
            ),
            0x76 => instruction("length", vec![]),
            0x77 => instruction(
                "host_call",
                vec![serde_json::json!("get_dir"), serde_json::json!(2)],
            ),
            0x79 => instruction("sin", vec![]),
            0x7a => instruction("cos", vec![]),
            0x7b => instruction("tan", vec![]),
            0x7c => instruction("asin", vec![]),
            0x7d => instruction("acos", vec![]),
            0x7e => instruction("atan", vec![]),
            0x7f => instruction("atan2", vec![]),
            0x80 => instruction("sqrt", vec![]),
            0x81 => instruction("log", vec![]),
            0x82 => instruction("ln", vec![]),
            0x83 => instruction("abs", vec![]),
            0x87 => {
                lower_bulk_references(&mut reader, strings, globals, start, opcode, &mut decoded)?
            }
            0x88 => lower_bulk_constants(&mut reader, start, opcode, &mut decoded, |reader| {
                Ok(Constant::Number(reader.f32(start, opcode)? as f64))
            })?,
            0x89 => lower_bulk_resources(&mut reader, start, opcode, &mut decoded, false)?,
            0x8a => {
                emit_prefix(
                    &mut decoded,
                    start,
                    instruction(
                        "push_const",
                        vec![constant_operand(Constant::String(
                            reader.string(strings, start, opcode)?,
                        ))],
                    ),
                );
                instruction(
                    "push_const",
                    vec![constant_operand(Constant::Number(
                        reader.f32(start, opcode)? as f64,
                    ))],
                )
            }
            0x8c => lower_bulk_constants(&mut reader, start, opcode, &mut decoded, |reader| {
                Ok(Constant::String(reader.string(strings, start, opcode)?))
            })?,
            0x8d => {
                let value = reader.f32(start, opcode)?;
                jump_target = Some(reader.u32(start, opcode)?);
                instruction("switch_float", vec![serde_json::json!(value)])
            }
            0x8e => lower_bulk_string_floats(&mut reader, strings, start, opcode, &mut decoded)?,
            0x8f => {
                lower_bulk_list_constants(&mut reader, start, opcode, &mut decoded, |reader| {
                    Ok(Constant::Number(reader.f32(start, opcode)? as f64))
                })?
            }
            0x90 => {
                lower_bulk_list_constants(&mut reader, start, opcode, &mut decoded, |reader| {
                    Ok(Constant::String(reader.string(strings, start, opcode)?))
                })?
            }
            0x91 => lower_bulk_reference_list(
                &mut reader,
                strings,
                globals,
                start,
                opcode,
                &mut decoded,
            )?,
            0x92 => lower_bulk_resources(&mut reader, start, opcode, &mut decoded, true)?,
            0x93 => {
                let value = reader.string(strings, start, opcode)?;
                jump_target = Some(reader.u32(start, opcode)?);
                instruction("switch_string", vec![serde_json::json!(value)])
            }
            0x95 => instruction(
                "is_type",
                vec![serde_json::json!(reader.u32(start, opcode)?)],
            ),
            0x97 => {
                let load = lower_load_reference(&mut reader, strings, globals, start, opcode)?;
                emit_prefix(&mut decoded, start, load);
                instruction("return", vec![])
            }
            0x98 => {
                emit_prefix(
                    &mut decoded,
                    start,
                    instruction(
                        "push_const",
                        vec![constant_operand(Constant::Number(
                            reader.f32(start, opcode)? as f64,
                        ))],
                    ),
                );
                instruction("return", vec![])
            }
            0x85 => lower_store_reference(&mut reader, strings, globals, start, opcode)?,
            0x86 => {
                let load = lower_load_reference(&mut reader, strings, globals, start, opcode)?;
                emit_prefix(&mut decoded, start, load);
                instruction(
                    "load_field",
                    vec![serde_json::json!(reader.string(strings, start, opcode)?)],
                )
            }
            0x99 => {
                let load = lower_load_reference(&mut reader, strings, globals, start, opcode)?;
                emit_prefix(&mut decoded, start, load);
                emit_prefix(
                    &mut decoded,
                    start,
                    instruction(
                        "push_const",
                        vec![constant_operand(Constant::String(
                            reader.string(strings, start, opcode)?,
                        ))],
                    ),
                );
                instruction("list_get", vec![])
            }
            _ => {
                return Err(lowering_error(
                    start,
                    Some(opcode),
                    "unsupported OpenDream opcode",
                ));
            }
        };
        decoded.push(DecodedInstruction {
            byte_offset: start,
            instruction,
            jump_target,
        });
    }
    let mut offsets = std::collections::BTreeMap::new();
    for (index, item) in decoded.iter().enumerate() {
        offsets.entry(item.byte_offset).or_insert(index);
    }
    let end_index = decoded.len();
    for item in &mut decoded {
        if let Some(target) = item.jump_target {
            let index = if target as usize == bytes.len() {
                end_index
            } else {
                *offsets.get(&(target as usize)).ok_or_else(|| {
                    lowering_error(
                        item.byte_offset,
                        None,
                        "jump target is not an instruction boundary",
                    )
                })?
            };
            item.instruction.operands.push(serde_json::json!(index));
        }
    }
    Ok(decoded.into_iter().map(|item| item.instruction).collect())
}

fn instruction(opcode: &str, operands: Vec<Value>) -> rustydream_ir::Instruction {
    rustydream_ir::Instruction {
        opcode: opcode.into(),
        operands,
    }
}
fn constant_operand(value: Constant) -> Value {
    serde_json::to_value(value).expect("Constant is serializable")
}
fn lowering_error(
    offset: usize,
    opcode: Option<u8>,
    message: impl Into<String>,
) -> BytecodeLoweringError {
    BytecodeLoweringError {
        offset,
        opcode,
        message: message.into(),
    }
}

struct BytecodeReader<'a> {
    bytes: &'a [u8],
    offset: usize,
}
impl BytecodeReader<'_> {
    fn byte(&mut self) -> Result<u8, &'static str> {
        let value = self
            .bytes
            .get(self.offset)
            .copied()
            .ok_or("truncated byte operand")?;
        self.offset += 1;
        Ok(value)
    }
    fn u32(&mut self, start: usize, opcode: u8) -> Result<u32, BytecodeLoweringError> {
        let end = self
            .offset
            .checked_add(4)
            .ok_or_else(|| lowering_error(start, Some(opcode), "operand overflow"))?;
        let bytes = self
            .bytes
            .get(self.offset..end)
            .ok_or_else(|| lowering_error(start, Some(opcode), "truncated 32-bit operand"))?;
        self.offset = end;
        Ok(u32::from_le_bytes(bytes.try_into().unwrap()))
    }
    fn f32(&mut self, start: usize, opcode: u8) -> Result<f32, BytecodeLoweringError> {
        Ok(f32::from_bits(self.u32(start, opcode)?))
    }
    fn string(
        &mut self,
        strings: &[String],
        start: usize,
        opcode: u8,
    ) -> Result<String, BytecodeLoweringError> {
        let id = self.u32(start, opcode)?;
        strings
            .get(id as usize)
            .cloned()
            .ok_or_else(|| lowering_error(start, Some(opcode), format!("invalid string id {id}")))
    }
}

fn lower_load_reference(
    reader: &mut BytecodeReader<'_>,
    strings: &[String],
    globals: &[String],
    start: usize,
    opcode: u8,
) -> Result<rustydream_ir::Instruction, BytecodeLoweringError> {
    let kind = reader
        .byte()
        .map_err(|m| lowering_error(start, Some(opcode), m))?;
    match kind {
        0 => Ok(instruction(
            "push_const",
            vec![constant_operand(Constant::Null)],
        )),
        1 | 2 => Ok(instruction("load_src", vec![])),
        3 => Ok(instruction("load_usr", vec![])),
        4 => Ok(instruction("load_args", vec![])),
        5 => Ok(instruction("load_world", vec![])),
        7 => Ok(instruction("list_get", vec![])),
        8 => Ok(instruction(
            "load_arg",
            vec![serde_json::json!(reader
                .byte()
                .map_err(|m| lowering_error(start, Some(opcode), m))?)],
        )),
        9 => Ok(instruction(
            "load_local",
            vec![serde_json::json!(reader
                .byte()
                .map_err(|m| lowering_error(start, Some(opcode), m))?)],
        )),
        10 => {
            let id = reader.u32(start, opcode)?;
            let name = globals.get(id as usize).ok_or_else(|| {
                lowering_error(start, Some(opcode), format!("invalid global id {id}"))
            })?;
            Ok(instruction("load_global", vec![serde_json::json!(name)]))
        }
        12 => Ok(instruction(
            "load_field",
            vec![serde_json::json!(reader.string(strings, start, opcode)?)],
        )),
        13 => Ok(instruction(
            "load_src_field",
            vec![serde_json::json!(reader.string(strings, start, opcode)?)],
        )),
        15 => Ok(instruction("load_callee", vec![])),
        16 => Ok(instruction("load_caller", vec![])),
        _ => Err(lowering_error(
            start,
            Some(opcode),
            format!("unsupported reference type {kind}"),
        )),
    }
}
fn lower_store_reference(
    reader: &mut BytecodeReader<'_>,
    strings: &[String],
    globals: &[String],
    start: usize,
    opcode: u8,
) -> Result<rustydream_ir::Instruction, BytecodeLoweringError> {
    let kind = reader
        .byte()
        .map_err(|m| lowering_error(start, Some(opcode), m))?;
    match kind {
        0 => Ok(instruction("pop", vec![])),
        7 => Ok(instruction("list_set", vec![])),
        9 => Ok(instruction(
            "store_local",
            vec![serde_json::json!(reader
                .byte()
                .map_err(|m| lowering_error(start, Some(opcode), m))?)],
        )),
        10 => {
            let id = reader.u32(start, opcode)?;
            let name = globals.get(id as usize).ok_or_else(|| {
                lowering_error(start, Some(opcode), format!("invalid global id {id}"))
            })?;
            Ok(instruction("store_global", vec![serde_json::json!(name)]))
        }
        12 => Ok(instruction(
            "store_field",
            vec![serde_json::json!(reader.string(strings, start, opcode)?)],
        )),
        13 => Ok(instruction(
            "store_src_field",
            vec![serde_json::json!(reader.string(strings, start, opcode)?)],
        )),
        _ => Err(lowering_error(
            start,
            Some(opcode),
            format!("unsupported assignment reference type {kind}"),
        )),
    }
}
fn lower_call(
    reader: &mut BytecodeReader<'_>,
    strings: &[String],
    start: usize,
    opcode: u8,
    current_proc_name: Option<&str>,
) -> Result<rustydream_ir::Instruction, BytecodeLoweringError> {
    let kind = reader
        .byte()
        .map_err(|m| lowering_error(start, Some(opcode), m))?;
    let target = match kind {
        6 => {
            let name = current_proc_name.ok_or_else(|| {
                lowering_error(
                    start,
                    Some(opcode),
                    "SuperProc call requires procedure-name context",
                )
            })?;
            (
                "parent",
                serde_json::json!(name),
                "call_parent",
                vec![serde_json::json!(name)],
            )
        }
        11 => {
            let id = reader.u32(start, opcode)?;
            (
                "global",
                serde_json::json!(id),
                "call",
                vec![serde_json::json!(id)],
            )
        }
        14 => {
            let name = reader.string(strings, start, opcode)?;
            (
                "virtual",
                serde_json::json!(name),
                "call_virtual",
                vec![serde_json::json!(name)],
            )
        }
        15 => ("dynamic", Value::Null, "call_dynamic", vec![]),
        _ => {
            return Err(lowering_error(
                start,
                Some(opcode),
                format!("unsupported call reference type {kind}"),
            ));
        }
    };
    let argument_type = reader
        .byte()
        .map_err(|message| lowering_error(start, Some(opcode), message))?
        as u32;
    let argc = reader.u32(start, opcode)?;
    if argument_type > 1 {
        let (source, count) = match argument_type {
            2 if argc % 2 == 0 => ("keyed", argc / 2),
            2 => {
                return Err(lowering_error(
                    start,
                    Some(opcode),
                    "keyed call stack size must be even",
                ));
            }
            3 if argc == 1 => ("arglist", 1),
            3 => {
                return Err(lowering_error(
                    start,
                    Some(opcode),
                    "arglist call stack size must be one",
                ));
            }
            4 if argc == 0 => ("implicit", 0),
            4 => {
                return Err(lowering_error(
                    start,
                    Some(opcode),
                    "implicit call stack size must be zero",
                ));
            }
            _ => {
                return Err(lowering_error(
                    start,
                    Some(opcode),
                    format!("invalid call argument type {argument_type}"),
                ));
            }
        };
        return Ok(instruction(
            "call_ex",
            vec![
                serde_json::json!(target.0),
                target.1,
                serde_json::json!(source),
                serde_json::json!(count),
            ],
        ));
    }
    let mut operands = target.3;
    operands.push(serde_json::json!(argc));
    Ok(instruction(target.2, operands))
}

fn lower_stack_call(
    reader: &mut BytecodeReader<'_>,
    start: usize,
    opcode: u8,
    operation: &str,
    mut operands: Vec<Value>,
) -> Result<rustydream_ir::Instruction, BytecodeLoweringError> {
    let argument_type = reader
        .byte()
        .map_err(|m| lowering_error(start, Some(opcode), m))?;
    let stack_delta = reader.u32(start, opcode)?;
    if argument_type > 1 {
        return Err(lowering_error(
            start,
            Some(opcode),
            format!("{operation} argument form {argument_type} cannot be normalized yet"),
        ));
    }
    operands.push(serde_json::json!(stack_delta));
    Ok(instruction(operation, operands))
}

fn lower_reference_mutation(
    reader: &mut BytecodeReader<'_>,
    strings: &[String],
    globals: &[String],
    start: usize,
    opcode: u8,
    operation: &str,
) -> Result<rustydream_ir::Instruction, BytecodeLoweringError> {
    let reference = lower_reference_descriptor(reader, strings, globals, start, opcode)?;
    Ok(instruction(operation, vec![reference]))
}

fn lower_reference_descriptor(
    reader: &mut BytecodeReader<'_>,
    strings: &[String],
    globals: &[String],
    start: usize,
    opcode: u8,
) -> Result<Value, BytecodeLoweringError> {
    let kind = reader
        .byte()
        .map_err(|m| lowering_error(start, Some(opcode), m))?;
    let (name, value) = match kind {
        0 => ("none", Value::Null),
        1 => ("src", Value::Null),
        2 => ("self", Value::Null),
        3 => ("usr", Value::Null),
        4 => ("args", Value::Null),
        5 => ("world", Value::Null),
        6 => ("super_proc", Value::Null),
        7 => ("list_index", Value::Null),
        8 => (
            "argument",
            serde_json::json!(reader
                .byte()
                .map_err(|m| lowering_error(start, Some(opcode), m))?),
        ),
        9 => (
            "local",
            serde_json::json!(reader
                .byte()
                .map_err(|m| lowering_error(start, Some(opcode), m))?),
        ),
        10 => {
            let id = reader.u32(start, opcode)?;
            let n = globals.get(id as usize).ok_or_else(|| {
                lowering_error(start, Some(opcode), format!("invalid global id {id}"))
            })?;
            ("global", serde_json::json!(n))
        }
        11 => ("global_proc", serde_json::json!(reader.u32(start, opcode)?)),
        12 => (
            "field",
            serde_json::json!(reader.string(strings, start, opcode)?),
        ),
        13 => (
            "src_field",
            serde_json::json!(reader.string(strings, start, opcode)?),
        ),
        14 => (
            "src_proc",
            serde_json::json!(reader.string(strings, start, opcode)?),
        ),
        15 => ("callee", Value::Null),
        16 => ("caller", Value::Null),
        _ => {
            return Err(lowering_error(
                start,
                Some(opcode),
                format!("invalid reference type {kind}"),
            ));
        }
    };
    Ok(serde_json::json!({"kind": name, "value": value}))
}

fn lower_enumerate(
    reader: &mut BytecodeReader<'_>,
    strings: &[String],
    globals: &[String],
    start: usize,
    opcode: u8,
    associative: bool,
    jump_target: &mut Option<u32>,
) -> Result<rustydream_ir::Instruction, BytecodeLoweringError> {
    let id = reader.u32(start, opcode)?;
    let key = lower_reference_descriptor(reader, strings, globals, start, opcode)?;
    let value = associative
        .then(|| lower_reference_descriptor(reader, strings, globals, start, opcode))
        .transpose()?;
    *jump_target = Some(reader.u32(start, opcode)?);
    Ok(instruction(
        "enumerator_next",
        vec![serde_json::json!(id), key, value.unwrap_or(Value::Null)],
    ))
}

fn constant(value: &Value) -> Constant {
    match value {
        Value::Null => Constant::Null,
        Value::Number(n) => n
            .as_f64()
            .map(Constant::Number)
            .unwrap_or_else(|| Constant::Raw(value.clone())),
        Value::String(s) => Constant::String(s.clone()),
        Value::Array(items) => Constant::List(items.iter().map(constant).collect()),
        Value::Object(object) => match object.get("type").and_then(Value::as_u64) {
            Some(0) => object
                .get("resourcePath")
                .and_then(Value::as_str)
                .map(|v| Constant::Resource(v.into()))
                .unwrap_or_else(|| Constant::Raw(value.clone())),
            Some(1) => object
                .get("value")
                .and_then(Value::as_u64)
                .map(|v| Constant::TypeId(v as u32))
                .unwrap_or_else(|| Constant::Raw(value.clone())),
            Some(2) => object
                .get("value")
                .and_then(Value::as_u64)
                .map(|v| Constant::ProcedureId(v as u32))
                .unwrap_or_else(|| Constant::Raw(value.clone())),
            Some(3) => Constant::List(
                object
                    .get("values")
                    .and_then(Value::as_array)
                    .map(|v| v.iter().map(constant).collect())
                    .unwrap_or_default(),
            ),
            Some(4) => Constant::PositiveInfinity,
            Some(5) => Constant::NegativeInfinity,
            Some(6) => Constant::AssociativeList(
                object
                    .get("values")
                    .and_then(Value::as_array)
                    .map(|values| {
                        values
                            .iter()
                            .filter_map(|pair| {
                                let p = pair.as_array()?;
                                Some((constant(p.first()?), constant(p.get(1)?)))
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
            ),
            _ => Constant::Raw(value.clone()),
        },
        _ => Constant::Raw(value.clone()),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct CompiledJson {
    metadata: MetadataJson,
    strings: Vec<String>,
    #[serde(default)]
    resources: Option<Vec<String>>,
    #[serde(default)]
    global_procs: Option<Vec<u32>>,
    #[serde(default)]
    globals: Option<GlobalsJson>,
    #[serde(default)]
    global_init_proc: Option<ProcJson>,
    #[serde(default)]
    maps: Vec<MapJson>,
    #[serde(default)]
    interface: Option<String>,
    types: Vec<TypeJson>,
    procs: Vec<ProcJson>,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct MetadataJson {
    version: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct GlobalsJson {
    global_count: u32,
    names: Vec<String>,
    #[serde(rename = "Globals")]
    values: std::collections::BTreeMap<u32, Value>,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct TypeJson {
    path: String,
    #[serde(default)]
    parent: Option<u32>,
    #[serde(default)]
    init_proc: Option<u32>,
    #[serde(default)]
    procs: Vec<Vec<u32>>,
    #[serde(default)]
    verbs: Vec<String>,
    #[serde(default)]
    variables: std::collections::BTreeMap<String, Value>,
    #[serde(default)]
    global_variables: std::collections::BTreeMap<String, u32>,
    #[serde(default)]
    const_variables: Vec<String>,
    #[serde(default)]
    tmp_variables: Vec<String>,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ProcJson {
    #[serde(default)]
    owning_type_id: u32,
    name: String,
    #[serde(default)]
    attributes: u32,
    #[serde(default)]
    max_variable_id: u32,
    #[serde(default)]
    max_stack_size: u32,
    #[serde(default)]
    arguments: Vec<ArgumentJson>,
    #[serde(default)]
    locals: Vec<LocalJson>,
    #[serde(default)]
    source_info: Vec<SourceJson>,
    #[serde(default, deserialize_with = "deserialize_bytecode")]
    bytecode: Vec<u8>,
    #[serde(default)]
    is_verb: bool,
    #[serde(default)]
    verb_src: Option<u32>,
    #[serde(default)]
    verb_name: Option<String>,
    #[serde(default)]
    verb_category: Option<String>,
    #[serde(default)]
    verb_desc: Option<String>,
    #[serde(default)]
    invisibility: i8,
}
fn deserialize_bytecode<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<u8>, D::Error> {
    use base64::Engine;
    let encoded = String::deserialize(deserializer)?;
    base64::engine::general_purpose::STANDARD
        .decode(encoded)
        .map_err(serde::de::Error::custom)
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ArgumentJson {
    name: String,
    #[serde(default)]
    #[allow(dead_code)]
    r#type: u32,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct LocalJson {
    #[serde(default)]
    #[allow(dead_code)]
    offset: u32,
    #[serde(default)]
    #[allow(dead_code)]
    remove: Option<u32>,
    #[serde(default)]
    add: Option<String>,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct SourceJson {
    #[serde(default)]
    offset: u32,
    #[serde(default)]
    file: Option<u32>,
    #[serde(default)]
    line: u32,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct MapJson {
    max_x: u32,
    max_y: u32,
    max_z: u32,
    #[serde(default)]
    cell_definitions: std::collections::BTreeMap<String, CellJson>,
    #[serde(default)]
    blocks: Vec<BlockJson>,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct CellJson {
    name: String,
    #[serde(default)]
    turf: Option<MapObjectJson>,
    #[serde(default)]
    area: Option<MapObjectJson>,
    #[serde(default)]
    objects: Vec<MapObjectJson>,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct MapObjectJson {
    #[serde(rename = "Type")]
    type_id: u32,
    #[serde(default)]
    var_overrides: std::collections::BTreeMap<String, Value>,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct BlockJson {
    x: u32,
    y: u32,
    z: u32,
    width: u32,
    height: u32,
    #[serde(default)]
    cells: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn translates_observed_opendream_schema_and_preserves_input() {
        let ir = translate_slice(include_bytes!("../tests/fixtures/minimal.json")).unwrap();
        assert_eq!(ir.strings, ["hello"]);
        assert_eq!(ir.globals[0].value, Constant::Number(42.0));
        assert_eq!(ir.types[0].path, "/datum");
        assert_eq!(ir.types[0].procedure_chains["test"], vec![vec![0]]);
        assert!(ir.procedures[0]
            .lowering_error
            .as_deref()
            .unwrap()
            .contains("unsupported OpenDream bytecode version"));
        assert_eq!(ir.maps[0].blocks[0].cells, ["a"]);
        assert_eq!(
            ir.compiler.as_ref().unwrap().revision.as_deref(),
            Some(OPENDREAM_REVISION)
        );
        assert!(ir.metadata["opendream_document"]
            .get("OptionalErrors")
            .is_some());
    }
    #[test]
    fn rejects_non_object_root() {
        assert!(matches!(
            translate_slice(b"[]"),
            Err(Error::InvalidDocument(_))
        ));
    }

    #[test]
    fn lowers_references_assignment_and_byte_offset_jump() {
        // Push arg 0; assign local 0 (leaves value); jump over pop; return.
        let bytes = [0x06, 8, 0, 0x09, 9, 0, 0x0e, 12, 0, 0, 0, 0x51, 0x10];
        let instructions = lower_bytecode(&bytes, &[], &[]).unwrap();
        assert_eq!(
            instructions
                .iter()
                .map(|i| i.opcode.as_str())
                .collect::<Vec<_>>(),
            ["load_arg", "dup", "store_local", "jump", "pop", "return"]
        );
        assert_eq!(instructions[3].operands, [serde_json::json!(5)]);
    }

    #[test]
    fn unsupported_opcode_reports_exact_location() {
        let error = lower_bytecode(&[0x11, 0xff], &[], &[]).unwrap_err();
        assert_eq!(error.offset, 1);
        assert_eq!(error.opcode, Some(0xff));
        assert!(error.to_string().contains("unsupported OpenDream opcode"));
    }

    #[test]
    fn imports_real_pinned_compiler_output() {
        let program = translate_slice(include_bytes!("../tests/fixtures/arithmetic.json")).unwrap();
        assert_eq!(
            program.compiler.as_ref().unwrap().bytecode_version,
            "D1DA3EA63B1FC329D7C203D650F2128E"
        );
        let proc_ = &program.procedures[0];
        assert_eq!(proc_.name, "fixture_add");
        assert!(proc_.lowering_error.is_none());
        assert_eq!(
            proc_
                .instructions
                .iter()
                .map(|i| i.opcode.as_str())
                .collect::<Vec<_>>(),
            ["push_const", "return"]
        );
        assert_eq!(
            proc_.instructions[0].operands,
            [constant_operand(Constant::Number(42.0))]
        );
    }

    #[test]
    fn lowers_real_compiler_control_flow_references_and_call() {
        let program =
            translate_slice(include_bytes!("../tests/fixtures/bytecode_subset.json")).unwrap();
        assert_eq!(program.procedures.len(), 2);
        for proc_ in &program.procedures {
            assert!(
                proc_.lowering_error.is_none(),
                "{}: {:?}",
                proc_.name,
                proc_.lowering_error
            );
        }
        let flow = &program.procedures[1];
        assert!(flow
            .instructions
            .iter()
            .any(|i| i.opcode == "jump_if_false"));
        assert!(flow.instructions.iter().any(|i| i.opcode == "store_global"));
        assert!(flow.instructions.iter().any(|i| i.opcode == "call"));
    }

    #[test]
    fn lowers_pinned_object_list_and_dynamic_call_opcodes() {
        let strings = ["value".to_string(), "increment".to_string()];
        let bytes = [
            0x02, 3, 0, 0, 0, // PushType(3)
            0x2e, 1, 0, 0, 0, 0, // CreateObject(FromStack, argc=0)
            0x68, 0, 0, 0, 0, // DereferenceField("value")
            0x22, 2, 0, 0, 0,    // CreateList(2)
            0x69, // DereferenceIndex
            0x6a, 1, 0, 0, 0, 1, 2, 0, 0, 0, // owner.increment(one arg)
            0x20, 0x10,
        ];
        let instructions = lower_bytecode(&bytes, &strings, &[]).unwrap();
        assert_eq!(
            instructions
                .iter()
                .map(|i| i.opcode.as_str())
                .collect::<Vec<_>>(),
            [
                "push_const",
                "new_object_dynamic",
                "load_field",
                "list_new",
                "list_get",
                "call_virtual",
                "delete_object",
                "return"
            ]
        );
        assert_eq!(
            instructions[5].operands,
            [serde_json::json!("increment"), serde_json::json!(1)]
        );
    }

    #[test]
    fn normalizes_extended_call_argument_forms() {
        // GlobalProc(0), FromStackKeyed, stack size 2.
        let lowered = lower_bytecode(&[0x0a, 11, 0, 0, 0, 0, 2, 2, 0, 0, 0], &[], &[]).unwrap();
        assert_eq!(lowered[0].opcode, "call_ex");
        assert_eq!(
            lowered[0].operands,
            [
                serde_json::json!("global"),
                serde_json::json!(0),
                serde_json::json!("keyed"),
                serde_json::json!(1)
            ]
        );
        let error = lower_bytecode(&[0x0a, 11, 0, 0, 0, 0, 2, 1, 0, 0, 0], &[], &[]).unwrap_err();
        assert!(error.message.contains("must be even"));
    }

    #[test]
    fn expands_pinned_bulk_push_and_list_opcodes() {
        let bytes = [
            0x88, 2, 0, 0, 0, 0, 0, 0x80, 0x3f, 0, 0, 0, 0x40, // PushNFloats(1,2)
            0x90, 2, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, // CreateListNStrings
            0x10,
        ];
        let lowered = lower_bytecode(&bytes, &["a".into(), "b".into()], &[]).unwrap();
        assert_eq!(
            lowered
                .iter()
                .map(|i| i.opcode.as_str())
                .collect::<Vec<_>>(),
            [
                "push_const",
                "push_const",
                "push_const",
                "push_const",
                "list_new",
                "return"
            ]
        );
        assert_eq!(lowered[4].operands, [serde_json::json!(2)]);
    }

    #[test]
    fn normalizes_parent_call_with_procedure_context() {
        // Call SuperProc with no arguments, then return.
        let lowered =
            lower_bytecode_named(&[0x0a, 6, 0, 0, 0, 0, 0, 0x10], &[], &[], Some("increment"))
                .unwrap();
        assert_eq!(lowered[0].opcode, "call_parent");
        assert_eq!(
            lowered[0].operands,
            [serde_json::json!("increment"), serde_json::json!(0)]
        );
        let error = lower_bytecode(&[0x0a, 6, 0, 0, 0, 0, 0], &[], &[]).unwrap_err();
        assert!(error.message.contains("procedure-name context"));
    }

    #[test]
    fn lowers_null_jumps_and_semantic_host_calls() {
        let bytes = [
            0x11, 0x65, 12, 0, 0, 0,    // null; JumpIfNullNoPop(return)
            0x4f, // Output
            0x51, 0x51, 0x51, 0x51, 0x51, // padding instructions
            0x10,
        ];
        let lowered = lower_bytecode(&bytes, &[], &[]).unwrap();
        assert_eq!(lowered[1].opcode, "jump_if_null_keep");
        assert_eq!(
            lowered[2].operands,
            [serde_json::json!("output"), serde_json::json!(2)]
        );
        assert_eq!(lowered[1].operands.last(), Some(&serde_json::json!(8)));
    }

    #[test]
    fn expands_pinned_reference_peephole_opcodes() {
        let bytes = [
            0x86, 9, 0, 0, 0, 0, 0, // local 0 then field string 0
            0x99, 9, 1, 1, 0, 0, 0, // local 1 indexed by string 1
            0x97, 9, 2, // return local 2
        ];
        let lowered = lower_bytecode(&bytes, &["value".into(), "key".into()], &[]).unwrap();
        assert_eq!(
            lowered
                .iter()
                .map(|i| i.opcode.as_str())
                .collect::<Vec<_>>(),
            [
                "load_local",
                "load_field",
                "load_local",
                "push_const",
                "list_get",
                "load_local",
                "return"
            ]
        );
    }

    #[test]
    fn lowers_pinned_numeric_and_world_builtin_contracts() {
        let bytes = [
            0x01, 0x24, 0x2a, 0x2b, 0x2c, 0x40, 0x42, 0x4a, 0x4b, 0x4c, 0x52, 0x75, 0x77, 0x79,
            0x80, 0x81, 0x82, 0x83, 0x10,
        ];
        let lowered = lower_bytecode(&bytes, &[], &[]).unwrap();
        assert_eq!(
            lowered
                .iter()
                .map(|i| i.opcode.as_str())
                .collect::<Vec<_>>(),
            [
                "shift_left",
                "bit_and",
                "bit_xor",
                "bit_or",
                "bit_not",
                "shift_right",
                "pow",
                "host_call",
                "host_call",
                "is_null",
                "prob",
                "host_call",
                "host_call",
                "sin",
                "sqrt",
                "log",
                "ln",
                "abs",
                "return"
            ]
        );
    }

    #[test]
    fn lowers_pinned_short_circuit_switch_and_exception_contracts() {
        let and_ = lower_bytecode(&[0x15, 5, 0, 0, 0, 0x10], &[], &[]).unwrap();
        assert_eq!(and_[0].opcode, "boolean_and");
        assert_eq!(and_[0].operands, [serde_json::json!(1)]);

        let switch = lower_bytecode(&[0x8d, 0, 0, 0x80, 0x3f, 9, 0, 0, 0, 0x10], &[], &[]).unwrap();
        assert_eq!(switch[0].opcode, "switch_float");
        assert_eq!(
            switch[0].operands,
            [serde_json::json!(1.0), serde_json::json!(1)]
        );

        let try_ = lower_bytecode(&[0x6f, 7, 0, 0, 0, 9, 2, 0x71, 0x10], &[], &[]).unwrap();
        assert_eq!(try_[0].opcode, "try_begin");
        assert_eq!(
            try_[0].operands,
            [serde_json::json!(2), serde_json::json!(1)]
        );
        assert_eq!(try_[1].opcode, "try_end");

        let error =
            lower_bytecode(&[0x6f, 6, 0, 0, 0, 10, 0, 0, 0, 0], &[], &["g".into()]).unwrap_err();
        assert!(error.message.contains("must be a local"));
    }
}
