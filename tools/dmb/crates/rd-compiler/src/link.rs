use super::{
    lower::{Function, Import},
    Result,
};
use rustydream_image::*;
use foldhash::{HashMap, HashMapExt, HashSet, HashSetExt};

use std::sync::{Arc, Weak};

// A published image pins its own bindings. The same symbolic procedure
// can have several simultaneously valid operand vectors across worktrees.
pub struct Bound {
    pub(super) answers: Vec<Operand>,
    code: ProcCode,
}
impl Bound {
    pub(super) fn relocate(&self, f: &Function) -> Arc<Self> {
        bind(f, self.answers.clone(), &mut 0)
    }
    pub(super) fn code(&self) -> ProcCode {
        self.code.clone()
    }
}
fn bind(function: &Function, answers: Vec<Operand>, reused: &mut usize) -> Arc<Bound> {
    let mut live = function.linked.lock().unwrap();
    live.retain(|weak| weak.strong_count() > 0);
    if let Some(found) = live
        .iter()
        .filter_map(Weak::upgrade)
        .find(|b| b.answers == answers)
    {
        *reused += 1;
        return found;
    }
    // Allocate the final operand capacity on first copy. In particular,
    // calls carry a literal argument count before their callee is bound.
    let mut sites = function.imports.iter().peekable();
    let mut code: Vec<_> = function.code.iter().enumerate().map(|(i, op)| {
        let mut extra = 0;
        while sites.next_if(|(at,_)| *at == i).is_some() { extra += 1; }
        let mut operands = Vec::with_capacity(op.operands.len() + extra);
        operands.extend_from_slice(&op.operands);
        Insn { opcode: op.opcode, operands }
    }).collect();
    for ((at, _), operand) in function.imports.iter().zip(&answers) {
        let instruction = &mut code[*at];
        if instruction.opcode == 2 {
            instruction.operands.insert(0, operand.clone())
        } else if instruction.opcode == 0x30 && matches!(operand, Operand::Var(_)) {
            instruction.opcode = 0x29;
            instruction.operands.insert(0, operand.clone());
        } else if instruction.opcode == 0x30
            && matches!(instruction.operands.as_slice(), [Operand::Word(0xffff)])
        {
            // The VM recognizes a named-argument package by the consuming
            // instruction. CallGlob takes a literal count, never a list.
            instruction.opcode = 0xcd;
            instruction.operands[0] = operand.clone();
        } else {
            instruction.operands.push(operand.clone())
        }
    }
    let binding = Arc::new(Bound {
        answers,
        code: code.into(),
    });
    live.push(Arc::downgrade(&binding));
    binding
}

fn bind_batch(rows: Vec<(&Function, Vec<Operand>, Option<&Arc<Bound>>)>) -> (Vec<Arc<Bound>>, usize) {
    let mut hits = 0;
    let bindings = rows.into_iter().map(|(function, answers, retained)| {
        if let Some(bound) = retained {
            hits += 1;
            bound.clone()
        } else {
            bind(function, answers, &mut hits)
        }
    }).collect();
    (bindings, hits)
}

