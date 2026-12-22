//! Request-owned spool using the ordinary segment format. Payload bytes live on
//! disk; index descriptors grow with record/variant/symbol count, not payload size.
//! Producers serialize append through their request owner. Only finish publishes.
use crate::{Cache, CacheError, Record, RecordKey};
use fs2::FileExt;
use std::{
    collections::BTreeMap,
    fs::{File, OpenOptions},
    io::{self, Read, Seek, SeekFrom, Write},
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};
use xxhash_rust::xxh3::Xxh3;
#[cfg(test)]
mod orphan_tests;
mod orphans;
#[cfg(test)]
mod tests;
mod write;
const HEADER: u64 = 72;
const DESCRIPTOR: usize = 56;
const COPY_BYTES: usize = 65536;
static NEXT: AtomicU64 = AtomicU64::new(0);
#[derive(Clone, Copy)]
struct Extent {
    at: u64,
    /// Stored length in the spool.
    len: u64,
    /// The stored bytes are an LZ4 block (size prepended) of a payload; symbol text is always verbatim.
    packed: bool,
}
struct Entry {
    symbols: Vec<(u64, Extent)>,
    payloads: Vec<Extent>,
    framed: bool,
}
pub struct BatchSpool {
    cache: Cache,
    file: Option<File>,
    path: PathBuf,
    entries: BTreeMap<RecordKey, Entry>,
    symbols: BTreeMap<u64, Extent>,
    failed: bool,
    /// Spool bytes already proven to fit on the volume. One free-space query covers many
    /// small records (a request appends tens of thousands), instead of one query each.
    headroom: u64,
    /// End of the spool and whether the file cursor is there (a duplicate check reads elsewhere).
    end: Option<u64>,
    at_end: bool,
    pending: Vec<u8>,
    writer: Option<BlockWriter>,
}
// A large request can write hundreds of MiB under the shared spool lock.
// Keep at most 16 full blocks queued. The cloned handle shares its cursor
// with the spool, so every seek/read, direct write and publication first
// closes the queue and joins the writer. Small spools stay synchronous.
const BLOCK: usize = 256 * 1024;
struct BlockWriter {
    sender: std::sync::mpsc::SyncSender<Vec<u8>>,
    worker: std::thread::JoinHandle<io::Result<()>>,
}
impl BlockWriter {
    fn start(file: &File) -> io::Result<Self> {
        let mut output = file.try_clone()?;
        let (sender, blocks) = std::sync::mpsc::sync_channel::<Vec<u8>>(16);
        let worker = std::thread::Builder::new().name("dmb-spool".into()).spawn(move || {
            for bytes in blocks {
                output.write_all(&bytes)?;
            }
            Ok(())
        })?;
        Ok(Self { sender, worker })
    }

    fn finish(self) -> io::Result<()> {
        drop(self.sender);
        self.worker.join().map_err(|_| io::Error::other("spool writer panicked"))?
    }
}

/// Free space proven per query beyond the record being written.
const HEADROOM_CHUNK: u64 = 64 << 20;
#[derive(Debug, Default)]
pub struct BatchReport {
    pub segment: Option<u128>,
    pub records: usize,
    pub variants: usize,
}
/// Vec allocations are exact. BTree values/counts describe logical ownership,
/// not private node capacity; callers must disclose that index overhead separately.
pub enum BatchStorageView {
    Index {
        records: usize,
        symbols: usize,
    },
    Buffer {
        pointer: usize,
        len_bytes: usize,
        capacity_bytes: usize,
    },
}
fn invalid(message: &str) -> CacheError {
    CacheError::Invalid(message.into())
}
impl Cache {
    pub fn batch_spool(&self) -> Result<BatchSpool, CacheError> {
        let directory = orphans::prepare_root(self.root())?;
        // Advisory, bounded maintenance of only lifetime-locked v2 spools.
        let _ = orphans::reap(&directory, orphans::Bounds::default());
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|error| invalid(&error.to_string()))?
            .as_nanos();
        let path = directory.join(format!(
            ".batch-v2-{}-{stamp}-{}.tmp",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        // Publish the recognizable name only after acquiring its lifetime lock.
        // A killed opening leaves at most an empty, unrecognized file.
        let opening = path.with_extension("opening");
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .open(&opening)?;
        if let Err(error) = FileExt::try_lock_exclusive(&file) {
            drop(file);
            let _ = std::fs::remove_file(&opening);
            return Err(error.into());
        }
        if let Err(error) = std::fs::rename(&opening, &path) {
            drop(file);
            let _ = std::fs::remove_file(&opening);
            return Err(error.into());
        }
        Ok(BatchSpool {
            cache: Cache {
                root: self.root.clone(),
                limits: self.limits,
            },
            file: Some(file),
            path,
            entries: BTreeMap::new(),
            symbols: BTreeMap::new(),
            failed: false,
            headroom: 0,
            end: None,
            at_end: false,
            pending: Vec::new(),
            writer: None,
        })
    }
}
/// A producer can compress a single variant before entering the shared spool.
/// Keep the original immutable record bound to its packing decision. Framing,
/// collisions, space limits and write failures are still checked by the spool.
pub struct PreparedAppend {
    record: Record,
    single: Option<Option<Vec<u8>>>,
}

impl PreparedAppend {
    pub fn new(record: Record) -> Self {
        let single = if record.payload.starts_with(b"DMCVAR01") {
            match crate::decode_variants(&record.payload).as_deref() {
                Ok([payload]) => Some(crate::segment::pack_payload(record.key.stage, payload)),
                _ => None,
            }
        } else {
            Some(crate::segment::pack_payload(record.key.stage, &record.payload))
        };
        Self { record, single }
    }

