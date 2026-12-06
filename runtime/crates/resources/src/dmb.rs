//! Strict, offline parsing of the prefix and string table used by BYOND 516 DMBs.

use std::fmt;

const HEADER: &[u8] = b"world bin v516\nmin compatibility v514 468\n";
const MAX_ENTRIES: usize = 1 << 20;
const MAX_STRING_BYTES: usize = 256 << 20;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Dmb516Error {
    Header,
    UnsupportedFlags(u32),
    Truncated {
        offset: usize,
        needed: usize,
    },
    InvalidGridRun {
        offset: usize,
        copies: u8,
        remaining: u64,
    },
    Limit {
        offset: usize,
    },
    StringBytes {
        declared: u32,
        actual: usize,
    },
    StringHash {
        declared: u32,
        actual: u32,
    },
}

impl fmt::Display for Dmb516Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Header => f.write_str("not a standalone BYOND 516 / 514 468 DMB"),
            Self::UnsupportedFlags(flags) => write!(f, "unsupported DMB flags {flags:#010x}"),
            Self::Truncated { offset, needed } => {
                write!(f, "truncated DMB at {offset:#x} (need {needed} bytes)")
            }
            Self::InvalidGridRun {
                offset,
                copies,
                remaining,
            } => write!(
                f,
                "invalid grid run at {offset:#x}: {copies} copies with {remaining} cells remaining"
            ),
            Self::Limit { offset } => write!(f, "DMB limit exceeded at {offset:#x}"),
            Self::StringBytes { declared, actual } => {
                write!(
                    f,
                    "string-byte total mismatch: declared {declared}, decoded {actual}"
                )
            }
            Self::StringHash { declared, actual } => write!(
                f,
                "string-table hash mismatch: declared {declared:#010x}, decoded {actual:#010x}"
            ),
        }
    }
}