pub fn image(
    mut schema: super::schema::Schema,
    defs: &[(Option<TypeId>, &Function)],
    previous: Option<&super::Build>,
    mut slots: Vec<usize>,
) -> Result<(ProgramImage, Vec<Arc<Bound>>, usize)> {

    let mut image = ProgramImage {
        version: IMAGE_VERSION,
        ..Default::default()
    };
    image.header.flags = schema.header_flags;
    image.map = std::mem::take(&mut schema.map);
    image.instances = std::mem::take(&mut schema.instances);
    image.world = std::mem::take(&mut schema.world);
    image.world.skin = schema.skin;
    image.world.savefile_byond_version = schema.savefile_version;
    let mut static_bases = Vec::with_capacity(defs.len());
    let mut procs = HashMap::with_capacity(defs.len());
    let mut reopened = vec![false; schema.types.len()];
    let mut method_names = HashSet::new();
    for (i, (owner, f)) in defs.iter().enumerate() {
        static_bases.push(schema.globals.len());
        for (slot, (name, init)) in f.statics.iter().enumerate() {
            let id = GlobalId(
                schema
                    .globals
                    .len()
                    .try_into()
                    .map_err(|_| "too many statics")?,
            );
            let default = if let Some(expr) = init {
                let before = schema.startup.imports.len();
                schema
                    .startup
                    .init_static(expr, id, &f.static_types[slot])?;
                for (_, import) in &mut schema.startup.imports[before..] {
                    if let Import::Field(key) = import {
                        if let Some(prev) = f.statics[..slot].iter().rposition(|(n, _)| n == key) {
                            *import = Import::Cell(GlobalId((static_bases[i] + prev) as u32));
                        } else if let Some(t) = owner {
                            if let Some(cell) = schema
                                .type_statics
                                .get(&(*t, schema.strings.intern(key.as_bytes())))
                            {
                                *import = Import::Cell(*cell);
                            }
                        }
                    }
                }
                schema.schedule.write(
                    schema.schedule.jobs[i],
                    true,
                    name,
                    &f.static_types[slot],
                    &schema.startup,
                );
                Const::Hidden(id.0)
            } else {
                Const::Null
            };
            schema.globals.push(GlobalDef {
                name: schema.strings.intern(name.as_bytes()),
                flags: 0,
                default,
            });
        }
        let id = ProcId(i as u32);
        if procs.insert((*owner, &f.name), id).is_some() {
            if let Some(ty) = owner {
                reopened[ty.index()] = true;
            } else {
                return Err(format!("duplicate procedure {}", f.name));
            }
        }
        if owner.is_some() {
            method_names.insert(f.name.as_str());
        }
        match owner {
            Some(ty) if f.is_verb => schema.types[ty.index()].verbs.push(id),
            Some(ty) => schema.types[ty.index()].procs.push(id),
            None => image.world.global_procs.push(id),
        }
    }
    // RustyDream follows the next matching entry for ..() on a reopened type.
    // Preserve unrelated declaration order while putting each newest body first.
    for (ty, has_override) in schema.types.iter_mut().zip(reopened) {
        if !has_override {
            continue;
        }
        for ids in [&mut ty.procs, &mut ty.verbs] {
            let mut positions: HashMap<&str, Vec<usize>> = HashMap::new();
            for (pos, id) in ids.iter().enumerate() {
                positions
                    .entry(&defs[id.index()].1.name)
                    .or_default()
                    .push(pos);
            }
            for slots in positions.values() {
                for i in 0..slots.len() / 2 {
                    ids.swap(slots[i], slots[slots.len() - 1 - i]);
                }
            }
        }
    }
    // world is the VM's singleton receiver. World methods keep their
    // qualified paths and override order but dispatch from the world list.
    let world = schema.paths.get("/world").copied();
    if let Some(id) = world {
        let ty = &mut schema.types[id.index()];
        image.world.global_procs.append(&mut ty.procs);
        image.world.global_procs.append(&mut ty.verbs);
    }
    let mut misses = std::collections::BTreeMap::new();
    let mut type_names = vec![""; schema.types.len()];
    for (name, id) in &schema.paths {
        type_names[id.index()] = name.as_str();
    }
    let mut strings = std::mem::take(&mut schema.strings);
    strings.reserve(defs.len() * 2);

    schema.schedule.apply(&mut schema.startup)?;
    let mut generated = Vec::new();
    if !schema.startup.code.is_empty() {
        generated.push((None, std::mem::take(&mut schema.startup)))
    }
    generated.extend(
        std::mem::take(&mut schema.paths_for_init)
            .into_iter()
            .map(|(ty, f)| (Some(ty), f)),
    );
    let first_placement = defs.len() + generated.len();
    for (id, f) in std::mem::take(&mut schema.placements) {
        image.instances[id.index()].init = Some(ProcId((defs.len() + generated.len()) as u32));
        generated.push((Some(image.instances[id.index()].ty), f));
    }
    let mut helpers = HashMap::new();
    for (idx, (owner, f)) in defs.iter().enumerate() {
        for (param, raw) in &f.helpers {
            let id = ProcId((defs.len() + generated.len()) as u32);
            helpers.insert((idx, *param), id);
            generated.push((*owner, f.parameter_helper(raw)?))
        }
    }
    let mut prototypes = HashMap::new();
    let mut next = 0;
    while next < defs.len() + generated.len() {
        let f = if next < defs.len() {
            defs[next].1
        } else {
            &generated[next - defs.len()].1
        };
        let mut extra = Vec::new();
        for (offset, import) in &f.imports {
            if let Import::Prototype(path, fields) = import {
                let ty = *schema
                    .paths
                    .get(path)
                    .ok_or_else(|| format!("unknown prototype {path}"))?;
                let kind = match path.split('/').nth(1) {
                    Some("mob") => 8,
                    Some("obj") => 9,
                    Some("turf" | "atom") => 10,
                    Some("area") => 11,
                    _ => 32,
                };
                let mut init = Function::default();
                for (name, expr) in fields {
                    init.init_field(expr, strings.intern(name.as_bytes()))?
                }
                let index = InstId(image.instances.len() as u32);
                let id = ProcId((defs.len() + generated.len() + extra.len()) as u32);
                image.instances.push(Instance {
                    kind,
                    ty,
                    init: Some(id),
                });
                prototypes.insert((next, *offset), index);
                extra.push((Some(ty), init));
            }
        }
        generated.extend(extra);
        next += 1;
    }
    for (_, init) in &mut generated {
        init.finish()
    }
    // Keep name resolution in declaration order. Translate only the
    // executable edges, after dispatch and overload precedence are final.
    if !slots.is_empty() {
        if slots.len() != defs.len() { return Err("invalid procedure slot count".into()); }
        let size = (defs.len()+generated.len()).max(1 + slots.iter().copied().max().unwrap());
        let mut occupied = vec![false; size];
        for &i in &slots {
            if std::mem::replace(&mut occupied[i], true) { return Err("duplicate procedure slot".into()); }
        }
        slots.extend((0..size).filter(|&i| !occupied[i]).take(generated.len()));
    }
    let physical = |id: ProcId| slots.get(id.index()).map_or(id, |&slot| ProcId(slot as u32));
    if !slots.is_empty() {
        for id in &mut image.world.global_procs { *id = physical(*id); }
        for ty in &mut schema.types {
            for id in ty.procs.iter_mut().chain(&mut ty.verbs) { *id = physical(*id); }
        }
        for instance in &mut image.instances { instance.init = instance.init.map(physical); }
    }
    // The graph is sealed here. Cache both successful ancestor lookups
    // and misses (global bindings) for the duration of this layout only.
    let mut resolved_fields = HashMap::new();
    let mut dispatch = HashMap::new();
    // Built-in membership depends on the spelling and type family only.
    // Avoid repeating path parsing and binary searches at every ancestor.
    let plain: Vec<_> = type_names.iter().map(|name| dm_ir::builtin_names::is_plain_datum_path(name)).collect();
    let mut builtins = HashMap::new();
    let mut global_only = HashSet::new();
    for (owner, name) in procs.keys() {
        if owner.is_none() && !method_names.contains(name.as_str()) && !dm_ir::builtin_names::is_builtin_proc(name) {
            global_only.insert(name.as_str());
        }
    }
    drop(method_names);
    image.procs.reserve(defs.len() + generated.len());
    // Declaration order determines string and procedure IDs. Once a batch
    // has its answers, relocate it concurrently with resolving later batches.
    const BATCH: usize = 256;
    let mut completed: Vec<_> = (0..(defs.len()+generated.len()).div_ceil(BATCH))
        .map(|_| (Vec::new(), 0usize)).collect();
    rayon::in_place_scope(|scope| -> Result<()> {
        let mut pending = Vec::with_capacity(BATCH);
        let mut slots = completed.iter_mut();
        for (idx, (owner, f)) in defs
            .iter()
            .copied()
            .chain(generated.iter().map(|(o, f)| (*o, f)))
            .enumerate()
        {
            let auto = idx >= defs.len();
            if auto && idx < first_placement {
                let id = physical(ProcId(idx.try_into().map_err(|_| "too many procedures")?));
                if let Some(ty) = owner {
                    schema.types[ty.index()].initializer = Some(id)
                } else {
                    image.world.global_init = Some(id)
                }
            }

            // An identical symbolic function can retain its relocation until
            // the first changed answer, even when the layout has changed.
            let mut retained = previous.and_then(|old| {
                let prior = old.functions.get(idx)?.result.get()?.as_ref().ok()?;
                std::ptr::eq(f, prior).then(|| &old._bindings[idx])
            });
            let mut answers = if retained.is_some() { Vec::new() } else { Vec::with_capacity(f.imports.len()) };
            let mut failed = false;
            for (ordinal, (at, import)) in f.imports.iter().enumerate() {
                let answer = (|| -> Result<Operand> {
                    let (import, meta) = match import {
                        Import::Meta(inner, saved) => (inner.as_ref(), Some(*saved)),
                        _ => (import, None),
                    };
                    let operand = match import {
                        Import::Meta(..) => unreachable!(),
                        Import::Inferred(steps) => {
                            let mut receiver = owner;
                            let mut path = "";
                            for (i, step) in steps.iter().enumerate() {
                                if let Some(call) = step.strip_suffix("()") {
                                    let key = call.to_owned();
                                    loop {
                                        if let Some(id) = procs.get(&(receiver, &key)) {
                                            path =
                                                defs[id.index()].1.return_type.as_deref().ok_or_else(
                                                    || format!("missing return type {call}"),
                                                )?;
                                            break;
                                        }
                                        receiver = match receiver {
                                            Some(t) => schema.types[t.index()].parent,
                                            None => return Err(format!("cannot infer {steps:?}")),
                                        };
                                    }
                                } else if i == 0 && step.starts_with('/') {
                                    path = step;
                                } else if i == 0 && step == "src" {
                                    path = owner.map(|id| type_names[id.index()]).unwrap_or("");
                                } else if i == 0 && step == "global" {
                                    receiver = None;
                                    continue;
                                } else {
                                    let id = strings.intern(step.as_bytes());
                                    loop {
                                        if let Some(p) = schema.annotations.get(&(receiver, id)) {
                                            path = p.as_str();
                                            break;
                                        }
                                        receiver = match receiver {
                                            Some(t) => schema.types[t.index()].parent,
                                            None => return Err(format!("cannot infer {steps:?}")),
                                        };
                                    }
                                }
                                if i + 1 != steps.len() {
                                    receiver = Some(
                                        *schema
                                            .paths
                                            .get(path)
                                            .ok_or_else(|| format!("missing receiver type {path}"))?,
                                    );
                                }
                            }
                            Operand::Value(Value::new(type_value(path, &schema.paths)?))
                        }

                        Import::Prototype(..) => {
                            Operand::Value(Value::new(Const::Instance(prototypes[&(idx, *at)])))
                        }
                        Import::Cell(id) => Operand::Var(VarRef::Global(*id)),
                        Import::Static(slot) => {
                            Operand::Var(VarRef::Global(GlobalId((static_bases[idx] + slot) as u32)))
                        }
                        Import::Resource(path) => Operand::Value(Value::new(Const::Resource(
                            *schema
                                .aliases
                                .get(path)
                                .ok_or_else(|| format!("unresolved asset {path}"))?,
                        ))),
                        Import::GlobalProc(name) => Operand::Proc(
                            *procs
                                .get(&(None, name))
                                .ok_or_else(|| format!("unknown global proc {name}"))?,
                        ),
                        Import::Global(name) => {
                            let key = strings.intern(name.as_bytes());
                            Operand::Var(VarRef::Global(
                                *schema
                                    .global_ids
                                    .get(&key)
                                    .ok_or_else(|| format!("unknown global {name}"))?,
                            ))
                        }
                        Import::Path(path) => {
                            let v = if let Some(base) = path
                                .strip_suffix("/proc")
                                .or_else(|| path.strip_suffix("/verb"))
                            {
                                if !base.is_empty() && !schema.paths.contains_key(base) {
                                    return Err(format!("missing namespace owner {base}"));
                                }
                                Const::Str(strings.intern(path.as_bytes()))
                            } else if let Some((base, method)) =
                                ["/proc/", ".proc/", "/verb/", ".verb/"]
                                    .iter()
                                    .find_map(|sep| path.rsplit_once(sep))
                            {
                                let mut cursor = if base.is_empty() {
                                    None
                                } else {
                                    Some(
                                        *schema
                                            .paths
                                            .get(base)
                                            .ok_or_else(|| format!("unresolved type {base}"))?,
                                    )
                                };
                                let key = method.to_owned();
                                loop {
                                    if let Some(id) = procs.get(&(cursor, &key)) {
                                        break Const::Proc(*id);
                                    }
                                    cursor = Some(
                                        cursor
                                            .and_then(|t| schema.types[t.index()].parent)
                                            .ok_or_else(|| format!("unresolved proc path {path}"))?,
                                    );
                                }
                            } else {
                                type_value(path, &schema.paths)?
                            };
                            Operand::Value(Value::new(v))
                        }
                        Import::Initial(name) => Operand::Var(VarRef::Initial(Box::new(
                            VarRef::Field(strings.intern(name.as_bytes())),
                        ))),
                        Import::Member(name) => {
                            Operand::Var(VarRef::Field(strings.intern(name.as_bytes())))
                        }
                        Import::Method(name) => {
                            Operand::Var(VarRef::DynamicProc(strings.intern(name.as_bytes())))
                        }
                        Import::Function(name) => {
                            let is_method = !global_only.contains(name.as_str())
                                && *dispatch.entry((owner, name.as_str())).or_insert_with(|| {
                                    let mut receiver = owner;
                                    while let Some(ty) = receiver {
                                        if procs.contains_key(&(Some(ty), name))
                                            || (matches!(type_names[ty.index()], "/icon" | "/matrix")
                                                && dm_ir::builtin_names::is_builtin_proc(name))
                                        {
                                            return true;
                                        }
                                        receiver = schema.types[ty.index()].parent;
                                    }
                                    false
                                });
                            if is_method {
                                Operand::Var(VarRef::SetCache(
                                    Box::new(VarRef::Src),
                                    Box::new(VarRef::DynamicProc(strings.intern(name.as_bytes()))),
                                ))
                            } else {
                                Operand::Proc(
                                    *procs
                                        .get(&(None, name))
                                        .ok_or_else(|| format!("{}: unresolved call {name}", f.name))?,
                                )
                            }
                        }
                        Import::Field(name) => {
                            let key = strings.intern(name.as_bytes());
                            let cursor = *resolved_fields.entry((owner, key)).or_insert_with(|| {
                                let builtin = builtins.entry(key).or_insert_with(|| [
                                    dm_ir::builtin_names::is_builtin_var_in(false, name),
                                    dm_ir::builtin_names::is_builtin_var_in(true, name),
                                ]);
                                let mut cursor = owner;
                                while let Some(ty) = cursor {
                                    let info = &schema.types[ty.index()];
                                    if (type_names[ty.index()] == "/matrix"
                                        && matches!(name.as_str(), "a" | "b" | "c" | "d" | "e" | "f"))
                                        || schema.field_slots.contains_key(&(ty, key))
                                        || builtin[usize::from(plain[ty.index()])]
                                    {
                                        break;
                                    }
                                    cursor = info.parent;
                                }
                                cursor
                            });
                            if let Some(id) = cursor.and_then(|ty| schema.type_statics.get(&(ty, key)))
                            {
                                Operand::Var(VarRef::Global(*id))
                            } else if cursor.is_some() {
                                Operand::Var(VarRef::SetCache(
                                    Box::new(VarRef::Src),
                                    Box::new(VarRef::Field(key)),
                                ))
                            } else if let Some(id) = schema.global_ids.get(&key) {
                                Operand::Var(VarRef::Global(*id))
                            } else {
                                return Err(format!("{}: unknown binding {name}", f.name));
                            }
                        }
                        Import::Template(bytes) => Operand::Str(strings.intern(bytes)),
                        Import::Text(text) => {
                            Operand::Value(Value::new(Const::Str(strings.intern(text))))
                        }
                    };
                    let mut operand = operand;
                    match &mut operand {
                        Operand::Proc(id) | Operand::Value(Value { constant: Const::Proc(id), .. }) => *id = physical(*id),
                        _ => {}
                    }
                    if let Some(saved) = meta {
                        let Operand::Var(v) = operand else {
                            return Err("expected variable".into());
                        };
                        Ok(Operand::Var(if saved {
                            VarRef::IsSaved(Box::new(v))
                        } else {
                            VarRef::Initial(Box::new(v))
                        }))
                    } else {
                        Ok(operand)
                    }
                })();
                match answer {
                    Ok(x) => {
                        if let Some(bound) = retained {
                            if bound.answers[ordinal] == x {
                                continue;
                            }
                            answers.reserve(f.imports.len());
                            answers.extend_from_slice(&bound.answers[..ordinal]);
                            retained = None;
                        }
                        answers.push(x);
                    }
                    Err(error) => {
                        failed = true;
                        let key = error
                            .strip_prefix(&format!("{}: ", f.name))
                            .unwrap_or(&error)
                            .to_string();
                        let row = misses.entry(key).or_insert((0usize, f.name.clone()));
                        row.0 += 1;
                    }
                }
            }
            if failed || (retained.is_none() && answers.len() != f.imports.len()) {
                continue;
            }
            pending.push((f, answers, retained));
            if pending.len() == BATCH {
                let slot = slots.next().expect("procedure batch");
                let rows = std::mem::replace(&mut pending, Vec::with_capacity(BATCH));
                scope.spawn(move |_| *slot = bind_batch(rows));
            }
            image.procs.push(header(f, owner, world, auto,
                owner.map(|id| type_names[id.index()]).unwrap_or(""),
                &mut strings, |i| helpers.get(&(idx, i)).copied().map(physical)));
        }
        if !pending.is_empty() {
            *slots.next().expect("partial procedure batch") = bind_batch(pending);
        }
        Ok(())
    })?;
    if !misses.is_empty() {
        let mut errors: Vec<_> = misses.into_iter().collect();
        errors.sort_by_key(|(_, (n, _))| std::cmp::Reverse(*n));
        let mut details = Vec::new();
        for (msg, (n, name)) in &errors {
            let line = format!("{n} x {msg} in {name}");
            if std::env::var_os("RD_AUDIT_SITES").is_some() {
                eprintln!("binding {line}");
            }
            if details.len() < 20 {
                details.push(line);
            }
        }
        return Err(format!(
            "{} distinct link errors\n{}",
            errors.len(),
            details.join("\n")
        ));
    }
    let mut bindings = Vec::with_capacity(image.procs.len());
    let mut reused = 0;
    for (rows, hits) in completed {
        reused += hits;
        for bound in rows {
            image.procs[bindings.len()].code = bound.code();
            bindings.push(bound);
        }
    }
    debug_assert_eq!(bindings.len(), image.procs.len());
    if !slots.is_empty() {
        let mut ordered: Vec<Option<ProcDef>> = (0..=slots.iter().copied().max().unwrap()).map(|_| None).collect();
        for (index,row) in slots.into_iter().zip(image.procs) {
            ordered[index] = Some(row);
        }
        // Unreferenced holes left by a deletion are inert, with no path
        // or dispatch registration. Future additions can reuse these IDs.
        image.procs = ordered.into_iter().map(|row| row.unwrap_or_else(|| {
            let mut stub = Function::default();
            stub.finish();
            let mut row = header(&stub, None, None, true, "", &mut strings, |_| None);
            row.code = stub.code.into();
            row
        })).collect();
    }
    image.types = schema.types;
    image.globals = schema.globals;
    image.strings = strings.finish();
    Ok((image, bindings, reused))
}