    pub fn into_record(self) -> Record {
        self.record
    }
}

impl BatchSpool {
    pub fn append(&mut self, record: Record) -> Result<(), CacheError> {
        self.append_prepared(PreparedAppend { record, single: None })
    }

    pub fn append_prepared(&mut self, prepared: PreparedAppend) -> Result<(), CacheError> {
        if self.failed {
            return Err(invalid("batch append previously failed"));
        }
        let result = self.append_inner(prepared);
        self.failed |= result.is_err();
        result
    }
    fn append_inner(&mut self, prepared: PreparedAppend) -> Result<(), CacheError> {
        let PreparedAppend { record, mut single } = prepared;
        let mut local = BTreeMap::new();
        for symbol in &record.symbols {
            if local.insert(symbol.id, &symbol.text).is_some() {
                return Err(invalid("duplicate symbol identity"));
            }
            if let Some(extent) = self.symbols.get(&symbol.id).copied() {
                if !self.equal(extent, &symbol.text)? {
                    return Err(invalid("symbol collision"));
                }
            }
        }
        u32::try_from(record.symbols.len()).map_err(|_| invalid("symbol count overflow"))?;
        let framed = record.payload.starts_with(b"DMCVAR01");
        let payloads = if framed {
            crate::decode_variants(&record.payload).map_err(|error| invalid(&error))?
        } else {
            vec![record.payload.as_ref()]
        };
        if let Some(entry) = self.entries.get(&record.key) {
            if entry.framed != framed {
                return Err(invalid("same key has incompatible variant framing"));
            }
        }
        let mut symbols = self
            .entries
            .get(&record.key)
            .map(|entry| entry.symbols.clone())
            .unwrap_or_default();
        for symbol in &record.symbols {
            let extent = if let Some(extent) = self.symbols.get(&symbol.id) {
                *extent
            } else {
                let extent = self.write(&symbol.text)?;
                self.symbols.insert(symbol.id, extent);
                extent
            };
            if !symbols.iter().any(|(id, _)| *id == symbol.id) {
                symbols.push((symbol.id, extent));
            }
        }
        let mut extents = self
            .entries
            .get(&record.key)
            .map(|entry| entry.payloads.clone())
            .unwrap_or_default();
        for payload in payloads {
            // Payloads are spooled in their segment form (compressed when that pays), so the spool writes a fraction of the bytes;
            // the same bytes always pack the same way, so equal stored forms are equal payloads.
            let packed = single.take().unwrap_or_else(|| crate::segment::pack_payload(record.key.stage, payload));
            let stored: &[u8] = packed.as_deref().unwrap_or(payload);
            let mut duplicate = false;
            for extent in &extents {
                if extent.packed == packed.is_some() && self.equal(*extent, stored)? {
                    duplicate = true;
                    break;
                }
            }
            if duplicate {
                continue;
            }
            if !framed && !extents.is_empty() {
                return Err(invalid("different raw payloads share one key"));
            }
            let mut extent = self.write(stored)?;
            extent.packed = packed.is_some();
            extents.push(extent);
        }
        u32::try_from(extents.len()).map_err(|_| invalid("variant count overflow"))?;
        self.entries.insert(
            record.key,
            Entry {
                symbols,
                payloads: extents,
                framed,
            },
        );
        Ok(())
    }
    fn finish_writes(&mut self) -> io::Result<()> {
        if let Some(writer) = self.writer.take() {
            writer.finish()?;
        }
        Ok(())
    }

