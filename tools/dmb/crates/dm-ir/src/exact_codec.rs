//! Exact, versioned byte form of declaration metadata, for stored front-end records (`dm_tree::tree_codec`).
//!
//! `canonical_bytes` is a semantic fingerprint and is not invertible (it drops relative spans); this form keeps every field,
//! so `decode(encode(x)) == x` and re-encoding gives the same bytes. Shared `Arc`s are not interned here: the caller
//! interns whole `DeclarationMeaning`s. `SemanticValue::ModifiedInstance` holds syntax and captured resources and has no
//! stored form: encoding it is an error, and the caller stores nothing.
use crate::{
    ArrayDeclaration, DeclarationMeaning, DeclaredTypeKnowledge, ExpressionToken, OpaqueFieldBase, Parameter,
    ProcedureIdentity, ProcedureMetadata, ProcedureSetting, ProcedureSettingNode, ProcedureSignature, SemanticValue,
    SettingOperation, SymbolId, SymbolicExpression,
};
use dm_syntax::{Span, TokenKind};
use std::sync::Arc;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CodecError(pub String);
impl std::fmt::Display for CodecError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for CodecError {}
pub type CodecResult<T> = Result<T, CodecError>;
fn error<T>(message: impl Into<String>) -> CodecResult<T> {
    Err(CodecError(message.into()))
}

/// The symbols a record writes by position (`Writer::use_dictionary`), with their spellings where known: a spelling the
/// dictionary holds (a token text in a canonical declaration form) is written by position too.
#[derive(Debug, Default)]
pub struct Dictionary {
    positions: std::collections::HashMap<SymbolId, u32>,
    ids: Vec<SymbolId>,
    texts: Vec<Option<Arc<str>>>,
}
impl Dictionary {
    pub fn new(entries: impl IntoIterator<Item = (SymbolId, Option<Arc<str>>)>) -> Arc<Self> {
        let mut dictionary = Self::default();
        for (id, text) in entries {
            dictionary.positions.entry(id).or_insert(dictionary.ids.len() as u32);
            dictionary.ids.push(id);
            dictionary.texts.push(text);
        }
        Arc::new(dictionary)
    }
    /// The position of `text` when the dictionary holds exactly this spelling.
    fn text_position(&self, text: &str) -> Option<u32> {
        let at = *self.positions.get(&SymbolId::of(text))?;
        (self.texts[at as usize].as_deref() == Some(text)).then_some(at)
    }
}
/// Little-endian writer with LEB128 lengths and counts. With a dictionary (`use_dictionary`), a symbol it holds is written as
/// its position (a varint) instead of its eight id bytes.
#[derive(Default)]
pub struct Writer {
    pub bytes: Vec<u8>,
    dictionary: Option<Arc<Dictionary>>,
}
impl Writer {
    pub fn with_capacity(capacity: usize) -> Self {
        Self { bytes: Vec::with_capacity(capacity), dictionary: None }
    }
    /// Write the symbols of `dictionary` by position from here on; the reader passes the same list (`Reader::use_dictionary`).
    pub fn use_dictionary(&mut self, dictionary: Arc<Dictionary>) {
        self.dictionary = Some(dictionary);
    }
    /// An empty writer with this writer's dictionary (to encode a part elsewhere the same way).
    pub fn sibling(&self) -> Self {
        Self { bytes: Vec::new(), dictionary: self.dictionary.clone() }
    }
    /// Start a part whose length is written before it (`end_sized`): a reader can take it whole without decoding it.
    pub fn begin_sized(&mut self) -> usize {
        self.bytes.extend_from_slice(&[0; 4]);
        self.bytes.len()
    }
    pub fn end_sized(&mut self, start: usize) -> CodecResult<()> {
        let length = u32::try_from(self.bytes.len() - start).map_err(|_| CodecError("part too large".into()))?;
        self.bytes[start - 4..start].copy_from_slice(&length.to_le_bytes());
        Ok(())
    }
    pub fn u8(&mut self, value: u8) {
        self.bytes.push(value);
    }
    pub fn bool(&mut self, value: bool) {
        self.bytes.push(u8::from(value));
    }
    pub fn var(&mut self, mut value: u64) {
        loop {
            let byte = (value & 0x7f) as u8;
            value >>= 7;
            if value == 0 {
                self.bytes.push(byte);
                return;
            }
            self.bytes.push(byte | 0x80);
        }
    }
    pub fn usize(&mut self, value: usize) {
        self.var(value as u64);
    }
    pub fn u32(&mut self, value: u32) {
        self.var(u64::from(value));
    }
    pub fn u64(&mut self, value: u64) {
        self.bytes.extend_from_slice(&value.to_le_bytes());
    }
    pub fn u128(&mut self, value: u128) {
        self.bytes.extend_from_slice(&value.to_le_bytes());
    }
    pub fn symbol(&mut self, id: SymbolId) {
        match self.dictionary.as_ref().and_then(|dictionary| dictionary.positions.get(&id).copied()) {
            Some(at) => self.var(u64::from(at) + 1),
            None => {
                if self.dictionary.is_some() {
                    self.u8(0);
                }
                self.u64(id.bits());
            }
        }
    }
    pub fn option_symbol(&mut self, id: Option<SymbolId>) {
        self.bool(id.is_some());
        if let Some(id) = id {
            self.symbol(id);
        }
    }
    pub fn bytes(&mut self, bytes: &[u8]) {
        self.usize(bytes.len());
        self.bytes.extend_from_slice(bytes);
    }
    pub fn str(&mut self, text: &str) {
        self.bytes(text.as_bytes());
    }
}

