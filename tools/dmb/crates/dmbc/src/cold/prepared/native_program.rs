//! Compile a native page independently of all other procedure bodies.
//! The planner retains frozen inputs through publication. Only misses need
//! operand numbers, relocation buffers, instruction decoding or source maps.
use super::*;
use crate::debug_sources::FrozenDebugOrigins;
use dm_codegen_byond::FrozenProc;
use sha2::{Digest, Sha256};
use std::{io, sync::Arc};

struct Body {
    proc: Arc<FrozenProc>,
    origins: FrozenDebugOrigins,
}

impl From<Job<'_>> for Body {
    fn from(job: Job<'_>) -> Self {
        let (code, origins) = match job {
            Job::Unit(u) => (&u.frozen, &u.lowered.debug_origins),
            Job::Initializer(u) => (&u.frozen, &u.debug_origins),
            Job::Helper(u) => (&u.frozen, &u.debug_origins),
        };
        Self {
            proc: code.clone(),
            origins: origins.clone(),
        }
    }
}

struct Imports {
    content: [u8; 32],
    targets: Vec<Target>,
    uses_vars: bool,
}

impl Imports {
    fn scan(rows: &[Option<Body>]) -> Result<Self, ImageError> {
        let mut digest = Sha256::new();
        let mut targets = Vec::new();
        let mut seen = HashSet::new();
        let mut uses_vars = false;
        for row in rows {
            let Some(body) = row else {
                digest.update([0]);
                continue;
            };
            digest.update([1]);
            digest.update(body.proc.symbolic_digest());
            let origins = &body.origins;
            let mut last = None;
            for site in body.proc.code().relocations() {
                // Operand kinds and ordinals are already covered by the
                // symbolic digest. Include each referenced external answer.
                let target = match site.reference {
                    SymRef::LineDelta(delta) => {
                        let line = origins
                            .first_line()
                            .checked_add(delta)
                            .ok_or_else(|| ImageError("line overflow".into()))?;
                        digest.update(line.to_le_bytes());
                        continue;
                    }
                    SymRef::SourceLine(n) => {
                        let line = origins
                            .line(n)
                            .ok_or_else(|| ImageError(format!("missing line {n}")))?;
                        digest.update(line.to_le_bytes());
                        continue;
                    }
                    SymRef::SourceFile(n) => {
                        let id = match last {
                            Some((ordinal, file)) if ordinal == n => file,
                            _ => origins
                                .file(n)
                                .ok_or_else(|| ImageError(format!("missing source {n}")))?,
                        };
                        last = Some((n, id));
                        digest.update(id.bits().to_le_bytes());
                        Target::File(id)
                    }
                    sym => {
                        uses_vars |= sym == SymRef::BuiltinGlobalVars
                            && !matches!(
                                site.encoding,
                                dm_ir::RelocationEncoding::PackedValue24 { .. }
                            );
                        Target::Sym(sym)
                    }
                };
                if seen.insert(target) {
                    targets.push(target);
                }
            }
        }
        Ok(Self {
            content: digest.finalize().into(),
            targets,
            uses_vars,
        })
    }

    fn bind(
        self,
        strip: bool,
        mut resolve: impl FnMut(Target) -> Result<Resolved, ImageError>,
    ) -> Result<Plan, ImageError> {
        let values = self
            .targets
            .iter()
            .copied()
            .map(&mut resolve)
            .collect::<Result<Vec<_>, _>>()?;
        let proof = rustydream_image::pages::fingerprint(&(
            "native-symbolic-v1",
            strip,
            self.content,
            &values,
        ))
        .map_err(|e| ImageError(e.to_string()))?;
        Ok(Plan {
            proof,
            targets: self.targets,
            values,
        })
    }
}

struct Plan {
    proof: [u8; 32],
    targets: Vec<Target>,
    values: Vec<Resolved>,
}

pub struct NativeProgram {
    rows: Vec<Option<Body>>,
    plans: Vec<Plan>,
    strip: bool,
}

