//! Checked byte-level codecs used by BYOND packet implementations.
//!
//! These primitives deliberately do not implement a generic serialization
//! framework. BYOND packets frequently mix byte orders and conditional fields,
//! so packet codecs should remain explicit while delegating bounds checking and
//! cursor management to [`WireReader`] and [`WireWriter`].

mod error;
mod reader;
mod writer;

pub use error::WireError;
pub use reader::WireReader;
pub use writer::WireWriter;

/// A zero-copy decoder for one packet payload or nested wire structure.
pub trait WireDecode<'a>: Sized {
    fn decode(reader: &mut WireReader<'a>) -> Result<Self, WireError>;

    fn decode_exact(input: &'a [u8]) -> Result<Self, WireError> {
        let mut reader = WireReader::new(input);
        let value = Self::decode(&mut reader)?;
        reader.finish()?;
        Ok(value)
    }
}

/// An encoder for one packet payload or nested wire structure.
pub trait WireEncode {
    fn encode(&self, writer: &mut WireWriter) -> Result<(), WireError>;

    fn encode_to_vec(&self) -> Result<Vec<u8>, WireError> {
        let mut writer = WireWriter::new();
        self.encode(&mut writer)?;
        Ok(writer.into_inner())
    }
}