/// The reader of `Writer`'s bytes; every read is bounds-checked (a short or corrupt record is an error, never a panic).
pub struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
    dictionary: Option<Arc<Dictionary>>,
}
impl<'a> Reader<'a> {
    pub fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, at: 0, dictionary: None }
    }
    /// The writer's dictionary (`Writer::use_dictionary`), from the same point of the record.
    pub fn use_dictionary(&mut self, dictionary: Arc<Dictionary>) {
        self.dictionary = Some(dictionary);
    }
    /// A writer that writes symbols as this reader reads them (to compare a value with stored bytes by encoding it).
    pub fn writer_for_comparison(&self) -> Writer {
        Writer { bytes: Vec::new(), dictionary: self.dictionary.clone() }
    }
    /// A reader of `bytes` with this reader's dictionary.
    pub fn sibling<'b>(&self, bytes: &'b [u8]) -> Reader<'b> {
        Reader { bytes, at: 0, dictionary: self.dictionary.clone() }
    }
    /// A part written between `Writer::begin_sized` and `end_sized`.
    pub fn sized(&mut self) -> CodecResult<&'a [u8]> {
        let length = u32::from_le_bytes(self.take(4)?.try_into().expect("four bytes")) as usize;
        self.take(length)
    }
    pub fn is_empty(&self) -> bool {
        self.at == self.bytes.len()
    }
    pub fn position(&self) -> usize {
        self.at
    }
    fn take(&mut self, length: usize) -> CodecResult<&'a [u8]> {
        let end = self.at.checked_add(length).filter(|&end| end <= self.bytes.len());
        match end {
            Some(end) => {
                let slice = &self.bytes[self.at..end];
                self.at = end;
                Ok(slice)
            }
            None => error(format!("record truncated at byte {}", self.at)),
        }
    }
    /// Exactly `length` raw bytes (a fixed-size field such as a magic number).
    pub fn bytes_exact(&mut self, length: usize) -> CodecResult<&'a [u8]> {
        self.take(length)
    }
    pub fn u8(&mut self) -> CodecResult<u8> {
        Ok(self.take(1)?[0])
    }
    pub fn bool(&mut self) -> CodecResult<bool> {
        match self.u8()? {
            0 => Ok(false),
            1 => Ok(true),
            other => error(format!("invalid flag byte {other}")),
        }
    }
    pub fn var(&mut self) -> CodecResult<u64> {
        let mut value = 0u64;
        let mut shift = 0;
        loop {
            let byte = self.u8()?;
            if shift >= 64 {
                return error("varint overflow");
            }
            value |= u64::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                return Ok(value);
            }
            shift += 7;
        }
    }
    pub fn usize(&mut self) -> CodecResult<usize> {
        usize::try_from(self.var()?).map_err(|_| CodecError("count overflow".into()))
    }
    /// A count of items each at least one byte long, bounded by what is left (a corrupt count never allocates).
    pub fn count(&mut self) -> CodecResult<usize> {
        let count = self.usize()?;
        if count > self.bytes.len() - self.at {
            return error(format!("count {count} exceeds the record"));
        }
        Ok(count)
    }
    pub fn u32(&mut self) -> CodecResult<u32> {
        u32::try_from(self.var()?).map_err(|_| CodecError("u32 overflow".into()))
    }
    pub fn u64(&mut self) -> CodecResult<u64> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().expect("eight bytes")))
    }
    pub fn u128(&mut self) -> CodecResult<u128> {
        Ok(u128::from_le_bytes(self.take(16)?.try_into().expect("sixteen bytes")))
    }
    pub fn symbol(&mut self) -> CodecResult<SymbolId> {
        if self.dictionary.is_none() {
            return Ok(SymbolId::from_stored_bits(self.u64()?));
        }
        let at = self.var()?;
        if at == 0 {
            return Ok(SymbolId::from_stored_bits(self.u64()?));
        }
        let dictionary = self.dictionary.as_ref().expect("dictionary");
        usize::try_from(at - 1)
            .ok()
            .and_then(|at| dictionary.ids.get(at).copied())
            .ok_or_else(|| CodecError(format!("symbol position {at} outside the dictionary")))
    }
    pub fn option_symbol(&mut self) -> CodecResult<Option<SymbolId>> {
        Ok(if self.bool()? { Some(self.symbol()?) } else { None })
    }
    pub fn bytes(&mut self) -> CodecResult<&'a [u8]> {
        let length = self.usize()?;
        self.take(length)
    }
    pub fn str(&mut self) -> CodecResult<&'a str> {
        std::str::from_utf8(self.bytes()?).map_err(|_| CodecError("invalid utf-8".into()))
    }
}

