//! The in-process implementation: a `Copy` handle with the shape and method names of `ByondValue`, and the [`Host`] the
//! reads and calls go through.

use std::cell::Cell;
use std::collections::HashMap;
use std::fmt;
use std::sync::{Mutex, OnceLock, PoisonError};

pub use inventory;

/// Type tags, numerically the same as BYOND's (`byondapi::value::types::ValueType`), so `as u8` comparisons read the same.
#[repr(u8)]
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum HostType {
    Null = 0x00,
    Turf = 0x01,
    Obj = 0x02,
    Mob = 0x03,
    Area = 0x04,
    Client = 0x05,
    String = 0x06,
    World = 0x0E,
    List = 0x0F,
    Datum = 0x21,
    Number = 0x2A,
}

const T_NULL: u8 = HostType::Null as u8;
const T_STRING: u8 = HostType::String as u8;
const T_LIST: u8 = HostType::List as u8;
const T_NUMBER: u8 = HostType::Number as u8;

/// One DM value as the binds see it: a number, a string id, a typed reference or a list reference. Like `ByondValue`
/// it is `Copy` and owns nothing; whatever a reference points at lives in the [`Host`].
#[derive(Clone, Copy)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct HostValue {
    kind: u8,
    bits: u32,
}

impl Default for HostValue {
    fn default() -> Self {
        Self::null()
    }
}

impl PartialEq for HostValue {
    fn eq(&self, other: &Self) -> bool {
        self.kind == other.kind && self.bits == other.bits
    }
}

impl fmt::Debug for HostValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.kind == T_NUMBER {
            write!(f, "HostValue(number {})", f32::from_bits(self.bits))
        } else {
            write!(f, "HostValue(type {:#04x} ref {})", self.kind, self.bits)
        }
    }
}

/// What a host operation can fail with.
#[derive(Debug)]
#[derive(serde::Serialize, serde::Deserialize)]
pub enum HostError {
    /// A bind ran on a thread with no [`Host`] installed (only plain numbers and null work then).
    NoHost,
    NotAList(HostValue),
    NotANumber(HostValue),
    NotAString(HostValue),
    NotARef(HostValue),
    /// The host refused or failed the operation.
    Host(String),
}

impl fmt::Display for HostError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HostError::NoHost => write!(f, "no host installed for this call"),
            HostError::NotAList(v) => write!(f, "not a list: {v:?}"),
            HostError::NotANumber(v) => write!(f, "not a number: {v:?}"),
            HostError::NotAString(v) => write!(f, "not a string: {v:?}"),
            HostError::NotARef(v) => write!(f, "not a reference: {v:?}"),
            HostError::Host(m) => write!(f, "{m}"),
        }
    }
}

impl std::error::Error for HostError {}

type Res<T> = Result<T, HostError>;

/// The operations the binds need from the world they run in. Everything else on [`HostValue`] (numbers, null, type
/// tests, ids) is computed from the handle itself. Names (vars, procs) are passed as text; string and list handles
/// belong to the host.
pub trait Host {
    /// A new DM string; returns its id (the `bits` of a string value).
    fn str_new(&self, text: &[u8]) -> Res<u32>;
    /// The text of string id `id`.
    fn str_get(&self, id: u32) -> Res<String>;
    /// A new empty list.
    fn list_new(&self) -> Res<HostValue>;
    /// Bulk numeric exchange. A runtime may gather/scatter once at the VM boundary.
    /// Neither call borrows the VM while the simulation runs.
    fn list_numbers(&self, list: HostValue) -> Res<Vec<f32>> {
        self.list_values(list)?.iter().map(HostValue::get_number).collect()
    }
    /// Return a new list with the same ownership as list_new followed by list_set.
    fn number_list(&self, values: &[f32]) -> Res<HostValue> {
        let list = self.list_new()?;
        let raw: Vec<_> = values.iter().copied().map(HostValue::new_num).collect();
        if let Err(e) = self.list_set(list, &raw) {
            self.release(list);
            return Err(e);
        }
        Ok(list)
    }
    /// Number of entries of `list`.
    fn list_len(&self, list: HostValue) -> Res<usize>;
    /// `list[key]`: a 1-based number is a position, any other key is an association.
    fn list_read(&self, list: HostValue, key: HostValue) -> Res<HostValue>;
    /// `list[key] = value`.
    fn list_write(&self, list: HostValue, key: HostValue, value: HostValue) -> Res<()>;
    /// Replaces the contents of `list` with `values`.
    fn list_set(&self, list: HostValue, values: &[HostValue]) -> Res<()>;
    /// The entries of `list` in order (the keys of an association list).
    fn list_values(&self, list: HostValue) -> Res<Vec<HostValue>>;
    /// `obj.name`.
    fn var_read(&self, obj: HostValue, name: &str) -> Res<HostValue>;
    /// The stable spelling index produced by byond_string!, for hosts with their own field tables.
    fn var_read_id(&self, obj: HostValue, id: u32) -> Res<HostValue> {
        self.var_read(obj, &name_of(id)?)
    }
    /// `obj.name = value`.
    fn var_write(&self, obj: HostValue, name: &str, value: HostValue) -> Res<()>;
    /// `obj.name(args...)`.
    fn call(&self, obj: HostValue, name: &str, args: &[HostValue]) -> Res<HostValue>;
    /// The global proc `name(args...)`.
    fn call_global(&self, name: &str, args: &[HostValue]) -> Res<HostValue>;
    /// Stage transport at a bulk operation boundary. No simulation reads,
    /// callbacks or scheduling are permitted while a field batch is active.
    fn materialized_chunk(&self) {}
    /// Drops the reference a value created by a read or a call holds.
    fn release(&self, value: HostValue);
    /// Raises `message` as a DM runtime (what `byondapi_stack_trace` does under BYOND).
    fn runtime_error(&self, message: &str);
}