    fn write(&mut self, bytes: &[u8]) -> Result<Extent, CacheError> {
        let len = bytes.len() as u64;
        if len > self.headroom {
            // Prove a chunk beyond this record; near a full volume fall back to the exact need.
            let chunk = len.saturating_add(HEADROOM_CHUNK);
            self.headroom = match self.cache.check_population_space(chunk) {
                Ok(()) => chunk,
                Err(_) => {
                    self.cache.check_population_space(len)?;
                    len
                }
            };
        }
        if !self.at_end || bytes.len() >= BLOCK {
            self.finish_writes()?;
        }
        let file = self.file.as_mut().ok_or_else(|| invalid("closed batch"))?;
        let at = match self.end {
            Some(end) if self.at_end => end,
            Some(end) => {
                file.seek(SeekFrom::Start(end - self.pending.len() as u64))?;
                end
            }
            None => file.seek(SeekFrom::End(0))?,
        };
        // A failed write leaves the cursor unknown; the spool is marked failed by the caller.
        self.at_end = false;
        // Coalesce the many short symbol and artifact writes into sequential blocks.
        if self.pending.len() + bytes.len() > BLOCK {
            if at >= (4 << 20) && bytes.len() < BLOCK && self.writer.is_none() {
                self.writer = BlockWriter::start(file).ok();
            }
            if let Some(writer) = &self.writer {
                let block = std::mem::replace(&mut self.pending, Vec::with_capacity(BLOCK));
                if writer.sender.send(block).is_err() {
                    self.finish_writes()?;
                    return Err(invalid("spool writer disconnected"));
                }
            } else {
                file.write_all(&self.pending)?;
                self.pending.clear();
            }
        }
        if bytes.len() >= BLOCK {
            file.write_all(bytes)?;
        } else {
            self.pending.extend_from_slice(bytes);
        }
        self.headroom -= len;
        self.end = Some(at + len);
        self.at_end = true;
        Ok(Extent {
            at,
            len: bytes.len() as u64,
            packed: false,
        })
    }
    fn equal(&mut self, extent: Extent, bytes: &[u8]) -> Result<bool, CacheError> {
        // Each extent is wholly buffered or wholly flushed.
        let flushed = self.end.unwrap_or(0) - self.pending.len() as u64;
        if extent.at >= flushed {
            let start = (extent.at - flushed) as usize;
            return Ok(self.pending.get(start..start + extent.len as usize) == Some(bytes));
        }
        if extent.len != bytes.len() as u64 {
            return Ok(false);
        }
        self.finish_writes()?;
        let file = self.file.as_mut().ok_or_else(|| invalid("closed batch"))?;
        self.at_end = false;
        file.seek(SeekFrom::Start(extent.at))?;
        let mut buffer = [0; COPY_BYTES];
        for chunk in bytes.chunks(COPY_BYTES) {
            file.read_exact(&mut buffer[..chunk.len()])?;
            if &buffer[..chunk.len()] != chunk {
                return Ok(false);
            }
        }
        Ok(true)
    }
    pub fn visit_storage(&self, mut visit: impl FnMut(BatchStorageView)) {
        visit(BatchStorageView::Index {
            records: self.entries.len(),
            symbols: self.symbols.len(),
        });
        for entry in self.entries.values() {
            visit(BatchStorageView::Buffer {
                pointer: entry.symbols.as_ptr() as usize,
                len_bytes: entry.symbols.len() * std::mem::size_of::<(u64, Extent)>(),
                capacity_bytes: entry.symbols.capacity() * std::mem::size_of::<(u64, Extent)>(),
            });
            visit(BatchStorageView::Buffer {
                pointer: entry.payloads.as_ptr() as usize,
                len_bytes: entry.payloads.len() * std::mem::size_of::<Extent>(),
                capacity_bytes: entry.payloads.capacity() * std::mem::size_of::<Extent>(),
            });
        }
    }
    pub fn finish(mut self) -> Result<BatchReport, CacheError> {
        if self.failed {
            return Err(invalid("batch append previously failed"));
        }
        if self.entries.is_empty() {
            return Ok(BatchReport::default());
        }
        self.finish_writes()?;
        if !self.pending.is_empty() {
            let file = self.file.as_mut().ok_or_else(|| invalid("closed batch"))?;
            file.seek(SeekFrom::End(0))?;
            file.write_all(&self.pending)?;
            self.pending.clear();
        }
        self.finish_inner()
    }
}
impl Drop for BatchSpool {
    fn drop(&mut self) {
        let _ = self.finish_writes();
        if let Some(file) = &self.file {
            // If staging cleanup is denied, retain the master name so a later
            // nonblocking reaper can retry after this lifetime lock is released.
            let _ = orphans::remove_owned(&self.path, file);
        }
        drop(self.file.take());
    }
}