pub fn token_kind(byte: u8) -> CodecResult<TokenKind> {
    Ok(match byte {
        0 => TokenKind::Ident,
        1 => TokenKind::Number,
        2 => TokenKind::String,
        3 => TokenKind::Resource,
        4 => TokenKind::Interpolation,
        5 => TokenKind::Operator,
        6 => TokenKind::Punctuation,
        7 => TokenKind::Whitespace,
        8 => TokenKind::Newline,
        9 => TokenKind::Comment,
        10 => TokenKind::Unknown,
        other => return error(format!("invalid token kind {other}")),
    })
}
pub fn token_kind_byte(kind: TokenKind) -> u8 {
    match kind {
        TokenKind::Ident => 0,
        TokenKind::Number => 1,
        TokenKind::String => 2,
        TokenKind::Resource => 3,
        TokenKind::Interpolation => 4,
        TokenKind::Operator => 5,
        TokenKind::Punctuation => 6,
        TokenKind::Whitespace => 7,
        TokenKind::Newline => 8,
        TokenKind::Comment => 9,
        TokenKind::Unknown => 10,
    }
}
fn write_span(out: &mut Writer, span: Span) {
    out.usize(span.start);
    out.usize(span.end);
}
fn read_span(input: &mut Reader<'_>) -> CodecResult<Span> {
    Ok(Span { start: input.usize()?, end: input.usize()? })
}

impl SymbolicExpression {
    pub fn encode_exact(&self, out: &mut Writer) {
        out.usize(self.tokens.len());
        for token in self.tokens.iter() {
            out.u8(token_kind_byte(token.kind));
            out.symbol(token.text);
            write_span(out, token.relative_span);
        }
    }
    pub fn decode_exact(input: &mut Reader<'_>) -> CodecResult<Self> {
        let count = input.count()?;
        let mut tokens = Vec::with_capacity(count);
        for _ in 0..count {
            tokens.push(ExpressionToken {
                kind: token_kind(input.u8()?)?,
                text: input.symbol()?,
                relative_span: read_span(input)?,
            });
        }
        Ok(Self { tokens: tokens.into() })
    }
}
fn write_expression(out: &mut Writer, value: Option<&SymbolicExpression>) {
    out.bool(value.is_some());
    if let Some(value) = value {
        value.encode_exact(out);
    }
}
fn read_expression(input: &mut Reader<'_>) -> CodecResult<Option<SymbolicExpression>> {
    Ok(if input.bool()? { Some(SymbolicExpression::decode_exact(input)?) } else { None })
}

impl ArrayDeclaration {
    pub fn encode_exact(&self, out: &mut Writer) {
        out.option_symbol(self.element_type);
        out.usize(self.dimensions.len());
        for dimension in self.dimensions.iter() {
            write_expression(out, dimension.as_ref());
        }
    }
    pub fn decode_exact(input: &mut Reader<'_>) -> CodecResult<Self> {
        let element_type = input.option_symbol()?;
        let count = input.count()?;
        let mut dimensions = Vec::with_capacity(count);
        for _ in 0..count {
            dimensions.push(read_expression(input)?);
        }
        Ok(Self { dimensions: dimensions.into(), element_type })
    }
}
fn write_array(out: &mut Writer, value: Option<&Arc<ArrayDeclaration>>) {
    out.bool(value.is_some());
    if let Some(value) = value {
        value.encode_exact(out);
    }
}
fn read_array(input: &mut Reader<'_>) -> CodecResult<Option<Arc<ArrayDeclaration>>> {
    Ok(if input.bool()? { Some(Arc::new(ArrayDeclaration::decode_exact(input)?)) } else { None })
}

