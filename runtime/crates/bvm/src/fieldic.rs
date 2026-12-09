//! The field cache: `x.name` resolved to a storage slot once per site, not looked up by name on every access.
//!
//! A site is one `VarRef::Field` node of the image (its address: the image is immutable and outlives the interpreter). The
//! table is direct-mapped (a collision replaces the entry; it is a cache). An entry holds the host's slot for the name and the
//! guard, a range of host type keys: the host numbers types in depth-first preorder and lays out variables prefix-compatibly
//! (a child keeps its parent's slots), so "the object's type lies in the subtree of the type that first has the variable" is
//! `lo <= key <= hi`, and one entry serves every subtype ([`crate::host::Host::field_slot`]). A guard that fails, or a site
//! never filled, takes the name path ([`Vm::read_field`]) and refills the entry.
//!
//! Not cached (the name path decides each time): `vars`, `parent_type`, names some type declares `var/global` (the object's
//! variable is the global), `/regex` objects (their variables live in the interpreter), and whatever the host says is not a
//! plain stored variable (built-ins it computes: `loc`, `x`, `contents`, ...; extras). A site that found no slot is marked so
//! and retried every [`RETRY_EVERY`] reads.
//!
//! `BVM_PROFILE=1` counts hits and misses per site ([`crate::vm::Counters::ic_sites`]) and slow reads by name.

use rustydream_image::{ProgramImage, StrId, VarRef};

use crate::host::Host;
use crate::ids::ObjId;
use crate::value::Value;
use crate::vm::{Trap, Vm};

pub(crate) const IC_BITS: u32 = 16;
const IC_MASK: usize = (1 << IC_BITS) - 1;
/// A site marked "no slot" asks the host again after this many reads.
const RETRY_EVERY: u32 = 64;

#[derive(Clone, Copy, Debug, Default)]
pub struct IcEntry {
    /// The site (address of its `VarRef::Field` node); 0 for an empty entry.
    key: usize,
    lo: u32,
    hi: u32,
    slot: u32,
    /// Bit 0: a write is a plain store. Bit 1: no slot (the name path serves this site). Bits 8..: reads since marked.
    flags: u32,
    /// Hits since the entry was filled (moved to [`crate::vm::Counters::ic_sites`] when it is replaced, and by the profile).
    hits: u32,
}

const PLAIN_WRITE: u32 = 1;
const NO_SLOT: u32 = 2;

/// Read-hit, read-miss, read-uncached, write-hit, write-miss, write-uncached (see [`crate::vm::Counters::field_ic`]).
pub const IC_READ_HIT: usize = 0;
pub const IC_READ_MISS: usize = 1;
pub const IC_READ_SLOW: usize = 2;
pub const IC_WRITE_HIT: usize = 3;
pub const IC_WRITE_MISS: usize = 4;
pub const IC_WRITE_SLOW: usize = 5;

#[inline(always)]
pub(crate) fn site_key(site: &VarRef) -> usize {
    site as *const VarRef as usize
}

/// The key of dense site `site` (odd: a node address is even).
#[inline(always)]
pub(crate) fn dense_key(site: usize) -> usize {
    (site << 1) | 1
}

/// The hashed entry of a node address (the first `1 << IC_BITS` entries of the table; dense sites follow them).
#[inline(always)]
pub(crate) fn index(key: usize) -> usize {
    ((key >> 3) ^ (key >> (3 + IC_BITS as usize))) & IC_MASK
}

pub(crate) fn new_table() -> Vec<IcEntry> {
    vec![IcEntry::default(); 1 << IC_BITS]
}

impl Vm {
    /// `o.name` at the site whose `VarRef::Field` node is `key` (the hashed part of the table).
    #[inline]
    pub(crate) fn read_obj_field<H: Host>(&mut self, host: &mut H, o: ObjId, name: StrId, key: usize) -> Result<Value, Trap> {
        self.read_obj_field_at(host, o, name, key, index(key))
    }

    /// `o.name` at a dense site of the pre-decoded code (`fastcode.rs`): its own entry, never shared.
    #[inline]
    pub(crate) fn read_obj_field_site<H: Host>(&mut self, host: &mut H, o: ObjId, name: StrId, site: usize) -> Result<Value, Trap> {
        self.read_obj_field_at(host, o, name, dense_key(site), site)
    }

    #[inline(always)]
    fn read_obj_field_at<H: Host>(&mut self, host: &mut H, o: ObjId, name: StrId, key: usize, idx: usize) -> Result<Value, Trap> {
        let e = self.field_ic[idx];
        if e.key == key {
            if e.flags & NO_SLOT == 0 {
                if let Some(v) = host.slot_read(o, e.lo, e.hi, e.slot) {
                    self.counters.field_ic[IC_READ_HIT] += 1;
                    self.field_ic[idx].hits = e.hits.wrapping_add(1);
                    return Ok(v);
                }
            } else if (e.flags >> 8) < RETRY_EVERY {
                self.field_ic[idx].flags += 1 << 8;
                self.counters.field_ic[IC_READ_SLOW] += 1;
                if self.profile {
                    *self.counters.field_slow_names.entry(name).or_insert(0) += 1;
                }
                return self.read_field(host, &Value::Obj(o), name);
            }
        }
        self.counters.field_ic[IC_READ_MISS] += 1;
        if self.profile {
            self.ic_site_miss(key);
            *self.counters.field_slow_names.entry(name).or_insert(0) += 1;
        }
        let v = self.read_field(host, &Value::Obj(o), name)?;
        self.ic_fill(host, o, name, key, idx);
        Ok(v)
    }

