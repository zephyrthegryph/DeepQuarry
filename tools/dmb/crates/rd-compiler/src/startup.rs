//! Adapt native declaration and relocation records to the shared startup walk.
//! Stable storage slots are independent of execution order.
use super::{
    lower::{Function, Import},
    Result,
};
use dm_ir::{
    startup_order::{self, EventKind, OrderEvent, OrderWrite, Ref},
    SymbolId, SymbolTable,
};
use rustydream_image::{Operand, VarRef};
#[derive(Default)]
pub(super) struct Startup {
    symbols: SymbolTable,
    events: Vec<OrderEvent>,
    writes: Vec<OrderWrite>,
    spans: Vec<(usize, usize)>,
    pub jobs: Vec<u32>,
}
impl Startup {
    pub fn event(
        &mut self,
        owner: &str,
        name: &str,
        kind: EventKind,
        formal: bool,
        verb: bool,
        target: Option<&str>,
    ) -> Result<u32> {
        let path = if owner.is_empty() { "/" } else { owner };
        let owner = self
            .symbols
            .intern(path)
            .map_err(|_| format!("collision in initializer owner {path}"))?;
        let index = self.events.len() as u32;
        self.events.push(OrderEvent {
            owner,
            name: SymbolId::of(name),
            kind,
            formal,
            verb,
            target: target.map(SymbolId::of),
        });
        Ok(index)
    }
    pub fn write(&mut self, event: u32, local: bool, name: &str, ty: &str, f: &Function) {
        let start = self.spans.last().map_or(0, |s| s.0);
        let imports = self.spans.last().map_or(0, |s| s.1);
        let mut refs = Vec::new();
        refs.extend(startup_order::declared_type_ref(
            ty.starts_with('/').then_some(ty),
        ));
        for (_, import) in &f.imports[imports..] {
            match import {
                Import::Path(p) => {
                    if let Some((owner, name)) =
                        p.split_once("/proc/").or_else(|| p.split_once("/verb/"))
                    {
                        refs.push(Ref::Procedure {
                            owner: SymbolId::of(if owner.is_empty() { "/" } else { owner }),
                            name: SymbolId::of(name),
                        });
                    } else {
                        refs.push(Ref::Type(SymbolId::of(p)))
                    }
                }
                Import::Function(n) | Import::GlobalProc(n) => {
                    refs.push(Ref::Call(SymbolId::of(n)))
                }
                Import::Field(n) | Import::Global(n) => refs.push(Ref::Ident(SymbolId::of(n))),
                _ => {}
            }
        }
        let world = f.code[start..]
            .iter()
            .flat_map(|i| &i.operands)
            .any(|o| matches!(o, Operand::Var(VarRef::World)));
        self.writes.push(OrderWrite {
            event,
            procedure_static: local,
            owner: self.events[event as usize].owner,
            name: SymbolId::of(name),
            world,
            refs,
        });
        self.spans.push((f.code.len(), f.imports.len()));
    }
    pub fn apply(self, f: &mut Function) -> Result<()> {
        if self.writes.len() < 2 {
            return Ok(());
        }
        let order = startup_order::order(&self.events, &self.writes, &self.symbols);
        let mut code = Vec::with_capacity(f.code.len());
        let mut imports = Vec::with_capacity(f.imports.len());
        for index in order {
            let i = index as usize;
            let (start, base) = if i == 0 { (0, 0) } else { self.spans[i - 1] };
            let (end, limit) = self.spans[i];
            let dest = code.len();
            for mut op in f.code[start..end].iter().cloned() {
                for o in &mut op.operands {
                    if let Operand::Target(t) = o {
                        if !(start..=end).contains(&(*t as usize)) {
                            return Err("initializer branch outside its assignment".into());
                        }
                        *t = (dest + *t as usize - start) as u32;
                    }
                }
                code.push(op)
            }
            for (at, import) in &mut f.imports[base..limit] {
                imports.push((
                    dest + *at - start,
                    std::mem::replace(import, Import::Static(0)),
                ));
            }
        }
        if code.len() != f.code.len() || imports.len() != f.imports.len() {
            return Err("incomplete startup schedule".into());
        }
        f.code = code;
        f.imports = imports;
        Ok(())
    }
}
