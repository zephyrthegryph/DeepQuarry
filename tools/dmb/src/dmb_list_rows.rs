//! Row-level splicing of a canonical image's list table.
//!
//! A list record is a u16 element count followed by width-sized words. The list
//! table follows the offset-ciphered string table, and no later record depends
//! on byte offsets, so replacing whole rows of a canonical image yields exactly
//! the canonical writer's output for the model with those rows replaced.
use crate::dmb::EncodedDmb;
use std::{io, ops::Range, sync::Arc};

/// Replace rows `(index, words)` (strictly increasing indexes). Returns the new
/// bytes and the shifted row ranges. `head` `(bytes, cut)`: the new image starts
/// with `bytes` in place of the old image's first `cut` bytes (a string table
/// whose tail changed, `dmb_write::string_tail_head`); `cut` must not pass the
/// first list row, and every row moves by the difference.
pub(in crate::dmb) fn splice_rows(
    old: &[u8],
    head: Option<(&[u8], usize)>,
    ranges: &[Range<usize>],
    width: usize,
    ordered: &[(usize, &[u32])],
) -> io::Result<(Vec<u8>, Vec<Range<usize>>)> {
    let (head, cut) = head.unwrap_or((&[], 0));
    if cut > ranges.first().map_or(old.len(), |range| range.start) {
        return Err(io::Error::other("replaced head passes the list table"));
    }
    if !matches!(width, 2 | 4) {
        return Err(io::Error::other("list width differs"));
    }
    if ordered.windows(2).any(|pair| pair[0].0 >= pair[1].0) {
        return Err(io::Error::other("list row replacements are not ordered"));
    }
    let mut delta: isize = 0;
    for (index, words) in ordered {
        let range = ranges
            .get(*index)
            .ok_or_else(|| io::Error::other("list row replacement out of range"))?;
        if words.len() > u16::MAX as usize {
            return Err(io::Error::other("list exceeds u16 element count"));
        }
        if width == 2 && words.iter().any(|&word| word > u16::MAX as u32) {
            return Err(io::Error::other("object ID exceeds selected 16-bit width"));
        }
        if old.get(range.clone()).is_none() {
            return Err(io::Error::other("list row range outside image"));
        }
        delta += (2 + words.len() * width) as isize - range.len() as isize;
    }
    delta += head.len() as isize - cut as isize;
    let mut bytes = Vec::with_capacity((old.len() as isize + delta).max(0) as usize);
    bytes.extend_from_slice(head);
    let mut through = cut;
    for (index, words) in ordered {
        let range = &ranges[*index];
        bytes.extend_from_slice(&old[through..range.start]);
        bytes.extend_from_slice(&(words.len() as u16).to_le_bytes());
        for &word in words.iter() {
            if width == 2 {
                bytes.extend_from_slice(&(word as u16).to_le_bytes());
            } else {
                bytes.extend_from_slice(&word.to_le_bytes());
            }
        }
        through = range.end;
    }
    bytes.extend_from_slice(&old[through..]);
    let mut shifted = Vec::with_capacity(ranges.len());
    let mut shift: isize = head.len() as isize - cut as isize;
    let mut next = ordered.iter().peekable();
    for (index, range) in ranges.iter().enumerate() {
        let start = (range.start as isize + shift) as usize;
        match next.peek() {
            Some((replaced, words)) if *replaced == index => {
                let size = 2 + words.len() * width;
                shifted.push(start..start + size);
                shift += size as isize - range.len() as isize;
                next.next();
            }
            _ => shifted.push(start..(range.end as isize + shift) as usize),
        }
    }
    Ok((bytes, shifted))
}