pub(super) fn type_value(path: &str, paths: &HashMap<String, TypeId>) -> Result<Const> {
    match path {
        "/list" => return Ok(Const::Primitive(40)),
        p if p.starts_with("/list/") => return Ok(Const::Primitive(40)),
        "/savefile" => return Ok(Const::Primitive(36)),
        "/file" => return Ok(Const::Primitive(39)),
        _ => {}
    }
    let ty = *paths
        .get(path)
        .ok_or_else(|| format!("unresolved type {path}"))?;
    let tag = match path.split('/').nth(1) {
        Some("mob") => 8,
        Some("obj") => 9,
        Some("atom") if path.starts_with("/atom/movable") => 9,
        Some("atom" | "turf") => 10,
        Some("area") => 11,
        Some("image") => 63,
        Some("alist" | "vector" | "callee") => 89,
        _ => 32,
    };
    Ok(Const::Type { tag, ty })
}

/// Recover previously resolved imports from one verified procedure, without
/// pinning all the linked instructions in every configuration. Replaying the
/// original binding is mandatory. Unsupported encodings take the full linker.
pub(super) fn rebind(old: &Function, new: &Function, code: &ProcCode) -> Option<ProcCode> {
    let mut scratch = code.to_vec();
    let mut answers = Vec::with_capacity(old.imports.len());
    for (at, _) in old.imports.iter().rev() {
        let ins = scratch.get_mut(*at)?;
        let template = old.code.get(*at)?;
        let arg = match (template.opcode, ins.opcode) {
            (2, _) | (0x30, 0x29) if !ins.operands.is_empty() => ins.operands.remove(0),
            (0x30, 0xcd) => ins.operands.first()?.clone(),
            _ => ins.operands.pop()?,
        };
        answers.push(arg);
    }
    answers.reverse();
    let previous = bind(old, answers, &mut 0);
    (previous.code == *code).then(|| previous.relocate(new).code())
}


