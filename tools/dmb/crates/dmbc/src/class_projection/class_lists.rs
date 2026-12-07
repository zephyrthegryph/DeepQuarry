//! The class side's list rows (`tools/dmb/doc/incremental_core.md` section 14, lane 12): a class record's verb and
//! procedure lists, initial values, declarations and builtin overrides, the world's procedure list and the shared variable
//! footer. One key, one writer, one row: the member and header writers stage each list's final words here, and `flush`
//! writes every staged list once, at the index the link gave its `Key::ListRow` (`symbolic::class_list_key`). A list
//! that starts from an engine row starts from that row's words; the engine row itself is never written, so a composed
//! model's engine rows stay the engine image's.
//!
//! `list_demands` (in `string_demands.rs`) lists the same (owner, slot) pairs from the writers' inputs minus link
//! indexes; a staged list the link did not number appends (counted by composition's row census and reported, a hard
//! error under `DMB_LINK_VERIFY=1`), and a numbered row nobody wrote stays the unwritten placeholder (reported the same
//! way).
use super::*;
use crate::symbolic::{ClassListOwner, DECLARATIONS_LIST, INITIAL_VALUES_LIST, OVERRIDES_LIST, PROC_LIST, VERB_LIST};
use byond_dmb::{dmb::Dmb, ids::NONE};

/// Where a staged list's index is stored in the model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Field {
    Class(u32),
    World,
    Footer,
}

#[derive(Default)]
pub(crate) struct ClassLists {
    pending: BTreeMap<(ClassListOwner, u32), (Field, Vec<u32>)>,
}

