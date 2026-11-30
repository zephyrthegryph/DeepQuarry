//! In-place resource-table renumbering for incremental output. Resource indexes follow the sorted content keys of the
//! resources (`dm_link` numbers the resource table in key order), so a resource whose file content changed takes another
//! index and every resource between its old and new index moves by one. A patch renumbers every resource reference instead
//! of recomposing the world: typed values in code, class value lists and Variables records, the class icon, the world's
//! client script files and skin. List rows are rewritten in place, so a row shared between a code role and a value-list
//! role is refused (the two decode differently).
use super::*;
use crate::bytecode::{self, Operand};
use crate::operands::{Value, ValueKind};

fn mapped(map: &[u32], id: u32) -> u32 {
    if id == NONE {
        NONE
    } else {
        map.get(id as usize).copied().unwrap_or(id)
    }
}
fn value(map: &[u32], v: &Value) -> Value {
    if v.kind() != ValueKind::Resource {
        return *v;
    }
    let id = mapped(map, v.id());
    Value {
        tag_word: (v.tag_word & !0xff00) | ((id >> 8) & 0xff00),
        data_word: (v.data_word & !0xffff) | (id & 0xffff),
        extra_word: v.extra_word,
    }
}
fn invalid(reason: &str) -> io::Error {
    io::Error::new(ErrorKind::InvalidData, reason.to_string())
}
fn code(map: &[u32], words: &[u32]) -> io::Result<Vec<u32>> {
    let instructions = bytecode::decode(words).map_err(|e| invalid(&e.reason))?;
    let mut out = Vec::with_capacity(words.len());
    for instruction in &instructions {
        let operands = instruction.typed_operands().map_err(|e| invalid(&e.reason))?;
        out.push(instruction.opcode);
        for operand in operands {
            match operand {
                Operand::Word(x) => out.push(x),
                Operand::Value(v) => out.extend(value(map, &v).encode()),
                Operand::Variable(v) => out.extend(v.encode()),
                Operand::Switch { cases, default } => {
                    out.push(cases.len() as u32);
                    for (v, target) in cases {
                        out.extend(value(map, &v).encode());
                        out.push(target);
                    }
                    out.push(default);
                }
                Operand::PickSwitch { cases, default } => {
                    out.push(cases.len() as u32);
                    for (p, target) in cases {
                        out.push(p);
                        out.push(target);
                    }
                    out.push(default);
                }
                Operand::RangeSwitch { ranges, exact, default } => {
                    out.push(ranges.len() as u32);
                    for (a, b, target) in ranges {
                        out.extend(value(map, &a).encode());
                        out.extend(value(map, &b).encode());
                        out.push(target);
                    }
                    out.push(exact.len() as u32);
                    for (v, target) in exact {
                        out.extend(value(map, &v).encode());
                        out.push(target);
                    }
                    out.push(default);
                }
                Operand::PickProb(targets) => {
                    out.push(targets.len() as u32);
                    out.extend(targets);
                }
            }
        }
    }
    if out.len() != words.len() {
        return Err(invalid("re-encoded code changed length"));
    }
    Ok(out)
}
/// (name or variable id, value) pairs.
fn values_list(map: &[u32], words: &[u32]) -> io::Result<Vec<u32>> {
    let mut out = Vec::with_capacity(words.len());
    let mut at = 0;
    while at < words.len() {
        out.push(words[at]);
        at += 1;
        let (v, used) = Value::decode(&words[at..]).map_err(|e| invalid(&e.reason))?;
        out.extend(value(map, &v).encode());
        at += used;
    }
    Ok(out)
}

/// Whether `words` reads as a whole (string id, value) list with a resource among its values.
fn names_resources(words: &[u32], strings: usize) -> bool {
    let mut at = 0;
    let mut resource = false;
    while at < words.len() {
        if words[at] as usize >= strings {
            return false;
        }
        at += 1;
        let Ok((v, used)) = Value::decode(&words[at..]) else {
            return false;
        };
        if matches!(v.kind(), ValueKind::Other(_)) {
            return false;
        }
        resource |= v.kind() == ValueKind::Resource;
        at += used;
    }
    resource
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    Code,
    Values,
    Other,
}