fn header(f: &Function, owner: Option<TypeId>, world: Option<TypeId>, auto: bool,
          parent: &str, strings: &mut StringInterner, helper: impl Fn(usize) -> Option<ProcId>) -> ProcDef {
    ProcDef {
                owner: if auto {
                    ProcOwner::Generated
                } else {
                    owner
                        .filter(|&id| Some(id) != world)
                        .map_or(ProcOwner::Global, ProcOwner::Type)
                },
                is_verb: f.is_verb,
                path: if auto {
                    None
                } else {

                    let mut path = Vec::with_capacity(parent.len() + 6 + f.name.len());
                    path.extend_from_slice(parent.as_bytes());
                    path.extend_from_slice(if f.is_verb { b"/verb/" } else { b"/proc/" });
                    path.extend_from_slice(f.name.as_bytes());
                    Some(strings.intern_owned(path))
                },
                name: (!auto)
                    .then(|| strings.intern(f.display.as_deref().unwrap_or(f.name.as_bytes()))),
                desc: f.desc.as_deref().map(|s| strings.intern(s)),
                category: f.category.as_deref().map(|s| strings.intern(s)),
                src_kind: f.src_mode.0,
                src_param: f.src_mode.1,
                flags_compact: 0,
                flags_extended: Some((if auto { 4 } else { f.attributes }, 0)),
                params: f
                    .args
                    .iter()
                    .zip(&f.flags)
                    .enumerate()
                    .map(|(i, (n, &flags))| ParamDef {
                        name: strings.intern(n.as_bytes()),
                        default: Const::Null,
                        type_flags: flags,
                        value_source: f.sources[i],
                        source_proc: helper(i),
                    })
                    .collect(),
                locals: f
                    .locals
                    .iter()
                    .map(|n| LocalDef {
                        name: strings.intern(n.as_bytes()),
                        default: Const::Null,
                    })
                    .collect(),
                source: None,
                code: ProcCode::default(),
            }
}

