use super::WireError;

/// A packet builder with checked length-prefix and C-string helpers.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WireWriter {
    output: Vec<u8>,
}

impl WireWriter {
    #[must_use]
    pub const fn new() -> Self {
        Self { output: Vec::new() }
    }

    #[must_use]
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            output: Vec::with_capacity(capacity),
        }
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.output.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.output.is_empty()
    }

    #[must_use]
    pub fn as_slice(&self) -> &[u8] {
        &self.output
    }

    #[must_use]
    pub fn into_inner(self) -> Vec<u8> {
        self.output
    }

    pub fn write_slice(&mut self, bytes: &[u8]) {
        self.output.extend_from_slice(bytes);
    }
    pub fn write_u8(&mut self, value: u8) {
        self.output.push(value);
    }
    pub fn write_i8(&mut self, value: i8) {
        self.write_slice(&value.to_ne_bytes());
    }
    pub fn write_u16_le(&mut self, value: u16) {
        self.write_slice(&value.to_le_bytes());
    }
    pub fn write_u16_be(&mut self, value: u16) {
        self.write_slice(&value.to_be_bytes());
    }
    pub fn write_i16_le(&mut self, value: i16) {
        self.write_slice(&value.to_le_bytes());
    }
    pub fn write_i16_be(&mut self, value: i16) {
        self.write_slice(&value.to_be_bytes());
    }
    pub fn write_u32_le(&mut self, value: u32) {
        self.write_slice(&value.to_le_bytes());
    }
    pub fn write_u32_be(&mut self, value: u32) {
        self.write_slice(&value.to_be_bytes());
    }
    pub fn write_i32_le(&mut self, value: i32) {
        self.write_slice(&value.to_le_bytes());
    }
    pub fn write_i32_be(&mut self, value: i32) {
        self.write_slice(&value.to_be_bytes());
    }
    pub fn write_u64_le(&mut self, value: u64) {
        self.write_slice(&value.to_le_bytes());
    }
    pub fn write_u64_be(&mut self, value: u64) {
        self.write_slice(&value.to_be_bytes());
    }
    pub fn write_f32_le(&mut self, value: f32) {
        self.write_u32_le(value.to_bits());
    }
    pub fn write_f32_be(&mut self, value: f32) {
        self.write_u32_be(value.to_bits());
    }

    pub fn write_c_bytes(&mut self, value: &[u8]) -> Result<(), WireError> {
        if let Some(offset) = value.iter().position(|byte| *byte == 0) {
            return Err(WireError::InteriorNul { offset });
        }
        self.write_slice(value);
        self.write_u8(0);
        Ok(())
    }

    pub fn write_c_str(&mut self, value: &str) -> Result<(), WireError> {
        self.write_c_bytes(value.as_bytes())
    }

    pub fn write_u16_be_slice(&mut self, value: &[u8]) -> Result<(), WireError> {
        let length = u16::try_from(value.len()).map_err(|_| WireError::LengthOverflow {
            length: value.len(),
            field: "u16",
        })?;
        self.write_u16_be(length);
        self.write_slice(value);
        Ok(())
    }

    pub fn write_u32_le_slice(&mut self, value: &[u8]) -> Result<(), WireError> {
        let length = u32::try_from(value.len()).map_err(|_| WireError::LengthOverflow {
            length: value.len(),
            field: "u32",
        })?;
        self.write_u32_le(length);
        self.write_slice(value);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_mixed_fields() {
        let mut writer = WireWriter::new();
        writer.write_u16_be(0x1234);
        writer.write_u32_le(0x1234_5678);
        writer.write_c_str("ok").unwrap();
        assert_eq!(
            writer.into_inner(),
            [0x12, 0x34, 0x78, 0x56, 0x34, 0x12, b'o', b'k', 0]
        );
    }

    #[test]
    fn rejects_interior_nul_without_mutating_output() {
        let mut writer = WireWriter::new();
        writer.write_u8(7);
        assert_eq!(
            writer.write_c_bytes(b"a\0b"),
            Err(WireError::InteriorNul { offset: 1 })
        );
        assert_eq!(writer.as_slice(), &[7]);
    }

    #[test]
    fn length_prefixed_round_trip() {
        let mut writer = WireWriter::new();
        writer.write_u16_be_slice(b"payload").unwrap();
        let bytes = writer.into_inner();
        let mut reader = crate::codec::WireReader::new(&bytes);
        assert_eq!(reader.read_u16_be_slice(32).unwrap(), b"payload");
        reader.finish().unwrap();
    }
}
