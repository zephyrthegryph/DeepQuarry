//! Canonical v516 writer with bounded borrowed-worker table encoding.
use super::*;
use dm_exec::BuildExecutor;
use std::ops::Range;
use xxhash_rust::xxh3::Xxh3;

/// Interner of finished images (set once by a daemon, never by a one-shot compile or a test): an image equal to one
/// another session still holds becomes that session's allocation, so equal outputs are retained once.
static IMAGE_INTERNER: std::sync::OnceLock<fn(std::sync::Arc<Vec<u8>>, u128) -> std::sync::Arc<Vec<u8>>> =
    std::sync::OnceLock::new();
/// Install the image interner; the first installation wins.
pub fn set_image_interner(intern: fn(std::sync::Arc<Vec<u8>>, u128) -> std::sync::Arc<Vec<u8>>) {
    let _ = IMAGE_INTERNER.set(intern);
}
fn interned(bytes: Vec<u8>, content_hash: u128) -> std::sync::Arc<Vec<u8>> {
    let bytes = std::sync::Arc::new(bytes);
    match IMAGE_INTERNER.get() {
        Some(intern) => intern(bytes, content_hash),
        None => bytes,
    }
}

/// Immutable canonical bytes paired with the digest computed by serialization.
/// Consuming the owner into mutable bytes discards the digest certificate.
#[derive(Clone, Debug)]
pub struct EncodedDmb {
    bytes: std::sync::Arc<Vec<u8>>,
    content_hash: u128,
}
impl EncodedDmb {
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }
    pub fn content_hash(&self) -> u128 {
        self.content_hash
    }
    pub fn len(&self) -> usize {
        self.bytes.len()
    }
    /// Retained backing capacity, exposed without mutable byte access.
    pub fn capacity(&self) -> usize {
        self.bytes.capacity()
    }
    pub fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }
    /// One span for a local edit, or bounded disjoint spans for scattered changes. The canonical output pair
    /// remains authoritative if either endpoint is absent or the edit is large.
    pub fn reload_delta(&self, previous: &Self) -> Option<Vec<u8>> {
        let a = previous.bytes();
        let b = self.bytes();
        let head = a.chunks_exact(64).zip(b.chunks_exact(64)).take_while(|(l,r)| l == r).count() * 64;
        let tail = a[head..].rchunks_exact(64).zip(b[head..].rchunks_exact(64)).take_while(|(l,r)| l == r).count() * 64;
        let body = &b[head..b.len()-tail];
        // A relocated string or instruction can also change a distant table.
        // Preserve the old compact representation for small and resizing edits.
        if body.len() >= 1024 && a.len() == b.len() {
            let limit = (body.len() + 56).min(b.len() / 2);
            let mut delta = b"RDDIFF02".to_vec();
            delta.extend_from_slice(&previous.content_hash.to_le_bytes());
            delta.extend_from_slice(&self.content_hash.to_le_bytes());
            delta.extend_from_slice(&(b.len() as u64).to_le_bytes());
            let mut runs = 0u64;
            delta.extend_from_slice(&runs.to_le_bytes());
            let mut last = 0;
            let mut length_at = 0;
            for (i, chunk) in body.chunks(64).enumerate() {
                let offset = head + i * 64;
                if a[offset..offset + chunk.len()] == *chunk { continue }
                if runs == 0 || offset != last {
                    runs += 1;
                    delta.extend_from_slice(&(offset as u64).to_le_bytes());
                    length_at = delta.len();
                    delta.extend_from_slice(&0u64.to_le_bytes());
                }
                delta.extend_from_slice(chunk);
                last = offset + chunk.len();
                let len = (delta.len() - length_at - 8) as u64;
                delta[length_at..length_at+8].copy_from_slice(&len.to_le_bytes());
                if delta.len() >= limit { break }
            }
            if delta.len() < limit && runs > 0 {
                delta[48..56].copy_from_slice(&runs.to_le_bytes());
                return Some(delta);
            }
        }
        if body.len() + 56 >= b.len()/2 { return None; }
        let mut data = Vec::with_capacity(body.len()+56);
        data.extend_from_slice(b"RDDIFF01");
        data.extend_from_slice(&previous.content_hash.to_le_bytes());
        data.extend_from_slice(&self.content_hash.to_le_bytes());
        data.extend_from_slice(&(head as u64).to_le_bytes());
        data.extend_from_slice(&(tail as u64).to_le_bytes());
        data.extend_from_slice(body);
        Some(data)
    }

    /// Matches the digest in the compiler's pair receipt.
    pub fn reload_hash(bytes: &[u8]) -> u128 {
        xxhash_rust::xxh3::xxh3_128(bytes)
    }

    /// A scheduler retry may already have reconstructed the exact target.
    pub fn matches_reload_target(bytes: &[u8], delta: &[u8]) -> bool {
        delta.len() >= 56 && (delta.starts_with(b"RDDIFF01") || delta.starts_with(b"RDDIFF02")) &&
            xxhash_rust::xxh3::xxh3_128(bytes).to_le_bytes() == delta[24..40]
    }

    /// Validate the entire patch before exposing borrowed replacement slices.
    /// A receiver with a decoded model can consume the edits without a second image allocation.
    pub fn reload_edits<'a>(base: &[u8], delta: &'a [u8]) -> Option<Vec<(Range<usize>, &'a [u8])>> {
        if delta.len() < 56 || Self::reload_hash(base).to_le_bytes() != delta[8..24] { return None }
        let number = |bytes: &[u8]| usize::try_from(u64::from_le_bytes(bytes.try_into().ok()?)).ok();
        let head = number(&delta[40..48])?;
        let tail = number(&delta[48..56])?;
        let mut edits = Vec::new();
        let mut rest = &delta[56..];
        if delta.starts_with(b"RDDIFF02") {
            if head != base.len() || tail == 0 || tail > rest.len()/17 { return None }
            let mut end = 0;
            for _ in 0..tail {
                let start = number(rest.get(..8)?)?;
                let n = number(rest.get(8..16)?)?;
                if start < end || n == 0 { return None }
                end = start.checked_add(n)?;
                if end > base.len() { return None }
                let stop = 16usize.checked_add(n)?;
                edits.push((start..end, rest.get(16..stop)?));
                rest = &rest[stop..];
            }
            if !rest.is_empty() { return None }
        } else if delta.starts_with(b"RDDIFF01") && head.checked_add(tail)? <= base.len() {
            edits.push((head..base.len()-tail, rest));
        } else { return None }
        let mut hash = Xxh3::new();
        let mut cursor = 0;
        for (range, words) in &edits {
            hash.update(&base[cursor..range.start]);
            hash.update(words);
            cursor = range.end;
        }
        hash.update(&base[cursor..]);
        (hash.digest128().to_le_bytes() == delta[24..40]).then_some(edits)
    }

    pub fn apply_reload_delta(base: &[u8], delta: &[u8]) -> Option<Vec<u8>> {
        let edits = Self::reload_edits(base, delta)?;
        let mut next = Vec::with_capacity(base.len());
        let mut cursor = 0;
        for (range, words) in edits {
            next.extend_from_slice(&base[cursor..range.start]);
            next.extend_from_slice(words);
            cursor = range.end;
        }
        next.extend_from_slice(&base[cursor..]);
        Some(next)
    }

    pub fn shared_bytes(&self) -> &std::sync::Arc<Vec<u8>> {
        &self.bytes
    }
    pub fn into_bytes(self) -> Vec<u8> {
        std::sync::Arc::try_unwrap(self.bytes).unwrap_or_else(|bytes| bytes.as_ref().clone())
    }
}
impl EncodedDmb {
    /// Owner for bytes produced by splicing a validated canonical image; the
    /// digest is the same one-pass xxh3-128 the canonical writer streams.
    /// Owner for bytes stored by an earlier process, accepted only when they hash to the digest stored with them.
    pub fn from_stored(bytes: Vec<u8>, content_hash: u128) -> std::io::Result<Self> {
        if xxhash_rust::xxh3::xxh3_128(&bytes) != content_hash {
            return Err(std::io::Error::other("stored image differs from its digest"));
        }
        Ok(Self {
            bytes: interned(bytes, content_hash),
            content_hash,
        })
    }
    pub(super) fn from_spliced(bytes: Vec<u8>) -> Self {
        let content_hash = xxhash_rust::xxh3::xxh3_128(&bytes);
        Self {
            bytes: interned(bytes, content_hash),
            content_hash,
        }
    }
}
impl AsRef<[u8]> for EncodedDmb {
    fn as_ref(&self) -> &[u8] {
        self.bytes()
    }
}
impl std::ops::Deref for EncodedDmb {
    type Target = [u8];
    fn deref(&self) -> &Self::Target {
        self.bytes()
    }
}

