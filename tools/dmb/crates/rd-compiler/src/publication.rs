//! A publication owns one native output. The caller's exclusive borrow
//! makes the final commit invisible until all changed functions validate.
use super::*;
use dm_syntax::ItemKind;
use lower::Function;

#[derive(Default)]
pub struct Publication {
    current: Option<Arc<Build>>,
    shared: Option<Arc<SharedImage>>,
    groups: Vec<(Shared<Vec<Item>>, usize)>,
    changed: Vec<usize>,
    relinked: bool,
}
fn count(items: &[Item]) -> usize {
    items
        .iter()
        .map(|item| match item.kind {
            ItemKind::Proc | ItemKind::Verb => 1,
            ItemKind::Type => count(&item.children),
            _ => 0,
        })
        .sum()
}
fn compare(items: &[Item], next: &[Item], bodies: &mut Vec<std::ops::Range<usize>>) -> bool {
    items.len() == next.len()
        && items.iter().zip(next).all(|(a, b)| {
            if a.kind != b.kind || a.header != b.header {
                return false;
            }
            match b.kind {
                ItemKind::Proc | ItemKind::Verb => {
                    bodies.push(b.span.range());
                    true
                }
                _ => compare(&a.children, &b.children, bodies),
            }
        })
}
fn same_layout(a: &Function, b: &Function) -> bool {
    a.name == b.name
        && a.return_type == b.return_type
        && a.arg_types == b.arg_types
        && a.static_types == b.static_types
        && a.is_verb == b.is_verb
        && a.display == b.display
        && a.desc == b.desc
        && a.category == b.category
        && a.attributes == b.attributes
        && a.statics == b.statics
        && a.args == b.args
        && a.flags == b.flags
        && a.sources == b.sources
        && a.helpers == b.helpers
        && a.src_mode == b.src_mode
        && a.locals == b.locals
        && a.imports
            .iter()
            .map(|(_, i)| i)
            .eq(b.imports.iter().map(|(_, i)| i))
}
impl Publication {
    pub fn current(&self) -> Option<&Build> {
        self.current.as_deref()
    }
    pub fn relinked(&self) -> bool {
        self.relinked
    }
    pub fn changed(&self) -> &[usize] {
        &self.changed
    }
    /// Source-only publication. Asset changes need a new capture.
    pub fn publish(&mut self, c: &Compiler, r: &Revision) -> Result<&Build> {
        if r.plan
            .items
            .iter()
            .any(|item| matches!(item, regions::OrderedItem::NonText { .. }))
        {
            return Err("maps and skins require compile_project".into());
        }
        if !self.publish_edits(c, r)? {
            let next = c.compile(r)?;
            self.install(r, next)?;
        }
        Ok(self.current.as_ref().unwrap())
    }
    fn install(&mut self, r: &Revision, next: Build) -> Result<()> {
        self.install_image(r, Arc::new(next), None)
    }
    fn install_image(
        &mut self,
        r: &Revision,
        next: Arc<Build>,
        shared: Option<Arc<SharedImage>>,
    ) -> Result<()> {
        let mut offset = 0;
        let groups = r
            .chunks
            .iter()
            .map(|ch| {
                let base = offset;
                offset += count(ch.items.result.get().unwrap().as_ref().unwrap());
                (ch.items.clone(), base)
            })
            .collect();
        if offset != next.functions.len() {
            return Err("declaration index disagrees with image".into());
        }
        self.shared = shared;
        self.current = Some(next);
        self.groups = groups;
        self.changed = (0..offset).collect();
        self.relinked = true;
        Ok(())
    }
    fn publish_edits(&mut self, c: &Compiler, r: &Revision) -> Result<bool> {
        let Some(old) = self.current.as_mut() else {
            return Ok(false);
        };
        if self.groups.len() != r.chunks.len() {
            return Ok(false);
        }
        let mut lowered = 0;
        let mut edits = Vec::new();
        let mut groups = Vec::new();
        for (i, ((prior, base), ch)) in self.groups.iter().zip(&r.chunks).enumerate() {
            if Arc::ptr_eq(prior, &ch.items) {
                continue;
            }
            let mut bodies = Vec::new();
            if !compare(
                prior.result.get().unwrap().as_ref().unwrap(),
                ch.items.result.get().unwrap().as_ref().unwrap(),
                &mut bodies,
            ) {
                return Ok(false);
            }
            groups.push(i);
            for (j, span) in bodies.into_iter().enumerate() {
                let index = base + j;
                let src = &ch.items.text[span.clone()];
                let previous = &old.functions[index];
                if *previous.text == *src {
                    continue;
                }
                let candidate = c.functions.intern(src);
                let f = candidate
                    .result
                    .get_or_init(|| {
                        lowered += 1;
                        lower::function(src)
                    })
                    .as_ref()
                    .map_err(|e| r.diagnostic(ch.offset + span.start, e.clone()))?;
                if !same_layout(previous.result.get().unwrap().as_ref().unwrap(), f) {
                    return Ok(false);
                }
                let linked = old._bindings[index].relocate(f);
                edits.push((index, candidate, linked));
            }
        }
        self.changed.clear();
        self.relinked = false;
        if edits.is_empty() && groups.is_empty() {
            return Ok(true);
        }
        // Detach only after validation succeeds. Once the last identical
        // sibling is gone this mutation is in place again.
        self.shared = None;
        let old = Arc::make_mut(old);
        old.lowered = lowered;
        old.reused_code = old.functions.len() - edits.len();
        for i in groups {
            self.groups[i].0 = r.chunks[i].items.clone()
        }
        for (i, f, bound) in edits {
            self.changed.push(i);
            old.image.procs[i].code = bound.code();
            old.functions[i] = f;
            old._bindings[i] = bound;
        }
        Ok(true)
    }
}