impl std::error::Error for Dmb516Error {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dmb516StringTable {
    pub table_offset: usize,
    pub end_offset: usize,
    pub strings: Vec<Vec<u8>>,
    /// Serialized `world.hub` string ID, loaded into the runtime field at `+0x84`.
    pub world_hub_id: Option<u16>,
}

impl Dmb516StringTable {
    pub fn get(&self, id: u16) -> Option<&[u8]> {
        self.strings.get(usize::from(id)).map(Vec::as_slice)
    }
}

pub fn extract_string_table_516_514_468(data: &[u8]) -> Result<Dmb516StringTable, Dmb516Error> {
    if !data.starts_with(HEADER) {
        return Err(Dmb516Error::Header);
    }
    let mut r = Reader {
        data,
        at: HEADER.len(),
    };
    let flags = r.u32()?;
    // The pinned compatibility form uses 16-bit object IDs. Bit 31 adds an
    // unknown header word and bit 30 selects 32-bit IDs; neither is accepted.
    if flags & 0xc000_0000 != 0 {
        return Err(Dmb516Error::UnsupportedFlags(flags));
    }

    let width = u64::from(r.u16()?);
    let height = u64::from(r.u16()?);
    let levels = u64::from(r.u16()?);
    let mut cells = width
        .checked_mul(height)
        .and_then(|v| v.checked_mul(levels))
        .ok_or(Dmb516Error::Limit { offset: r.at })?;
    while cells != 0 {
        r.skip(6)?; // turf, area, and additional-turf list IDs
        let run_at = r.at;
        let copies = r.u8()?;
        if copies == 0 || u64::from(copies) > cells {
            return Err(Dmb516Error::InvalidGridRun {
                offset: run_at,
                copies,
                remaining: cells,
            });
        }
        cells -= u64::from(copies);
    }

    let declared_string_bytes = r.u32()?;
    let paths = usize::from(r.u16()?);
    if paths > MAX_ENTRIES {
        return Err(Dmb516Error::Limit { offset: r.at - 2 });
    }
    for _ in 0..paths {
        r.skip(12)?; // path, parent, name, desc, icon, icon_state
        r.skip(1)?; // direction
        let interface = r.u8()?;
        if interface == 0x0f {
            r.skip(4)?;
        }
        r.skip(2)?; // text
        r.skip(6)?; // maptext and dimensions
        r.skip(4)?; // maptext x/y
        r.skip(2)?; // suffix
        r.skip(8)?; // 64-bit flags in RHS 514+
        r.skip(12)?; // verbs, procs, initializer, initialized/defining vars, RHS 514 field
        r.skip(4)?; // layer
        if r.u8()? != 0 {
            r.skip(24)?;
        }
        if r.u8()? != 0 {
            r.skip(80)?;
        }
        r.skip(2)?; // overriding vars
    }

    let mobs = usize::from(r.u16()?);
    if mobs > MAX_ENTRIES {
        return Err(Dmb516Error::Limit { offset: r.at - 2 });
    }
    for _ in 0..mobs {
        r.skip(4)?;
        if r.u8()? >= 0x80 {
            r.skip(6)?;
        }
    }

    let table_offset = r.at;
    let count = usize::from(r.u16()?);
    if count > MAX_ENTRIES {
        return Err(Dmb516Error::Limit {
            offset: table_offset,
        });
    }
    let mut strings = Vec::with_capacity(count);
    let mut total = 0usize;
    let mut hash = u32::MAX;
    for _ in 0..count {
        let mut length = 0usize;
        loop {
            let length_at = r.at;
            let encoded = r.u16()?;
            let part = encoded ^ (length_at as u16);
            length = length
                .checked_add(usize::from(part))
                .ok_or(Dmb516Error::Limit { offset: length_at })?;
            if length > MAX_STRING_BYTES {
                return Err(Dmb516Error::Limit { offset: length_at });
            }
            if part != u16::MAX {
                break;
            }
        }
        let body_at = r.at;
        let encoded = r.take(length)?;
        let mut decoded = Vec::with_capacity(length);
        for (index, byte) in encoded.iter().copied().enumerate() {
            decoded.push(byte ^ (body_at as u8).wrapping_add((index as u8).wrapping_mul(9)));
        }
        for byte in decoded.iter().copied().chain([0]) {
            hash = (hash << 8) ^ nqcrc_entry(((hash >> 24) as u8) ^ byte);
        }
        total = total
            .checked_add(length + 1)
            .ok_or(Dmb516Error::Limit { offset: body_at })?;
        strings.push(decoded);
    }
    let declared_hash = r.u32()?;
    if declared_hash != hash {
        return Err(Dmb516Error::StringHash {
            declared: declared_hash,
            actual: hash,
        });
    }
    if usize::try_from(declared_string_bytes).ok() != Some(total) {
        return Err(Dmb516Error::StringBytes {
            declared: declared_string_bytes,
            actual: total,
        });
    }
    let end_offset = r.at;
    // Sub-blocks 4 through 9, whose pinned-version shapes are fixed.
    let misc = bounded_count(&mut r)?;
    for _ in 0..misc {
        let entries = usize::from(r.u16()?);
        r.skip(
            entries
                .checked_mul(2)
                .ok_or(Dmb516Error::Limit { offset: r.at })?,
        )?;
    }
    let procs = bounded_count(&mut r)?;
    for _ in 0..procs {
        r.skip(8)?; // path, name, desc, category
        r.skip(2)?;
        let flags = r.u8()?;
        if flags & 0x80 != 0 {
            r.skip(5)?;
        }
        r.skip(6)?; // bytecode, locals, parameters
    }
    let variables = bounded_count(&mut r)?;
    r.skip(
        variables
            .checked_mul(7)
            .ok_or(Dmb516Error::Limit { offset: r.at })?,
    )?;
    r.skip(4)?; // GEN and LHS >= 512 footer
    let some_procs = bounded_count(&mut r)?;
    r.skip(
        some_procs
            .checked_mul(2)
            .ok_or(Dmb516Error::Limit { offset: r.at })?,
    )?;
    let instances = bounded_count(&mut r)?;
    r.skip(
        instances
            .checked_mul(7)
            .ok_or(Dmb516Error::Limit { offset: r.at })?,
    )?;
    let map_entries =
        usize::try_from(r.u32()?).map_err(|_| Dmb516Error::Limit { offset: r.at - 4 })?;
    if map_entries > MAX_ENTRIES {
        return Err(Dmb516Error::Limit { offset: r.at - 4 });
    }
    r.skip(
        map_entries
            .checked_mul(4)
            .ok_or(Dmb516Error::Limit { offset: r.at })?,
    )?;

    // Pinned 516 world record through `channel`. Object IDs remain u16.
    r.skip(14)?; // mob, turf, area, procs, initializer, domain, name
    r.skip(4)?; // tick lag
    r.skip(4)?; // client and image
    r.skip(2)?; // lazy_eye and dir
    r.skip(2)?; // control_freak
    r.skip(1)?;
    r.skip(2)?; // client.script
    let script_files = usize::from(r.u16()?);
    r.skip(
        script_files
            .checked_mul(2)
            .ok_or(Dmb516Error::Limit { offset: r.at })?,
    )?;
    r.skip(2)?; // versioned unknown
    r.skip(2)?; // hub password
    r.skip(2)?; // server name
    r.skip(8)?; // hub number and world version
    r.skip(2)?; // cache lifespan
    r.skip(4)?; // command text and prompt
    let hub = r.u16()?;
    let world_hub_id = (hub != u16::MAX).then_some(hub);
    r.skip(2)?; // channel

    Ok(Dmb516StringTable {
        table_offset,
        end_offset,
        strings,
        world_hub_id,
    })
}

fn bounded_count(r: &mut Reader<'_>) -> Result<usize, Dmb516Error> {
    let at = r.at;
    let count = usize::from(r.u16()?);
    if count > MAX_ENTRIES {
        return Err(Dmb516Error::Limit { offset: at });
    }
    Ok(count)
}

fn nqcrc_entry(index: u8) -> u32 {
    let mut value = u32::from(index) << 24;
    for _ in 0..8 {
        value = (value << 1) ^ if value & 0x8000_0000 != 0 { 0xaf } else { 0 };
    }
    value
}

struct Reader<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, len: usize) -> Result<&'a [u8], Dmb516Error> {
        let end = self
            .at
            .checked_add(len)
            .ok_or(Dmb516Error::Limit { offset: self.at })?;
        let value = self.data.get(self.at..end).ok_or(Dmb516Error::Truncated {
            offset: self.at,
            needed: len,
        })?;
        self.at = end;
        Ok(value)
    }
    fn skip(&mut self, len: usize) -> Result<(), Dmb516Error> {
        self.take(len).map(|_| ())
    }
    fn u8(&mut self) -> Result<u8, Dmb516Error> {
        Ok(self.take(1)?[0])
    }
    fn u16(&mut self) -> Result<u16, Dmb516Error> {
        Ok(u16::from_le_bytes(self.take(2)?.try_into().expect("fixed")))
    }
    fn u32(&mut self) -> Result<u32, Dmb516Error> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().expect("fixed")))
    }
}