#[derive(Default)]
struct CanonicalHash {
    state: Xxh3,
    through: usize,
}
impl CanonicalHash {
    fn pending(&mut self, writer: &Writer) {
        self.state.update(&writer.bytes[self.through..]);
        self.through = writer.at();
    }
    fn append(&mut self, writer: &mut Writer, bytes: &[u8]) {
        debug_assert_eq!(self.through, writer.at());
        self.state.update(bytes);
        writer.raw(bytes);
        self.through = writer.at();
    }
    fn finish(mut self, writer: Writer<'static>) -> EncodedDmb {
        self.pending(&writer);
        let content_hash = self.state.digest128();
        let mut bytes = writer.bytes.into_owned();
        // The image is retained (output pool, patch base): a buffer grown by doubling can hold up to twice its length,
        // and the allocator does not give back the slack of a large block shrunk in place. One exact copy releases it.
        if bytes.capacity() - bytes.len() > bytes.len() / 16 {
            bytes = bytes.as_slice().to_vec();
        }
        EncodedDmb {
            bytes: interned(bytes, content_hash),
            content_hash,
        }
    }
}

#[path = "dmb_write_slices.rs"]
mod slices;
use slices::sized_records;

struct Chunk {
    writer: Writer<'static>,
    spans: Vec<Range<usize>>,
}

fn table<T: Sync>(
    writer: &mut Writer,
    hash: &mut CanonicalHash,
    items: &[T],
    executor: Option<&BuildExecutor>,
    sizes: Option<&[usize]>,
    spans: bool,
    encode: impl Fn(&mut Writer, &T, usize) -> io::Result<()> + Sync,
) -> io::Result<Vec<Range<usize>>> {
    let count = u32::try_from(items.len()).map_err(|_| invalid("table exceeds u32 count"))?;
    writer.object(count);
    records(writer, hash, items, executor, sizes, spans, encode)
}