    /// `o.name = v` at a hashed site: `None` when the cache stored it, `Some(v)` (the value back) for the name path.
    #[inline]
    pub(crate) fn write_obj_field_fast<H: Host>(&mut self, host: &mut H, o: ObjId, key: usize, v: Value) -> Option<Value> {
        self.write_obj_field_fast_in(host, o, key, index(key), v)
    }

    /// The same at a dense site.
    #[inline]
    pub(crate) fn write_obj_field_fast_at<H: Host>(&mut self, host: &mut H, o: ObjId, site: usize, v: Value) -> Option<Value> {
        self.write_obj_field_fast_in(host, o, dense_key(site), site, v)
    }

    #[inline(always)]
    fn write_obj_field_fast_in<H: Host>(&mut self, host: &mut H, o: ObjId, key: usize, idx: usize, v: Value) -> Option<Value> {
        let e = self.field_ic[idx];
        if e.key == key && e.flags & (PLAIN_WRITE | NO_SLOT) == PLAIN_WRITE {
            match host.slot_write(o, e.lo, e.hi, e.slot, v) {
                Ok(()) => {
                    self.counters.field_ic[IC_WRITE_HIT] += 1;
                    self.field_ic[idx].hits = e.hits.wrapping_add(1);
                    return None;
                }
                Err(v) => {
                    self.counters.field_ic[IC_WRITE_MISS] += 1;
                    return Some(v);
                }
            }
        }
        self.counters.field_ic[if e.key == key { IC_WRITE_SLOW } else { IC_WRITE_MISS }] += 1;
        Some(v)
    }

    /// After a write by name at a site: fill its entry for the next one.
    pub(crate) fn ic_after_slow_write<H: Host>(&mut self, host: &mut H, o: ObjId, name: StrId, key: usize, idx: usize) {
        if self.profile {
            self.ic_site_miss(key);
        }
        let e = self.field_ic[idx];
        if e.key == key && e.flags & NO_SLOT != 0 && (e.flags >> 8) < RETRY_EVERY {
            self.field_ic[idx].flags += 1 << 8;
            return;
        }
        self.ic_fill(host, o, name, key, idx);
    }

    fn ic_fill<H: Host>(&mut self, host: &mut H, o: ObjId, name: StrId, key: usize, idx: usize) {
        let mut entry = IcEntry { key, lo: 1, hi: 0, slot: 0, flags: NO_SLOT, hits: 0 };
        if self.ic_cacheable(host, o, name) {
            if let Some(fs) = host.field_slot(o, name) {
                let (mut lo, mut hi) = (fs.lo, fs.hi);
                // `/regex` objects keep their variables here: a guard that spans the regex subtree narrows to this type.
                if let Some(rk) = self.regex_ty.and_then(|r| host.type_key(r)) {
                    if lo <= rk && rk <= hi {
                        match host.type_of(o).and_then(|t| host.type_key(t)) {
                            Some(k) => (lo, hi) = (k, k),
                            None => return self.ic_store(idx, entry),
                        }
                    }
                }
                entry = IcEntry { key, lo, hi, slot: fs.slot, flags: if fs.plain_write { PLAIN_WRITE } else { 0 }, hits: 0 };
            }
        }
        self.ic_store(idx, entry);
    }

    fn ic_store(&mut self, i: usize, e: IcEntry) {
        let old = self.field_ic[i];
        if old.key != 0 && old.key != e.key {
            self.counters.field_ic_evictions += 1;
        }
        if old.key != 0 && old.hits > 0 && self.profile {
            self.counters.ic_sites.entry(old.key).or_insert((0, 0)).0 += u64::from(old.hits);
        }
        self.field_ic[i] = e;
    }

    /// Per-site (hits, misses) so far, live entries included (`BVM_PROFILE=1`; hits are kept in the entries, misses on the slow path).
    pub fn field_ic_sites(&self) -> Vec<(usize, u64, u64)> {
        let mut m = self.counters.ic_sites.clone();
        for e in self.field_ic.iter() {
            if e.key != 0 && e.hits > 0 {
                m.entry(e.key).or_insert((0, 0)).0 += u64::from(e.hits);
            }
        }
        m.into_iter().map(|(k, (h, n))| (k, h, n)).collect()
    }

    fn ic_cacheable<H: Host>(&mut self, host: &mut H, o: ObjId, name: StrId) -> bool {
        if uncached_name(&self.image, &self.static_decl_names, name) {
            return false;
        }
        if self.regexes.contains_key(&o) {
            return false;
        }
        if let (Some(r), Some(t)) = (self.regex_ty, host.type_of(o)) {
            if self.is_subtype(t, r) {
                return false;
            }
        }
        true
    }

    fn ic_site_miss(&mut self, key: usize) {
        self.counters.ic_sites.entry(key).or_insert((0, 0)).1 += 1;
    }
}

/// The names whose reads and writes never take a cached slot, for any receiver: `vars` and `parent_type` (computed), and a
/// name some type declares `var/global` (one value, not a slot). `static_names` is [`static_decl_names`]. The field cache's
/// rule (`ic_cacheable`) and the generator's direct sites (`aot::Layout::direct`) both ask this one function.
pub(crate) fn uncached_name(image: &ProgramImage, static_names: &[bool], name: StrId) -> bool {
    if static_names.get(name.index()).copied().unwrap_or(false) {
        return true;
    }
    let text = image.string(name);
    text == b"vars" || text == b"parent_type"
}

/// Which name ids some type declares `var/global` (indexed by name id).
pub(crate) fn static_decl_names(image: &ProgramImage) -> Vec<bool> {
    let mut out = Vec::new();
    for t in &image.types {
        for d in &t.var_decls {
            if d.flags & 1 != 0 {
                let i = d.name.index();
                if out.len() <= i {
                    out.resize(i + 1, false);
                }
                out[i] = true;
            }
        }
    }
    out
}