/// Exact inputs to binding, independent of disk provenance. Syntax entries
/// are interned after a byte comparison. Resource aliases resolve through
/// checkout-local receipts, so no search roots or files are shared here.
pub(super) struct SharedImage {
    chunks: Vec<Shared<Vec<Item>>>,
    maps: Vec<Arc<str>>,
    skins: Vec<String>,
    resources: Vec<String>,
    layout: OnceLock<Result<Mutex<Option<PreparedLayout>>>>,
    result: OnceLock<Result<Mutex<Arc<Build>>>>,
}

impl SharedImage {
    // Preparation and final linking are serial owners. Only wait on these
    // cells outside their parallel scheduling phases. The winner consumes
    // the layout, so no second schema is retained by a sibling worktree.
    fn link(&self, c: &Compiler, r: &Revision, extra: &maps::Inputs) -> &Result<Mutex<Arc<Build>>> {
        if let Some(done) = self.result.get() {
            return done;
        }
        let (layout, methods) = rayon::join(
            || {
                self.layout.get_or_init(|| {
                    c.prepare_layout(
                        r,
                        None,
                        self.resources.iter().map(String::as_str),
                        Some(extra),
                    )
                    .map(|schema| Mutex::new(Some(schema)))
                })
            },
            || c.lower_revision(r, None),
        );
        self.result.get_or_init(|| {
            let prepared = layout
                .as_ref()
                .map_err(Clone::clone)?
                .lock()
                .unwrap()
                .take()
                .expect("layout consumed once");
            c.finish_layout(r, prepared, methods)
                .map(|v| Mutex::new(Arc::new(v)))
        })
    }
    fn resolved(shared: &Mutex<Arc<Build>>, answers: &[(&str, u32, u8)]) -> Result<Arc<Build>> {
        let mut image = shared.lock().unwrap();
        if Arc::strong_count(&*image) == 1 && !answers.is_empty() {
            Arc::make_mut(&mut *image).resolve_resources(answers)?;
        }
        let mut next = Arc::clone(&*image);
        drop(image);
        if !next
            .image
            .resources
            .iter()
            .map(|r| (r.id, r.kind))
            .eq(answers.iter().map(|a| (a.1, a.2)))
        {
            Arc::make_mut(&mut next).resolve_resources(answers)?;
        }
        Ok(next)
    }
}