fn records<T: Sync>(
    writer: &mut Writer,
    hash: &mut CanonicalHash,
    items: &[T],
    executor: Option<&BuildExecutor>,
    sizes: Option<&[usize]>,
    spans: bool,
    encode: impl Fn(&mut Writer, &T, usize) -> io::Result<()> + Sync,
) -> io::Result<Vec<Range<usize>>> {
    let Some(executor) = executor.filter(|executor| executor.workers() > 1 && items.len() >= 64)
    else {
        let mut offsets = Vec::with_capacity(if spans { items.len() } else { 0 });
        for item in items {
            let start = writer.at();
            encode(writer, item, 0)?;
            if spans {
                offsets.push(start..writer.at());
            }
        }
        hash.pending(writer);
        return Ok(offsets);
    };
    let ranges = chunk_ranges(items.len(), sizes, executor.workers().saturating_mul(4))?;
    if let Some(sizes) = sizes {
        return sized_records(writer, hash, items, executor, sizes, spans, encode, ranges);
    }
    hash.pending(writer);
    let prefix = writer.at();
    let object_size = writer.object_size;
    let compatibility_version = writer.compatibility_version;
    let mut bases = Vec::with_capacity(ranges.len());
    let mut base = prefix;
    for range in &ranges {
        bases.push(base);
        if let Some(sizes) = sizes {
            for &size in &sizes[range.clone()] {
                base = base
                    .checked_add(size)
                    .ok_or_else(|| invalid("serialization offset overflow"))?;
            }
        }
    }
    let mut outputs: Vec<Option<io::Result<Chunk>>> = (0..ranges.len()).map(|_| None).collect();
    let scoped = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        executor.scope(|scope| {
            for ((range, base), output) in ranges.iter().zip(bases).zip(&mut outputs) {
                let encode = &encode;
                scope.spawn(move |_| {
                    let _profile = dm_profile::stage("output.dmb_encode");
                    let mut chunk = Writer::new(object_size, compatibility_version);
                    if let Some(sizes) = sizes {
                        // The prefix sum above has already checked this count.
                        let count = sizes[range.clone()].iter().sum();
                        chunk.bytes.reserve(count);
                    }
                    let mut offsets = Vec::with_capacity(if spans { range.len() } else { 0 });
                    let result = (|| {
                        for item in &items[range.clone()] {
                            let start = chunk.at();
                            encode(&mut chunk, item, base)?;
                            if spans {
                                offsets.push(start..chunk.at());
                            }
                        }
                        Ok(Chunk {
                            writer: chunk,
                            spans: offsets,
                        })
                    })();
                    *output = Some(result);
                });
            }
        });
    }));
    if scoped.is_err() {
        return Err(io::Error::other("DMB encoding worker panicked"));
    }
    // Choose errors in canonical chunk order, independent of completion order.
    let chunks: Vec<Chunk> = outputs
        .into_iter()
        .map(|output| {
            output.ok_or_else(|| io::Error::other("DMB encoding worker omitted its result"))?
        })
        .collect::<io::Result<_>>()?;
    let bytes = chunks.iter().try_fold(0usize, |total, chunk| {
        total
            .checked_add(chunk.writer.bytes.len())
            .ok_or_else(|| invalid("serialization size overflow"))
    })?;
    writer.bytes.reserve(bytes);
    let mut offsets = Vec::with_capacity(if spans { items.len() } else { 0 });
    for chunk in chunks {
        let at = writer.at();
        writer.object_overflow |= chunk.writer.object_overflow;
        hash.append(writer, &chunk.writer.bytes);
        offsets.extend(
            chunk
                .spans
                .into_iter()
                .map(|span| at + span.start..at + span.end),
        );
    }
    Ok(offsets)
}

fn chunk_ranges(
    count: usize,
    sizes: Option<&[usize]>,
    chunks: usize,
) -> io::Result<Vec<Range<usize>>> {
    if let Some(sizes) = sizes {
        if sizes.len() != count {
            return Err(invalid("serialization size count mismatch"));
        }
    }
    if count == 0 {
        return Ok(Vec::new());
    }
    let total = if let Some(sizes) = sizes {
        sizes
            .iter()
            .try_fold(0usize, |sum, &size| sum.checked_add(size))
            .ok_or_else(|| invalid("serialization size overflow"))?
    } else {
        count
    };
    let chunks = chunks.max(1).min(count);
    let target = total.div_ceil(chunks).max(1);
    let mut ranges = Vec::with_capacity(chunks);
    let mut start = 0;
    let mut weight = 0usize;
    for index in 0..count {
        weight = weight
            .checked_add(sizes.map_or(1, |sizes| sizes[index]))
            .ok_or_else(|| invalid("serialization size overflow"))?;
        if weight >= target && ranges.len() + 1 < chunks {
            ranges.push(start..index + 1);
            start = index + 1;
            weight = 0;
        }
    }
    if start < count {
        ranges.push(start..count);
    }
    Ok(ranges)
}

fn string_size(string: &DmString) -> io::Result<usize> {
    let long_bytes = usize::from(string.long_chunks)
        .checked_mul(u16::MAX as usize)
        .ok_or_else(|| invalid("invalid long string chunks"))?;
    let remaining = string
        .data
        .len()
        .checked_sub(long_bytes)
        .ok_or_else(|| invalid("invalid long string chunks"))?;
    if remaining >= u16::MAX as usize {
        return Err(invalid("string needs additional length chunks"));
    }
    string
        .data
        .len()
        .checked_add((usize::from(string.long_chunks) + 1) * 2)
        .ok_or_else(|| invalid("string serialization size overflow"))
}

fn write_string(
    writer: &mut Writer,
    string: &DmString,
    base: usize,
    origin: usize,
) -> io::Result<()> {
    let remaining = string.data.len() - usize::from(string.long_chunks) * u16::MAX as usize;
    for _ in 0..string.long_chunks {
        let offset = base
            .checked_add(writer.at())
            .and_then(|offset| offset.checked_sub(origin))
            .ok_or_else(|| invalid("string cipher offset overflow"))?;
        writer.u16(u16::MAX ^ offset as u16);
    }
    let offset = base
        .checked_add(writer.at())
        .and_then(|offset| offset.checked_sub(origin))
        .ok_or_else(|| invalid("string cipher offset overflow"))?;
    writer.u16((remaining as u16) ^ offset as u16);
    let start = writer.at();
    let offset = base
        .checked_add(start)
        .and_then(|offset| offset.checked_sub(origin))
        .ok_or_else(|| invalid("string cipher offset overflow"))?;
    writer.raw(&string.data);
    writer.check_storage()?;
    // Encrypt the just-appended payload in place, eliminating the old clone.
    crypt_string(&mut writer.bytes[start..], offset);
    Ok(())
}