// Only imports whose resolution is independent of a rebuilt schema can
// enter a delta. Unknown imports force normal validation and a complete link.
pub(super) fn independent(
    f: &Function, parent: &str, owner: Option<TypeId>, strings: &mut StringInterner,
    globals: &std::collections::HashMap<String, ProcId>,
) -> Option<ProcDef> {
    if !f.statics.is_empty() || !f.helpers.is_empty() { return None; }
    let mut answers = Vec::with_capacity(f.imports.len());
    for (_, import) in &f.imports {
        answers.push(match import {
            Import::GlobalProc(name) => Operand::Proc(*globals.get(name)?),
            Import::Function(name) if owner.is_none() => Operand::Proc(*globals.get(name)?),
            Import::Initial(name) => Operand::Var(VarRef::Initial(Box::new(VarRef::Field(strings.intern(name.as_bytes()))))),
            Import::Member(name) => Operand::Var(VarRef::Field(strings.intern(name.as_bytes()))),
            Import::Method(name) => Operand::Var(VarRef::DynamicProc(strings.intern(name.as_bytes()))),
            Import::Template(bytes) => Operand::Str(strings.intern(bytes)),
            Import::Text(bytes) => Operand::Value(Value::new(Const::Str(strings.intern(bytes)))),
            _ => return None,
        });
    }
    let mut row = header(f, owner, None, false, parent, strings, |_| None);
    row.code = bind(f, answers, &mut 0).code();
    Some(row)
}
