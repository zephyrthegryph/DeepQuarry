//! Canonical list-row ranges on a previously validated immutable output owner.
//! Addresses select candidates only; retained exact words and width authorize use.
use crate::dmb::EncodedDmb;
use std::{collections::HashMap, io, ops::Range, sync::Arc};

pub(in crate::dmb) struct ListEncoding {
    words: Vec<Arc<Vec<u32>>>,
    image: EncodedDmb,
    ranges: Vec<Range<usize>>,
    width: usize,
    by_owner: HashMap<usize, usize>,
    /// The class order the rows' bytes were written under (`dmb_class_order.rs`).
    order: crate::dmb::ClassOrder,
    /// The class sites of each row that holds class ids, where known (empty: none known).
    sites: Vec<Option<Arc<[u32]>>>,
}
impl ListEncoding {
    /// Called only after the ordinary canonical writer and independent output
    /// validation succeed. This is a serialization certificate, not source proof.
    pub(in crate::dmb) fn capture(
        words: &[Arc<Vec<u32>>],
        image: &EncodedDmb,
        ranges: Vec<Range<usize>>,
        width: usize,
        order: crate::dmb::ClassOrder,
        sites: Vec<Option<Arc<[u32]>>>,
    ) -> io::Result<Self> {
        if !matches!(width, 2 | 4) || words.len() != ranges.len() || !(sites.is_empty() || sites.len() == words.len()) {
            return Err(io::Error::other("list encoding shape differs"));
        }
        let mut through = 0;
        for (words, range) in words.iter().zip(&ranges) {
            let size = words
                .len()
                .checked_mul(width)
                .and_then(|n| n.checked_add(2))
                .ok_or_else(|| io::Error::other("list encoding size overflow"))?;
            if words.len() > u16::MAX as usize
                || range.start < through
                || range.end.checked_sub(range.start) != Some(size)
                || image.bytes().get(range.clone()).is_none()
            {
                return Err(io::Error::other("list encoding range differs"));
            }
            through = range.end;
        }
        let mut by_owner = HashMap::with_capacity(words.len());
        for (ordinal, words) in words.iter().enumerate() {
            by_owner
                .entry(Arc::as_ptr(words) as usize)
                .or_insert(ordinal);
        }
        Ok(Self {
            words: words.to_vec(),
            image: image.clone(),
            ranges,
            width,
            by_owner,
            order,
            sites,
        })
    }
    /// The class order this certificate's bytes were written under.
    pub(in crate::dmb) fn order(&self) -> &crate::dmb::ClassOrder {
        &self.order
    }
    /// The index of the certified row `words` is (`row`'s lookup), when it is one.
    fn certified(&self, words: &Arc<Vec<u32>>, ordinal: usize) -> Option<usize> {
        let index = self
            .by_owner
            .get(&(Arc::as_ptr(words) as usize))
            .copied()
            .or_else(|| (ordinal < self.words.len()).then_some(ordinal))?;
        let previous = self.words.get(index)?;
        (Arc::ptr_eq(words, previous) || words.as_ref() == previous.as_ref()).then_some(index)
    }
    /// The known class sites of the certified row `words` is.
    pub(in crate::dmb) fn sites(&self, words: &Arc<Vec<u32>>, ordinal: usize) -> Option<Arc<[u32]>> {
        let index = self.certified(words, ordinal)?;
        self.sites.get(index)?.clone()
    }
    /// `row` for a model written under `order`: the bytes hold only when they were written under the same order or the
    /// row is known to hold no class id (`class_row`: the row holds class ids by its role).
    pub(in crate::dmb) fn row_under(
        &self,
        words: &Arc<Vec<u32>>,
        ordinal: usize,
        width: usize,
        order: &crate::dmb::ClassOrder,
        class_row: bool,
    ) -> Option<&[u8]> {
        if class_row && !self.order.same(order) {
            let index = self.certified(words, ordinal)?;
            if !self.sites.get(index)?.as_ref()?.is_empty() {
                return None;
            }
        }
        self.row(words, ordinal, width)
    }
    pub(in crate::dmb) fn matches(&self, words: &[Arc<Vec<u32>>]) -> bool {
        self.words.len() == words.len()
            && self
                .words
                .iter()
                .zip(words)
                .all(|(a, b)| Arc::ptr_eq(a, b) || a == b)
    }
    /// Reordered shared rows find their original owner; separately allocated
    /// words may reuse the same ordinal only after complete value equality.
    /// New/mutated rows and width changes follow the ordinary row encoder.
    pub(in crate::dmb) fn row(
        &self,
        words: &Arc<Vec<u32>>,
        ordinal: usize,
        width: usize,
    ) -> Option<&[u8]> {
        if self.width != width {
            return None;
        }
        let index = self
            .by_owner
            .get(&(Arc::as_ptr(words) as usize))
            .copied()
            .or_else(|| (ordinal < self.words.len()).then_some(ordinal))?;
        let previous = self.words.get(index)?;
        if !(Arc::ptr_eq(words, previous) || words.as_ref() == previous.as_ref()) {
            return None;
        }
        self.image.bytes().get(self.ranges.get(index)?.clone())
    }
    /// Detached row image of this certificate (see `ListRowImage`).
    pub(in crate::dmb) fn row_image(&self) -> crate::dmb::ListRowImage {
        crate::dmb::ListRowImage::new(self.image.clone(), self.ranges.clone(), self.width)
    }
    /// Splice replacement rows into the certified image (see
    /// `list_rows::splice_rows`). Returns the new image and shifted certificate.
    pub(in crate::dmb) fn splice(
        &self,
        replacements: &[(usize, Arc<Vec<u32>>)],
    ) -> io::Result<(EncodedDmb, Self)> {
        if !self.order.is_identity() {
            return Err(io::Error::other("rows written under a class order are spliced by the model's encoder"));
        }
        self.splice_with(None, replacements, &HashMap::new(), |_, _| Ok(()))
    }
    /// `splice`, then `edit` rewrites bytes outside the list table (rows of later
    /// tables) before the image is hashed and certified. `head` replaces the
    /// image's bytes before the list table (`list_rows::splice_rows`).
    /// `written`: for a replacement row that holds class ids under a non-identity order, the words its bytes are written
    /// from (translated) and its class sites; the certificate keeps the model's row.
    pub(in crate::dmb) fn splice_with(
        &self,
        head: Option<(&[u8], usize)>,
        replacements: &[(usize, Arc<Vec<u32>>)],
        written: &HashMap<usize, (Vec<u32>, Arc<[u32]>)>,
        edit: impl FnOnce(&mut Vec<u8>, &[Range<usize>]) -> io::Result<()>,
    ) -> io::Result<(EncodedDmb, Self)> {
        let mut ordered: Vec<&(usize, Arc<Vec<u32>>)> = replacements.iter().collect();
        ordered.sort_by_key(|(index, _)| *index);
        let rows: Vec<(usize, &[u32])> = ordered
            .iter()
            .map(|(index, words)| {
                (*index, written.get(index).map_or(words.as_slice(), |(words, _)| words.as_slice()))
            })
            .collect();
        let (mut bytes, ranges) = crate::dmb::list_rows::splice_rows(
            self.image.bytes(),
            head,
            &self.ranges,
            self.width,
            &rows,
        )?;
        edit(&mut bytes, &ranges)?;
        let image = EncodedDmb::from_spliced(bytes);
        let mut words = self.words.clone();
        for (index, replacement) in &ordered {
            words[*index] = Arc::clone(replacement);
        }
        let mut by_owner = self.by_owner.clone();
        for (index, replacement) in &ordered {
            let previous = &self.words[*index];
            let address = Arc::as_ptr(previous) as usize;
            if by_owner.get(&address) == Some(index) {
                by_owner.remove(&address);
                // Another row may still share the replaced payload.
                if let Some(other) = words.iter().position(|row| Arc::ptr_eq(row, previous)) {
                    by_owner.insert(address, other);
                }
            }
            by_owner
                .entry(Arc::as_ptr(replacement) as usize)
                .or_insert(*index);
        }
        let mut sites = self.sites.clone();
        if !sites.is_empty() {
            for (index, _) in &ordered {
                sites[*index] = written.get(index).map(|(_, sites)| Arc::clone(sites));
            }
        }
        let encoding = Self {
            words,
            image: image.clone(),
            ranges,
            width: self.width,
            by_owner,
            order: self.order.clone(),
            sites,
        };
        Ok((image, encoding))
    }
    pub(in crate::dmb) fn rows(&self) -> usize {
        self.words.len()
    }
    pub(in crate::dmb) fn image_bytes(&self) -> &[u8] {
        self.image.bytes()
    }
    /// Offset of the first list row in the certified image.
    pub(in crate::dmb) fn first_row_start(&self) -> Option<usize> {
        self.ranges.first().map(|range| range.start)
    }
    pub(in crate::dmb) fn width(&self) -> usize {
        self.width
    }
    pub(in crate::dmb) fn visit_storage(
        &self,
        mut visit: impl FnMut(&Vec<Arc<Vec<u32>>>, &EncodedDmb, &Vec<Range<usize>>, usize, usize),
    ) {
        visit(
            &self.words,
            &self.image,
            &self.ranges,
            self.by_owner.len(),
            self.by_owner.capacity(),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn retain(model: &crate::dmb::Dmb) -> EncodedDmb {
        let (image, certificate) = model.encode_reusing_list_rows(None, None).unwrap();
        crate::dmb::Dmb::from_bytes(image.bytes())
            .unwrap()
            .validate_references()
            .unwrap();
        assert!(model.lists.retain_encoded_rows(certificate));
        image
    }
    #[test]
    fn retained_canonical_writer_matches_fresh_after_cow_reorder_new_rows_and_width_change() {
        let mut previous =
            crate::dmb::Dmb::from_bytes(include_bytes!("../fixtures/native_template.bin")).unwrap();
        previous.lists.push(vec![]);
        previous.lists.push(vec![1, 2, 3]);
        let old = retain(&previous);
        let mut next = previous.clone();
        let last = next.lists.shared(next.lists.len() - 1).unwrap().clone();
        let empty = next.lists.shared(next.lists.len() - 2).unwrap().clone();
        next.lists.pop();
        next.lists.pop();
        assert!(
            next.lists.encoding().is_none(),
            "COW facade drops its old certificate"
        );
        assert!(
            previous.lists.encoding().is_some(),
            "immutable sibling stays admitted"
        );
        next.lists.push_shared(last);
        next.lists.push_shared(empty);
        next.lists.push(vec![7, 8]);
        let (retained, certificate) = next
            .encode_reusing_list_rows(Some(&previous.lists), None)
            .unwrap();
        assert_eq!(retained.bytes(), next.encode().unwrap().bytes());
        assert_eq!(
            retained.content_hash(),
            next.encode().unwrap().content_hash()
        );
        crate::dmb::Dmb::from_bytes(retained.bytes())
            .unwrap()
            .validate_references()
            .unwrap();
        assert!(next.lists.retain_encoded_rows(certificate));
        next.lists.last_mut().unwrap().push(9);
        assert!(next.lists.encoding().is_none());
        let (changed, certificate) = next
            .encode_reusing_list_rows(Some(&previous.lists), None)
            .unwrap();
        assert_eq!(changed.bytes(), next.encode().unwrap().bytes());
        next.lists.last_mut().unwrap().push(10);
        assert!(
            !next.lists.retain_encoded_rows(certificate),
            "changed words cannot install old issuance"
        );
        next.header.flags ^= 0x4000_0000;
        let (wide, _) = next
            .encode_reusing_list_rows(Some(&previous.lists), None)
            .unwrap();
        assert_eq!(wide.bytes(), next.encode().unwrap().bytes());
        assert_eq!(
            old.bytes(),
            previous.encode().unwrap().bytes(),
            "previous generation immutable"
        );
        let old_bytes = Arc::downgrade(old.shared_bytes());
        drop(old);
        drop(previous);
        assert!(
            old_bytes.upgrade().is_none(),
            "current certificates cannot retain historical images"
        );
    }
    #[test]
    fn changed_rows_encode_equals_canonical_encoding() {
        let mut model =
            crate::dmb::Dmb::from_bytes(include_bytes!("../fixtures/native_template.bin")).unwrap();
        model.lists.push(vec![1, 2, 3]);
        model.lists.push(vec![4]);
        let template = model.procs.first().cloned().expect("template has a procedure");
        model.procs.push(template.clone());
        model.procs.push(template.clone());
        model.variables.push(crate::dmb::Variable { kind: 42, value: 7, name: 0 });
        model.variables.push(crate::dmb::Variable { kind: 42, value: 8, name: 0 });
        retain(&model);
        let base = model.lists.encoded_rows().unwrap();
        let (last_list, last_proc, last_variable) =
            (model.lists.len() - 1, model.procs.len() - 1, model.variables.len() - 1);
        let mut next = model.clone();
        next.lists.set_shared(last_list - 1, Arc::new(vec![9, 9, 9, 9, 9]));
        next.procs[last_proc - 1].source_parameter ^= 1;
        next.procs[last_proc - 1].code_locals_args[0] = last_list as u32;
        next.variables[last_variable].value = 99;
        let (image, certificate) = next
            .encode_changed_rows(
                &base,
                &crate::dmb::ChangedRows {
                    lists: vec![last_list - 1],
                    procs: vec![last_proc - 1],
                    variables: vec![last_variable],
                    ..Default::default()
                },
            )
            .unwrap();
        let fresh = next.encode().unwrap();
        assert_eq!(image.bytes(), fresh.bytes());
        assert_eq!(image.content_hash(), fresh.content_hash());
        assert!(next.lists.retain_encoded_rows(certificate));
        // A row that would change size is refused, not mis-encoded.
        let base = next.lists.encoded_rows().unwrap();
        let mut grown = next.clone();
        grown.procs[last_proc].extended_flags = match template.extended_flags {
            Some(_) => None,
            None => Some((0x100, 0)),
        };
        grown.procs[last_proc].flags ^= 0x80;
        assert!(grown
            .encode_changed_rows(
                &base,
                &crate::dmb::ChangedRows { procs: vec![last_proc], ..Default::default() }
            )
            .is_err());
    }
    #[test]
    fn changed_tails_encode_equals_canonical_encoding() {
        let mut model =
            crate::dmb::Dmb::from_bytes(include_bytes!("../fixtures/native_template.bin")).unwrap();
        model.lists.push(vec![1, 2, 3]);
        for text in [&b"kept"[..], b"old tail one", b"old tail two"] {
            model.strings.push(crate::dmb::DmString { data: text.to_vec(), long_chunks: 0 });
        }
        for value in 0..4 {
            model.variables.push(crate::dmb::Variable { kind: 42, value, name: 0 });
        }
        retain(&model);
        let base = model.lists.encoded_rows().unwrap();
        // Cut two strings, add three (one long); cut one variable, add two; change a list row.
        let keep = model.strings.len() - 2;
        let old_tail = model.strings[keep..].to_vec();
        let vlen = model.variables.len();
        let mut next = model.clone();
        next.strings.truncate(keep);
        next.strings.push(crate::dmb::DmString { data: b"new tail".to_vec(), long_chunks: 0 });
        next.strings.push(crate::dmb::DmString { data: vec![b'y'; 65540], long_chunks: 1 });
        next.strings.push(crate::dmb::DmString { data: b"last".to_vec(), long_chunks: 0 });
        next.variables.truncate(vlen - 1);
        next.variables.push(crate::dmb::Variable { kind: 42, value: 70, name: 0 });
        next.variables.push(crate::dmb::Variable { kind: 42, value: 71, name: 0 });
        next.variables[0].value ^= 5;
        let last_list = next.lists.len() - 1;
        next.lists.set_shared(last_list, Arc::new(vec![7, 7]));
        let (image, certificate) = next
            .encode_changed_rows(
                &base,
                &crate::dmb::ChangedRows {
                    lists: vec![last_list],
                    variables: vec![0, vlen],
                    strings: Some((keep, old_tail)),
                    variable_tail: Some((vlen - 1, vlen)),
                    ..Default::default()
                },
            )
            .unwrap();
        let fresh = next.encode().unwrap();
        assert_eq!(image.bytes(), fresh.bytes());
        assert!(next.lists.retain_encoded_rows(certificate));
        // A wrong old tail is refused, not mis-encoded.
        let base = next.lists.encoded_rows().unwrap();
        let mut again = next.clone();
        again.strings.push(crate::dmb::DmString { data: b"more".to_vec(), long_chunks: 0 });
        let wrong = vec![crate::dmb::DmString { data: b"x".to_vec(), long_chunks: 0 }];
        assert!(again
            .encode_changed_rows(
                &base,
                &crate::dmb::ChangedRows { strings: Some((again.strings.len() - 1, wrong)), ..Default::default() }
            )
            .is_err());
        let keep = again.strings.len() - 1;
        let (image, _) = again
            .encode_changed_rows(
                &base,
                &crate::dmb::ChangedRows { strings: Some((keep, Vec::new())), ..Default::default() },
            )
            .unwrap();
        assert_eq!(image.bytes(), again.encode().unwrap().bytes());
    }
    #[test]
    fn spliced_row_patches_equal_canonical_encoding() {
        let mut model =
            crate::dmb::Dmb::from_bytes(include_bytes!("../fixtures/native_template.bin")).unwrap();
        model.lists.push(vec![1, 2, 3]);
        model.lists.push(vec![4]);
        model.lists.push(vec![]);
        model.lists.push(vec![5, 6]);
        retain(&model);
        let last = model.lists.len() - 1;
        let shared = model.lists.shared(last - 3).unwrap().clone();
        // Grow, shrink and empty rows in one patch, out of order.
        let patched = model
            .patch_list_rows(&[
                (last, Arc::new(vec![])),
                (last - 3, Arc::new(vec![9, 8, 7, 6, 5])),
                (last - 2, Arc::new(vec![1, 1])),
            ])
            .unwrap();
        let fresh = model.encode().unwrap();
        assert_eq!(patched.bytes(), fresh.bytes());
        assert_eq!(patched.content_hash(), fresh.content_hash());
        assert_eq!(model.lists[last - 3], vec![9, 8, 7, 6, 5]);
        assert_eq!(*shared, vec![1, 2, 3], "replaced payload is not mutated");
        // A detached row image splices to the same bytes.
        let rows = model.list_row_image().unwrap();
        assert!(rows.row_equals(last - 3, &[9, 8, 7, 6, 5]));
        assert!(!rows.row_equals(last - 3, &[9, 8, 7, 6]));
        let detached = rows.splice(&[(last - 1, Arc::new(vec![3, 3, 3]))]).unwrap();
        // A second patch chains on the shifted certificate.
        let again = model
            .patch_list_rows(&[(last - 1, Arc::new(vec![3, 3, 3]))])
            .unwrap();
        assert_eq!(again.bytes(), model.encode().unwrap().bytes());
        assert_eq!(detached.image().bytes(), again.bytes());
        assert_eq!(detached.image().content_hash(), again.content_hash());
        let chained = detached.splice(&[(last, Arc::new(vec![4, 4]))]).unwrap();
        model.patch_list_rows(&[(last, Arc::new(vec![4, 4]))]).unwrap();
        assert_eq!(chained.image().bytes(), model.encode().unwrap().bytes());
        // Without a certificate the patch declines and leaves the model intact.
        let mut uncertified = model.clone();
        uncertified.lists.push(vec![1]);
        let before = uncertified.lists.len();
        assert!(uncertified.patch_list_rows(&[(0, Arc::new(vec![]))]).is_err());
        assert_eq!(uncertified.lists.len(), before);
    }
    #[test]
    fn a_stored_row_image_restores_only_when_it_is_exactly_what_was_stored() {
        let mut model =
            crate::dmb::Dmb::from_bytes(include_bytes!("../fixtures/native_template.bin")).unwrap();
        model.lists.push(vec![1, 2, 3]);
        model.lists.push(vec![]);
        model.lists.push(vec![5, 6]);
        retain(&model);
        let rows = model.list_row_image().unwrap();
        let (bytes, hash) = (rows.image().bytes().to_vec(), rows.image().content_hash());
        let (ranges, width) = (rows.ranges().to_vec(), rows.width());
        let restored =
            crate::dmb::ListRowImage::from_stored(bytes.clone(), hash, ranges.clone(), width).unwrap();
        assert_eq!(restored.image().bytes(), rows.image().bytes());
        assert_eq!(restored.len(), rows.len());
        // The restored image splices exactly as the live one does.
        let last = rows.len() - 1;
        let patch = [(last, Arc::new(vec![7, 7, 7]))];
        assert_eq!(
            restored.splice(&patch).unwrap().image().bytes(),
            rows.splice(&patch).unwrap().image().bytes()
        );
        // A byte that differs from the stored digest, a wrong digest, a width that does not fit, a range that is not a list
        // record and a range outside the image are each refused.
        let mut damaged = bytes.clone();
        let at = ranges[last].start + 3;
        damaged[at] ^= 1;
        assert!(crate::dmb::ListRowImage::from_stored(damaged.clone(), hash, ranges.clone(), width).is_err());
        let rehashed = xxhash_rust::xxh3::xxh3_128(&damaged);
        assert!(crate::dmb::ListRowImage::from_stored(bytes.clone(), rehashed, ranges.clone(), width).is_err());
        assert!(crate::dmb::ListRowImage::from_stored(bytes.clone(), hash, ranges.clone(), 3).is_err());
        let other_width = if width == 2 { 4 } else { 2 };
        assert!(crate::dmb::ListRowImage::from_stored(bytes.clone(), hash, ranges.clone(), other_width).is_err());
        let mut shifted = ranges.clone();
        shifted[last] = ranges[last].start + 1..ranges[last].end + 1;
        assert!(crate::dmb::ListRowImage::from_stored(bytes.clone(), hash, shifted, width).is_err());
        let mut outside = ranges.clone();
        outside.push(bytes.len()..bytes.len() + 4);
        assert!(crate::dmb::ListRowImage::from_stored(bytes.clone(), hash, outside, width).is_err());
        let mut overlapping = ranges.clone();
        overlapping.swap(last, last - 1);
        assert!(crate::dmb::ListRowImage::from_stored(bytes, hash, overlapping, width).is_err());
        assert!(crate::dmb::EncodedDmb::from_stored(vec![1, 2, 3], hash).is_err());
    }
    #[test]
    fn checked_rows_preserve_exact_words_width_order_and_empty_rows() {
        let mut model =
            crate::dmb::Dmb::from_bytes(include_bytes!("../fixtures/native_template.bin")).unwrap();
        model.lists.push(vec![]);
        model.lists.push(vec![1, 2, 3]);
        let image = model.encode().unwrap();
        let (bytes, ranges) = model.to_bytes_with_list_spans().unwrap();
        assert_eq!(image.bytes(), bytes);
        let width = if model.header.flags & 0x4000_0000 != 0 {
            4
        } else {
            2
        };
        let cached = ListEncoding::capture(model.lists.storage(), &image, ranges, width, Default::default(), Vec::new()).unwrap();
        let last = model.lists.len() - 1;
        let words = model.lists.shared(last).unwrap();
        assert_eq!(
            cached.row(words, 0, width),
            cached.row(words, last, width),
            "shared reordering"
        );
        assert!(
            cached.row(&Arc::new(vec![1, 2, 3]), last, width).is_some(),
            "full equality fallback"
        );
        assert!(cached.row(&Arc::new(vec![1, 2, 4]), last, width).is_none());
        assert!(cached
            .row(words, last, if width == 2 { 4 } else { 2 })
            .is_none());
        assert_eq!(
            cached
                .row(model.lists.shared(last - 1).unwrap(), last - 1, width)
                .unwrap(),
            [0, 0]
        );
        assert!(ListEncoding::capture(model.lists.storage(), &image, vec![0..2], width, Default::default(), Vec::new()).is_err());
    }
}
