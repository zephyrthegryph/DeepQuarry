use super::WireError;

/// A bounds-checked, zero-copy cursor over a packet payload.
#[derive(Debug, Clone, Copy)]
pub struct WireReader<'a> {
    input: &'a [u8],
    offset: usize,
}

impl<'a> WireReader<'a> {
    #[must_use]
    pub const fn new(input: &'a [u8]) -> Self {
        Self { input, offset: 0 }
    }

    #[must_use]
    pub const fn position(&self) -> usize {
        self.offset
    }

    #[must_use]
    pub const fn len(&self) -> usize {
        self.input.len()
    }

    #[must_use]
    pub const fn remaining_len(&self) -> usize {
        self.input.len() - self.offset
    }

    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.remaining_len() == 0
    }

    #[must_use]
    pub fn remaining(&self) -> &'a [u8] {
        &self.input[self.offset..]
    }

    pub fn finish(self) -> Result<(), WireError> {
        if self.is_empty() {
            Ok(())
        } else {
            Err(WireError::TrailingBytes {
                offset: self.offset,
                remaining: self.remaining_len(),
            })
        }
    }

    pub fn read_slice(&mut self, length: usize) -> Result<&'a [u8], WireError> {
        if length > self.remaining_len() {
            return Err(WireError::UnexpectedEof {
                offset: self.offset,
                needed: length,
                remaining: self.remaining_len(),
            });
        }
        let start = self.offset;
        self.offset += length;
        Ok(&self.input[start..self.offset])
    }

    pub fn read_array<const N: usize>(&mut self) -> Result<[u8; N], WireError> {
        let bytes = self.read_slice(N)?;
        let mut result = [0; N];
        result.copy_from_slice(bytes);
        Ok(result)
    }

    pub fn skip(&mut self, length: usize) -> Result<(), WireError> {
        self.read_slice(length).map(|_| ())
    }

    pub fn read_u8(&mut self) -> Result<u8, WireError> {
        Ok(self.read_array::<1>()?[0])
    }

    pub fn read_i8(&mut self) -> Result<i8, WireError> {
        Ok(i8::from_ne_bytes(self.read_array()?))
    }

    pub fn read_u16_le(&mut self) -> Result<u16, WireError> {
        Ok(u16::from_le_bytes(self.read_array()?))
    }

    pub fn read_u16_be(&mut self) -> Result<u16, WireError> {
        Ok(u16::from_be_bytes(self.read_array()?))
    }

    pub fn read_i16_le(&mut self) -> Result<i16, WireError> {
        Ok(i16::from_le_bytes(self.read_array()?))
    }

    pub fn read_i16_be(&mut self) -> Result<i16, WireError> {
        Ok(i16::from_be_bytes(self.read_array()?))
    }

    pub fn read_u32_le(&mut self) -> Result<u32, WireError> {
        Ok(u32::from_le_bytes(self.read_array()?))
    }

    pub fn read_u32_be(&mut self) -> Result<u32, WireError> {
        Ok(u32::from_be_bytes(self.read_array()?))
    }

    pub fn read_i32_le(&mut self) -> Result<i32, WireError> {
        Ok(i32::from_le_bytes(self.read_array()?))
    }

    pub fn read_i32_be(&mut self) -> Result<i32, WireError> {
        Ok(i32::from_be_bytes(self.read_array()?))
    }

    pub fn read_u64_le(&mut self) -> Result<u64, WireError> {
        Ok(u64::from_le_bytes(self.read_array()?))
    }

    pub fn read_u64_be(&mut self) -> Result<u64, WireError> {
        Ok(u64::from_be_bytes(self.read_array()?))
    }

    pub fn read_f32_le(&mut self) -> Result<f32, WireError> {
        Ok(f32::from_bits(self.read_u32_le()?))
    }

    pub fn read_f32_be(&mut self) -> Result<f32, WireError> {
        Ok(f32::from_bits(self.read_u32_be()?))
    }

    /// Read bytes up to, but not including, the next NUL and consume it.
    pub fn read_c_bytes(&mut self) -> Result<&'a [u8], WireError> {
        let start = self.offset;
        let Some(relative_end) = self.remaining().iter().position(|byte| *byte == 0) else {
            return Err(WireError::MissingNul { offset: start });
        };
        let end = start + relative_end;
        self.offset = end + 1;
        Ok(&self.input[start..end])
    }

    pub fn read_c_str(&mut self) -> Result<&'a str, WireError> {
        let offset = self.offset;
        core::str::from_utf8(self.read_c_bytes()?).map_err(|_| WireError::InvalidUtf8 { offset })
    }

    /// Validate an externally supplied length before consuming its bytes.
    pub fn read_bounded_slice(
        &mut self,
        length: usize,
        maximum: usize,
    ) -> Result<&'a [u8], WireError> {
        if length > maximum {
            return Err(WireError::LengthLimit { length, maximum });
        }
        self.read_slice(length)
    }

    pub fn read_u16_be_slice(&mut self, maximum: usize) -> Result<&'a [u8], WireError> {
        let length = usize::from(self.read_u16_be()?);
        self.read_bounded_slice(length, maximum)
    }

    pub fn read_u32_le_slice(&mut self, maximum: usize) -> Result<&'a [u8], WireError> {
        let length =
            usize::try_from(self.read_u32_le()?).map_err(|_| WireError::LengthOverflow {
                length: usize::MAX,
                field: "usize",
            })?;
        self.read_bounded_slice(length, maximum)
    }

    /// Create a bounded child cursor and advance this cursor past its input.
    pub fn read_subreader(&mut self, length: usize) -> Result<Self, WireError> {
        Ok(Self::new(self.read_slice(length)?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixed_endian_and_zero_copy_fields() {
        let input = [0x12, 0x34, 0x78, 0x56, b'o', b'k', 0, 9];
        let mut reader = WireReader::new(&input);
        assert_eq!(reader.read_u16_be().unwrap(), 0x1234);
        assert_eq!(reader.read_u16_le().unwrap(), 0x5678);
        let text = reader.read_c_bytes().unwrap();
        assert_eq!(text, b"ok");
        assert_eq!(text.as_ptr(), input[4..].as_ptr());
        assert_eq!(reader.read_u8().unwrap(), 9);
        assert_eq!(reader.finish(), Ok(()));
    }

    #[test]
    fn errors_report_cursor_without_advancing() {
        let mut reader = WireReader::new(&[1, 2]);
        let error = reader.read_u32_le().unwrap_err();
        assert_eq!(reader.position(), 0);
        assert_eq!(
            error,
            WireError::UnexpectedEof {
                offset: 0,
                needed: 4,
                remaining: 2
            }
        );
    }

    #[test]
    fn length_limit_precedes_input_bounds() {
        let mut reader = WireReader::new(&[0, 10]);
        assert_eq!(
            reader.read_u16_be_slice(4),
            Err(WireError::LengthLimit {
                length: 10,
                maximum: 4
            })
        );
    }

    #[test]
    fn missing_nul_does_not_advance() {
        let mut reader = WireReader::new(b"unterminated");
        assert_eq!(
            reader.read_c_bytes(),
            Err(WireError::MissingNul { offset: 0 })
        );
        assert_eq!(reader.position(), 0);
    }
}
