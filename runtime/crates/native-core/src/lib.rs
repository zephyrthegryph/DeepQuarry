//! Host-independent implementations of pure and type-system DM natives.
//!
//! This crate deliberately has no ECS dependency. Runtime backends provide
//! randomness and type enumeration through [`NativeHost`], while values cross
//! the boundary through [`NativeValue`].
//!
//! # Compatibility status
//!
//! `text2num`'s decimal-prefix behavior is backed by a local BYOND observation.
//! The remaining edge behavior currently follows OpenDream and is covered by
//! regression tests, but has not yet been proven against BYOND. In particular,
//! Unicode indexing in `copytext`, rounding ties, non-finite numbers, and
//! `typesof` ordering require differential probes before being called exact.

use std::fmt;

mod regex_runtime;
pub use regex_runtime::{
    RegexExecutionError, RegexLimits, RegexMatchState, RegexObject, RegexReplaceResult,
};

pub type TypeId = u32;
pub type ObjectId = u64;
pub type ProcId = u32;

#[derive(Clone, Debug, PartialEq)]
pub enum NativeValue {
    Null,
    Number(f64),
    Text(String),
    /// An unresolved DM type path, kept distinct from ordinary text.
    Path(String),
    Resource(u32),
    ResourcePath(String),
    Type(TypeId),
    Object {
        id: ObjectId,
        type_id: TypeId,
    },
    Proc(ProcId),
    List(Vec<NativeValue>),
    /// A host-owned list. `id` preserves reference identity while `values`
    /// gives pure natives a snapshot of its sequential portion.
    HostList {
        id: ObjectId,
        values: Vec<NativeValue>,
    },
}

