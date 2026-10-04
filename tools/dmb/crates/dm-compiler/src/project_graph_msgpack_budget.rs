//! Conservative optional MessagePack allocation gate, before serde allocation.
//! This measures framing bounds, not exact heap use. Ordinary readers remain
//! authoritative; unsupported depth or budget pressure is an optional miss.
use std::io;

pub(super) fn preflight(bytes: &[u8], budget: usize) -> io::Result<bool> {
    let mut scan = Scan { bytes, at: 0, charge: 0, budget, within: true };
    if !scan.value(0)? { return Ok(false); }
    if scan.at != bytes.len() { return Err(invalid("trailing MessagePack bytes")); }
    Ok(scan.within)
}
fn invalid(message: &str) -> io::Error { io::Error::new(io::ErrorKind::InvalidData, message) }
struct Scan<'a> { bytes: &'a [u8], at: usize, charge: usize, budget: usize, within: bool }
impl Scan<'_> {
    fn take(&mut self, len: usize) -> io::Result<&[u8]> {
        let end = self.at.checked_add(len).filter(|end| *end <= self.bytes.len())
            .ok_or_else(|| invalid("truncated MessagePack framing"))?;
        let result = &self.bytes[self.at..end]; self.at = end; Ok(result)
    }
    fn size(&mut self, width: usize) -> io::Result<usize> {
        let mut value = 0usize;
        for byte in self.take(width)? { value = value.checked_mul(256).and_then(|n| n.checked_add(*byte as usize))
            .ok_or_else(|| invalid("MessagePack extent overflow"))?; }
        Ok(value)
    }
    fn charge(&mut self, count: usize, width: usize) {
        match count.checked_mul(width).and_then(|n| self.charge.checked_add(n)) {
            Some(total) => { self.charge = total; self.within &= total <= self.budget; }
            None => { self.within = false; self.charge = usize::MAX; }
        }
    }
    fn payload(&mut self, len: usize, text: bool) -> io::Result<()> {
        self.charge(len, 4);
        let payload = self.take(len)?;
        if text && std::str::from_utf8(payload).is_err() { return Err(invalid("invalid MessagePack string UTF-8")); }
        Ok(())
    }
    fn children(&mut self, count: usize, depth: usize) -> io::Result<bool> {
        // Collection size hints are charged before any element is visited.
        self.charge(count, 512);
        if count > self.bytes.len().saturating_sub(self.at) { return Err(invalid("truncated MessagePack collection")); }
        for _ in 0..count { if !self.value(depth + 1)? { return Ok(false); } }
        Ok(true)
    }
    fn value(&mut self, depth: usize) -> io::Result<bool> {
        if depth >= 64 { return Ok(false); }
        self.charge(1, 512);
        let tag = self.take(1)?[0];
        match tag {
            0x00..=0x7f | 0xe0..=0xff | 0xc0 | 0xc2 | 0xc3 => {},
            0x80..=0x8f => return self.children(usize::from(tag & 15) * 2, depth),
            0x90..=0x9f => return self.children(usize::from(tag & 15), depth),
            0xa0..=0xbf => self.payload(usize::from(tag & 31), true)?,
            0xc1 => return Err(invalid("reserved MessagePack marker")),
            0xc4..=0xc6 => { let len = self.size(1usize << (tag - 0xc4))?; self.payload(len, false)?; },
            0xc7..=0xc9 => { let len = self.size(1usize << (tag - 0xc7))?; self.take(1)?; self.payload(len, false)?; },
            0xca | 0xce | 0xd2 => { self.take(4)?; },
            0xcb | 0xcf | 0xd3 => { self.take(8)?; },
            0xcc | 0xd0 => { self.take(1)?; },
            0xcd | 0xd1 => { self.take(2)?; },
            0xd4..=0xd8 => { self.take(1)?; self.payload(1usize << (tag - 0xd4), false)?; },
            0xd9..=0xdb => { let len = self.size(1usize << (tag - 0xd9))?; self.payload(len, true)?; },
            0xdc | 0xdd => { let count = self.size(if tag == 0xdc { 2 } else { 4 })?; return self.children(count, depth); },
            0xde | 0xdf => { let count = self.size(if tag == 0xde { 2 } else { 4 })?.checked_mul(2)
                .ok_or_else(|| invalid("MessagePack map extent overflow"))?; return self.children(count, depth); },
        }
        Ok(true)
    }
}
