//! BYOND 516.1687 protocol implementation.
//!
//! The public API is organized by protocol domain. Wire details which have not
//! been proven by controlled captures remain private or explicitly opaque.

#[allow(dead_code)]
mod wire;

pub mod codec;
pub mod initialization;
pub mod input;
pub mod inventory;
pub mod packet;
pub mod query;
pub mod resources;
pub mod session;
pub mod transport;
pub mod typed_value;
pub mod ui;
pub mod world;