impl ClassLists {
    fn field_id(dmb: &Dmb, field: Field, slot: u32) -> Result<u32, ProjectionError> {
        Ok(match field {
            Field::Class(class) => {
                let record = dmb.classes.get(class as usize).ok_or(ProjectionError::MissingMember)?;
                match slot {
                    OVERRIDES_LIST => record.overrides,
                    VERB_LIST | PROC_LIST | INITIAL_VALUES_LIST | DECLARATIONS_LIST => {
                        record.lists_and_procs[slot as usize]
                    }
                    _ => return Err(ProjectionError::Unsupported(format!("class list slot {slot}"))),
                }
            }
            Field::World => dmb.world.ids[3],
            Field::Footer => dmb.variable_footer,
        })
    }
    fn set_field(dmb: &mut Dmb, field: Field, slot: u32, id: u32) -> Result<(), ProjectionError> {
        match field {
            Field::Class(class) => {
                let record = dmb.classes.get_mut(class as usize).ok_or(ProjectionError::MissingMember)?;
                match slot {
                    OVERRIDES_LIST => record.overrides = id,
                    VERB_LIST | PROC_LIST | INITIAL_VALUES_LIST | DECLARATIONS_LIST => {
                        record.lists_and_procs[slot as usize] = id
                    }
                    _ => return Err(ProjectionError::Unsupported(format!("class list slot {slot}"))),
                }
            }
            Field::World => dmb.world.ids[3] = id,
            Field::Footer => dmb.variable_footer = id,
        }
        Ok(())
    }
    fn field_of(owner: ClassListOwner, class: Option<u32>) -> Result<Field, ProjectionError> {
        Ok(match owner {
            ClassListOwner::Class(_) => Field::Class(class.ok_or(ProjectionError::MissingMember)?),
            ClassListOwner::World => Field::World,
            ClassListOwner::Footer => Field::Footer,
        })
    }
    /// The list's current words: the staged ones, else the row the model's field names (an engine row), else none.
    pub(crate) fn current<'a>(
        &'a self,
        dmb: &'a Dmb,
        owner: ClassListOwner,
        class: Option<u32>,
        slot: u32,
    ) -> Result<&'a [u32], ProjectionError> {
        if let Some((_, words)) = self.pending.get(&(owner, slot)) {
            return Ok(words);
        }
        let id = Self::field_id(dmb, Self::field_of(owner, class)?, slot)?;
        if id == NONE {
            return Ok(&[]);
        }
        dmb.lists.get(id as usize).map(Vec::as_slice).ok_or(ProjectionError::MissingMember)
    }
    /// Extend the list (starting from its current words) with `words`.
    pub(crate) fn extend(
        &mut self,
        dmb: &Dmb,
        owner: ClassListOwner,
        class: Option<u32>,
        slot: u32,
        words: impl IntoIterator<Item = u32>,
    ) -> Result<(), ProjectionError> {
        if !self.pending.contains_key(&(owner, slot)) {
            let current = self.current(dmb, owner, class, slot)?.to_vec();
            self.pending.insert((owner, slot), (Self::field_of(owner, class)?, current));
        }
        let (_, staged) = self.pending.get_mut(&(owner, slot)).expect("staged above");
        staged.extend(words);
        Ok(())
    }
    /// Replace the list's words.
    pub(crate) fn set(
        &mut self,
        owner: ClassListOwner,
        class: Option<u32>,
        slot: u32,
        words: Vec<u32>,
    ) -> Result<(), ProjectionError> {
        self.pending.insert((owner, slot), (Self::field_of(owner, class)?, words));
        Ok(())
    }
    /// Write every staged list once at its link index (`tables`: `None` or a key the link did not number appends) and
    /// point its field at it. Returns how many lists were written.
    pub(crate) fn flush(self, dmb: &mut Dmb, tables: Option<&dm_link::LinkTables>) -> Result<usize, ProjectionError> {
        let count = self.pending.len();
        let mut unnumbered = 0usize;
        for ((owner, slot), (field, words)) in self.pending {
            let index = tables.and_then(|tables| tables.index(crate::symbolic::class_list_key(owner, slot)));
            if index.is_none() && tables.is_some() {
                // A list the listing did not name: it appends (composition's census reports it and
                // `DMB_LINK_VERIFY=1` fails the request); name the first few here.
                unnumbered += 1;
                if unnumbered <= 8 {
                    crate::daemon_eprintln!("native compose: class list {owner:?} slot {slot} was not numbered by the link");
                }
            }
            let id = crate::composition::put_list(dmb, index, words)
                .map_err(|error| ProjectionError::Unsupported(format!("class list writer {error:?}")))?;
            Self::set_field(dmb, field, slot, id)?;
        }
        Ok(count)
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    /// A list that starts from an engine row is staged from that row's words, written once as a new row, and the engine
    /// row is left as the engine image has it.
    #[test]
    fn staged_lists_start_from_the_engine_row_and_never_write_it() {
        let mut dmb = Dmb::from_bytes(include_bytes!("../../../../fixtures/native_template.bin")).unwrap();
        let (class, row) = dmb
            .classes
            .iter()
            .enumerate()
            .find_map(|(index, class)| {
                let id = class.lists_and_procs[PROC_LIST as usize];
                (id != NONE && dmb.lists.get(id as usize).is_some_and(|words| !words.is_empty()))
                    .then_some((index as u32, id))
            })
            .expect("an engine class with procedures");
        let engine_words = dmb.lists.get(row as usize).unwrap().clone();
        let owner = ClassListOwner::Class(SymbolId::of("/engine_class"));
        let mut lists = ClassLists::default();
        assert_eq!(lists.current(&dmb, owner, Some(class), PROC_LIST).unwrap(), engine_words.as_slice());
        lists.extend(&dmb, owner, Some(class), PROC_LIST, [7, 8]).unwrap();
        lists.extend(&dmb, owner, Some(class), PROC_LIST, [9]).unwrap();
        let mut expected = engine_words.clone();
        expected.extend([7, 8, 9]);
        assert_eq!(lists.current(&dmb, owner, Some(class), PROC_LIST).unwrap(), expected.as_slice());
        let before = dmb.lists.len();
        assert_eq!(lists.flush(&mut dmb, None).unwrap(), 1);
        let written = dmb.classes[class as usize].lists_and_procs[PROC_LIST as usize];
        assert!(written as usize >= before, "the list is a new row");
        assert_eq!(dmb.lists.get(written as usize).unwrap(), &expected);
        assert_eq!(dmb.lists.get(row as usize).unwrap(), &engine_words, "the engine row is untouched");
    }

    /// `set` replaces, and the world and footer lists are written to their own fields.
    #[test]
    fn world_and_footer_lists_are_written_to_their_fields() {
        let mut dmb = Dmb::from_bytes(include_bytes!("../../../../fixtures/native_template.bin")).unwrap();
        let mut lists = ClassLists::default();
        lists.set(ClassListOwner::World, None, PROC_LIST, vec![1, 2]).unwrap();
        lists.set(ClassListOwner::Footer, None, crate::symbolic::FOOTER_LIST, vec![3, 4]).unwrap();
        assert_eq!(lists.flush(&mut dmb, None).unwrap(), 2);
        assert_eq!(dmb.lists.get(dmb.world.ids[3] as usize).unwrap(), &vec![1, 2]);
        assert_eq!(dmb.lists.get(dmb.variable_footer as usize).unwrap(), &vec![3, 4]);
    }
}