impl Parameter {
    pub fn encode_exact(&self, out: &mut Writer) {
        out.symbol(self.name);
        out.option_symbol(self.declared_type);
        out.option_symbol(self.list_element_type);
        out.u32(self.flags);
        write_array(out, self.array.as_ref());
        write_expression(out, self.default.as_ref());
        write_expression(out, self.input_annotation.as_ref());
        write_expression(out, self.source_expression.as_ref());
        write_span(out, self.relative_span);
    }
    pub fn decode_exact(input: &mut Reader<'_>) -> CodecResult<Self> {
        Ok(Self {
            name: input.symbol()?,
            declared_type: input.option_symbol()?,
            list_element_type: input.option_symbol()?,
            flags: input.u32()?,
            array: read_array(input)?,
            default: read_expression(input)?,
            input_annotation: read_expression(input)?,
            source_expression: read_expression(input)?,
            relative_span: read_span(input)?,
        })
    }
}

impl ProcedureSignature {
    pub fn encode_exact(&self, out: &mut Writer) {
        out.usize(self.parameters.len());
        for parameter in self.parameters.iter() {
            parameter.encode_exact(out);
        }
        out.bool(self.variadic);
        write_expression(out, self.return_annotation.as_ref());
    }
    pub fn decode_exact(input: &mut Reader<'_>) -> CodecResult<Self> {
        let count = input.count()?;
        let mut parameters = Vec::with_capacity(count);
        for _ in 0..count {
            parameters.push(Parameter::decode_exact(input)?);
        }
        Ok(Self {
            parameters: parameters.into(),
            variadic: input.bool()?,
            return_annotation: read_expression(input)?,
        })
    }
}

fn write_settings(out: &mut Writer, nodes: &[ProcedureSettingNode]) {
    out.usize(nodes.len());
    for node in nodes {
        match node {
            ProcedureSettingNode::Setting(setting) => {
                out.u8(0);
                out.symbol(setting.name);
                out.u8(match setting.operation {
                    SettingOperation::Assign => 0,
                    SettingOperation::In => 1,
                });
                setting.value.encode_exact(out);
            }
            ProcedureSettingNode::Conditional { condition, then_branch, else_branch } => {
                out.u8(1);
                condition.encode_exact(out);
                write_settings(out, then_branch);
                write_settings(out, else_branch);
            }
            ProcedureSettingNode::UnsupportedContext { canonical_header, children } => {
                out.u8(2);
                canonical_header.encode_exact(out);
                write_settings(out, children);
            }
        }
    }
}
fn read_settings(input: &mut Reader<'_>, depth: usize) -> CodecResult<Arc<[ProcedureSettingNode]>> {
    if depth > 256 {
        return error("setting nesting too deep");
    }
    let count = input.count()?;
    let mut nodes = Vec::with_capacity(count);
    for _ in 0..count {
        nodes.push(match input.u8()? {
            0 => ProcedureSettingNode::Setting(ProcedureSetting {
                name: input.symbol()?,
                operation: match input.u8()? {
                    0 => SettingOperation::Assign,
                    1 => SettingOperation::In,
                    other => return error(format!("invalid setting operation {other}")),
                },
                value: SymbolicExpression::decode_exact(input)?,
            }),
            1 => ProcedureSettingNode::Conditional {
                condition: SymbolicExpression::decode_exact(input)?,
                then_branch: read_settings(input, depth + 1)?,
                else_branch: read_settings(input, depth + 1)?,
            },
            2 => ProcedureSettingNode::UnsupportedContext {
                canonical_header: SymbolicExpression::decode_exact(input)?,
                children: read_settings(input, depth + 1)?,
            },
            other => return error(format!("invalid setting node {other}")),
        });
    }
    Ok(nodes.into())
}

impl ProcedureMetadata {
    pub fn encode_exact(&self, out: &mut Writer) {
        self.signature.encode_exact(out);
        write_settings(out, &self.settings);
    }
    pub fn decode_exact(input: &mut Reader<'_>) -> CodecResult<Self> {
        Ok(Self { signature: ProcedureSignature::decode_exact(input)?, settings: read_settings(input, 0)? })
    }
}