impl Compiler {
    fn image_slot(
        &self,
        r: &Revision,
        extra: &maps::Inputs,
        demand: &dm_resources::capture::ResourceDemand,
    ) -> Result<Arc<SharedImage>> {
        let mut seen = std::collections::HashSet::new();
        let resources: Vec<_> = demand
            .literals
            .iter()
            .map(|l| &l.path)
            .chain(extra.encoded.iter().map(|e| &e.input.archive_name))
            .filter(|p| seen.insert(p.as_str()))
            .cloned()
            .collect();
        self.layout_slot(r, extra, resources)
    }
    fn layout_slot(
        &self,
        r: &Revision,
        extra: &maps::Inputs,
        resources: Vec<String>,
    ) -> Result<Arc<SharedImage>> {
        let maps: Vec<_> = extra
            .plans
            .iter()
            .map(|p| Arc::clone(&p.captured.source))
            .collect();
        let skins: Vec<_> = extra.skins.iter().map(|s| s.archive_name.clone()).collect();
        let mut slots = self.images.lock().unwrap();
        slots.retain(|slot| slot.strong_count() > 0);
        for base in slots.iter().filter_map(Weak::upgrade) {
            if base.chunks.len() == r.chunks.len()
                && base
                    .chunks
                    .iter()
                    .zip(&r.chunks)
                    .all(|(a, b)| Arc::ptr_eq(a, &b.items))
                && base.resources == resources
                && base.maps == maps
                && base.skins == skins
            {
                return Ok(base);
            }
        }
        let base = Arc::new(SharedImage {
            chunks: r.chunks.iter().map(|c| Arc::clone(&c.items)).collect(),
            maps,
            skins,
            resources,
            layout: OnceLock::new(),
            result: OnceLock::new(),
        });
        slots.push(Arc::downgrade(&base));
        Ok(base)
    }
}

/// One asset snapshot and its current image. A caller must start a fresh
/// snapshot when assets, including missing candidates, might have changed.
/// The source journal alone cannot certify unchanged filesystem resources.
pub struct ProjectPublication<P> {
    pub parallel_phases: [std::time::Duration; 2],
    assets: P,
    publication: Publication,
    retained_code: Vec<Shared<Function>>,
    inputs: Option<ProjectInputs>,
    capture: Option<dm_resources::capture::CapturedResources>,
}
#[derive(PartialEq)]
struct ProjectInputs {
    root: std::path::PathBuf,
    dirs: Vec<std::path::PathBuf>,
    other: Vec<(regions::NonTextKind, Arc<std::path::PathBuf>)>,
}
impl ProjectInputs {
    fn new(r: &Revision) -> Self {
        Self {
            root: r.plan.project_dir.clone(),
            dirs: r.plan.file_dirs.clone(),
            other: r
                .plan
                .items
                .iter()
                .filter_map(|event| {
                    if let regions::OrderedItem::NonText { occurrence, kind } = *event {
                        Some((kind, r.plan.occurrences[occurrence].path.clone()))
                    } else {
                        None
                    }
                })
                .collect(),
        }
    }
}
impl<P> ProjectPublication<P> {
    pub fn current(&self) -> Option<&Build> {
        self.publication.current()
    }
    pub fn capture(&self) -> Option<&dm_resources::capture::CapturedResources> {
        self.capture.as_ref()
    }
    pub fn changed(&self) -> &[usize] {
        self.publication.changed()
    }
    pub fn relinked(&self) -> bool {
        self.publication.relinked()
    }

