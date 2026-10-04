//! Pure sparse typed-page facets; logical indices are composed by TypedTable.
use byond_dmb::dmb::{Class,Variable};
pub struct Projection<T>{pub schema:&'static str,pub project:fn(&T)->Option<[u32;2]>}
impl<T> Copy for Projection<T>{}
impl<T> Clone for Projection<T>{fn clone(&self)->Self{*self}}
pub const PROCEDURE_VALUES:Projection<Variable>=Projection{schema:"variable-procedure-value-v1",project:|row|if row.kind==38{Some([row.value,0])}else{None}};
pub const CLASS_VALUE_LISTS:Projection<Class>=Projection{schema:"class-value-list-pointers-v1",project:|row|if row.lists_and_procs[3]!=0xffff||row.overrides!=0xffff{Some([row.lists_and_procs[3],row.overrides])}else{None}};