impl SemanticValue {
    /// `Err` for a modified instance (no stored form).
    pub fn encode_exact(&self, out: &mut Writer) -> CodecResult<()> {
        match self {
            Self::Null => out.u8(0),
            Self::NumberBits(bits) => {
                out.u8(1);
                out.bytes.extend_from_slice(&bits.to_le_bytes());
            }
            Self::Text(text) => {
                out.u8(2);
                out.bytes(text);
            }
            Self::Type(path) => {
                out.u8(3);
                out.symbol(*path);
            }
            Self::Resource(path) => {
                out.u8(4);
                out.symbol(*path);
            }
            Self::List(entries) => {
                out.u8(5);
                out.usize(entries.len());
                for (key, value) in entries.iter() {
                    out.bool(key.is_some());
                    if let Some(key) = key {
                        key.encode_exact(out)?;
                    }
                    value.encode_exact(out)?;
                }
            }
            Self::Procedure(procedure) => {
                out.u8(6);
                out.symbol(procedure.owner);
                out.symbol(procedure.name);
                out.bool(procedure.verb);
                out.u32(procedure.occurrence);
            }
            Self::ModifiedInstance(_) => return error("a modified instance has no stored form"),
        }
        Ok(())
    }
    pub fn decode_exact(input: &mut Reader<'_>) -> CodecResult<Self> {
        Self::decode_at(input, 0)
    }
    fn decode_at(input: &mut Reader<'_>, depth: usize) -> CodecResult<Self> {
        if depth > 256 {
            return error("value nesting too deep");
        }
        Ok(match input.u8()? {
            0 => Self::Null,
            1 => Self::NumberBits(u32::from_le_bytes(input.take(4)?.try_into().expect("four bytes"))),
            2 => Self::Text(Arc::from(input.bytes()?)),
            3 => Self::Type(input.symbol()?),
            4 => Self::Resource(input.symbol()?),
            5 => {
                let count = input.count()?;
                let mut entries = Vec::with_capacity(count);
                for _ in 0..count {
                    let key = if input.bool()? { Some(Self::decode_at(input, depth + 1)?) } else { None };
                    entries.push((key, Self::decode_at(input, depth + 1)?));
                }
                Self::List(entries.into())
            }
            6 => Self::Procedure(ProcedureIdentity {
                owner: input.symbol()?,
                name: input.symbol()?,
                verb: input.bool()?,
                occurrence: input.u32()?,
            }),
            other => return error(format!("invalid semantic value {other}")),
        })
    }
}

impl OpaqueFieldBase {
    pub fn encode_exact(&self, out: &mut Writer) {
        out.symbol(self.owner);
        out.symbol(self.name);
        match self.declared_type {
            DeclaredTypeKnowledge::Unsupported => out.u8(0),
            DeclaredTypeKnowledge::Known(path) => {
                out.u8(1);
                out.symbol(path);
            }
            DeclaredTypeKnowledge::KnownUntyped => out.u8(2),
        }
    }
    pub fn decode_exact(input: &mut Reader<'_>) -> CodecResult<Self> {
        Ok(Self {
            owner: input.symbol()?,
            name: input.symbol()?,
            declared_type: match input.u8()? {
                0 => DeclaredTypeKnowledge::Unsupported,
                1 => DeclaredTypeKnowledge::Known(input.symbol()?),
                2 => DeclaredTypeKnowledge::KnownUntyped,
                other => return error(format!("invalid declared type knowledge {other}")),
            },
        })
    }
}

