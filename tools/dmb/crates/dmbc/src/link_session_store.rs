//! A variant's link session on disk (doc/incremental_core.md, "The restore that closes the gap", item 1, and "The dmbc
//! wiring"): the state a new process's first request applies its delta to, instead of adding every contributor's rows.
//!
//! One file per variant (`variant_spill::key`) in the spill directory, bounded with the stored patch bases by that
//! directory's budget and age (`variant_spill::evict`). The parts (`dm_link::session::SessionParts`) go through one
//! checksummed `dm_wire` frame; the two byte blobs (key content and spellings) are written raw after it, each with its
//! digest in the header. The file appears whole or not at all (written aside, then renamed). Everything here is a hint:
//! an unreadable, foreign or damaged file is an `Err` and the session is built from its contributors, as without a file.
use dm_link::session::{LinkSession, SessionParts};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{BufWriter, Read, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

/// Bump with any change to the layout or to a stored type: an old file is then ignored (and ages out).
const VERSION: u32 = 1;
const MAGIC: &[u8; 8] = b"DMBLINK1";
pub(crate) const EXTENSION: &str = "link";
/// Largest frame or blob read back (the production session's parts are well under it).
const MAX_FRAME: usize = 1 << 31;

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Header {
    version: u32,
    variant: u128,
    written_unix: u64,
    keys: u64,
    contributors: u64,
    content_bytes: u64,
    content_digest: u128,
    spelling_bytes: u64,
    spelling_digest: u128,
}

fn path_of(dir: &Path, variant: u128) -> PathBuf {
    dir.join(format!("{variant:032x}.{EXTENSION}"))
}

fn frame<T: Serialize>(out: &mut impl Write, schema: u32, value: &T) -> Result<u64, String> {
    let bytes = dm_wire::encode_bounded(schema, value, MAX_FRAME)?;
    out.write_all(&(bytes.len() as u64).to_le_bytes()).map_err(|e| e.to_string())?;
    out.write_all(&bytes).map_err(|e| e.to_string())?;
    Ok(8 + bytes.len() as u64)
}

fn read_bytes(input: &mut impl Read, expected: Option<u64>) -> Result<Vec<u8>, String> {
    let mut length = [0u8; 8];
    input.read_exact(&mut length).map_err(|e| e.to_string())?;
    let length = u64::from_le_bytes(length);
    if expected.is_some_and(|expected| expected != length) || length as usize > MAX_FRAME {
        return Err("stored length differs from its header".into());
    }
    let mut bytes = vec![0u8; length as usize];
    input.read_exact(&mut bytes).map_err(|e| e.to_string())?;
    Ok(bytes)
}

fn schema(section: u32) -> u32 {
    0x4c00_0000 | (VERSION << 4) | section
}

/// `write`'s error when it was given up for a request.
pub(crate) const STOPPED: &str = "given up: a request arrived";

pub(crate) struct Written {
    pub bytes: u64,
    pub seconds: f64,
    pub keys: usize,
    pub contributors: usize,
}

/// Store `session` as the variant's link session. Reads every contributor's rows: run off the request path, on a
/// clone of the session (`RetainedBindings::session_snapshot`). Given up, leaving the previous file, as soon as `stop`
/// answers true (checked while the parts are built and before the rename).
pub(crate) fn write(dir: &Path, variant: u128, session: &LinkSession, stop: &dyn Fn() -> bool) -> Result<Written, String> {
    let started = std::time::Instant::now();
    let Some(mut parts) = session.to_parts_until(stop) else {
        return Err(if stop() { STOPPED.into() } else { "the session holds rows it does not count".into() });
    };
    let content = std::mem::take(&mut parts.content);
    let spellings = std::mem::take(&mut parts.spelling_bytes);
    let header = Header {
        version: VERSION,
        variant,
        written_unix: SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()),
        keys: parts.keys.len() as u64,
        contributors: parts.contributors.len() as u64,
        content_bytes: content.len() as u64,
        content_digest: xxhash_rust::xxh3::xxh3_128(&content),
        spelling_bytes: spellings.len() as u64,
        spelling_digest: xxhash_rust::xxh3::xxh3_128(&spellings),
    };
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    static WRITES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let aside = dir.join(format!(
        "{variant:032x}.{EXTENSION}.tmp{}-{}",
        std::process::id(),
        WRITES.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    let result = (|| -> Result<u64, String> {
        let mut out = BufWriter::with_capacity(1 << 20, fs::File::create(&aside).map_err(|e| e.to_string())?);
        out.write_all(MAGIC).map_err(|e| e.to_string())?;
        let mut total = 8u64;
        total += frame(&mut out, schema(0), &header)?;
        total += frame(&mut out, schema(1), &parts)?;
        for blob in [&content, &spellings] {
            out.write_all(&(blob.len() as u64).to_le_bytes()).map_err(|e| e.to_string())?;
            out.write_all(blob).map_err(|e| e.to_string())?;
            total += 8 + blob.len() as u64;
        }
        out.flush().map_err(|e| e.to_string())?;
        Ok(total)
    })();
    let bytes = match result {
        Ok(bytes) => bytes,
        Err(error) => {
            let _ = fs::remove_file(&aside);
            return Err(error);
        }
    };
    if stop() {
        let _ = fs::remove_file(&aside);
        return Err(STOPPED.into());
    }
    if let Err(error) = fs::rename(&aside, path_of(dir, variant)) {
        let _ = fs::remove_file(&aside);
        return Err(error.to_string());
    }
    Ok(Written {
        bytes,
        seconds: started.elapsed().as_secs_f64(),
        keys: parts.keys.len(),
        contributors: parts.contributors.len(),
    })
}

/// The variant's stored link session, read back and checked (`LinkSession::from_parts`).
pub(crate) fn read(dir: &Path, variant: u128) -> Result<LinkSession, String> {
    let mut file = std::io::BufReader::with_capacity(1 << 20, fs::File::open(path_of(dir, variant)).map_err(|e| e.to_string())?);
    let mut magic = [0u8; 8];
    file.read_exact(&mut magic).map_err(|e| e.to_string())?;
    if &magic != MAGIC {
        return Err("not a stored link session".into());
    }
    let header: Header = dm_wire::decode(schema(0), &read_bytes(&mut file, None)?, MAX_FRAME)?;
    if header.version != VERSION || header.variant != variant {
        return Err(format!("stored for another variant or format (layout {}, this build reads {VERSION})", header.version));
    }
    let mut parts: SessionParts = dm_wire::decode(schema(1), &read_bytes(&mut file, None)?, MAX_FRAME)?;
    if parts.keys.len() as u64 != header.keys || parts.contributors.len() as u64 != header.contributors {
        return Err("stored counts differ from the header".into());
    }
    parts.content = read_bytes(&mut file, Some(header.content_bytes))?;
    if xxhash_rust::xxh3::xxh3_128(&parts.content) != header.content_digest {
        return Err("stored content differs from its digest".into());
    }
    parts.spelling_bytes = read_bytes(&mut file, Some(header.spelling_bytes))?;
    if xxhash_rust::xxh3::xxh3_128(&parts.spelling_bytes) != header.spelling_digest {
        return Err("stored spellings differ from their digest".into());
    }
    LinkSession::from_parts(parts)
}

#[cfg(test)]
mod tests {
    use super::*;
    use dm_link::session::{Contributor, ContributorId, ContributorSource, SessionInput};
    use dm_link::{Entry, Key, LinkInventory, Table};
    use std::{collections::BTreeMap, sync::Arc};

    struct Rows(LinkInventory);
    impl ContributorSource for Rows {
        fn rows(&self, rows: &mut LinkInventory) {
            rows.entries.extend(self.0.entries.iter().cloned());
            rows.spellings.extend(self.0.spellings.iter().cloned());
        }
        fn same_as(&self, _: &dyn ContributorSource) -> bool {
            false
        }
        fn as_any(&self) -> &dyn std::any::Any {
            self
        }
    }
    fn input(strings: &[&str]) -> SessionInput {
        let mut inventory = LinkInventory::default();
        for text in strings {
            let id = dm_ir::SymbolId::of(text);
            inventory.spellings.push((id, Arc::from(text.as_bytes())));
            inventory.entries.push(Entry { key: Key::String(id), content: Arc::<[u8]>::from(text.as_bytes()).into() });
        }
        SessionInput {
            contributors: vec![Contributor { id: ContributorId::Base(0), source: Arc::new(Rows(inventory)) }],
            fixed: Vec::new(),
            orders: BTreeMap::new(),
            lead_orders: BTreeMap::from([(Table::Procedure, Vec::new()), (Table::String, Vec::new())]),
            reserved_prefixes: BTreeMap::new(),
            strip_debug_ops: false,
            workers: 1,
        }
    }

    #[test]
    fn a_stored_session_reads_back_and_a_damaged_file_is_refused() {
        let dir = crate::test_scratch::dir("link-session-store");
        let (session, tables, _) = LinkSession::seeded(None).rebuild(&input(&["alpha", "beta", "gamma"])).unwrap();
        let written = write(&dir, 7, &session, &|| false).unwrap();
        assert_eq!(write(&dir, 7, &session, &|| true).err().as_deref(), Some(STOPPED), "a stopped write");
        assert_eq!(written.contributors, 1);
        let mut restored = read(&dir, 7).unwrap();
        assert_eq!(restored.to_parts(), session.to_parts());
        // The next request applies a delta to the restored session and numbers like the live one.
        let next = input(&["alpha", "gamma", "delta"]);
        let mut live = session.clone();
        let (expected, _) = live.apply(&next).unwrap();
        let (got, _) = restored.apply(&next).unwrap();
        assert!(dm_link::session::compare(&got, &expected, 10).is_empty());
        assert!(tables.index(Key::String(dm_ir::SymbolId::of("alpha"))).is_some());
        assert!(read(&dir, 8).is_err(), "another variant's file");
        let path = path_of(&dir, 7);
        let mut bytes = fs::read(&path).unwrap();
        let last = bytes.len() - 1;
        bytes[last] ^= 1;
        fs::write(&path, &bytes).unwrap();
        assert!(read(&dir, 7).is_err(), "a damaged blob");
    }
}