/// A canonical image with its list-row ranges, detached from the model that
/// produced it (it holds no list words). It can be spliced repeatedly.
#[derive(Clone)]
pub struct ListRowImage {
    image: EncodedDmb,
    ranges: Arc<Vec<Range<usize>>>,
    width: usize,
}
impl ListRowImage {
    pub(in crate::dmb) fn new(image: EncodedDmb, ranges: Vec<Range<usize>>, width: usize) -> Self {
        Self {
            image,
            ranges: Arc::new(ranges),
            width,
        }
    }
    pub fn image(&self) -> &EncodedDmb {
        &self.image
    }
    /// Byte range of every list row, in table order (for persisting the image beside its rows).
    pub fn ranges(&self) -> &[Range<usize>] {
        &self.ranges
    }
    /// Word width of the image's lists (2 or 4 bytes).
    pub fn width(&self) -> usize {
        self.width
    }
    /// Rebuild an image stored by `ranges()`/`width()`. The bytes must hash to `content_hash` (the digest the writer
    /// stamped) and every range must be an exact list record of that width, in order and inside the image: a stored image
    /// that fails any of this is refused rather than spliced.
    pub fn from_stored(
        bytes: Vec<u8>,
        content_hash: u128,
        ranges: Vec<Range<usize>>,
        width: usize,
    ) -> io::Result<Self> {
        if !matches!(width, 2 | 4) {
            return Err(io::Error::other("list width differs"));
        }
        let image = EncodedDmb::from_stored(bytes, content_hash)?;
        let data = image.bytes();
        let mut through = 0usize;
        for range in &ranges {
            let row = data
                .get(range.clone())
                .filter(|_| range.start >= through)
                .ok_or_else(|| io::Error::other("stored list row outside the image or out of order"))?;
            let count = row
                .get(..2)
                .map(|head| u16::from_le_bytes([head[0], head[1]]) as usize)
                .ok_or_else(|| io::Error::other("stored list row has no count"))?;
            if row.len() != 2 + count * width {
                return Err(io::Error::other("stored list row differs from its count"));
            }
            through = range.end;
        }
        Ok(Self::new(image, ranges, width))
    }
    pub fn len(&self) -> usize {
        self.ranges.len()
    }
    pub fn is_empty(&self) -> bool {
        self.ranges.is_empty()
    }
    /// Whether row `index` currently holds exactly `words`.
    pub fn row_equals(&self, index: usize, words: &[u32]) -> bool {
        let Some(row) = self
            .ranges
            .get(index)
            .and_then(|range| self.image.bytes().get(range.clone()))
        else {
            return false;
        };
        if row.len() != 2 + words.len() * self.width
            || row[..2] != (words.len() as u16).to_le_bytes()
        {
            return false;
        }
        row[2..]
            .chunks_exact(self.width)
            .zip(words)
            .all(|(bytes, &word)| match self.width {
                2 => word <= u16::MAX as u32 && bytes == (word as u16).to_le_bytes(),
                _ => bytes == word.to_le_bytes(),
            })
    }
    /// Replace whole rows; the result equals the canonical encoding of the
    /// model with those rows replaced. Errors leave `self` unchanged.
    pub fn splice(&self, replacements: &[(usize, Arc<Vec<u32>>)]) -> io::Result<Self> {
        let mut ordered: Vec<(usize, &[u32])> = replacements
            .iter()
            .map(|(index, words)| (*index, words.as_slice()))
            .collect();
        ordered.sort_by_key(|(index, _)| *index);
        let (bytes, ranges) =
            splice_rows(self.image.bytes(), None, &self.ranges, self.width, &ordered)?;
        Ok(Self {
            image: EncodedDmb::from_spliced(bytes),
            ranges: Arc::new(ranges),
            width: self.width,
        })
    }
}