impl NativeValue {
    pub const FALSE: Self = Self::Number(0.0);
    pub const TRUE: Self = Self::Number(1.0);
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TypeQuery {
    Type(TypeId),
    Object(TypeId),
    Path(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ResolvedTypeQuery {
    Type(TypeId),
    Procs(Vec<ProcId>),
    Ignored,
}

/// Runtime services needed by otherwise host-independent natives.
pub trait NativeHost {
    /// Supplies entropy. Deterministic hosts may use a seeded generator.
    fn next_random_u64(&mut self) -> u64;

    /// Resolve type paths and the special `/proc` and `/verb` query forms.
    fn resolve_type_query(&self, query: &TypeQuery) -> ResolvedTypeQuery;

    /// Returns `type_id` and every descendant in DM-observable order.
    fn descendants_inclusive(&self, type_id: TypeId) -> Vec<TypeId>;
}

/// Construction boundary for native objects whose behavior belongs to a
/// concrete runtime. Native-core validates DM arguments and records portable
/// startup metadata; the host assigns stable identity and stores the object.
pub trait NativeObjectHost {
    fn create_startup_object(&mut self, object: StartupObject) -> NativeValue;
}

#[derive(Clone, Debug, PartialEq)]
pub enum StartupObject {
    Image(ImageConstruction),
    Icon(IconConstruction),
    Regex(RegexConstruction),
}

#[derive(Clone, Debug, PartialEq)]
pub struct ImageConstruction {
    pub icon: NativeValue,
    pub location: NativeValue,
    pub icon_state: Option<String>,
    pub layer: Option<f32>,
    pub direction: Option<f32>,
    pub pixel_x: Option<f32>,
    pub pixel_y: Option<f32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct IconConstruction {
    pub source: NativeValue,
    pub icon_state: Option<String>,
    pub direction: Option<f32>,
    pub frame: Option<f32>,
    pub moving: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RegexConstruction {
    pub pattern: String,
    pub flags: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NativeError {
    Arity {
        native: &'static str,
        expected: &'static str,
        actual: usize,
    },
    Type {
        native: &'static str,
        message: &'static str,
    },
    Range {
        native: &'static str,
        message: &'static str,
    },
}

impl fmt::Display for NativeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Arity {
                native,
                expected,
                actual,
            } => write!(f, "{native} expects {expected} arguments, got {actual}"),
            Self::Type { native, message } | Self::Range { native, message } => {
                write!(f, "{native}: {message}")
            }
        }
    }
}

impl std::error::Error for NativeError {}

/// Validate and describe `image()` construction. Appearance realization and
/// network IDs are intentionally delegated to the host.
pub fn image(
    host: &mut impl NativeObjectHost,
    arguments: &[NativeValue],
) -> Result<NativeValue, NativeError> {
    if arguments.len() > 7 {
        return Err(arity("image", "zero to seven", arguments.len()));
    }
    let icon = arguments.first().cloned().unwrap_or(NativeValue::Null);
    if !matches!(
        icon,
        NativeValue::Null
            | NativeValue::Resource(_)
            | NativeValue::ResourcePath(_)
            | NativeValue::Object { .. }
    ) {
        return Err(native_type(
            "image",
            "icon must be a resource, object, or null",
        ));
    }
    let location = arguments.get(1).cloned().unwrap_or(NativeValue::Null);
    if !matches!(
        location,
        NativeValue::Null
            | NativeValue::Object { .. }
            | NativeValue::Type(_)
            | NativeValue::Path(_)
    ) {
        return Err(native_type(
            "image",
            "loc must be an object, type path, or null",
        ));
    }
    Ok(
        host.create_startup_object(StartupObject::Image(ImageConstruction {
            icon,
            location,
            icon_state: optional_text(
                arguments.get(2),
                "image",
                "icon_state must be text or null",
            )?,
            layer: optional_float(arguments.get(3), "image", "layer must be numeric or null")?,
            direction: optional_float(arguments.get(4), "image", "dir must be numeric or null")?,
            pixel_x: optional_float(arguments.get(5), "image", "pixel_x must be numeric or null")?,
            pixel_y: optional_float(arguments.get(6), "image", "pixel_y must be numeric or null")?,
        })),
    )
}

/// Validate and describe `icon()` construction. DMI decoding and all pixel
/// manipulation remain host services.
pub fn icon(
    host: &mut impl NativeObjectHost,
    arguments: &[NativeValue],
) -> Result<NativeValue, NativeError> {
    if arguments.is_empty() || arguments.len() > 5 {
        return Err(arity("icon", "one to five", arguments.len()));
    }
    let source = arguments[0].clone();
    if !matches!(
        source,
        NativeValue::Null
            | NativeValue::Resource(_)
            | NativeValue::ResourcePath(_)
            | NativeValue::Object { .. }
    ) {
        return Err(native_type(
            "icon",
            "source must be a resource, object, or null",
        ));
    }
    Ok(
        host.create_startup_object(StartupObject::Icon(IconConstruction {
            source,
            icon_state: optional_text(arguments.get(1), "icon", "icon_state must be text or null")?,
            direction: optional_float(arguments.get(2), "icon", "dir must be numeric or null")?,
            frame: optional_float(arguments.get(3), "icon", "frame must be numeric or null")?,
            moving: optional_float(arguments.get(4), "icon", "moving must be numeric or null")?
                .map(|value| value != 0.0),
        })),
    )
}

/// Construct a regex metadata object, or implement BYOND's numeric escaping
/// modes. Compiling and executing the expression remains a host boundary.
pub fn regex(
    host: &mut impl NativeObjectHost,
    arguments: &[NativeValue],
) -> Result<NativeValue, NativeError> {
    if !(1..=2).contains(&arguments.len()) {
        return Err(arity("regex", "one or two", arguments.len()));
    }
    let NativeValue::Text(pattern) = &arguments[0] else {
        return Err(native_type("regex", "pattern must be text"));
    };
    match arguments.get(1) {
        Some(NativeValue::Number(1.0)) => return Ok(NativeValue::Text(regex_escape(pattern))),
        Some(NativeValue::Number(2.0)) => {
            return Ok(NativeValue::Text(pattern.replace('$', "$$")));
        }
        Some(NativeValue::Number(_)) => {
            return Err(native_type("regex", "numeric mode must be 1 or 2"));
        }
        _ => {}
    }
    let flags =
        optional_text(arguments.get(1), "regex", "flags must be text or null")?.unwrap_or_default();
    let mut seen = Vec::new();
    for flag in flags.chars() {
        if !matches!(flag, 'g' | 'i' | 'm') || seen.contains(&flag) {
            return Err(native_type(
                "regex",
                "flags must be unique g, i, or m characters",
            ));
        }
        seen.push(flag);
    }
    Ok(
        host.create_startup_object(StartupObject::Regex(RegexConstruction {
            pattern: pattern.clone(),
            flags,
        })),
    )
}

fn optional_text(
    value: Option<&NativeValue>,
    native: &'static str,
    message: &'static str,
) -> Result<Option<String>, NativeError> {
    match value {
        None | Some(NativeValue::Null) => Ok(None),
        Some(NativeValue::Text(value)) => Ok(Some(value.clone())),
        _ => Err(native_type(native, message)),
    }
}

fn optional_float(
    value: Option<&NativeValue>,
    native: &'static str,
    message: &'static str,
) -> Result<Option<f32>, NativeError> {
    match value {
        None | Some(NativeValue::Null) => Ok(None),
        Some(NativeValue::Number(value)) => Ok(Some(*value as f32)),
        _ => Err(native_type(native, message)),
    }
}

fn native_type(native: &'static str, message: &'static str) -> NativeError {
    NativeError::Type { native, message }
}

fn regex_escape(pattern: &str) -> String {
    let mut escaped = String::with_capacity(pattern.len());
    for character in pattern.chars() {
        if matches!(
            character,
            '\\' | '.' | '^' | '$' | '|' | '?' | '*' | '+' | '(' | ')' | '[' | ']' | '{' | '}'
        ) {
            escaped.push('\\');
        }
        escaped.push(character);
    }
    escaped
}

pub fn rand(
    host: &mut impl NativeHost,
    arguments: &[NativeValue],
) -> Result<NativeValue, NativeError> {
    match arguments {
        [] => {
            // Exactly 24 random bits, matching the precision of a DM float.
            let fraction = (host.next_random_u64() >> 40) as f32 / (1_u32 << 24) as f32;
            Ok(NativeValue::Number(fraction as f64))
        }
        [high] => random_integer(host, 0, integer(high, "rand")?),
        [low, high] => random_integer(host, integer(low, "rand")?, integer(high, "rand")?),
        _ => Err(arity("rand", "zero, one, or two", arguments.len())),
    }
}

fn random_integer(
    host: &mut impl NativeHost,
    mut low: i64,
    mut high: i64,
) -> Result<NativeValue, NativeError> {
    if low > high {
        std::mem::swap(&mut low, &mut high);
    }
    let width = (high as i128 - low as i128 + 1) as u128;
    if width > u64::MAX as u128 {
        return Err(NativeError::Range {
            native: "rand",
            message: "integer range is too wide",
        });
    }
    let width = width as u64;
    let offset = if width == 0 {
        host.next_random_u64()
    } else {
        // Rejection avoids modulo bias.
        let threshold = width.wrapping_neg() % width;
        loop {
            let sample = host.next_random_u64();
            if sample >= threshold {
                break sample % width;
            }
        }
    };
    Ok(NativeValue::Number((low as i128 + offset as i128) as f64))
}

pub fn typesof(host: &impl NativeHost, queries: &[TypeQuery]) -> NativeValue {
    let mut values = Vec::new();
    for query in queries {
        match host.resolve_type_query(query) {
            ResolvedTypeQuery::Type(id) => values.extend(
                host.descendants_inclusive(id)
                    .into_iter()
                    .map(NativeValue::Type),
            ),
            ResolvedTypeQuery::Procs(ids) => values.extend(ids.into_iter().map(NativeValue::Proc)),
            ResolvedTypeQuery::Ignored => {}
        }
    }
    NativeValue::List(values)
}

pub fn subtypesof(host: &impl NativeHost, query: &TypeQuery) -> NativeValue {
    let ResolvedTypeQuery::Type(id) = host.resolve_type_query(query) else {
        return NativeValue::List(Vec::new());
    };
    let mut descendants = host.descendants_inclusive(id);
    if descendants.first() == Some(&id) {
        descendants.remove(0);
    } else {
        descendants.retain(|item| *item != id);
    }
    NativeValue::List(descendants.into_iter().map(NativeValue::Type).collect())
}

/// Materializes the common SS13 `typecacheof()` representation.
pub fn typecacheof(
    host: &impl NativeHost,
    queries: &[TypeQuery],
    include_root: bool,
) -> NativeValue {
    let NativeValue::List(types) = typesof(host, queries) else {
        unreachable!()
    };
    NativeValue::List(types.into_iter().filter_map(|value| match value {
        NativeValue::Type(id) if include_root || !queries.iter().any(|query| matches!(host.resolve_type_query(query), ResolvedTypeQuery::Type(root) if root == id)) =>
            Some(NativeValue::List(vec![NativeValue::Type(id), NativeValue::TRUE])),
        _ => None,
    }).collect())
}

pub fn round(arguments: &[NativeValue]) -> Result<NativeValue, NativeError> {
    let [value, rest @ ..] = arguments else {
        return Err(arity("round", "one or two", 0));
    };
    if rest.len() > 1 {
        return Err(arity("round", "one or two", arguments.len()));
    }
    let value = number_or_null(value, "round")? as f32;
    let result = if let Some(step) = rest.first() {
        let step = number_or_null(step, "round")? as f32;
        if step == 0.0 {
            f32::NAN
        } else {
            (value / step).round_ties_even() * step
        }
    } else {
        value.floor()
    };
    Ok(NativeValue::Number(result as f64))
}

pub fn clamp(
    value: &NativeValue,
    low: &NativeValue,
    high: &NativeValue,
) -> Result<NativeValue, NativeError> {
    let mut low = number(low, "clamp")? as f32;
    let mut high = number(high, "clamp")? as f32;
    if low > high {
        std::mem::swap(&mut low, &mut high);
    }
    let clamp_one = |value: &NativeValue| -> Result<NativeValue, NativeError> {
        Ok(NativeValue::Number(
            (number_or_null(value, "clamp")? as f32).clamp(low, high) as f64,
        ))
    };
    match value {
        NativeValue::List(values) => Ok(NativeValue::List(
            values
                .iter()
                .filter_map(|value| clamp_one(value).ok())
                .collect(),
        )),
        NativeValue::HostList { values, .. } => Ok(NativeValue::HostList {
            // clamp() constructs a result list; it is not the source reference.
            id: 0,
            values: values
                .iter()
                .filter_map(|value| clamp_one(value).ok())
                .collect(),
        }),
        value => clamp_one(value),
    }
}

pub fn isnum(value: &NativeValue) -> NativeValue {
    if matches!(value, NativeValue::Number(_)) {
        NativeValue::TRUE
    } else {
        NativeValue::FALSE
    }
}

/// Implements `ispath(value, optional_ancestor)` for portable type values.
///
/// Resolved [`NativeValue::Type`] values are authoritative. [`NativeValue::Path`]
/// is accepted only when the host resolves it to a type; resource paths and
/// procedure values are not type paths. Following the pinned OpenDream
/// behavior, an invalid or null optional constraint does not make an otherwise
/// valid path false. BYOND's coercion of exotic second-argument values still
/// needs a differential probe.
pub fn ispath(
    host: &impl NativeHost,
    arguments: &[NativeValue],
) -> Result<NativeValue, NativeError> {
    if !(1..=2).contains(&arguments.len()) {
        return Err(arity("ispath", "one or two", arguments.len()));
    }
    let Some(value_type) = path_type(host, &arguments[0]) else {
        return Ok(NativeValue::FALSE);
    };
    let Some(constraint) = arguments.get(1) else {
        return Ok(NativeValue::TRUE);
    };
    let Some(ancestor) = path_type(host, constraint) else {
        return Ok(NativeValue::TRUE);
    };
    Ok(
        if host.descendants_inclusive(ancestor).contains(&value_type) {
            NativeValue::TRUE
        } else {
            NativeValue::FALSE
        },
    )
}

fn path_type(host: &impl NativeHost, value: &NativeValue) -> Option<TypeId> {
    match value {
        NativeValue::Type(id) => Some(*id),
        NativeValue::Path(path) => match host.resolve_type_query(&TypeQuery::Path(path.clone())) {
            ResolvedTypeQuery::Type(id) => Some(id),
            ResolvedTypeQuery::Procs(_) | ResolvedTypeQuery::Ignored => None,
        },
        _ => None,
    }
}

pub fn max(arguments: &[NativeValue]) -> Result<NativeValue, NativeError> {
    extrema(arguments, true)
}
pub fn min(arguments: &[NativeValue]) -> Result<NativeValue, NativeError> {
    extrema(arguments, false)
}

fn extrema(arguments: &[NativeValue], want_max: bool) -> Result<NativeValue, NativeError> {
    let values: &[NativeValue] = match arguments {
        [NativeValue::List(values) | NativeValue::HostList { values, .. }] => values,
        values => values,
    };
    let Some(mut best) = values.first().cloned() else {
        return Ok(NativeValue::Null);
    };
    for value in &values[1..] {
        let replace = compare_extrema(value, &best, want_max)?;
        if replace {
            best = value.clone();
        }
    }
    Ok(best)
}

fn compare_extrema(
    lhs: &NativeValue,
    rhs: &NativeValue,
    want_max: bool,
) -> Result<bool, NativeError> {
    let ordering = match (lhs, rhs) {
        (NativeValue::Number(a), NativeValue::Number(b)) => a.partial_cmp(b),
        (NativeValue::Number(a), NativeValue::Null) => a.partial_cmp(&0.0),
        (NativeValue::Null, NativeValue::Number(b)) => 0.0_f64.partial_cmp(b),
        (NativeValue::Null, NativeValue::Null) => Some(std::cmp::Ordering::Equal),
        (NativeValue::Text(a), NativeValue::Text(b)) => Some(a.cmp(b)),
        (NativeValue::Text(_), NativeValue::Null) => Some(std::cmp::Ordering::Greater),
        (NativeValue::Null, NativeValue::Text(_)) => Some(std::cmp::Ordering::Less),
        _ => {
            return Err(NativeError::Type {
                native: if want_max { "max" } else { "min" },
                message: "values are not comparable",
            });
        }
    };
    Ok(ordering.is_some_and(|order| {
        if want_max {
            order.is_gt()
        } else {
            order.is_lt() || order.is_eq()
        }
    }))
}

pub fn text2num(
    value: &NativeValue,
    radix: Option<&NativeValue>,
) -> Result<NativeValue, NativeError> {
    match value {
        NativeValue::Null => Ok(NativeValue::Null),
        NativeValue::Number(_) => Ok(value.clone()),
        NativeValue::Text(text) => {
            let radix = radix
                .map(|value| integer(value, "text2num"))
                .transpose()?
                .unwrap_or(10);
            if !(2..=36).contains(&radix) {
                return Ok(NativeValue::Null);
            }
            Ok(parse_number_prefix(text.trim(), radix as u32)
                .map(NativeValue::Number)
                .unwrap_or(NativeValue::Null))
        }
        _ => Err(NativeError::Type {
            native: "text2num",
            message: "argument must be text, number, or null",
        }),
    }
}

/// Convert a DM number to text. BYOND's three-argument form is also the
/// primitive behind the ubiquitous `num2hex` macro used by SS13 codebases.
/// Non-decimal conversion operates on the integer portion and pads to the
/// requested minimum width.
pub fn num2text(
    value: &NativeValue,
    width: Option<&NativeValue>,
    radix: Option<&NativeValue>,
) -> Result<NativeValue, NativeError> {
    let value = number_or_null(value, "num2text")? as f32;
    let width = width
        .map(|value| integer(value, "num2text"))
        .transpose()?
        .unwrap_or(0)
        .max(0) as usize;
    let radix = radix
        .map(|value| integer(value, "num2text"))
        .transpose()?
        .unwrap_or(10);
    if radix == 10 {
        let text = if value.is_nan() {
            "nan".to_owned()
        } else if value == f32::INFINITY {
            "1.#INF".to_owned()
        } else if value == f32::NEG_INFINITY {
            "-1.#INF".to_owned()
        } else {
            value.to_string()
        };
        return Ok(NativeValue::Text(text));
    }
    if !(2..=36).contains(&radix) {
        return Err(NativeError::Range {
            native: "num2text",
            message: "radix must be between 2 and 36",
        });
    }
    if !value.is_finite() {
        return Ok(NativeValue::Null);
    }
    let integer = value.trunc() as i64;
    let negative = integer < 0;
    let mut magnitude = integer.unsigned_abs();
    let mut digits = Vec::new();
    loop {
        let digit = (magnitude % radix as u64) as u8;
        digits.push(if digit < 10 {
            b'0' + digit
        } else {
            b'a' + digit - 10
        });
        magnitude /= radix as u64;
        if magnitude == 0 {
            break;
        }
    }
    while digits.len() < width {
        digits.push(b'0');
    }
    if negative {
        digits.push(b'-');
    }
    digits.reverse();
    Ok(NativeValue::Text(
        String::from_utf8(digits).expect("radix digits are ASCII"),
    ))
}

fn parse_number_prefix(text: &str, radix: u32) -> Option<f64> {
    if text.is_empty() {
        return None;
    }
    if radix != 10 {
        let bytes = text.as_bytes();
        let sign_len = usize::from(matches!(bytes.first(), Some(b'+') | Some(b'-')));
        let digits = text[sign_len..]
            .chars()
            .take_while(|c| c.is_digit(radix))
            .count();
        if digits == 0 {
            return None;
        }
        let magnitude =
            u128::from_str_radix(&text[sign_len..sign_len + digits], radix).ok()? as f64;
        return Some(if bytes.first() == Some(&b'-') {
            -magnitude
        } else {
            magnitude
        });
    }
    let bytes = text.as_bytes();
    let mut end = usize::from(matches!(bytes.first(), Some(b'+') | Some(b'-')));
    let mut digits = 0;
    while end < bytes.len() && bytes[end].is_ascii_digit() {
        end += 1;
        digits += 1;
    }
    if end < bytes.len() && bytes[end] == b'.' {
        end += 1;
        while end < bytes.len() && bytes[end].is_ascii_digit() {
            end += 1;
            digits += 1;
        }
    }
    if digits == 0 {
        return None;
    }
    if end < bytes.len() && matches!(bytes[end], b'e' | b'E') {
        let exponent_start = end;
        end += 1;
        if end < bytes.len() && matches!(bytes[end], b'+' | b'-') {
            end += 1;
        }
        let exponent_digits = end;
        while end < bytes.len() && bytes[end].is_ascii_digit() {
            end += 1;
        }
        if end == exponent_digits {
            end = exponent_start;
        }
    }
    text[..end].parse().ok()
}

pub fn copytext(
    text: &NativeValue,
    start: Option<&NativeValue>,
    end: Option<&NativeValue>,
) -> Result<NativeValue, NativeError> {
    let end = end
        .map(|v| integer(v, "copytext"))
        .transpose()?
        .unwrap_or(0);
    let NativeValue::Text(text) = text else {
        return Ok(if end == 0 {
            NativeValue::Null
        } else {
            NativeValue::Text(String::new())
        });
    };
    let start = start
        .map(|v| integer(v, "copytext"))
        .transpose()?
        .unwrap_or(1);
    let chars: Vec<char> = text.chars().collect();
    let boundary = chars.len() as i64 + 1;
    let start = if start < 0 { start + boundary } else { start };
    let end = if end <= 0 {
        end + boundary
    } else {
        end.min(boundary)
    };
    if start == 0 || start > boundary || end <= start {
        return Ok(NativeValue::Text(String::new()));
    }
    if start < 1 {
        return Err(NativeError::Range {
            native: "copytext",
            message: "start precedes text",
        });
    }
    Ok(NativeValue::Text(
        chars[(start - 1) as usize..(end - 1) as usize]
            .iter()
            .collect(),
    ))
}

fn number(value: &NativeValue, native: &'static str) -> Result<f64, NativeError> {
    match value {
        NativeValue::Number(value) => Ok(*value),
        _ => Err(NativeError::Type {
            native,
            message: "expected number",
        }),
    }
}
fn number_or_null(value: &NativeValue, native: &'static str) -> Result<f64, NativeError> {
    match value {
        NativeValue::Null => Ok(0.0),
        value => number(value, native),
    }
}
fn integer(value: &NativeValue, native: &'static str) -> Result<i64, NativeError> {
    let value = number_or_null(value, native)?;
    if !value.is_finite() || value < i64::MIN as f64 || value > i64::MAX as f64 {
        return Err(NativeError::Range {
            native,
            message: "number cannot be represented as an integer",
        });
    }
    Ok(value.trunc() as i64)
}
fn arity(native: &'static str, expected: &'static str, actual: usize) -> NativeError {
    NativeError::Arity {
        native,
        expected,
        actual,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[derive(Default)]
    struct Objects {
        next: ObjectId,
        created: Vec<(ObjectId, StartupObject)>,
    }

    impl NativeObjectHost for Objects {
        fn create_startup_object(&mut self, object: StartupObject) -> NativeValue {
            self.next += 1;
            self.created.push((self.next, object));
            NativeValue::Object {
                id: self.next,
                type_id: 100,
            }
        }
    }

    struct Host {
        random: Vec<u64>,
        types: BTreeMap<u32, Vec<u32>>,
    }
    impl NativeHost for Host {
        fn next_random_u64(&mut self) -> u64 {
            self.random.remove(0)
        }
        fn resolve_type_query(&self, query: &TypeQuery) -> ResolvedTypeQuery {
            match query {
                TypeQuery::Type(id) | TypeQuery::Object(id) => ResolvedTypeQuery::Type(*id),
                TypeQuery::Path(path) if path == "/datum/proc" => {
                    ResolvedTypeQuery::Procs(vec![90, 91])
                }
                TypeQuery::Path(path) if path == "/missing" => ResolvedTypeQuery::Ignored,
                TypeQuery::Path(_) => ResolvedTypeQuery::Type(1),
            }
        }
        fn descendants_inclusive(&self, type_id: TypeId) -> Vec<TypeId> {
            self.types.get(&type_id).cloned().unwrap_or_default()
        }
    }

    #[test]
    fn rand_is_inclusive_swaps_bounds_and_avoids_float_output_for_bounded_calls() {
        let mut host = Host {
            random: vec![6, 5, u64::MAX - 1],
            types: BTreeMap::new(),
        };
        assert_eq!(
            rand(&mut host, &[NativeValue::Number(5.0)]).unwrap(),
            NativeValue::Number(0.0)
        );
        assert_eq!(
            rand(
                &mut host,
                &[NativeValue::Number(7.0), NativeValue::Number(3.0)]
            )
            .unwrap(),
            NativeValue::Number(3.0)
        );
        let value = rand(&mut host, &[]).unwrap();
        assert!(matches!(value, NativeValue::Number(n) if (0.0..1.0).contains(&n)));
    }

    #[test]
    fn type_queries_preserve_host_order_and_subtypes_exclude_root() {
        let host = Host {
            random: vec![],
            types: BTreeMap::from([(1, vec![1, 2, 3])]),
        };
        assert_eq!(
            typesof(
                &host,
                &[TypeQuery::Type(1), TypeQuery::Path("/datum/proc".into())]
            ),
            NativeValue::List(vec![
                NativeValue::Type(1),
                NativeValue::Type(2),
                NativeValue::Type(3),
                NativeValue::Proc(90),
                NativeValue::Proc(91)
            ])
        );
        assert_eq!(
            subtypesof(&host, &TypeQuery::Type(1)),
            NativeValue::List(vec![NativeValue::Type(2), NativeValue::Type(3)])
        );
        assert_eq!(
            typecacheof(&host, &[TypeQuery::Type(1)], false),
            NativeValue::List(vec![
                NativeValue::List(vec![NativeValue::Type(2), NativeValue::TRUE]),
                NativeValue::List(vec![NativeValue::Type(3), NativeValue::TRUE])
            ])
        );
    }

    #[test]
    fn ispath_distinguishes_type_paths_and_honors_optional_ancestor() {
        let host = Host {
            random: vec![],
            types: BTreeMap::from([(1, vec![1, 2, 3]), (2, vec![2])]),
        };
        assert_eq!(
            ispath(&host, &[NativeValue::Type(2)]).unwrap(),
            NativeValue::TRUE
        );
        assert_eq!(
            ispath(&host, &[NativeValue::Type(2), NativeValue::Type(1)]).unwrap(),
            NativeValue::TRUE
        );
        assert_eq!(
            ispath(&host, &[NativeValue::Type(1), NativeValue::Type(2)]).unwrap(),
            NativeValue::FALSE
        );
        assert_eq!(
            ispath(&host, &[NativeValue::Path("/datum".into())]).unwrap(),
            NativeValue::TRUE
        );
        for value in [
            NativeValue::ResourcePath("icons/a.dmi".into()),
            NativeValue::Proc(90),
            NativeValue::Object { id: 4, type_id: 2 },
            NativeValue::Text("/datum".into()),
            NativeValue::Null,
        ] {
            assert_eq!(ispath(&host, &[value]).unwrap(), NativeValue::FALSE);
        }
        assert_eq!(
            ispath(&host, &[NativeValue::Type(2), NativeValue::Null]).unwrap(),
            NativeValue::TRUE
        );
        assert!(ispath(&host, &[]).is_err());
        assert!(
            ispath(
                &host,
                &[
                    NativeValue::Type(1),
                    NativeValue::Type(1),
                    NativeValue::Type(1)
                ]
            )
            .is_err()
        );
    }

    #[test]
    fn numeric_natives_use_dm_float_precision_and_null_coercion() {
        assert_eq!(
            round(&[NativeValue::Number(2.9)]).unwrap(),
            NativeValue::Number(2.0)
        );
        assert_eq!(
            round(&[NativeValue::Number(2.5), NativeValue::Number(1.0)]).unwrap(),
            NativeValue::Number(2.0)
        );
        assert_eq!(
            clamp(
                &NativeValue::Null,
                &NativeValue::Number(5.0),
                &NativeValue::Number(-5.0)
            )
            .unwrap(),
            NativeValue::Number(0.0)
        );
        assert_eq!(isnum(&NativeValue::Number(f64::NAN)), NativeValue::TRUE);
        assert_eq!(isnum(&NativeValue::Null), NativeValue::FALSE);
        assert!(matches!(
            clamp(
                &NativeValue::Text("bad".into()),
                &NativeValue::Number(0.0),
                &NativeValue::Number(1.0)
            ),
            Err(NativeError::Type {
                native: "clamp",
                ..
            })
        ));
        assert_eq!(
            clamp(
                &NativeValue::List(vec![
                    NativeValue::Number(-2.0),
                    NativeValue::Text("skip".into()),
                    NativeValue::Number(4.0)
                ]),
                &NativeValue::Number(0.0),
                &NativeValue::Number(3.0),
            )
            .unwrap(),
            NativeValue::List(vec![NativeValue::Number(0.0), NativeValue::Number(3.0)])
        );
    }

    #[test]
    fn extrema_handle_lists_null_and_strings() {
        assert_eq!(
            max(&[NativeValue::Number(-2.0), NativeValue::Null]).unwrap(),
            NativeValue::Null
        );
        assert_eq!(
            min(&[NativeValue::List(vec![
                NativeValue::Text("b".into()),
                NativeValue::Text("a".into())
            ])])
            .unwrap(),
            NativeValue::Text("a".into())
        );
        assert_eq!(max(&[]).unwrap(), NativeValue::Null);
    }

    #[test]
    fn text2num_accepts_observed_decimal_prefix_and_radices() {
        assert_eq!(
            text2num(&NativeValue::Text(" 12.5xyz ".into()), None).unwrap(),
            NativeValue::Number(12.5)
        );
        assert_eq!(
            text2num(&NativeValue::Text("1e2tail".into()), None).unwrap(),
            NativeValue::Number(100.0)
        );
        assert_eq!(
            text2num(
                &NativeValue::Text("ff!".into()),
                Some(&NativeValue::Number(16.0))
            )
            .unwrap(),
            NativeValue::Number(255.0)
        );
        assert_eq!(
            text2num(&NativeValue::Text("".into()), None).unwrap(),
            NativeValue::Null
        );
        assert_eq!(
            text2num(
                &NativeValue::Text("12".into()),
                Some(&NativeValue::Number(1.0))
            )
            .unwrap(),
            NativeValue::Null
        );
        assert_eq!(
            text2num(&NativeValue::Number(3.0), None).unwrap(),
            NativeValue::Number(3.0)
        );
        assert!(matches!(
            text2num(&NativeValue::List(vec![]), None),
            Err(NativeError::Type { .. })
        ));
    }

    #[test]
    fn num2text_supports_ss13_hex_masks_and_decimal_values() {
        assert_eq!(
            num2text(
                &NativeValue::Number(5.0),
                Some(&NativeValue::Number(2.0)),
                Some(&NativeValue::Number(16.0)),
            )
            .unwrap(),
            NativeValue::Text("05".into())
        );
        assert_eq!(
            num2text(
                &NativeValue::Number(255.0),
                Some(&NativeValue::Number(2.0)),
                Some(&NativeValue::Number(16.0)),
            )
            .unwrap(),
            NativeValue::Text("ff".into())
        );
        assert_eq!(
            num2text(&NativeValue::Number(12.5), None, None).unwrap(),
            NativeValue::Text("12.5".into())
        );
    }

    #[test]
    fn copytext_honors_one_based_exclusive_and_negative_indices() {
        let text = NativeValue::Text("abcdef".into());
        assert_eq!(copytext(&text, None, None).unwrap(), text);
        assert_eq!(
            copytext(
                &text,
                Some(&NativeValue::Number(2.0)),
                Some(&NativeValue::Number(5.0))
            )
            .unwrap(),
            NativeValue::Text("bcd".into())
        );
        assert_eq!(
            copytext(&text, Some(&NativeValue::Number(-3.0)), None).unwrap(),
            NativeValue::Text("def".into())
        );
        assert_eq!(
            copytext(&NativeValue::Null, None, None).unwrap(),
            NativeValue::Null
        );
        assert_eq!(
            copytext(&NativeValue::Null, None, Some(&NativeValue::Number(1.0))).unwrap(),
            NativeValue::Text(String::new())
        );
        assert_eq!(
            copytext(&text, Some(&NativeValue::Number(0.0)), None).unwrap(),
            NativeValue::Text(String::new())
        );
    }

    #[test]
    fn image_construction_validates_and_preserves_startup_metadata() {
        let mut host = Objects::default();
        let value = image(
            &mut host,
            &[
                NativeValue::ResourcePath("icons/test.dmi".into()),
                NativeValue::Object { id: 9, type_id: 2 },
                NativeValue::Text("active".into()),
                NativeValue::Number(4.5),
                NativeValue::Number(8.0),
            ],
        )
        .unwrap();
        assert_eq!(
            value,
            NativeValue::Object {
                id: 1,
                type_id: 100
            }
        );
        assert_eq!(
            host.created[0].1,
            StartupObject::Image(ImageConstruction {
                icon: NativeValue::ResourcePath("icons/test.dmi".into()),
                location: NativeValue::Object { id: 9, type_id: 2 },
                icon_state: Some("active".into()),
                layer: Some(4.5),
                direction: Some(8.0),
                pixel_x: None,
                pixel_y: None,
            })
        );
        assert!(
            image(
                &mut host,
                &[NativeValue::Null, NativeValue::Path("/mob".into())]
            )
            .is_ok()
        );
        assert!(image(&mut host, &[NativeValue::Text("not an icon".into())]).is_err());
    }

    #[test]
    fn icon_construction_is_identity_bearing_but_pixel_work_is_deferred() {
        let mut host = Objects::default();
        let first = icon(
            &mut host,
            &[
                NativeValue::Resource(3),
                NativeValue::Text("idle".into()),
                NativeValue::Number(2.0),
                NativeValue::Number(1.0),
                NativeValue::Number(0.0),
            ],
        )
        .unwrap();
        let second = icon(&mut host, &[NativeValue::Resource(3)]).unwrap();
        assert_ne!(first, second);
        assert!(matches!(host.created[0].1, StartupObject::Icon(_)));
        assert!(icon(&mut host, &[]).is_err());
    }

    #[test]
    fn regex_records_pattern_flags_and_supports_escape_modes_without_matching() {
        let mut host = Objects::default();
        let value = regex(
            &mut host,
            &[
                NativeValue::Text("^station$".into()),
                NativeValue::Text("gm".into()),
            ],
        )
        .unwrap();
        assert_eq!(
            value,
            NativeValue::Object {
                id: 1,
                type_id: 100
            }
        );
        assert_eq!(
            host.created[0].1,
            StartupObject::Regex(RegexConstruction {
                pattern: "^station$".into(),
                flags: "gm".into(),
            })
        );
        assert_eq!(
            regex(
                &mut host,
                &[NativeValue::Text("a+b".into()), NativeValue::Number(1.0)]
            )
            .unwrap(),
            NativeValue::Text("a\\+b".into())
        );
        assert!(
            regex(
                &mut host,
                &[
                    NativeValue::Text("x".into()),
                    NativeValue::Text("gg".into())
                ]
            )
            .is_err()
        );
    }
}