    /// Drop the packed layout and bound instructions under pressure. Keep
    /// the validated capture and symbolic methods so a relink need not
    /// reacquire the checkout or lower every function after an idle trim.
    pub fn release_bound_image(&mut self) {
        if let Some(build) = self.publication.current.take() {
            self.retained_code = build.functions.clone();
            self.publication = Publication::default();
        }
    }
    /// Disallow the body-only path until fresh resource IDs have been bound.
    /// Retain the old image and its symbolic methods across the build.
    pub fn invalidate_resources(&mut self) {
        self.inputs = None;
    }
    /// Move the retained image to the next request's reader after validating
    /// all positive and negative asset observations against the same snapshot.
    pub fn with_validated_reader<Q>(self, assets: Q) -> ProjectPublication<Q> {
        ProjectPublication {
            parallel_phases: Default::default(),
            assets,
            publication: self.publication,
            retained_code: self.retained_code,
            inputs: self.inputs,
            capture: self.capture,
        }
    }
}
impl<P: dm_resources::capture::CaptureProvider + Sync> ProjectPublication<P> {
    pub fn new(assets: P) -> Self {
        Self {
            parallel_phases: Default::default(),
            assets,
            publication: Publication::default(),
            retained_code: Vec::new(),
            inputs: None,
            capture: None,
        }
    }
    pub fn publish(&mut self, c: &Compiler, r: &Revision) -> Result<&Build> {
        self.parallel_phases = Default::default();
        let inputs = ProjectInputs::new(r);
        let same_inputs = self.inputs.as_ref() == Some(&inputs);
        let mut stable = same_inputs
            && self.publication.groups.len() == r.chunks.len()
            && self
                .publication
                .groups
                .iter()
                .zip(&r.chunks)
                .all(|((prior, _), next)| {
                    if Arc::ptr_eq(prior, &next.items) {
                        return true;
                    }
                    let (a, b) = (&prior.text, &next.items.text);
                    if a.len() != b.len() {
                        return false;
                    }
                    use dm_resources::capture::discover_literals;
                    matches!((discover_literals(a),discover_literals(b)),(Ok(x),Ok(y)) if x==y)
                });
        // Repartitioning and variable-length edits change byte offsets, not
        // necessarily the resource search. Preserve the exact lookup order.
        let mut replacement = None;
        if same_inputs && !stable {
            let capture = self.capture.as_ref().unwrap();
            let boundaries = r.chunks.iter().map(|ch| ch.offset).collect::<Vec<_>>();
            let literals =
                dm_resources::capture::discover_literals_in_pieces(&r.expanded.text, &boundaries)
                    .map_err(|e| format!("asset discovery {e:?}"))?;
            let old = &capture.literals[..capture.source_literal_count];
            if old
                .iter()
                .map(|x| &x.path)
                .eq(literals.iter().map(|x| &x.path))
            {
                replacement = Some(literals);
                stable = true;
            }
        }
        if stable {
            if !self.publication.publish_edits(c, r)? {
                // Structural changes still require a new layout. Only map
                // templates and skin bind against that layout. Never reread
                // the whole asset archive for a new method or field.
                let policy = dm_resources::encoding::byond516_raw_policy();
                let extra = maps::Inputs::capture(r, &self.assets, &policy)?;
                let capture = self.capture.as_ref().unwrap();
                let answers = Compiler::project_assets(capture, &extra)?;
                let slot =
                    c.layout_slot(r, &extra, answers.iter().map(|a| a.0.to_owned()).collect())?;
                let result = slot.link(c, r, &extra);
                let next = match result {
                    Ok(shared) => SharedImage::resolved(shared, &answers)?,
                    Err(_) => {
                        Arc::new(c.bind_project(r, capture, &extra, c.lower_revision(r, None))?)
                    }
                };
                self.publication.install_image(r, next, Some(slot))?;
            }
            if let Some(literals) = replacement {
                let capture = self.capture.as_mut().unwrap();
                for (old, new) in capture.literals.iter_mut().zip(literals) {
                    *old = new;
                }
            }
        } else {
            let started = std::time::Instant::now();
            let (demand, extra) = c.discover_project(r, &self.assets)?;
            let slot = c.image_slot(r, &extra, &demand)?;
            // No Rayon worker may wait for the layout while the owner
            // is still submitting parallel lowering work to the same pool.
            // Keep the once-only operation serial after the last parallel operation.
            let ((assets, acquired), methods) = rayon::join(
                || {
                    (
                        c.read_project(demand, &extra, &self.assets),
                        started.elapsed(),
                    )
                },
                || {
                    let result = slot.link(c, r, &extra);
                    (result, started.elapsed())
                },
            );
            let (result, lowered) = methods;
            self.parallel_phases = [acquired, lowered];
            let capture = assets?;
            let answers = Compiler::project_assets(&capture, &extra)?;
            // A resolver may normalize an authored name. Never bind by
            // position unless the complete lookup sequence agrees.
            let next = if answers
                .iter()
                .map(|a| a.0)
                .eq(slot.resources.iter().map(String::as_str))
            {
                match result {
                    Ok(shared) => SharedImage::resolved(shared, &answers)?,
                    // Report errors with this checkout's own source origins.
                    Err(_) => {
                        Arc::new(c.bind_project(r, &capture, &extra, c.lower_revision(r, None))?)
                    }
                }
            } else {
                Arc::new(c.bind_project(r, &capture, &extra, c.lower_revision(r, None))?)
            };
            self.publication.install_image(r, next, Some(slot))?;
            self.capture = Some(capture);
            self.inputs = Some(inputs);
        }
        self.retained_code = Vec::new();
        Ok(self.current().unwrap())
    }
}