/// The token form the adapter writes for a declaration header (`dm_tree` `adapter::canonical`): this header, then per token
/// an adjacency byte, a kind byte, the text length (u64) and the text.
const TOKEN_HEADER: &[u8] = b"dm-declaration-tokens-v1\0";
fn canonical_tokens(bytes: &[u8]) -> Option<Vec<(u8, u8, &str)>> {
    let mut rest = bytes.strip_prefix(TOKEN_HEADER)?;
    let mut tokens = Vec::new();
    while !rest.is_empty() {
        let (&adjacency, after) = rest.split_first()?;
        let (&kind, after) = after.split_first()?;
        if adjacency > 2 || kind > 15 {
            return None;
        }
        let length = usize::try_from(u64::from_le_bytes(after.get(..8)?.try_into().ok()?)).ok()?;
        let text = std::str::from_utf8(after.get(8..8usize.checked_add(length)?)?).ok()?;
        tokens.push((adjacency, kind, text));
        rest = &after[8 + length..];
    }
    Some(tokens)
}
/// The canonical bytes, in token form when they are one (each spelling the dictionary holds by its position), else raw. The
/// token form rebuilds exactly the same bytes.
fn write_canonical(out: &mut Writer, bytes: &[u8]) {
    match canonical_tokens(bytes) {
        Some(tokens) => {
            out.u8(1);
            out.usize(tokens.len());
            for (adjacency, kind, text) in tokens {
                out.u8(adjacency << 4 | kind);
                match out.dictionary.as_ref().and_then(|dictionary| dictionary.text_position(text)) {
                    Some(at) => out.var(u64::from(at) + 1),
                    None => {
                        out.var(0);
                        out.str(text);
                    }
                }
            }
        }
        None => {
            out.u8(0);
            out.bytes(bytes);
        }
    }
}
fn read_canonical(input: &mut Reader<'_>) -> CodecResult<Arc<[u8]>> {
    match input.u8()? {
        0 => Ok(Arc::from(input.bytes()?)),
        1 => {
            let count = input.count()?;
            let mut bytes = TOKEN_HEADER.to_vec();
            for _ in 0..count {
                let packed = input.u8()?;
                let (adjacency, kind) = (packed >> 4, packed & 15);
                if adjacency > 2 {
                    return error("invalid canonical token adjacency");
                }
                let at = input.var()?;
                let text: &str = if at == 0 {
                    input.str()?
                } else {
                    let dictionary = input.dictionary.as_ref().ok_or_else(|| CodecError("a spelling position without a dictionary".into()))?;
                    let text = usize::try_from(at - 1)
                        .ok()
                        .and_then(|at| dictionary.texts.get(at))
                        .and_then(|text| text.as_deref())
                        .ok_or_else(|| CodecError(format!("spelling position {at} outside the dictionary")))?;
                    bytes.extend_from_slice(&[adjacency, kind]);
                    bytes.extend_from_slice(&(text.len() as u64).to_le_bytes());
                    bytes.extend_from_slice(text.as_bytes());
                    continue;
                };
                bytes.extend_from_slice(&[adjacency, kind]);
                bytes.extend_from_slice(&(text.len() as u64).to_le_bytes());
                bytes.extend_from_slice(text.as_bytes());
            }
            Ok(bytes.into())
        }
        other => error(format!("invalid canonical form {other}")),
    }
}