pub(super) fn write(
    dmb: &Dmb,
    executor: Option<&BuildExecutor>,
) -> io::Result<(EncodedDmb, Vec<Range<usize>>)> {
    write_reusing_lists(dmb, executor, None).map(|(image, spans, _)| (image, spans))
}
/// The image, each list row's byte range and the class sites of the rows that hold class ids (where known, for the
/// certificate; empty when none are).
pub(super) fn write_reusing_lists(
    dmb: &Dmb,
    executor: Option<&BuildExecutor>,
    previous: Option<&super::word_lists::ListEncoding>,
) -> io::Result<(EncodedDmb, Vec<Range<usize>>, Vec<Option<std::sync::Arc<[u32]>>>)> {
    if dmb.header.version_line != b"world bin v516\n"
        || !dmb
            .header
            .compatibility_line
            .starts_with(b"min compatibility v")
        || !dmb.header.compatibility_line.ends_with(b"\n")
        || dmb
            .header
            .compatibility_line
            .iter()
            .filter(|&&byte| byte == b'\n')
            .count()
            != 1
        || (dmb.header.flags & 0x8000_0000 != 0) != dmb.header.extended_flags.is_some()
    {
        return Err(invalid("unsupported DMB header"));
    }
    {
        let _timer = dm_profile::detail_timer("dmb.write.validate_references");
        dmb.validate_references()?;
    }
    let head_timer = dm_profile::detail_timer("dmb.write.head");
    let cells = dmb
        .dimensions
        .iter()
        .try_fold(1usize, |product, &value| {
            product.checked_mul(usize::from(value))
        })
        .ok_or_else(|| invalid("grid dimensions overflow"))?;
    let mut covered = 0usize;
    for run in &dmb.grid {
        if run.copies == 0 {
            return Err(invalid("zero-length grid run"));
        }
        covered = covered
            .checked_add(usize::from(run.copies))
            .ok_or_else(|| invalid("grid run count overflow"))?;
    }
    if covered != cells {
        return Err(invalid("grid runs do not cover map dimensions"));
    }
    if dmb.lists.iter().any(|list| list.len() > u16::MAX as usize) {
        return Err(invalid("list exceeds u16 element count"));
    }
    if dmb.world.client_script_files.len() > u16::MAX as usize {
        return Err(invalid("client script file list exceeds u16 count"));
    }
    if compatibility_version(&dmb.header.compatibility_line)? <= 514
        && dmb.world.savefile_byond_version != 0
    {
        return Err(invalid(
            "savefile version has no field at this compatibility level",
        ));
    }
    for class in &dmb.classes {
        if (class.interface == 15) != class.extended_interface.is_some()
            || (class.transform_flag != 0) != class.transform.is_some()
            || (class.color_matrix_flag != 0) != class.color_matrix.is_some()
        {
            return Err(invalid("class presence flag disagrees with data"));
        }
    }
    if dmb
        .mobs
        .iter()
        .any(|mob| (mob.sight & 0x80 != 0) != mob.extended_sight.is_some())
    {
        return Err(invalid("mob sight flag disagrees with data"));
    }
    if dmb
        .procs
        .iter()
        .any(|proc| (proc.flags & 0x80 != 0) != proc.extended_flags.is_some())
    {
        return Err(invalid("proc flag disagrees with data"));
    }
    // Stable class slots (`dmb_class_order.rs`): with a non-identity order the classes are written at their positions and
    // every class id is translated. The rows that hold class ids are needed to translate them and to decide whether a
    // previous row's bytes, written under another order, still hold.
    let order = &dmb.class_order;
    let sites_timer = dm_profile::detail_timer("dmb.write.class_sites");
    let class_slots = order.slots_in_order(dmb.classes.len())?;
    let roles = if !order.is_identity() || previous.is_some_and(|previous| !previous.order().same(order)) {
        Some(super::class_order::class_rows(dmb)?)
    } else {
        None
    };
    let sites = match &roles {
        Some(roles) => super::class_order::sites_for(dmb, roles, previous, !order.is_identity(), executor)?,
        None => Vec::new(),
    };
    drop(sites_timer);
    let mut hash = CanonicalHash::default();
    let mut w = Writer::new(
        if dmb.header.flags & 0x4000_0000 != 0 {
            4
        } else {
            2
        },
        compatibility_version(&dmb.header.compatibility_line)?,
    );
    if let Some(line) = &dmb.header.executor_line {
        // Native world.executor text may contain newlines. The reader stops
        // at a version line followed by a compatibility line, so reject
        // that ambiguous sentinel rather than valid multiline text.
        if !line.starts_with(b"#!")
            || !line.ends_with(b"\n")
            || line
                .windows(b"\nworld bin v516\nmin compatibility v".len())
                .any(|part| part == b"\nworld bin v516\nmin compatibility v")
        {
            return Err(invalid("invalid executor shebang"));
        }
        w.raw(line);
    }
    w.raw(&dmb.header.version_line);
    w.raw(&dmb.header.compatibility_line);
    w.u32(dmb.header.flags);
    if let Some(flags) = dmb.header.extended_flags {
        w.u32(flags);
    }
    for value in dmb.dimensions {
        w.u16(value);
    }
    records(
        &mut w,
        &mut hash,
        &dmb.grid,
        executor,
        None,
        false,
        |w, run, _| {
            w.object(run.turf);
            w.object(run.area);
            w.object(run.contents);
            w.u8(run.copies);
            Ok(())
        },
    )?;
    let total_string_bytes = dmb.strings.iter().try_fold(0usize, |sum, string| {
        sum.checked_add(string.data.len() + 1)
            .ok_or_else(|| invalid("string total overflow"))
    })?;
    w.u32(u32::try_from(total_string_bytes).map_err(|_| invalid("string total exceeds u32"))?);
    match &class_slots {
        None => table(
            &mut w,
            &mut hash,
            &dmb.classes,
            executor,
            None,
            false,
            |w, item, _| {
                item.write(w);
                Ok(())
            },
        )?,
        Some(slots) => table(&mut w, &mut hash, slots, executor, None, false, |w, &slot, _| {
            let mut class = dmb.classes[slot as usize].clone();
            class.initial_ids[1] = order.position(class.initial_ids[1]);
            class.write(w);
            Ok(())
        })?,
    };
    table(
        &mut w,
        &mut hash,
        &dmb.mobs,
        executor,
        None,
        false,
        |w, item, _| {
            if order.is_identity() {
                item.write(w);
            } else {
                let mut mob = item.clone();
                mob.class = order.position(mob.class);
                mob.write(w);
            }
            Ok(())
        },
    )?;
    w.object(u32::try_from(dmb.strings.len()).map_err(|_| invalid("string count exceeds u32"))?);
    let string_origin = dmb.header.executor_line.as_ref().map_or(0, Vec::len);
    let string_sizes = dmb
        .strings
        .iter()
        .map(string_size)
        .collect::<io::Result<Vec<_>>>()?;
    records(
        &mut w,
        &mut hash,
        &dmb.strings,
        executor,
        Some(&string_sizes),
        false,
        |w, string, base| write_string(w, string, base, string_origin),
    )?;
    // CRC remains a serial canonical-order fold over clear payload bytes.
    // Cipher work can run in parallel; there is no composable CRC scheme.
    let mut string_hash = u32::MAX;
    for string in &dmb.strings {
        string_hash = nqcrc(string_hash, &string.data);
        string_hash = nqcrc(string_hash, &[0]);
    }
    w.u32(string_hash);
    let list_sizes = dmb
        .lists
        .iter()
        .map(|list| {
            list.len()
                .checked_mul(w.object_size)
                .and_then(|bytes| bytes.checked_add(2))
                .ok_or_else(|| invalid("list serialization size overflow"))
        })
        .collect::<io::Result<Vec<_>>>()?;
    drop(head_timer);
    let lists_timer = dm_profile::detail_timer("dmb.write.lists");
    let rows: Vec<_> = dmb.lists.storage().iter().enumerate().collect();
    let list_spans = table(
        &mut w,
        &mut hash,
        &rows,
        executor,
        Some(&list_sizes),
        true,
        |w, &(ordinal, list), _| {
            let class_row = roles.as_ref().is_some_and(|roles| roles[ordinal].is_some());
            if let Some(bytes) = previous
                .and_then(|previous| previous.row_under(list, ordinal, w.object_size, order, class_row))
            {
                w.raw(bytes);
                return Ok(());
            }
            // A certified row (of any order) whose sites are known: its bytes with the sites written again.
            if let (Some(Some(row_sites)), Some(bytes)) = (
                sites.get(ordinal).filter(|_| !order.is_identity()),
                previous.and_then(|previous| previous.row(list, ordinal, w.object_size)),
            ) {
                let (patched, overflow) =
                    super::class_order::patch_row_bytes(bytes, list, row_sites, order, w.object_size)?;
                w.object_overflow |= overflow;
                w.raw(&patched);
                return Ok(());
            }
            let translated = match sites.get(ordinal) {
                Some(Some(row_sites)) if !order.is_identity() && !row_sites.is_empty() => {
                    Some(super::class_order::translate(list, row_sites, order)?)
                }
                _ => None,
            };
            let words: &[u32] = translated.as_deref().unwrap_or(list);
            w.u16(words.len() as u16);
            for &value in words {
                w.object(value);
            }
            Ok(())
        },
    )?;
    drop(lists_timer);
    let _tail_timer = dm_profile::detail_timer("dmb.write.tail");
    table(
        &mut w,
        &mut hash,
        &dmb.procs,
        executor,
        None,
        false,
        |w, item, _| {
            item.write(w);
            Ok(())
        },
    )?;
    table(
        &mut w,
        &mut hash,
        &dmb.variables,
        executor,
        None,
        false,
        |w, item, _| {
            w.u8(item.kind);
            w.u32(order.variable_value(item.kind, item.value));
            w.object(item.name);
            Ok(())
        },
    )?;
    w.u32(dmb.variable_footer);
    table(
        &mut w,
        &mut hash,
        &dmb.proc_references,
        executor,
        None,
        false,
        |w, value, _| {
            w.object(*value);
            Ok(())
        },
    )?;
    table(
        &mut w,
        &mut hash,
        &dmb.instances,
        executor,
        None,
        false,
        |w, item, _| {
            w.u8(item.kind);
            w.u32(if item.kind != 8 { order.position(item.class) } else { item.class });
            w.object(item.initializer);
            Ok(())
        },
    )?;
    w.u32(
        u32::try_from(dmb.map_objects.len())
            .map_err(|_| invalid("map object count exceeds u32"))?,
    );
    records(
        &mut w,
        &mut hash,
        &dmb.map_objects,
        executor,
        None,
        false,
        |w, item, _| {
            w.u16(item.offset);
            w.object(item.instance);
            Ok(())
        },
    )?;
    if order.is_identity() {
        dmb.world.write(&mut w);
    } else {
        let mut world = dmb.world.clone();
        world.ids[1] = order.position(world.ids[1]);
        world.ids[2] = order.position(world.ids[2]);
        world.client = order.position(world.client);
        world.image = order.position(world.image);
        world.write(&mut w);
    }
    table(
        &mut w,
        &mut hash,
        &dmb.resources,
        executor,
        None,
        false,
        |w, item, _| {
            w.u32(item.id);
            w.u8(item.kind);
            Ok(())
        },
    )?;
    if w.object_overflow {
        return Err(invalid("object ID exceeds selected 16-bit width"));
    }
    Ok((hash.finish(w), list_spans, sites))
}

