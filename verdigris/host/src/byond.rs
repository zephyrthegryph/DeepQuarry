//! The BYOND implementation: byondapi's own types, re-exported under the host names.

pub use byondapi::Error as HostError;
pub use byondapi::byond_string;
pub use byondapi::global_call::call_global_id;
pub use byondapi::value::ByondValue as HostValue;
pub use byondapi::value::types::ValueType as HostType;

/// The raw type tag of a value (a field read, no API call).
#[must_use]
pub fn raw_type(value: &HostValue) -> u8 {
    value.0.type_
}

/// Releases the reference a value carries (`ByondValue_DecRef`).
pub fn release_value(value: &mut HostValue) {
    value.decrement_ref();
}

/// The raw reference field of a value, whatever its type (a type path's id, an object's ref).
#[must_use]
pub fn raw_ref(value: &HostValue) -> u32 {
    // Safety: every CByondValue carries its 4-byte payload; reading it as the reference field is what BYOND's own API does.
    unsafe { value.0.data.ref_ }
}