impl DeclarationMeaning {
    /// `Err` when a part has no stored form (a modified-instance constant).
    pub fn encode_exact(&self, out: &mut Writer) -> CodecResult<()> {
        out.bool(self.inherited_opaque.is_some());
        if let Some(base) = &self.inherited_opaque {
            base.encode_exact(out);
        }
        out.option_symbol(self.declared_type);
        out.option_symbol(self.list_element_type);
        out.option_symbol(self.display_name);
        out.u32(self.flags);
        out.bool(self.procedure.is_some());
        if let Some(procedure) = &self.procedure {
            procedure.encode_exact(out);
        }
        write_array(out, self.array.as_ref());
        write_expression(out, self.initializer.as_ref());
        // The formal default is usually the initializer itself: written once.
        match (&self.declared_initializer, &self.initializer) {
            (None, _) => out.u8(0),
            (Some(declared), Some(initializer))
                if Arc::ptr_eq(&declared.tokens, &initializer.tokens) || declared == initializer =>
            {
                out.u8(1)
            }
            (Some(declared), _) => {
                out.u8(2);
                declared.encode_exact(out);
            }
        }
        out.bool(self.resolved_constant.is_some());
        if let Some(value) = &self.resolved_constant {
            value.encode_exact(out)?;
        }
        write_canonical(out, &self.canonical);
        Ok(())
    }
    pub fn decode_exact(input: &mut Reader<'_>) -> CodecResult<Self> {
        let inherited_opaque = if input.bool()? { Some(OpaqueFieldBase::decode_exact(input)?) } else { None };
        let declared_type = input.option_symbol()?;
        let list_element_type = input.option_symbol()?;
        let display_name = input.option_symbol()?;
        let flags = input.u32()?;
        let procedure = if input.bool()? { Some(Arc::new(ProcedureMetadata::decode_exact(input)?)) } else { None };
        let array = read_array(input)?;
        let initializer = read_expression(input)?;
        let declared_initializer = match input.u8()? {
            0 => None,
            1 => Some(initializer.clone().ok_or_else(|| CodecError("a shared default without an initializer".into()))?),
            2 => Some(SymbolicExpression::decode_exact(input)?),
            other => return error(format!("invalid formal default tag {other}")),
        };
        Ok(Self {
            inherited_opaque,
            declared_type,
            list_element_type,
            display_name,
            flags,
            procedure,
            array,
            initializer,
            declared_initializer,
            resolved_constant: if input.bool()? { Some(SemanticValue::decode_exact(input)?) } else { None },
            canonical: read_canonical(input)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn expression(texts: &[(&str, TokenKind, usize)]) -> SymbolicExpression {
        let mut at = 0;
        SymbolicExpression {
            tokens: texts
                .iter()
                .map(|&(text, kind, gap)| {
                    at += gap;
                    let token = ExpressionToken {
                        kind,
                        text: SymbolId::of(text),
                        relative_span: Span { start: at, end: at + text.len() },
                    };
                    at += text.len();
                    token
                })
                .collect(),
        }
    }
    fn round_trip(meaning: &DeclarationMeaning) {
        round_trip_with(meaning, None);
        // With a dictionary holding some of the symbols: the others are written whole.
        round_trip_with(
            meaning,
            Some(Dictionary::new(
                ["/mob", "a", "Kick", "+", "var"].map(|text| (SymbolId::of(text), Some(Arc::from(text)))).into_iter()
                    .chain([(SymbolId::of("unspelled"), None)]),
            )),
        );
    }
    fn round_trip_with(meaning: &DeclarationMeaning, dictionary: Option<Arc<Dictionary>>) {
        let mut out = Writer::default();
        if let Some(dictionary) = &dictionary {
            out.use_dictionary(Arc::clone(dictionary));
        }
        meaning.encode_exact(&mut out).unwrap();
        let reader = |bytes| {
            let mut input = Reader::new(bytes);
            if let Some(dictionary) = &dictionary {
                input.use_dictionary(Arc::clone(dictionary));
            }
            input
        };
        let mut input = reader(&out.bytes);
        let decoded = DeclarationMeaning::decode_exact(&mut input).unwrap();
        assert!(input.is_empty());
        assert_eq!(&decoded, meaning);
        assert_eq!(decoded.canonical_bytes(), meaning.canonical_bytes());
        let mut again = Writer::default();
        if let Some(dictionary) = &dictionary {
            again.use_dictionary(Arc::clone(dictionary));
        }
        decoded.encode_exact(&mut again).unwrap();
        assert_eq!(again.bytes, out.bytes, "re-encoding a decoded meaning changed its bytes");
        // Every truncation is an error, never a panic or a shorter value.
        for length in 0..out.bytes.len() {
            assert!(DeclarationMeaning::decode_exact(&mut reader(&out.bytes[..length])).is_err());
        }
    }
    fn declared_type_flag(knowledge: &DeclaredTypeKnowledge) -> u32 {
        match knowledge {
            DeclaredTypeKnowledge::Known(_) => 1,
            DeclaredTypeKnowledge::KnownUntyped => 2,
            DeclaredTypeKnowledge::Unsupported => 3,
        }
    }
    #[test]
    fn every_declaration_meaning_part_round_trips_exactly() {
        use TokenKind::*;
        round_trip(&DeclarationMeaning::default());
        let value = expression(&[("list", Ident, 0), ("(", Punctuation, 0), ("1", Number, 0), (")", Punctuation, 0)]);
        // Adjacency the canonical form folds away: a gap of two spaces against one.
        let spaced = expression(&[("a", Ident, 0), ("+", Operator, 2), ("b", Ident, 1)]);
        let parameter = Parameter {
            name: SymbolId::of("target"),
            declared_type: Some(SymbolId::of("/mob")),
            list_element_type: Some(SymbolId::of("/obj")),
            flags: 0x41,
            array: Some(Arc::new(ArrayDeclaration {
                dimensions: vec![None, Some(spaced.clone())].into(),
                element_type: Some(SymbolId::of("/datum")),
            })),
            default: Some(value.clone()),
            input_annotation: Some(spaced.clone()),
            source_expression: None,
            relative_span: Span { start: 3, end: 17 },
        };
        let procedure = ProcedureMetadata {
            signature: ProcedureSignature {
                parameters: vec![parameter.clone(), Parameter { relative_span: Span { start: 19, end: 20 }, ..parameter }]
                    .into(),
                variadic: true,
                return_annotation: Some(value.clone()),
            },
            settings: vec![
                ProcedureSettingNode::Setting(ProcedureSetting {
                    name: SymbolId::of("name"),
                    operation: SettingOperation::Assign,
                    value: expression(&[("\"Kick\"", String, 0)]),
                }),
                ProcedureSettingNode::Conditional {
                    condition: spaced.clone(),
                    then_branch: vec![ProcedureSettingNode::UnsupportedContext {
                        canonical_header: value.clone(),
                        children: vec![ProcedureSettingNode::Setting(ProcedureSetting {
                            name: SymbolId::of("src"),
                            operation: SettingOperation::In,
                            value: expression(&[("view", Ident, 0)]),
                        })]
                        .into(),
                    }]
                    .into(),
                    else_branch: Vec::new().into(),
                },
            ]
            .into(),
        };
        let constant = SemanticValue::List(
            vec![
                (None, SemanticValue::Null),
                (Some(SemanticValue::Text(Arc::from(&b"k\xff"[..]))), SemanticValue::NumberBits(0x3f80_0000)),
                (Some(SemanticValue::Type(SymbolId::of("/obj"))), SemanticValue::Resource(SymbolId::of("'a.dmi'"))),
                (
                    None,
                    SemanticValue::Procedure(ProcedureIdentity {
                        owner: SymbolId::of("/mob"),
                        name: SymbolId::of("kick"),
                        verb: true,
                        occurrence: 300,
                    }),
                ),
                (None, SemanticValue::List(vec![(None, SemanticValue::NumberBits(7))].into())),
            ]
            .into(),
        );
        for declared_type in
            [DeclaredTypeKnowledge::Known(SymbolId::of("/list")), DeclaredTypeKnowledge::KnownUntyped, DeclaredTypeKnowledge::Unsupported]
        {
            round_trip(&DeclarationMeaning {
                inherited_opaque: Some(OpaqueFieldBase {
                    owner: SymbolId::of("/atom"),
                    name: SymbolId::of("icon"),
                    declared_type,
                }),
                declared_type: Some(SymbolId::of("/icon")),
                list_element_type: None,
                display_name: Some(SymbolId::of("Kick")),
                flags: 0x8000_0001,
                procedure: Some(Arc::new(procedure.clone())),
                array: Some(Arc::new(ArrayDeclaration { dimensions: vec![Some(value.clone())].into(), element_type: None })),
                initializer: Some(spaced.clone()),
                declared_initializer: Some(value.clone()),
                resolved_constant: Some(constant.clone()),
                canonical: Arc::from(&b"canonical\0bytes"[..]),
            });
            // A canonical header in the adapter's token form (spellings in and out of the dictionary, a zero-length one).
            let mut tokens = TOKEN_HEADER.to_vec();
            for (adjacency, kind, text) in [(0u8, 0u8, "var"), (1, 6, "/"), (2, 5, "+"), (0, 2, "\"text λ\""), (0, 10, "")] {
                tokens.extend_from_slice(&[adjacency, kind]);
                tokens.extend_from_slice(&(text.len() as u64).to_le_bytes());
                tokens.extend_from_slice(text.as_bytes());
            }
            round_trip(&DeclarationMeaning {
                canonical: tokens.into(),
                flags: declared_type_flag(&declared_type),
                ..DeclarationMeaning::default()
            });
        }
        // A token-form prefix that does not parse stays raw.
        let mut broken = TOKEN_HEADER.to_vec();
        broken.extend_from_slice(&[0, 0, 200]);
        round_trip(&DeclarationMeaning { canonical: broken.into(), ..DeclarationMeaning::default() });
        // A formal default that is the initializer itself (written once) and one that is another expression.
        let shared = DeclarationMeaning {
            initializer: Some(value.clone()),
            declared_initializer: Some(value.clone()),
            ..DeclarationMeaning::default()
        };
        round_trip(&shared);
        round_trip(&DeclarationMeaning { declared_initializer: Some(spaced.clone()), ..shared.clone() });
        round_trip(&DeclarationMeaning { initializer: None, ..shared });
        // The two spacings are different meanings and different stored bytes.
        let (mut one, mut two) = (Writer::default(), Writer::default());
        spaced.encode_exact(&mut one);
        expression(&[("a", Ident, 0), ("+", Operator, 1), ("b", Ident, 1)]).encode_exact(&mut two);
        assert_ne!(one.bytes, two.bytes);
    }
}