thread_local! {
    static CURRENT: Cell<Option<*const (dyn Host + 'static)>> = const { Cell::new(None) };
}

/// Runs `f` with `host` as the host of every bind called on this thread meanwhile.
pub fn with_host<R>(host: &dyn Host, f: impl FnOnce() -> R) -> R {
    struct Restore(Option<*const (dyn Host + 'static)>);
    impl Drop for Restore {
        fn drop(&mut self) {
            CURRENT.with(|c| c.set(self.0));
        }
    }
    // The pointer outlives only this call: it is cleared (or the previous one restored) on every exit path.
    let erased: *const (dyn Host + '_) = host;
    let erased: *const (dyn Host + 'static) = unsafe { std::mem::transmute(erased) };
    let _restore = Restore(CURRENT.with(|c| c.replace(Some(erased))));
    f()
}

/// Report progress without exposing the in-progress simulation to clients.
pub fn materialized_chunk() -> Res<()> {
    host(|h| Ok(h.materialized_chunk()))
}

fn host<T>(f: impl FnOnce(&dyn Host) -> Res<T>) -> Res<T> {
    match CURRENT.with(Cell::get) {
        // Safety: set by `with_host`, which keeps the host alive for the whole call.
        Some(ptr) => f(unsafe { &*ptr }),
        None => Err(HostError::NoHost),
    }
}

// ---- names -----------------------------------------------------------------------------------------------------

struct Names {
    by_text: HashMap<String, u32>,
    by_id: Vec<String>,
}

fn names() -> &'static Mutex<Names> {
    static NAMES: OnceLock<Mutex<Names>> = OnceLock::new();
    NAMES.get_or_init(|| {
        Mutex::new(Names {
            by_text: HashMap::new(),
            by_id: Vec::new(),
        })
    })
}

/// The id of a var or proc name (what `byond_string!` yields): stable for the process, the same text gives the same id.
pub fn name_id(text: &str) -> u32 {
    let mut n = names().lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(id) = n.by_text.get(text) {
        return *id;
    }
    let id = n.by_id.len() as u32;
    n.by_id.push(text.to_owned());
    n.by_text.insert(text.to_owned(), id);
    id
}

/// The text of a name id from [`name_id`].
pub fn name_of(id: u32) -> Res<String> {
    let n = names().lock().unwrap_or_else(PoisonError::into_inner);
    n.by_id
        .get(id as usize)
        .cloned()
        .ok_or_else(|| HostError::Host(format!("unknown name id {id}")))
}

/// The id of a name, cached per call site.
#[macro_export]
macro_rules! byond_string {
    ($text:expr) => {{
        static ID: ::std::sync::OnceLock<u32> = ::std::sync::OnceLock::new();
        *ID.get_or_init(|| $crate::name_id($text))
    }};
}

// ---- the value ---------------------------------------------------------------------------------------------------

/// The raw type tag of a value.
#[must_use]
pub fn raw_type(value: &HostValue) -> u8 {
    value.kind
}

/// The raw reference field of a value, whatever its type.
#[must_use]
pub fn raw_ref(value: &HostValue) -> u32 {
    value.bits
}

/// Releases the reference a value carries.
pub fn release_value(value: &mut HostValue) {
    let v = *value;
    let _ = host(|h| {
        h.release(v);
        Ok(())
    });
}

/// A global proc's result by name id.
pub fn call_global_id(name: u32, args: &[HostValue]) -> Res<HostValue> {
    let name = name_of(name)?;
    host(|h| h.call_global(&name, args))
}

impl HostValue {
    #[must_use]
    pub fn null() -> Self {
        Self { kind: T_NULL, bits: 0 }
    }
    #[must_use]
    pub fn new_num(f: f32) -> Self {
        Self { kind: T_NUMBER, bits: f.to_bits() }
    }
    #[must_use]
    pub fn new_ref(kind: HostType, id: u32) -> Self {
        Self { kind: kind as u8, bits: id }
    }
    /// The global object (`world`-typed reference 1), the receiver of global var reads.
    #[must_use]
    pub fn new_global_ref() -> Self {
        Self { kind: HostType::World as u8, bits: 1 }
    }
    /// A handle from a raw tag and id (what a host maps its own values to).
    #[must_use]
    pub fn from_raw(kind: u8, bits: u32) -> Self {
        Self { kind, bits }
    }
    /// The raw id of a non-number value.
    #[must_use]
    pub fn raw_bits(&self) -> u32 {
        self.bits
    }
    pub fn new_str<S: Into<Vec<u8>>>(s: S) -> Res<Self> {
        let text: Vec<u8> = s.into();
        let id = host(|h| h.str_new(&text))?;
        Ok(Self { kind: T_STRING, bits: id })
    }
    pub fn new_list() -> Res<Self> {
        host(|h| h.list_new())
    }

    pub fn get_type(&self) -> u8 {
        self.kind
    }
    pub fn is_null(&self) -> bool {
        self.kind == T_NULL
    }
    pub fn is_num(&self) -> bool {
        self.kind == T_NUMBER
    }
    pub fn is_str(&self) -> bool {
        self.kind == T_STRING
    }
    pub fn is_list(&self) -> bool {
        self.kind == T_LIST
    }
    /// DM truthiness: not null, not 0, not "".
    pub fn is_true(&self) -> bool {
        match self.kind {
            T_NULL => false,
            T_NUMBER => f32::from_bits(self.bits) != 0.0,
            T_STRING => host(|h| h.str_get(self.bits)).map(|s| !s.is_empty()).unwrap_or(true),
            _ => true,
        }
    }

    pub fn get_number(&self) -> Res<f32> {
        if self.kind == T_NUMBER {
            Ok(f32::from_bits(self.bits))
        } else {
            Err(HostError::NotANumber(*self))
        }
    }
    pub fn get_bool(&self) -> Res<bool> {
        Ok(self.is_true())
    }
    pub fn get_string(&self) -> Res<String> {
        if self.kind == T_STRING {
            host(|h| h.str_get(self.bits))
        } else {
            Err(HostError::NotAString(*self))
        }
    }
    pub fn get_strid(&self) -> Res<u32> {
        if self.kind == T_STRING {
            Ok(self.bits)
        } else {
            Err(HostError::NotAString(*self))
        }
    }
    pub fn get_ref(&self) -> Res<u32> {
        if self.kind == T_NULL || self.kind == T_NUMBER || self.kind == T_STRING {
            Err(HostError::NotARef(*self))
        } else {
            Ok(self.bits)
        }
    }
    pub fn set_number(&mut self, f: f32) {
        *self = Self::new_num(f);
    }

    pub fn read_var<T: Into<Vec<u8>>>(&self, name: T) -> Res<HostValue> {
        let name = String::from_utf8_lossy(&name.into()).into_owned();
        host(|h| h.var_read(*self, &name))
    }
    pub fn read_var_id(&self, name: u32) -> Res<HostValue> {
        host(|h| h.var_read_id(*self, name))
    }
    pub fn write_var_id(&mut self, name: u32, other: &HostValue) -> Res<()> {
        let name = name_of(name)?;
        host(|h| h.var_write(*self, &name, *other))
    }
    pub fn write_var<T: Into<Vec<u8>>>(&mut self, name: T, other: &HostValue) -> Res<()> {
        let name = String::from_utf8_lossy(&name.into()).into_owned();
        host(|h| h.var_write(*self, &name, *other))
    }
    pub fn call<T: Into<Vec<u8>>>(&self, name: T, args: &[HostValue]) -> Res<HostValue> {
        let name = String::from_utf8_lossy(&name.into()).into_owned();
        host(|h| h.call(*self, &name, args))
    }
    pub fn call_id(&self, name: u32, args: &[HostValue]) -> Res<HostValue> {
        let name = name_of(name)?;
        host(|h| h.call(*self, &name, args))
    }
    pub fn read_number_id(&self, id: u32) -> Res<f32> {
        self.read_var_id(id)?.get_number()
    }
    pub fn read_string_id(&self, id: u32) -> Res<String> {
        self.read_var_id(id)?.get_string()
    }
    pub fn decrement_ref(&mut self) {
        release_value(self);
    }

    fn list_check(&self) -> Res<()> {
        if self.is_list() { Ok(()) } else { Err(HostError::NotAList(*self)) }
    }
    pub fn builtin_length(&self) -> Res<HostValue> {
        self.list_check()?;
        let n = host(|h| h.list_len(*self))?;
        Ok(HostValue::new_num(n as f32))
    }
    pub fn get_list_numbers(&self) -> Res<Vec<f32>> {
        self.list_check()?;
        host(|h| h.list_numbers(*self))
    }
    pub fn new_number_list(values: &[f32]) -> Res<HostValue> {
        host(|h| h.number_list(values))
    }
    pub fn get_list_values(&self) -> Res<Vec<HostValue>> {
        self.list_check()?;
        host(|h| h.list_values(*self))
    }
    pub fn write_list(&self, list: &[HostValue]) -> Res<()> {
        self.list_check()?;
        host(|h| h.list_set(*self, list))
    }
    pub fn read_list_index<I: TryInto<HostValue>>(&self, index: I) -> Res<HostValue> {
        let key = index
            .try_into()
            .map_err(|_| HostError::Host("list index is not convertible to a value".into()))?;
        self.read_list_index_internal(&key)
    }
    pub fn read_list_index_internal(&self, key: &HostValue) -> Res<HostValue> {
        self.list_check()?;
        host(|h| h.list_read(*self, *key))
    }
    pub fn write_list_index<I: TryInto<HostValue>, V: TryInto<HostValue>>(
        &self,
        index: I,
        value: V,
    ) -> Res<()> {
        let key = index
            .try_into()
            .map_err(|_| HostError::Host("list index is not convertible to a value".into()))?;
        let value = value
            .try_into()
            .map_err(|_| HostError::Host("list value is not convertible to a value".into()))?;
        self.list_check()?;
        host(|h| h.list_write(*self, key, value))
    }
    /// `(key, value)` per position; `value` is null in a list without associations.
    pub fn iter(&self) -> Res<impl Iterator<Item = (HostValue, HostValue)> + '_> {
        let len = self.builtin_length()?.get_number()? as u32;
        Ok((1..=len).map_while(move |i| {
            let key = self.read_list_index_internal(&HostValue::new_num(i as f32)).ok()?;
            let value = self.read_list_index_internal(&key).ok()?;
            Some((key, value))
        }))
    }
    /// The numbered positions one by one.
    pub fn values(&self) -> Res<impl Iterator<Item = HostValue> + '_> {
        let len = self.builtin_length()?.get_number()? as u32;
        Ok((1..=len).map_while(move |i| self.read_list_index_internal(&HostValue::new_num(i as f32)).ok()))
    }
}

impl From<bool> for HostValue {
    fn from(b: bool) -> Self {
        Self::new_num(if b { 1.0 } else { 0.0 })
    }
}
impl From<f32> for HostValue {
    fn from(f: f32) -> Self {
        Self::new_num(f)
    }
}
impl TryFrom<&str> for HostValue {
    type Error = HostError;
    fn try_from(s: &str) -> Res<Self> {
        Self::new_str(s)
    }
}
impl TryFrom<String> for HostValue {
    type Error = HostError;
    fn try_from(s: String) -> Res<Self> {
        Self::new_str(s)
    }
}
impl TryFrom<HostValue> for f32 {
    type Error = HostError;
    fn try_from(v: HostValue) -> Res<f32> {
        v.get_number()
    }
}
impl TryFrom<&HostValue> for f32 {
    type Error = HostError;
    fn try_from(v: &HostValue) -> Res<f32> {
        v.get_number()
    }
}
impl TryFrom<HostValue> for bool {
    type Error = HostError;
    fn try_from(v: HostValue) -> Res<bool> {
        v.get_bool()
    }
}
impl TryFrom<&HostValue> for bool {
    type Error = HostError;
    fn try_from(v: &HostValue) -> Res<bool> {
        v.get_bool()
    }
}
impl TryFrom<HostValue> for String {
    type Error = HostError;
    fn try_from(v: HostValue) -> Res<String> {
        v.get_string()
    }
}
impl TryFrom<&HostValue> for String {
    type Error = HostError;
    fn try_from(v: &HostValue) -> Res<String> {
        v.get_string()
    }
}

// ---- the table the runtime registers from ------------------------------------------------------------------------

/// One bind, as `#[auxmacros::bind]` registers it in the in-process build: the symbol DM names after `byond:`, the
/// argument counts and the function. The runtime walks [`binds`] and registers each as an external native.
pub struct NativeBind {
    /// The exported name, `<fn>_ffi`.
    pub symbol: &'static str,
    /// The documented proc path.
    pub proc_path: &'static str,
    pub min_args: usize,
    /// `usize::MAX` for a variadic bind.
    pub max_args: usize,
    /// The bind. Its error is already wrapped with the bind's name.
    pub call: fn(&mut [HostValue]) -> eyre::Result<HostValue>,
}

inventory::collect!(NativeBind);

/// Every bind linked into the process.
pub fn binds() -> impl Iterator<Item = &'static NativeBind> {
    inventory::iter::<NativeBind>.into_iter()
}