impl Dmb {
    /// Renumber the resource table by `map` (`map[old] = new`, a permutation of `0..resources.len()`), moving the table's
    /// rows and every resource reference with it. Errors leave `self` unchanged only up to the role check; callers discard
    /// the model on error.
    pub fn remap_resources(&mut self, map: &[u32]) -> io::Result<()> {
        if map.len() != self.resources.len() {
            return Err(invalid("resource map length"));
        }
        let mut seen = vec![false; map.len()];
        for &new in map {
            let slot = seen.get_mut(new as usize).ok_or_else(|| invalid("resource map range"))?;
            if std::mem::replace(slot, true) {
                return Err(invalid("resource map is not a permutation"));
            }
        }
        let mut roles: HashMap<u32, Role> = HashMap::new();
        let mut claim = |id: u32, role: Role| -> io::Result<()> {
            if id == NONE {
                return Ok(());
            }
            match roles.insert(id, role) {
                Some(previous) if previous != role => Err(invalid("list row shared between code and value roles")),
                _ => Ok(()),
            }
        };
        for class in &self.classes {
            claim(class.verb_list_id(), Role::Other)?;
            claim(class.proc_list_id(), Role::Other)?;
            claim(class.initialized_variable_list_id(), Role::Values)?;
            claim(class.overriding_variable_list_id(), Role::Values)?;
            claim(class.defining_variable_list_id(), Role::Other)?;
        }
        for (index, proc_) in self.procs.iter().enumerate() {
            if self.is_reserved_proc_slot(index) {
                continue;
            }
            let [code, locals, args] = proc_.code_locals_args;
            claim(code, Role::Code)?;
            claim(locals, Role::Other)?;
            claim(args, Role::Other)?;
        }
        claim(self.world.ids[3], Role::Other)?;
        claim(self.variable_footer, Role::Other)?;
        for cell in &self.grid {
            claim(cell.contents, Role::Other)?;
        }
        // A row nothing references is dead data, but a fresh build writes it with the current indexes: one that reads as a
        // value list naming resources (an override list a class no longer points at) is renumbered like a live one.
        let strings = self.strings.len();
        let dead_values: Vec<u32> = (0..self.lists.len() as u32)
            .filter(|id| *id != NONE && !roles.contains_key(id))
            .filter(|id| self.lists.get(*id as usize).is_some_and(|words| names_resources(words, strings)))
            .collect();
        for id in dead_values {
            roles.insert(id, Role::Values);
        }
        // Rewrite rows (each once) on up to 8 threads, then write the changed ones back in row order.
        let mut rows: Vec<(u32, Role)> = roles.into_iter().filter(|(_, role)| *role != Role::Other).collect();
        rows.sort_unstable_by_key(|(id, _)| *id);
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).clamp(1, 8);
        let chunk = rows.len().div_ceil(threads).max(1);
        let lists = &self.lists;
        let rewritten: Vec<io::Result<Vec<(u32, Vec<u32>)>>> = std::thread::scope(|scope| {
            let handles: Vec<_> = rows
                .chunks(chunk)
                .map(|part| {
                    scope.spawn(move || {
                        let mut changed = Vec::new();
                        for &(id, role) in part {
                            let Some(words) = lists.get(id as usize) else {
                                continue;
                            };
                            let rewritten = match role {
                                Role::Code => code(map, words)?,
                                Role::Values => values_list(map, words)?,
                                Role::Other => continue,
                            };
                            if &rewritten != words {
                                changed.push((id, rewritten));
                            }
                        }
                        Ok(changed)
                    })
                })
                .collect();
            handles
                .into_iter()
                .map(|handle| handle.join().unwrap_or_else(|_| Err(invalid("resource remap worker panicked"))))
                .collect()
        });
        for part in rewritten {
            for (id, words) in part? {
                *self.lists.get_mut(id as usize).expect("listed row") = words;
            }
        }
        for class in &mut self.classes {
            class.initial_ids[4] = mapped(map, class.initial_ids[4]);
        }
        for v in &mut self.variables {
            if ValueKind::from_tag(v.kind) == ValueKind::Resource {
                v.value = mapped(map, v.value);
            }
        }
        for id in &mut self.world.client_script_files {
            *id = mapped(map, *id);
        }
        self.world.hub_channel_skin[2] = mapped(map, self.world.hub_channel_skin[2]);
        let mut resources = self.resources.clone();
        for (old, resource) in self.resources.drain(..).enumerate() {
            resources[map[old] as usize] = resource;
        }
        self.resources = resources;
        Ok(())
    }
}
