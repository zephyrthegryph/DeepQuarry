//! A publication owns one native output. The caller's exclusive borrow
//! makes the final commit invisible until all changed functions validate.
use super::*;
use dm_syntax::ItemKind;
use lower::Function;
use rustydream_image::pages::PROCEDURES_PER_PAGE as PAGE;

// Exact symbolic method identity covers the unrelocated instructions. Include
// every resolved operand and every header field in the compact layout proof.
// Never infer equality for generated initializers or a partial final page.
fn relocation_page(build: &Build, page: usize, logical: &[usize]) -> Option<[u8; 32]> {
    let range = page * PAGE..(page + 1) * PAGE;
    let ordinals = logical.get(range.clone())?;
    if ordinals.contains(&usize::MAX) { return None; }
    let empty = rustydream_image::ProcCode::default();
    let rows: Vec<_> = build.image.procs.get(range.clone())?.iter()
        .zip(ordinals.iter().map(|&ordinal| &build._bindings[ordinal]))
        .map(|(row, bound)| {
            let mut header = row.clone();
            header.code = empty.clone();
            (header, &bound.answers)
        }).collect();
    rustydream_image::pages::fingerprint(&rows).ok()
}


#[derive(Default)]
pub struct Publication {
    current: Option<Arc<Build>>,
    shared: Option<Arc<SharedImage>>,
    groups: Vec<(Shared<Vec<Item>>, usize)>,
    changed: Vec<usize>,
    relinked: bool,
}
fn symbols(r: &Revision) -> Result<Vec<(String, bool)>> {
    fn visit(items: &[Item], parent: &str, out: &mut Vec<(String, bool)>) -> Result<()> {
        for item in items {
            let qualify = |s: &str| if s.starts_with('/') { s.to_owned() } else { format!("{parent}/{s}") };
            let h = item.header.trim();
            match item.kind {
                ItemKind::Type => visit(&item.children, &qualify(h.trim_end_matches('/')), out)?,
                ItemKind::Proc | ItemKind::Verb => {
                    let path = qualify(h.split_once('(').ok_or("missing signature")?.0.trim());
                    let (owner,name) = path.rsplit_once('/').ok_or("missing owner")?;
                    let owner = owner.strip_suffix("/proc").or_else(|| owner.strip_suffix("/verb")).unwrap_or(owner);
                    out.push((format!("{owner}/{name}"),item.kind == ItemKind::Verb));
                }
                _ => {}
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    for ch in &r.chunks {
        visit(ch.items.result.get().ok_or("missing items")?.as_ref().map_err(Clone::clone)?, "", &mut out)?;
    }
    Ok(out)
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
        // A layout edit can renumber any operand. Compare the actual bound
        // rows, including metadata, before carrying a page across layouts.
        self.changed = match &self.current {
            Some(old) => {
                let before = &old.image.procs;
                let after = &next.image.procs;
                let mut dirty: Vec<_> = after.iter().enumerate()
                    .filter_map(|(i, row)| (before.get(i) != Some(row)).then_some(i))
                    .collect();
                // A shortened final page loses rows even if its prefix matches.
                if before.len() > after.len() && !after.is_empty() && dirty.last() != Some(&(after.len() - 1)) {
                    dirty.push(after.len() - 1);
                }
                dirty
            }
            None => (0..offset).collect(),
        };
        self.current = Some(next);
        self.groups = groups;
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
    fn link(&self, c: &Compiler, r: &Revision, extra: &maps::Inputs, previous: Option<&Build>) -> &Result<Mutex<Arc<Build>>> {
        if let Some(done) = self.result.get() {
            return done;
        }
        let (_, methods) = rayon::join(
            || self.prepare(c,r,extra),
            || c.lower_revision(r, None),
        );
        self.finish(c,r,methods,previous)
    }

    fn prepare(&self, c: &Compiler, r: &Revision, extra: &maps::Inputs) {
        self.layout.get_or_init(|| {
            c.prepare_layout(r, None, self.resources.iter().map(String::as_str), Some(extra))
                .map(|schema| Mutex::new(Some(schema)))
        });
    }

    fn finish(&self, c: &Compiler, r: &Revision, methods: Lowered, previous: Option<&Build>) -> &Result<Mutex<Arc<Build>>> {
        let layout = self.layout.get().expect("layout prepared before binding");
        self.result.get_or_init(|| {
            let prepared = layout
                .as_ref()
                .map_err(Clone::clone)?
                .lock()
                .unwrap()
                .take()
                .expect("layout consumed once");
            c.finish_layout(r, prepared, methods, previous)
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
    // Empty is the canonical identity mapping. Independent links append
    // physical slots while source ordinals continue to follow declarations.
    slots: Vec<usize>,
    retained_code: Vec<Shared<Function>>,
    relocation_pages: Vec<Option<[u8; 32]>>,
    inputs: Option<ProjectInputs>,
    capture: Option<dm_resources::capture::CapturedResources>,
    archive_digest: OnceLock<[u8; 32]>,
    archive_ids: Option<Arc<Vec<(String, u32, u8)>>>,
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
    /// Weak identity for sharing a verified manifest with a sibling. Any
    /// in-place mutation via Arc::make_mut invalidates past weak handles.
    pub fn image_identity(&self) -> Option<std::sync::Weak<Build>> {
        self.publication.current.as_ref().map(Arc::downgrade)
    }
    /// The digest belongs to this immutable resource snapshot. Re-emit
    /// from memory even on reuse: a previous output may have been modified.
    pub fn write_archive(&self, out: impl std::io::Write) -> std::io::Result<(usize, [u8; 32])> {
        let snapshot = self
            .capture()
            .ok_or_else(|| std::io::Error::other("missing native assets"))?;
        let (len, digest) = snapshot
            .resources
            .write_rsc(out, self.archive_digest.get().is_none())?;
        let digest = self
            .archive_digest
            .get_or_init(|| digest.expect("new archive digest"));
        Ok((len, *digest))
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
            let logical = self.source_ordinals(build.functions.len());
            self.relocation_pages = (0..logical.len() / PAGE)
                .into_par_iter().map(|i| relocation_page(&build, i, &logical)).collect();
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
            slots: self.slots,
            retained_code: self.retained_code,
            relocation_pages: self.relocation_pages,
            inputs: self.inputs,
            capture: self.capture,
            archive_digest: self.archive_digest,
            archive_ids: self.archive_ids,
        }
    }
}
impl<P: dm_resources::capture::CaptureProvider + Sync> ProjectPublication<P> {
    pub fn new(assets: P) -> Self {
        Self {
            parallel_phases: Default::default(),
            assets,
            publication: Publication::default(),
            slots: Vec::new(),
            retained_code: Vec::new(),
            relocation_pages: Vec::new(),
            inputs: None,
            capture: None,
            archive_digest: OnceLock::new(),
            archive_ids: None,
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
                let result = slot.link(c, r, &extra, self.current());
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
            // Source lowering needs neither the map plan nor the archive.
            // Start it while discovering resource names. After discovery, the
            // asset reader can run through layout preparation and binding.
            let mut captured = None;
            let assets = &self.assets;
            let previous = self.current();
            let (slot, extra, lowered) = rayon::in_place_scope(|scope| -> Result<_> {
                let (planned, methods) = rayon::join(
                    || -> Result<_> {
                        let (demand, extra) = c.discover_project(r, assets)?;
                        let slot = c.image_slot(r, &extra, &demand)?;
                        let extra = Arc::new(extra);
                        let reader = Arc::clone(&extra);
                        let captured = &mut captured;
                        scope.spawn(move |_| {
                            let result = c.read_project(demand, &reader, assets);
                            *captured = Some((result, started.elapsed()));
                        });
                        slot.prepare(c, r, &extra);
                        Ok((slot,extra))
                    },
                    || c.lower_revision(r, None),
                );
                let (slot, extra) = planned?;
                let _ = slot.finish(c, r, methods, previous);
                Ok((slot, extra, started.elapsed()))
            })?;
            let (assets, acquired) = captured.expect("asset scope completed");
            let result = slot.result.get().expect("binding completed");
            self.parallel_phases = [acquired, lowered];
            let capture = assets?;
            let answers = Compiler::project_assets(&capture, &extra)?;
            self.archive_ids = Some(Arc::new(answers.iter().map(|&(name,id,kind)| (name.to_owned(),id,kind)).collect()));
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
            self.archive_digest = OnceLock::new();
            self.capture = Some(capture);
            self.inputs = Some(inputs);
        }
        self.slots.clear();
        self.retained_code = Vec::new();
        self.relocation_pages.clear();
        Ok(self.current().unwrap())
    }
}
/// Sparse edits in the row namespace of a single validated bundle. Keep
/// both symbolic methods alive until the previous binding has been checked.
#[derive(Default)]
pub struct PackedEdits {
    methods: BTreeMap<usize, (usize, Shared<Function>, Shared<Function>)>,
}
impl PackedEdits {
    pub fn rows(&self) -> Vec<usize> {
        self.methods.keys().copied().collect()
    }
    pub fn patch(&self, i: usize, row: &mut rustydream_image::ProcDef) -> std::io::Result<()> {
        let (_, a, b) = self
            .methods
            .get(&i)
            .ok_or_else(|| std::io::Error::other("unexpected procedure"))?;
        row.code = link::rebind(
            a.result.get().unwrap().as_ref().unwrap(),
            b.result.get().unwrap().as_ref().unwrap(),
            &row.code,
        )
        .ok_or_else(|| std::io::Error::other("binding differs from prior layout"))?;
        Ok(())
    }
}

impl<P> ProjectPublication<P> {
    /// Keep interned symbolic methods shared across live layouts. The
    /// authenticated bundle now owns the executable code and asset bytes.
    pub fn compact(&mut self, edits: PackedEdits) {
        self.release_bound_image();
        self.release_archive();
        for (slot, (i, _, f)) in edits.methods {
            if let Some(page) = self.relocation_pages.get_mut(slot / PAGE) {
                *page = None;
            }
            self.retained_code[i] = f;
        }
    }
    /// Drop checkout-specific payloads after the archive has been sealed.
    /// A layout or resource change must rediscover inputs on the next publish.
    pub fn release_archive(&mut self) {
        self.inputs = None;
        self.capture = None;
        self.archive_digest = OnceLock::new();
    }

    pub fn packed_edits(
        &self,
        c: &Compiler,
        prior: &Revision,
        next: &Revision,
    ) -> Option<PackedEdits> {
        if prior.chunks.len() != next.chunks.len()
            || ProjectInputs::new(prior) != ProjectInputs::new(next)
        {
            return None;
        }
        let functions = self.current().map_or(&self.retained_code, |b| &b.functions);
        let mut result = PackedEdits::default();
        let mut base = 0;
        for (a, b) in prior.chunks.iter().zip(&next.chunks) {
            let old = a.items.result.get()?.as_ref().ok()?;
            if !Arc::ptr_eq(&a.items, &b.items) {
                let mut bodies = Vec::new();
                if !compare(old, b.items.result.get()?.as_ref().ok()?, &mut bodies) {
                    return None;
                }
                use dm_resources::capture::discover_literals;
                if discover_literals(&a.items.text)
                    .ok()?
                    .iter()
                    .map(|x| &x.path)
                    .ne(discover_literals(&b.items.text)
                        .ok()?
                        .iter()
                        .map(|x| &x.path))
                {
                    return None;
                }
                for (j, span) in bodies.into_iter().enumerate() {
                    let i = base + j;
                    let previous = functions.get(i)?;
                    let src = &b.items.text[span];
                    if *previous.text == *src {
                        continue;
                    }
                    let candidate = c.functions.intern(src);
                    let f = candidate
                        .result
                        .get_or_init(|| lower::function(src))
                        .as_ref()
                        .ok()?;
                    if !same_layout(previous.result.get()?.as_ref().ok()?, f) {
                        return None;
                    }
                    result.methods.insert(self.slot(i), (i, previous.clone(), candidate));
                }
            }
            base += count(old);
        }
        (base == functions.len()).then_some(result)
    }
}
/// The resource namespace survives code-only structural edits. The caller
/// must have validated this revision's input snapshot and archive digest.
/// The ordered paths matter even when the set of names is unchanged.
impl Revision {
    pub fn same_resource_plan(&self, next: &Revision) -> bool {
        if ProjectInputs::new(self) != ProjectInputs::new(next) {
            return false;
        }
        use dm_resources::capture::discover_literals;
        let mut prefix = 0;
        let mut a = self.chunks.as_slice();
        let mut b = next.chunks.as_slice();
        while prefix < a.len().min(b.len()) && Arc::ptr_eq(&a[prefix].items, &b[prefix].items) {
            prefix += 1;
        }
        a = &a[prefix..];
        b = &b[prefix..];
        while !a.is_empty()
            && !b.is_empty()
            && Arc::ptr_eq(&a.last().unwrap().items, &b.last().unwrap().items)
        {
            a = &a[..a.len() - 1];
            b = &b[..b.len() - 1];
        }
        fn paths(chunks: &[Chunk]) -> Option<Vec<String>> {
            let mut out = Vec::new();
            for chunk in chunks {
                out.extend(
                    discover_literals(&chunk.items.text)
                        .ok()?
                        .into_iter()
                        .map(|x| x.path),
                );
            }
            Some(out)
        }
        matches!((paths(a), paths(b)),(Some(a), Some(b)) if a==b)
    }
}

impl<P: dm_resources::capture::CaptureProvider + Sync> ProjectPublication<P> {
    /// Publish a new declaration layout using the old archive's ordered
    /// resource answers. Map objects still bind to the new schema.
    pub fn relink_stable(
        &mut self, c: &Compiler, r: &Revision, prior: &Revision,
        old: &ProjectPublication<()>, rows: usize,
    ) -> Result<()> {
        // Reopened definitions share a path. Pair occurrences in dispatch order.
        let mut available = HashMap::new();
        for (i, key) in symbols(prior)?.into_iter().enumerate() {
            available.entry(key).or_insert_with(std::collections::VecDeque::new).push_back(old.slot(i));
        }
        let mut slots: Vec<_> = symbols(r)?.into_iter().map(|key|
            available.get_mut(&key).and_then(|v| v.pop_front()).unwrap_or(usize::MAX)).collect();
        let mut released: Vec<_> = available.into_values().flatten().collect();
        released.sort_unstable();
        let mut free = released.into_iter().chain(rows..);
        for slot in &mut slots {
            if *slot == usize::MAX { *slot = free.next().ok_or("procedure slots exhausted")?; }
        }
        if slots.iter().copied().eq(0..slots.len()) {
            self.slots.clear();
            return self.relink_validated(c, r, old);
        }
        let extra = maps::Inputs::capture(r, &self.assets, &dm_resources::encoding::byond516_raw_policy())?;
        let ids = old.archive_ids.as_ref().ok_or("no archive bindings")?;
        let (prepared, methods) = rayon::join(
            || c.prepare_layout(r,None,ids.iter().map(|a|a.0.as_str()),Some(&extra)),
            || c.lower_revision(r,None));
        let mut prepared = prepared?;
        prepared.slots = slots.clone();
        let mut build = c.finish_layout(r,prepared,methods,None)?;
        let answers: Vec<_> = ids.iter().map(|(path,id,kind)|(path.as_str(),*id,*kind)).collect();
        build.resolve_resources(&answers)?;
        self.publication.install_image(r,Arc::new(build),None)?;
        self.slots = slots;
        self.mark_changed_pages(old);
        self.archive_ids = Some(ids.clone());
        Ok(())
    }

    pub fn relink_validated(
        &mut self,
        c: &Compiler,
        r: &Revision,
        old: &ProjectPublication<()>,
    ) -> Result<()> {
        let extra = maps::Inputs::capture(
            r,
            &self.assets,
            &dm_resources::encoding::byond516_raw_policy(),
        )?;
        let ids = old.archive_ids.as_ref().ok_or("no archive bindings")?;
        let slot = c.layout_slot(r, &extra, ids.iter().map(|a| a.0.clone()).collect())?;
        let shared = slot
            .link(c, r, &extra, None)
            .as_ref()
            .map_err(Clone::clone)?;
        let answers: Vec<_> = ids
            .iter()
            .map(|(path, id, kind)| (path.as_str(), *id, *kind))
            .collect();
        let next = SharedImage::resolved(shared, &answers)?;
        self.publication.install_image(r, next, Some(slot))?;
        self.mark_changed_pages(old);
        self.archive_ids = Some(ids.clone());
        Ok(())
    }
}

impl<P> ProjectPublication<P> {
    // Inverse map for exact physical-page reuse. Holes and generated
    // initializers have no symbolic source and cannot certify a page.
    fn source_ordinals(&self, count: usize) -> Vec<usize> {
        if self.slots.is_empty() { return (0..count).collect(); }
        let mut logical = vec![usize::MAX; self.slots.iter().max().unwrap() + 1];
        for (ordinal,&slot) in self.slots.iter().enumerate() { logical[slot] = ordinal; }
        logical
    }

    fn mark_changed_pages(&mut self, old: &ProjectPublication<()>) {
        let build = self.publication.current.as_ref().unwrap();
        let logical = self.source_ordinals(build.functions.len());
        let previous = old.source_ordinals(old.retained_code.len());
        let clean: Vec<_> = logical.par_chunks_exact(PAGE).enumerate()
            .map(|(page, methods)| {
                let Some(Some(proof)) = old.relocation_pages.get(page) else { return false };
                let start = page * PAGE;
                previous.get(start..start + PAGE).is_some_and(|before|
                    methods.iter().zip(before).all(|(&a,&b)| a != usize::MAX && b != usize::MAX
                        && Arc::ptr_eq(&build.functions[a], &old.retained_code[b])))
                    && relocation_page(build, page, &logical).as_ref() == Some(proof)
            }).collect();
        self.publication.changed = (0..build.image.procs.len())
            .filter(|i| !clean.get(i / PAGE).copied().unwrap_or(false)).collect();
    }

    pub fn has_stable_slots(&self) -> bool { !self.slots.is_empty() }

    fn slot(&self, ordinal: usize) -> usize {
        self.slots.get(ordinal).copied().unwrap_or(ordinal)
    }

    /// Link additions against a verified packed generation. Merge source
    /// order independently from storage order. Decline changes that could
    /// alter a previous initializer, shadow a call, or introduce a type.
    pub fn extend_layout(
        &self, compiler: &Compiler, prior: &Revision, next: &Revision,
        rows: usize, delta: &mut ProgramImage,
    ) -> Option<Self> where P: Clone {
        use rustydream_image::{ProcId, StringInterner, TypeId};
        if !prior.same_resource_plan(next) { return None; }
        let old = self.current().map_or(&self.retained_code, |b| &b.functions);
        let declarations = |r: &Revision| r.declarations();
        if declarations(next) <= declarations(prior) { return None; }
        fn items(r: &Revision) -> impl Iterator<Item=(&Item,&str)> {
            r.chunks.iter().flat_map(|ch| {
                ch.items.result.get().unwrap().as_ref().unwrap().iter()
                    .map(|item| (item, ch.items.text[item.span.range()].trim_end()))
            })
        }
        let mut original = items(prior).peekable();
        let mut additions = Vec::new();
        let mut order = Vec::with_capacity(old.len());
        let mut slots = Vec::with_capacity(old.len());
        let mut ordinal = 0;
        for (item, source) in items(next) {
            if original.peek().is_some_and(|(before, text)| before.kind == item.kind && *text == source) {
                original.next();
                let n = count(std::slice::from_ref(item));
                for i in ordinal..ordinal+n {
                    order.push(old.get(i)?.clone());
                    slots.push(self.slot(i));
                }
                ordinal += n;
                continue;
            }
            if !matches!(item.kind,ItemKind::Proc | ItemKind::Verb) { return None; }
            let prefix = item.header.split_once('(')?.0.trim();
            let (parent, name) = prefix.rsplit_once('/')?;
            let parent = parent.strip_suffix("/proc").or_else(|| parent.strip_suffix("/verb")).unwrap_or(parent);
            if !prefix.starts_with('/') || parent == "/world" || dm_ir::builtin_names::is_builtin_proc(name) {
                return None;
            }
            let cell = compiler.functions.intern(source);
            let f = cell.result.get_or_init(|| lower::function_item(item)).as_ref().ok()?;
            if f.name != name { return None; }
            let id = ProcId(u32::try_from(rows + additions.len()).ok()?);
            additions.push((order.len(), parent, id));
            slots.push(id.index());
            order.push(cell);
        }
        if additions.is_empty() || original.next().is_some() || ordinal != old.len() { return None; }
        let mut globals = HashMap::new();
        let mut names = std::collections::HashSet::new();
        for (index, _, _) in &additions {
            let name = &order[*index].result.get()?.as_ref().ok()?.name;
            if !names.insert(name.as_str()) { return None; }
        }
        let mut world_slots: std::collections::HashSet<_> = symbols(prior).ok()?.iter().enumerate()
            .filter(|(_, (path,_))| !path[1..].contains('/')).map(|(i,_)| ProcId(self.slot(i) as u32)).collect();
        for (i, cell) in old.iter().enumerate() {
            let f = cell.result.get()?.as_ref().ok()?;
            if names.contains(f.name.as_str()) { return None; }
            let id = ProcId(u32::try_from(self.slot(i)).ok()?);
            if world_slots.contains(&id) {
                globals.entry(f.name.clone()).or_insert(id);
            }
        }
        let mut types = HashMap::new();
        for (i, ty) in delta.types.iter().enumerate() {
            types.insert(std::str::from_utf8(delta.strings.get(ty.path.index())?).ok()?.to_owned(), TypeId(i as u32));
        }
        let mut ranks = vec![usize::MAX; rows + additions.len()];
        for (i,&slot) in slots.iter().enumerate() { *ranks.get_mut(slot)? = i; }
        let mut strings = StringInterner::from_strings(std::mem::take(&mut delta.strings));
        for &(i, parent, id) in &additions {
            if parent.is_empty() {
                globals.insert(order[i].result.get()?.as_ref().ok()?.name.clone(), id);
            }
        }
        for (i, parent, id) in additions {
            let f = order[i].result.get()?.as_ref().ok()?;
            let owner = if parent.is_empty() { None } else { Some(*types.get(parent)?) };
            let row = link::independent(f, parent, owner, &mut strings, &globals)?;
            let list = match owner {
                Some(ty) if f.is_verb => &mut delta.types[ty.index()].verbs,
                Some(ty) => &mut delta.types[ty.index()].procs,
                None => &mut delta.world.global_procs,
            };
            if owner.is_some() && list.windows(2).any(|w| ranks[w[0].index()] > ranks[w[1].index()]) { return None; }
            let pos = list.iter().position(|p| (owner.is_none() && !world_slots.contains(p)) || ranks[p.index()] > i).unwrap_or(list.len());
            if owner.is_none() { world_slots.insert(id); }
            list.insert(pos, id);
            delta.procs.push(row);
        }
        delta.strings = strings.finish();
        Some(Self {
            slots, retained_code: order, archive_ids: self.archive_ids.clone(),
            assets: self.assets.clone(), publication: Default::default(),
            inputs: None, capture: None, archive_digest: OnceLock::new(),
            relocation_pages: self.relocation_pages.clone(), parallel_phases: Default::default(),
        })
    }
}