impl NativeProgram {
    pub(super) fn plan(
        build: &mut Build<'_>,
        jobs: Vec<Job<'_>>,
        strip: bool,
        executor: Option<&dm_exec::BuildExecutor>,
    ) -> Result<Self, ImageError> {
        let mut rows: Vec<Option<Body>> = std::iter::repeat_with(|| None)
            .take(build.open.image.procs.len())
            .collect();
        for job in jobs {
            let row = build.proc_row(job.key())?.index();
            if rows[row].replace(job.into()).is_some() {
                return err(format!("duplicate native procedure {row}"));
            }
        }
        let groups = rows.chunks(PROCEDURES_PER_PAGE).collect::<Vec<_>>();
        let weights = |i: usize| {
            groups[i]
                .iter()
                .flatten()
                .map(|body| body.proc.code().word_len())
                .sum()
        };
        let blocks = over_ranges(executor, groups.len(), weights, |range| {
            groups[range]
                .iter()
                .map(|g| Imports::scan(g))
                .collect::<Vec<_>>()
        });
        let imports = blocks
            .into_iter()
            .flatten()
            .collect::<Result<Vec<_>, _>>()?;
        let uses_vars = imports.iter().any(|p| p.uses_vars);
        // Only interning mutates shared image tables. Visit page imports in
        // row order so worker scheduling never determines a string/global ID.
        let mut resolved: HashMap<Target, Resolved> = HashMap::new();
        let mut plans = Vec::with_capacity(imports.len());
        for page in imports {
            plans.push(page.bind(strip, |target| match resolved.entry(target) {
                std::collections::hash_map::Entry::Occupied(v) => Ok(v.get().clone()),
                std::collections::hash_map::Entry::Vacant(v) => {
                    Ok(v.insert(build.resolve(target, uses_vars)?).clone())
                }
            })?);
        }
        Ok(Self { rows, plans, strip })
    }
}

impl rustydream_image::pages::ProcedureSource for NativeProgram {
    fn row_count(&self) -> usize {
        self.rows.len()
    }
    fn binding(&self, start: usize) -> [u8; 32] {
        self.plans[start / PROCEDURES_PER_PAGE].proof
    }
    fn materialize(&self, start: usize, defs: &mut [rustydream_image::ProcDef]) -> io::Result<()> {
        let plan = &self.plans[start / PROCEDURES_PER_PAGE];
        let mut numbers = Numbering::default();
        let mut values = Vec::with_capacity(plan.values.len());
        for (&target, value) in plan.targets.iter().zip(&plan.values) {
            let id = match target {
                Target::File(file) => numbers.file(file),
                Target::Sym(sym) => numbers.sym(sym),
                Target::Filler => unreachable!(),
            };
            values.resize(id as usize - 1, Resolved::Filler);
            values.push(value.clone());
        }
        let mut decoder = Decoder { resolved: &values };
        for (i, def) in defs.iter_mut().enumerate() {
            let Some(body) = &self.rows[start + i] else {
                continue;
            };
            let fail = |e: ImageError| io::Error::other(format!("procedure {}: {e}", start + i));
            let words = relocate(
                body.proc.code(),
                &body.origins,
                &numbers,
                self.strip,
                "native body",
            )
            .map_err(fail)?;
            let (code, source) =
                decode::decode_code(&mut decoder, &words, "native body").map_err(fail)?;
            def.code = code.into();
            def.source = if self.strip { None } else { source };
        }
        Ok(())
    }
}

#[cfg(test)]
mod page_tests {
    use super::*;

    #[test]
    fn binding_tracks_used_ids_only() {
        fn recipe(global: usize, table: &[Resolved], strip: bool, content: u8) -> [u8; 32] {
            let imports = Imports {
                targets: vec![Target::Sym(SymRef::BuiltinGlobalVars)],
                content: [content; 32],
                uses_vars: true,
            };
            imports
                .bind(strip, |_| Ok(table[global - 1].clone()))
                .unwrap()
                .proof
        }
        let a = recipe(1, &[Resolved::Proc(ProcId(13))], false, 1);
        assert_eq!(
            a,
            recipe(2, &[Resolved::Filler, Resolved::Proc(ProcId(13))], false, 1)
        );
        assert_ne!(a, recipe(1, &[Resolved::Proc(ProcId(14))], false, 1));
        assert_ne!(a, recipe(1, &[Resolved::Proc(ProcId(13))], true, 1));
        assert_ne!(a, recipe(1, &[Resolved::Proc(ProcId(13))], false, 2));
    }
}
