//! A revision's whole-program row array kept as a list of shared chunks (doc/retained_frontend.md, "Chunked front end
//! arrays"): the next revision takes every chunk whose rows did not change by handle (`Arc` clone) and builds only the
//! edited ones, so an edit costs its chunks plus one handle per chunk instead of a copy of every row.
//!
//! Reads look like a slice's (`len`, `get`, `[index]`, `iter`); an index is found by a binary search over the chunk starts.
use std::sync::Arc;

pub struct Chunked<T> {
    chunks: Arc<[Arc<[T]>]>,
    /// `starts[i]` is the index of chunk `i`'s first row; one more entry holds the length.
    starts: Arc<[u32]>,
}

impl<T> Clone for Chunked<T> {
    fn clone(&self) -> Self {
        Self { chunks: Arc::clone(&self.chunks), starts: Arc::clone(&self.starts) }
    }
}
impl<T: std::fmt::Debug> std::fmt::Debug for Chunked<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Chunked").field("len", &self.len()).field("chunks", &self.chunks.len()).finish()
    }
}
/// Row by row, whatever the chunk boundaries.
impl<T: PartialEq> PartialEq for Chunked<T> {
    fn eq(&self, other: &Self) -> bool {
        self.ptr_eq(other) || (self.len() == other.len() && self.iter().zip(other.iter()).all(|(a, b)| a == b))
    }
}
impl<T> Default for Chunked<T> {
    fn default() -> Self {
        Self::from_chunks(Vec::new())
    }
}

impl<T> Chunked<T> {
    /// Empty chunks are dropped (they hold no row and would only lengthen the search).
    pub fn from_chunks(chunks: Vec<Arc<[T]>>) -> Self {
        let chunks: Vec<Arc<[T]>> = chunks.into_iter().filter(|chunk| !chunk.is_empty()).collect();
        let mut starts = Vec::with_capacity(chunks.len() + 1);
        let mut at = 0u32;
        for chunk in &chunks {
            starts.push(at);
            at += u32::try_from(chunk.len()).expect("chunk longer than u32");
        }
        starts.push(at);
        Self { chunks: chunks.into(), starts: starts.into() }
    }
    /// One chunk holding every row.
    pub fn from_vec(rows: Vec<T>) -> Self {
        Self::from_chunks(vec![rows.into()])
    }
    pub fn len(&self) -> usize {
        *self.starts.last().unwrap_or(&0) as usize
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    pub fn chunks(&self) -> &[Arc<[T]>] {
        &self.chunks
    }
    /// The index of chunk `chunk`'s first row.
    pub fn chunk_start(&self, chunk: usize) -> usize {
        self.starts[chunk] as usize
    }
    /// The chunk holding row `index` and the row's position in it.
    pub fn locate(&self, index: usize) -> Option<(usize, usize)> {
        if index >= self.len() {
            return None;
        }
        let index32 = index as u32;
        // The last chunk whose start is at or before `index`.
        let chunk = self.starts.partition_point(|&start| start <= index32) - 1;
        Some((chunk, index - self.starts[chunk] as usize))
    }
    pub fn get(&self, index: usize) -> Option<&T> {
        let (chunk, at) = self.locate(index)?;
        self.chunks[chunk].get(at)
    }
    pub fn iter(&self) -> Iter<'_, T> {
        Iter { chunks: &self.chunks, chunk: 0, at: 0, left: self.len() }
    }
    /// The same chunk list (both revisions hold every chunk by the same handles).
    pub fn ptr_eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.chunks, &other.chunks)
    }
    /// How many chunks of `self` are `other`'s chunks by handle (the shared part of two revisions).
    pub fn shared_chunks_with(&self, other: &Self) -> usize {
        let theirs: std::collections::HashSet<*const T> =
            other.chunks.iter().map(|chunk| chunk.as_ptr()).collect();
        self.chunks.iter().filter(|chunk| theirs.contains(&chunk.as_ptr())).count()
    }
    pub fn to_vec(&self) -> Vec<T>
    where
        T: Clone,
    {
        self.iter().cloned().collect()
    }
}

impl<T> std::ops::Index<usize> for Chunked<T> {
    type Output = T;
    fn index(&self, index: usize) -> &T {
        match self.get(index) {
            Some(row) => row,
            None => panic!("index {index} out of range for a chunked array of {} rows", self.len()),
        }
    }
}

pub struct Iter<'a, T> {
    chunks: &'a [Arc<[T]>],
    chunk: usize,
    at: usize,
    left: usize,
}
impl<'a, T> Iterator for Iter<'a, T> {
    type Item = &'a T;
    fn next(&mut self) -> Option<&'a T> {
        loop {
            let chunk = self.chunks.get(self.chunk)?;
            if let Some(row) = chunk.get(self.at) {
                self.at += 1;
                self.left -= 1;
                return Some(row);
            }
            self.chunk += 1;
            self.at = 0;
        }
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.left, Some(self.left))
    }
}
impl<T> ExactSizeIterator for Iter<'_, T> {}
impl<'a, T> IntoIterator for &'a Chunked<T> {
    type Item = &'a T;
    type IntoIter = Iter<'a, T>;
    fn into_iter(self) -> Iter<'a, T> {
        self.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_like_the_flat_rows() {
        let chunked = Chunked::from_chunks(vec![
            Arc::from(vec![0, 1, 2]),
            Arc::from(Vec::<i32>::new()),
            Arc::from(vec![3]),
            Arc::from(vec![4, 5]),
        ]);
        let flat: Vec<i32> = (0..6).collect();
        assert_eq!(chunked.len(), 6);
        assert_eq!(chunked.chunks().len(), 3);
        assert_eq!(chunked.iter().copied().collect::<Vec<_>>(), flat);
        assert_eq!(chunked.iter().len(), 6);
        for (index, value) in flat.iter().enumerate() {
            assert_eq!(chunked[index], *value);
        }
        assert_eq!(chunked.get(6), None);
        assert_eq!(chunked.locate(3), Some((1, 0)));
        assert_eq!(chunked.locate(5), Some((2, 1)));
        let empty = Chunked::<i32>::default();
        assert!(empty.is_empty());
        assert_eq!(empty.get(0), None);
        assert_eq!(empty.iter().count(), 0);
    }
    #[test]
    fn a_revision_shares_unchanged_chunks() {
        let a = Chunked::from_chunks(vec![Arc::from(vec![1]), Arc::from(vec![2, 3])]);
        let b = Chunked::from_chunks(vec![Arc::clone(&a.chunks()[0]), Arc::from(vec![2, 4])]);
        assert_eq!(b.shared_chunks_with(&a), 1);
        assert!(!b.ptr_eq(&a));
        assert!(a.clone().ptr_eq(&a));
    }
}