/// The new bytes before the list table of a canonical image whose string table changed only from row `keep` on
/// (`old_tail`: the rows it had from there), and the old image's offset they replace up to (the list count field).
/// The rows before `keep` keep their bytes and cipher (a string's cipher is its offset, unchanged for them); the tail is
/// encoded at its offsets, the string total and count fields are rewritten and the checksum is folded again. Every other
/// byte before the list table must already be `dmb`'s; a field that disagrees with the old table is an error.
pub(super) fn string_tail_head(
    dmb: &Dmb,
    old: &[u8],
    lists_start: usize,
    keep: usize,
    old_tail: &[DmString],
) -> io::Result<(Vec<u8>, usize)> {
    let width = if dmb.header.flags & 0x4000_0000 != 0 { 4 } else { 2 };
    let version = compatibility_version(&dmb.header.compatibility_line)?;
    let kept = dmb.strings.get(..keep).ok_or_else(|| invalid("kept string rows exceed the table"))?;
    let sizes = |strings: &[DmString]| -> io::Result<usize> {
        strings.iter().try_fold(0usize, |sum, string| {
            sum.checked_add(string_size(string)?).ok_or_else(|| invalid("string size overflow"))
        })
    };
    let totals = |strings: &[DmString]| -> usize { strings.iter().map(|string| string.data.len() + 1).sum() };
    let list_count_at = lists_start.checked_sub(width).ok_or_else(|| invalid("list table outside image"))?;
    let old_end = list_count_at.checked_sub(4).ok_or_else(|| invalid("string checksum outside image"))?;
    let tail_start = old_end
        .checked_sub(sizes(old_tail)?)
        .ok_or_else(|| invalid("old string tail outside image"))?;
    let strings_start = tail_start
        .checked_sub(sizes(kept)?)
        .ok_or_else(|| invalid("string table outside image"))?;
    let count_at = strings_start.checked_sub(width).ok_or_else(|| invalid("string count outside image"))?;
    let total_at = dmb.header.executor_line.as_ref().map_or(0, Vec::len)
        + dmb.header.version_line.len()
        + dmb.header.compatibility_line.len()
        + 4
        + if dmb.header.extended_flags.is_some() { 4 } else { 0 }
        + 6
        + dmb.grid.len() * (3 * width + 1);
    let read_u32 = |at: usize, size: usize| -> io::Result<u32> {
        let field = old.get(at..at + size).ok_or_else(|| invalid("string field outside image"))?;
        Ok(if size == 2 {
            u32::from(u16::from_le_bytes([field[0], field[1]]))
        } else {
            u32::from_le_bytes([field[0], field[1], field[2], field[3]])
        })
    };
    if read_u32(total_at, 4)? as usize != totals(kept) + totals(old_tail) {
        return Err(invalid("string total differs from the old table"));
    }
    if read_u32(count_at, width)? as usize != keep + old_tail.len() {
        return Err(invalid("string count differs from the old table"));
    }
    let total = u32::try_from(totals(&dmb.strings)).map_err(|_| invalid("string total exceeds u32"))?;
    let mut fields = Writer::new(width, version);
    fields.object(u32::try_from(dmb.strings.len()).map_err(|_| invalid("string count exceeds u32"))?);
    let origin = dmb.header.executor_line.as_ref().map_or(0, Vec::len);
    let mut tail = Writer::new(width, version);
    for string in &dmb.strings[keep..] {
        write_string(&mut tail, string, tail_start, origin)?;
    }
    if fields.object_overflow || tail.object_overflow {
        return Err(invalid("object ID exceeds selected 16-bit width"));
    }
    let mut crc = u32::MAX;
    for string in &dmb.strings {
        crc = nqcrc(crc, &string.data);
        crc = nqcrc(crc, &[0]);
    }
    let mut head = Vec::with_capacity(tail_start + tail.at() + 4);
    head.extend_from_slice(&old[..tail_start]);
    head[total_at..total_at + 4].copy_from_slice(&total.to_le_bytes());
    head[count_at..count_at + width].copy_from_slice(&fields.bytes);
    head.extend_from_slice(&tail.bytes);
    head.extend_from_slice(&crc.to_le_bytes());
    Ok((head, list_count_at))
}