impl ListRowImage {
    /// Byte offset of the first Variables-table record and the record count,
    /// found by skipping the procedure table that follows the last list row.
    fn variable_records(&self) -> io::Result<(usize, usize)> {
        let start = self
            .ranges
            .last()
            .map(|range| range.end)
            .ok_or_else(|| io::Error::other("image has no list rows"))?;
        let mut reader = crate::dmb::codec::Reader {
            data: self.image.bytes(),
            at: start,
            object_size: self.width,
            compatibility_version: 516,
        };
        reader.table(crate::dmb::Proc::read)?;
        let count = reader.object()? as usize;
        Ok((reader.at, count))
    }
    /// Replace the `value` word of existing Variables-table records whose kind
    /// byte equals the given kind (`(record, kind, value)`). Records are fixed
    /// width and no other record depends on their bytes, so the result equals
    /// the canonical encoding of the model with those values replaced.
    pub fn patch_variable_values(&self, values: &[(u32, u8, u32)]) -> io::Result<Self> {
        let (start, count) = self.variable_records()?;
        let stride = 1 + 4 + self.width;
        let mut bytes = self.image.bytes().to_vec();
        for &(record, kind, value) in values {
            let record = record as usize;
            if record >= count {
                return Err(io::Error::other("variable record out of range"));
            }
            let at = start + record * stride;
            if bytes.get(at) != Some(&kind) {
                return Err(io::Error::other("variable record kind differs"));
            }
            bytes[at + 1..at + 5].copy_from_slice(&value.to_le_bytes());
        }
        Ok(Self {
            image: EncodedDmb::from_spliced(bytes),
            ranges: Arc::clone(&self.ranges),
            width: self.width,
        })
    }
    /// Current `(kind, value, name)` of one Variables-table record.
    pub fn variable_record(&self, record: u32) -> io::Result<(u8, u32, u32)> {
        let (start, count) = self.variable_records()?;
        let record = record as usize;
        if record >= count {
            return Err(io::Error::other("variable record out of range"));
        }
        let mut reader = crate::dmb::codec::Reader {
            data: self.image.bytes(),
            at: start + record * (1 + 4 + self.width),
            object_size: self.width,
            compatibility_version: 516,
        };
        Ok((reader.u8()?, reader.u32()?, reader.object()?))
    }
}

impl ListRowImage {
    /// Produce a VM edit from linked rows alone, before canonical publication.
    /// Only the replacement span is allocated. Hash the untouched prefix and
    /// suffix in place so the VM can reject stale and out-of-order deliveries.
    pub fn procedure_delta(&self, changes: &[(usize, Arc<Vec<u32>>)]) -> Option<Vec<u8>> {
        let mut rows: Vec<_> = changes.iter().collect();
        rows.sort_unstable_by_key(|(index, _)| *index);
        let base = self.image.bytes();
        let head = self.ranges.get(rows.first()?.0)?.start;
        let end = self.ranges.get(rows.last()?.0)?.end;
        if end.checked_sub(head)? > 256 * 1024 || !matches!(self.width, 2 | 4) {
            return None;
        }
        let mut out = b"RDDIFF01".to_vec();
        out.extend_from_slice(&self.image.content_hash().to_le_bytes());
        out.extend_from_slice(&0u128.to_le_bytes());
        out.extend_from_slice(&(head as u64).to_le_bytes());
        out.extend_from_slice(&(base.len().checked_sub(end)? as u64).to_le_bytes());
        let mut cursor = head;
        for (index, words) in rows {
            let range = self.ranges.get(*index)?;
            out.extend_from_slice(base.get(cursor..range.start)?);
            out.extend_from_slice(&u16::try_from(words.len()).ok()?.to_le_bytes());
            for word in words.iter() {
                if self.width == 2 && *word > u16::MAX as u32 { return None; }
                out.extend_from_slice(&word.to_le_bytes()[..self.width]);
            }
            cursor = range.end;
            if out.len() > 256 * 1024 { return None; }
        }
        let mut target = xxhash_rust::xxh3::Xxh3::new();
        target.update(base.get(..head)?);
        target.update(&out[56..]);
        target.update(base.get(end..)?);
        out[24..40].copy_from_slice(&target.digest128().to_le_bytes());
        Some(out)
    }
}

#[test]
fn linked_delta_matches_splice_for_growth_and_disjoint_rows() {
    for width in [2, 4] {
        let n = 2 + width;
        let mut bytes = vec![0; 3*n+2];
        for i in 0..3 { bytes[1+i*n] = 1; }
        let image = ListRowImage::new(EncodedDmb::from_spliced(bytes),
            (0..3).map(|i| 1+i*n..1+(i+1)*n).collect(), width);
        let rows = [(2, Arc::new(vec![1u32, 3, 4])), (0, Arc::new(vec![9]))];
        let delta = image.procedure_delta(&rows).unwrap();
        let expected = image.splice(&rows).unwrap();
        assert_eq!(EncodedDmb::apply_reload_delta(image.image.bytes(), &delta).unwrap(), expected.image.bytes());
        assert!(image.procedure_delta(&[rows[0].clone(), rows[0].clone()]).is_none());
    }
}