/// Overwrite procedure and variable rows of a canonical image whose list table
/// ends at `lists_end`, in place. Every other byte must already be `dmb`'s: the
/// caller changed only these rows (and spliced the list rows), and the variable
/// table from row `tail.0` on (it had `tail.1` rows), which is encoded again here.
/// A row whose size would change, a count or footer that disagrees with `dmb`, or
/// an object ID beyond the width is an error and the caller encodes in full.
pub(super) fn overwrite_rows(
    dmb: &Dmb,
    bytes: &mut Vec<u8>,
    lists_end: usize,
    procs: &[usize],
    variables: &[usize],
    tail: Option<(usize, usize)>,
) -> io::Result<()> {
    let width = if dmb.header.flags & 0x4000_0000 != 0 { 4 } else { 2 };
    let version = compatibility_version(&dmb.header.compatibility_line)?;
    let object_at = |bytes: &[u8], at: usize| -> io::Result<u32> {
        let field = bytes
            .get(at..at + width)
            .ok_or_else(|| invalid("row offset outside image"))?;
        Ok(if width == 2 {
            u32::from(u16::from_le_bytes([field[0], field[1]]))
        } else {
            u32::from_le_bytes([field[0], field[1], field[2], field[3]])
        })
    };
    let proc_size = |proc: &Proc| 7 * width + 3 + if proc.extended_flags.is_some() { 5 } else { 0 };
    if object_at(bytes, lists_end)? as usize != dmb.procs.len() {
        return Err(invalid("procedure count differs from the image"));
    }
    let mut changed = procs.to_vec();
    changed.sort_unstable();
    changed.dedup();
    let mut next = changed.iter().peekable();
    let mut at = lists_end + width;
    for (index, proc) in dmb.procs.iter().enumerate() {
        let size = proc_size(proc);
        if next.peek() == Some(&&index) {
            next.next();
            // Offsets so far are the old image's: every earlier changed row kept its size.
            let flags = *bytes
                .get(at + 4 * width + 2)
                .ok_or_else(|| invalid("procedure row outside image"))?;
            if (flags & 0x80 != 0) != proc.extended_flags.is_some() {
                return Err(invalid("procedure row changes size"));
            }
            let mut w = Writer::new(width, version);
            proc.write(&mut w);
            if w.object_overflow || w.at() != size {
                return Err(invalid("procedure row encoding differs in size"));
            }
            bytes[at..at + size].copy_from_slice(&w.bytes);
        }
        at += size;
    }
    if next.peek().is_some() {
        return Err(invalid("procedure row out of range"));
    }
    let size = 5 + width;
    let start = at + width;
    let encode_variable = |variable: &Variable| -> io::Result<Vec<u8>> {
        let mut w = Writer::new(width, version);
        w.u8(variable.kind);
        w.u32(dmb.class_order.variable_value(variable.kind, variable.value));
        w.object(variable.name);
        if w.object_overflow || w.at() != size {
            return Err(invalid("variable row encoding differs in size"));
        }
        Ok(w.bytes.to_vec())
    };
    match tail {
        None => {
            if object_at(bytes, at)? as usize != dmb.variables.len() {
                return Err(invalid("variable count differs from the image"));
            }
        }
        Some((keep, old_len)) => {
            if object_at(bytes, at)? as usize != old_len || keep > old_len || keep > dmb.variables.len() {
                return Err(invalid("variable count differs from the old table"));
            }
            let mut count = Writer::new(width, version);
            count.object(u32::try_from(dmb.variables.len()).map_err(|_| invalid("variable count exceeds u32"))?);
            if count.object_overflow {
                return Err(invalid("object ID exceeds selected 16-bit width"));
            }
            bytes[at..at + width].copy_from_slice(&count.bytes);
            let mut rows = Vec::with_capacity((dmb.variables.len() - keep) * size);
            for variable in &dmb.variables[keep..] {
                rows.extend_from_slice(&encode_variable(variable)?);
            }
            let old_rows = start + keep * size..start + old_len * size;
            if old_rows.end > bytes.len() {
                return Err(invalid("variable rows outside image"));
            }
            bytes.splice(old_rows, rows);
        }
    }
    let kept = tail.map_or(dmb.variables.len(), |(keep, _)| keep);
    for &index in variables {
        let variable = dmb
            .variables
            .get(index)
            .ok_or_else(|| invalid("variable row out of range"))?;
        if index >= kept {
            // Encoded with the tail.
            continue;
        }
        let row = encode_variable(variable)?;
        let at = start + index * size;
        bytes
            .get_mut(at..at + size)
            .ok_or_else(|| invalid("variable row outside image"))?
            .copy_from_slice(&row);
    }
    let footer = start + dmb.variables.len() * size;
    let field = bytes
        .get(footer..footer + 4)
        .ok_or_else(|| invalid("variable footer outside image"))?;
    if u32::from_le_bytes([field[0], field[1], field[2], field[3]]) != dmb.variable_footer {
        return Err(invalid("variable footer differs from the image"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn populated(wide: bool) -> Dmb {
        let mut dmb = Dmb::from_bytes(include_bytes!("../fixtures/native_template.bin")).unwrap();
        if wide {
            dmb.header.flags |= 0x4000_0000;
        } else {
            dmb.header.flags &= !0x4000_0000;
        }
        dmb.header.flags |= 0x8000_0000;
        dmb.header.extended_flags = Some(0x54);
        dmb.header.executor_line =
            Some(b"#!/usr/bin/env DreamDaemon\n# second authored line\n".to_vec());
        for index in 0..256 {
            dmb.strings.push(DmString {
                data: [vec![0xff, 0x81, 0, index as u8], vec![b'x'; index % 63]].concat(),
                long_chunks: 0,
            });
        }
        dmb.strings.push(DmString {
            data: vec![0x80; u16::MAX as usize + 7],
            long_chunks: 1,
        });
        for index in 0..512 {
            dmb.lists.push(
                (0..(index % 127))
                    .map(|word| (word + index) as u32)
                    .collect(),
            );
        }
        dmb
    }

    #[test]
    fn parallel_and_serial_match_wide_and_narrow_cipher_crc_and_spans() {
        let executor = BuildExecutor::new(3).unwrap();
        for wide in [false, true] {
            let dmb = populated(wide);
            let serial = dmb.to_bytes_with_list_spans().unwrap();
            let parallel = dmb.to_bytes_with_list_spans_on_executor(&executor).unwrap();
            assert_eq!(parallel, serial);
            let (decoded, spans) = Dmb::from_bytes_with_list_spans(&parallel.0).unwrap();
            assert_eq!(decoded, dmb);
            assert_eq!(spans, parallel.1);
            for (list, span) in dmb.lists.iter().zip(&parallel.1) {
                assert_eq!(span.len(), 2 + list.len() * if wide { 4 } else { 2 });
            }
        }
    }

    #[test]
    fn one_worker_and_many_workers_keep_identical_generation_bytes() {
        let dmb = populated(true);
        let baseline = dmb.to_bytes().unwrap();
        for workers in [1, 2, 8] {
            let executor = BuildExecutor::new(workers).unwrap();
            assert_eq!(dmb.to_bytes_on_executor(&executor).unwrap(), baseline);
        }
    }

    #[test]
    fn immutable_owner_digest_matches_exact_ciphertext_for_all_worker_counts() {
        for wide in [false, true] {
            let dmb = populated(wide);
            let baseline = dmb.to_bytes().unwrap();
            let owner = dmb.encode().unwrap();
            assert_eq!(owner.bytes(), baseline);
            assert_eq!(owner.content_hash(), xxhash_rust::xxh3::xxh3_128(&baseline));
            assert_eq!(owner.len(), baseline.len());
            assert!(!owner.is_empty());
            for workers in [1, 2, 8] {
                let executor = BuildExecutor::new(workers).unwrap();
                let encoded = dmb.encode_on_executor(&executor).unwrap();
                assert_eq!(encoded.bytes(), owner.bytes());
                assert_eq!(encoded.content_hash(), owner.content_hash());
                assert_eq!(encoded.into_bytes(), baseline);
            }
        }
    }

    #[test]
    fn parallel_worker_panic_is_an_io_error_and_all_jobs_finish() {
        let executor = BuildExecutor::new(3).unwrap();
        let values: Vec<_> = (0..128).collect();
        let completed = std::sync::atomic::AtomicUsize::new(0);
        let mut writer = Writer::new(4, 516);
        let mut hash = CanonicalHash::default();
        let error = records(
            &mut writer,
            &mut hash,
            &values,
            Some(&executor),
            None,
            false,
            |writer, value, _| {
                completed.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                if *value == 64 {
                    panic!("intentional encoder panic");
                }
                writer.u32(*value);
                Ok(())
            },
        )
        .unwrap_err();
        assert_eq!(error.kind(), ErrorKind::Other);
        assert!(completed.load(std::sync::atomic::Ordering::SeqCst) > 64);
        // A scoped panic did not detach jobs or poison the reusable executor.
        assert_eq!(executor.install(|| 7), 7);
    }

    #[test]
    fn parallel_narrow_chunks_propagate_object_overflow() {
        let mut dmb = populated(false);
        dmb.lists.last_mut().unwrap().push(0x1_0000);
        let executor = BuildExecutor::new(2).unwrap();
        assert_eq!(dmb.to_bytes().unwrap_err().kind(), ErrorKind::InvalidData);
        assert_eq!(
            dmb.to_bytes_on_executor(&executor).unwrap_err().kind(),
            ErrorKind::InvalidData
        );
    }
}

#[test]
fn reload_delta_roundtrip_and_stale_endpoints() {
    fn encoded(bytes: Vec<u8>) -> EncodedDmb {
        let hash = xxhash_rust::xxh3::xxh3_128(&bytes);
        EncodedDmb::from_stored(bytes, hash).unwrap()
    }
    let old = encoded(vec![42; 4096]);
    let mut buf = old.bytes().to_vec();
    buf.splice(901..906, [1, 2, 3]);
    let new = encoded(buf);
    let mut delta = new.reload_delta(&old).unwrap();
    assert_eq!(EncodedDmb::apply_reload_delta(old.bytes(), &delta).unwrap(), new.bytes());
    assert!(EncodedDmb::apply_reload_delta(new.bytes(), &delta).is_none());
    delta[56] ^= 1;
    assert!(EncodedDmb::apply_reload_delta(old.bytes(), &delta).is_none());
    delta[40..48].fill(255);
    assert!(EncodedDmb::apply_reload_delta(old.bytes(), &delta).is_none());
}

#[test]
fn reload_delta_distant_writes_reject_overlap_truncation_and_overflow() {
    let encode = |v: Vec<u8>| {
        let hash = EncodedDmb::reload_hash(&v);
        EncodedDmb::from_stored(v, hash).unwrap()
    };
    let base = encode(vec![0; 8193]);
    let mut bytes = base.bytes().to_vec();
    bytes[0] = 1;
    bytes[8192] = 2;
    let new = encode(bytes);
    let mut delta = new.reload_delta(&base).unwrap();
    assert!(delta.starts_with(b"RDDIFF02") && delta.len() < 256);
    let apply = |d: &[u8]| EncodedDmb::apply_reload_delta(base.bytes(), d);
    assert_eq!(apply(&delta).unwrap(), new.bytes());
    assert!(EncodedDmb::matches_reload_target(new.bytes(), &delta));
    for i in 0..delta.len() { assert!(apply(&delta[..i]).is_none()); }
    delta[136..144].fill(0);
    assert!(apply(&delta).is_none());
    delta[64..72].fill(255);
    assert!(apply(&delta).is_none());
}
