//! Production frontend consumes shared expansion pieces. Contiguous strings
//! exist only for one bounded structural chunk or requested procedure range.
use super::*;
use dm_syntax::SegmentedSource;

impl OutlineSession {
    pub fn set_segmented_source(&mut self, source: SegmentedSource) {
        self.segmented_source = Some(source);
        self.last_source = None;
    }
    pub fn segmented_source(&self) -> Option<&SegmentedSource> {
        self.segmented_source.as_ref()
    }

    /// Immutable local-coordinate declaration fragments with a source offset
    /// sidecar. Consumers can traverse borrowed nodes and translate spans at the
    /// boundary instead of rebuilding an owned whole-project AST.
    pub fn declaration_fragments_segmented(
        &mut self,
        source: &SegmentedSource,
    ) -> Result<Vec<(usize, Arc<AstFile>)>, String> {
        self.snapshot_segmented(source, false, false)?;
        Ok(self.last_layout.iter().map(|(offset, chunk)| (*offset, Arc::clone(&chunk.ast))).collect())
    }

    /// License a source query against the exact current immutable chunk producer.
    /// Expanded offsets are locators, not part of the reusable result identity.
    pub(crate) fn declaration_chunk_identity(&self, offset: usize, source: &Arc<AstFile>) -> Option<&str> {
        let index = self.last_layout.binary_search_by_key(&offset, |(at, _)| *at).ok()?;
        let chunk = &self.last_layout[index].1;
        Arc::ptr_eq(source, &chunk.ast).then_some(chunk.digest.as_str())
    }

    /// Visit only the producer's immutable authored inventory, in original
    /// recursive order. Unknown/re-written chunks retain the normal traversal.
    pub(crate) fn visit_declaration_procedures<'a>(&self,offset:usize,source:&'a Arc<AstFile>,output:&mut Vec<(&'a Item,usize)>)->bool {
        let Ok(index)=self.last_layout.binary_search_by_key(&offset,|(at,_)|*at)else{return false;};
        let chunk=&self.last_layout[index].1;
        if !Arc::ptr_eq(source,&chunk.ast){return false;}
        let Some(paths)=&chunk.procedure_paths else{return false;};
        let entry=output.len();
        for path in paths.iter(){
            let mut items=source.items.as_slice();let mut resolved=None;
            for index in path {let Some(item)=items.get(*index)else{output.truncate(entry);return false;};resolved=Some(item);items=&item.children;}
            let Some(item)=resolved else{output.truncate(entry);return false;};
            if !matches!(item.kind,ItemKind::Proc|ItemKind::Verb){output.truncate(entry);return false;}
            output.push((item,offset));
        }
        true
    }

    /// Body identity lookup in source-order fragments, without constructing a
    /// project-sized span-to-String map for every request.
    pub fn procedure_digest_at(&self, span: Span) -> Option<&str> {
        let index = self.last_layout.partition_point(|(offset, _)| *offset <= span.start).checked_sub(1)?;
        let (offset, chunk) = &self.last_layout[index];
        let local_start = span.start.checked_sub(*offset)?;
        let index = chunk.fragments.partition_point(|fragment| fragment.descriptor.start < local_start);
        let fragment = chunk.fragments.get(index)?;
        (fragment.descriptor.start == local_start && offset+fragment.descriptor.end == span.end).then_some(fragment.digest.as_str())
    }

    /// Exact immutable expansion leaves covering an authored procedure range.
    /// Whole boundary chunks are included conservatively; moving the same leaves
    /// in expanded coordinates does not change their identity.
    pub(crate) fn procedure_range_identity(&self,first:Span,last:Span)->Option<[u8;32]>{
        if first.start>first.end||last.start>last.end||first.start>last.start{return None;}
        let begin=self.last_layout.partition_point(|(offset,_)|*offset<=first.start).checked_sub(1)?;
        let end=self.last_layout.partition_point(|(offset,_)|*offset<=last.start).checked_sub(1)?;
        let (first_offset,first_chunk)=self.last_layout.get(begin)?;let (last_offset,last_chunk)=self.last_layout.get(end)?;
        if first.end>*first_offset+first_chunk.source_len||last.end>*last_offset+last_chunk.source_len{return None;}
        let leaves:Vec<_>=self.last_layout.get(begin..=end)?.iter().map(|(_,chunk)|(&chunk.digest,chunk.source_len)).collect();
        crate::content_hash::compact(b"authored-range-expansion-leaves-v1",&(first.start-first_offset,last.end-last_offset,leaves))
    }

    /// Shared query surface for lints, documentation and analysis export.
    /// This uses the same persisted declaration fragments as native emission.
    pub fn analysis_view_segmented(&mut self,source:&SegmentedSource,builtin_image:&[u8]) -> Result<dm_analysis::FrontendView,Vec<String>> {
        self.snapshot_segmented(source,false,false).map_err(|error|vec![error])?;
        let fragments: Vec<_>=self.last_layout.iter().map(|(offset,chunk)|dm_analysis::FrontendFragment {
            id:chunk.digest.clone(),source_offset:*offset,source_len:chunk.source_len,ast:Arc::clone(&chunk.ast),
            procedures:chunk.fragments.iter().map(|fragment|dm_analysis::ProcedureFragment {
                symbol:fragment.descriptor.path.clone(),local_span:Span::new(fragment.descriptor.start,fragment.descriptor.end),body_digest:fragment.digest.clone(),
            }).collect::<Vec<_>>().into(),
        }).collect();
        let declarations=crate::declarations::lower_fragment_declarations(&fragments)?;
        let declarations=dm_semantics::DeclarationIndex::build(declarations).map_err(|errors|errors.into_iter().map(|error|format!("{error:?}")).collect::<Vec<_>>())?;
        let resolved=crate::bootstrap::analysis_resolved_model(&mut self.canonical,&fragments,source,builtin_image,self.cache_root.as_deref()).map_err(|error|vec![error])?;
        source.check_layout_error().map_err(|error|vec![error])?;
        Ok(dm_analysis::FrontendView {fragments:fragments.into(),declarations:Arc::new(declarations),resolved:Some(resolved)})
    }

    pub fn evict_segmented_payloads(&mut self) {
        if let Some(source)=self.segmented_source.as_mut() {source.evict_payloads();}
    }

    pub fn compact_snapshot_segmented(
        &mut self,
        source: &SegmentedSource,
    ) -> Result<(AstFile, SourceOutline), String> {
        self.snapshot_segmented(source, true, true)
    }
    /// Canonical builds need declaration nodes and body identities, never an
    /// all-procedure collection of copied body text.
    pub fn compact_declarations_segmented(
        &mut self,
        source: &SegmentedSource,
    ) -> Result<(AstFile, HashMap<(usize, usize), String>), String> {
        let (ast, _) = self.snapshot_segmented(source, false, true)?;
        let mut digests = HashMap::new();
        for (offset, chunk) in &self.last_layout {
            for fragment in &chunk.fragments {
                digests.insert(
                    (
                        offset + fragment.descriptor.start,
                        offset + fragment.descriptor.end,
                    ),
                    fragment.digest.clone(),
                );
            }
        }
        Ok((ast, digests))
    }
    fn snapshot_segmented(
        &mut self,
        source: &SegmentedSource,
        capture_bodies: bool,
        capture_ast: bool,
    ) -> Result<(AstFile, SourceOutline), String> {
        self.db = crate::Database::default();
        self.stats = OutlineStats::default();
        let limit = std::env::var("DM_BUILD_MAX_PARSE_CHUNK_BYTES")
            .ok()
            .and_then(|value| value.parse::<usize>().ok())
            .unwrap_or(1024 * 1024);
        // Jobs retain only source ranges and immutable cache references. Workers
        // borrow a single piece, allocating only a chunk crossing piece edges.
        let mut jobs = Vec::new();
        let mut transitions = std::mem::take(&mut self.segment_chunks);
        let report = source.for_each_chunk_identity_cached(&mut transitions, CHUNK_TARGET, limit, |span, digest| {
            let cached = self.chunks.get(digest).map(|entry| Arc::clone(&entry.parsed));
            jobs.push((span.start, span.end-span.start, digest.to_owned(), cached));
        });
        self.stats.boundary_scanned_bytes = transitions.scanned_bytes;
        self.segment_chunks = transitions;
        let report = report?;
        if report.skipped_declarations != 0 {
            return Err(format!("{} declarations exceed the parse chunk limit of {limit} bytes", report.skipped_declarations));
        }
        let cache_root = self.cache_root.as_deref();
        let limits=dm_work::WorkLimits::configured();
        let estimate=|job:&(usize,usize,String,Option<Arc<ParsedChunk>>)|if job.3.is_some(){1}else{job.1.saturating_mul(16).saturating_add(4096)};
        let window_cost=|window:&[(usize,usize,String,Option<Arc<ParsedChunk>>)]|window.iter().map(&estimate).fold(0usize,usize::saturating_add);
        let mut windows=Vec::new();let mut start=0;
        while start<jobs.len(){let mut end=start+1;let mut cost=estimate(&jobs[start]);
            while end<jobs.len()&&end-start<16&&cost.saturating_add(estimate(&jobs[end])).saturating_add(24*1024*1024)<=limits.max_active_bytes{cost=cost.saturating_add(estimate(&jobs[end]));end+=1;}
            windows.push(&jobs[start..end]);start=end;
        }
        let results = dm_work::map_ordered(
            &windows,
            limits,
            |window|{let cost=window_cost(window);if cost.saturating_add(24*1024*1024)<=limits.max_active_bytes{cost+24*1024*1024}else{cost}},
            |window| {
                let mut restored=vec![None;window.len()];
                let batch_admitted=window_cost(window).saturating_add(24*1024*1024)<=limits.max_active_bytes;
                if !capture_bodies && batch_admitted {
                    if let Some(root)=cache_root {
                        let requests=window.iter().enumerate().filter(|(_,job)|job.3.is_none()).map(|(index,job)|(index,job.2.clone(),job.1)).collect::<Vec<_>>();
                        let names=requests.iter().map(|(_,digest,len)|(digest.clone(),*len)).collect::<Vec<_>>();
                        if !names.is_empty(){
                            if let Err(error)=artifacts::read_many(root,&names,|index,stored|{
                                let original=requests[index].0;let job=&window[original];
                                restored[original]=restore_stored_fragment_segmented(source,Span::new(job.0,job.0+job.1),&job.2,stored);
                            }){if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE structural artifact batch miss: {error}");}}
                        }
                    }
                }
                window.iter().enumerate().map(|(index,job)| {
                    if let Some(cached)=&job.3{return Ok(Arc::clone(cached));}
                    if let Some(cached)=restored[index].take(){return Ok(cached);}
                    let span=Span::new(job.0,job.0+job.1);
                    if !batch_admitted&&!capture_bodies&&!capture_ast{if let Some(root)=cache_root{if let Some(cached)=restore_fragment_segmented(source,span,&job.2,root){return Ok(cached);}}}
                    let text=source.try_slice(span)?;
                    parse_fragment(&text,&job.2,cache_root)
                }).collect::<Vec<Result<Arc<ParsedChunk>,String>>>()
            },
        ).map_err(|error| format!("frontend worker failure: {error:?}"))?.into_iter().flatten().collect::<Vec<_>>();
        let mut publication=structural_publication(self._syntax_artifacts.as_ref());
        let mut ordered = Vec::with_capacity(jobs.len());
        let mut literals = Vec::new();
        for (job, result) in jobs.into_iter().zip(results) {
            let parsed = result?;
            self.stats.chunks += 1;
            if job.3.is_some() {
                self.stats.memory_hits += 1;
            } else {
                self.stats.disk_hits += usize::from(parsed.disk_hit);
                self.stats.parsed_chunks += usize::from(!parsed.disk_hit);
                self.stats.scanned_procedures += parsed.fragments.len();
            }
            // Canonical compilation already queried the dedicated persistent
            // resource inventory. Re-reading every literal here would hydrate
            // the same lazy chunk for each individual resource, even on AST hits.
            if (capture_bodies || capture_ast) && !parsed.resources.is_empty() {
                let text=source.try_slice(Span::new(job.0,job.0+job.1))?;
                for span in &parsed.resources {
                    let literal=text.get(span.range()).ok_or("invalid cached resource span")?;
                    if literal.as_bytes().first()!=Some(&39) {return Err("invalid cached resource literal".into());}
                    literals.push(literal.to_owned());
                }
            }
            if job.3.is_none(){publish_parsed(&mut publication,&parsed);}
            ordered.push((job.0, parsed));
        }
        finish_structural_publication(&mut publication);
        let ast = if capture_ast {
            compact_ast(&ordered)
        } else {
            AstFile::default()
        };
        let outline = if capture_bodies {
            assemble_segmented_outline(source, &ordered)?
        } else {
            SourceOutline {
                abi_digest: String::new(),
                procedures: BTreeMap::new(),
            }
        };
        if capture_bodies || capture_ast { self.last_resource_literals = literals; }
        self.chunks.clear();
        self.resident_bytes = 0;
        let layout_cost = ordered.capacity() * std::mem::size_of::<(usize, Arc<ParsedChunk>)>();
        let budget = self
            .cache_budget
            .saturating_sub(layout_cost + self.segment_chunks.resident_bytes());
        for (_, chunk) in &mut ordered {
            if self.chunks.contains_key(&chunk.digest) {
                continue;
            }
            let compact = if chunk.fragments.iter().all(|fragment| fragment.source.is_none()) {
                Arc::clone(chunk)
            } else {
                Arc::new(chunk.without_bodies())
            };
            let cost = compact.resident_bytes + compact.digest.len() + 256;
            if self.resident_bytes + cost <= budget && self.chunks.len() < 8192 {
                self.resident_bytes += cost;
                self.chunks.insert(
                    compact.digest.clone(),
                    CachedChunk {
                        parsed: Arc::clone(&compact),
                    },
                );
                *chunk = compact;
            }
        }
        // The current semantic projection must be complete even when decoded
        // cache retention exceeds its soft budget. Trimming may release this
        // layout after publication, never silently omit declarations.
        let mut charged = std::collections::HashSet::new();
        for (_, chunk) in &ordered {
            if charged.insert(chunk.digest.as_str()) && !self.chunks.contains_key(&chunk.digest) {
                self.resident_bytes += chunk.resident_bytes+chunk.digest.len()+256;
            }
        }
        self.last_layout = ordered;
        self.last_limit = limit;
        self.db = crate::Database::default();
        source.check_layout_error()?;
        Ok((ast, outline))
    }

    pub fn resource_literals_segmented(
        &mut self,
        source: &SegmentedSource,
    ) -> Result<Vec<String>, String> {
        let mut jobs = Vec::new();
        let mut transitions = std::mem::take(&mut self.segment_chunks);
        let limit = std::env::var("DM_BUILD_MAX_PARSE_CHUNK_BYTES").ok().and_then(|v| v.parse().ok()).unwrap_or(1024 * 1024);
        let result = source.for_each_chunk_identity_cached(&mut transitions, CHUNK_TARGET, limit, |span, digest| {
            jobs.push((span.start, span.end-span.start, digest.to_owned()));
        });
        self.stats.boundary_scanned_bytes = transitions.scanned_bytes;
        self.segment_chunks = transitions;
        result?;
        let literals = self.resource_queries.query_ranges(source, &jobs)?;
        self.resource_queries.flush();
        self.last_resource_literals = literals.clone();
        source.check_layout_error()?;
        Ok(literals)
    }
}

fn assemble_segmented_outline(
    source: &SegmentedSource,
    chunks: &[(usize, Arc<ParsedChunk>)],
) -> Result<SourceOutline, String> {
    let mut counts = HashMap::<&str, usize>::new();
    for (_, chunk) in chunks {
        for fragment in &chunk.fragments {
            *counts.entry(&fragment.descriptor.path).or_default() += 1;
        }
    }
    let mut abi = Sha256::new();
    let mut procedures = BTreeMap::new();
    let mut previous_chunk = 0;
    for (offset, chunk) in chunks {
        let gap = source
            .try_slice(Span::new(previous_chunk, *offset))?;
        abi.update(gap.as_bytes());
        let text = source
            .try_slice(Span::new(*offset, *offset + chunk.source_len))?;
        let mut previous = 0;
        for fragment in &chunk.fragments {
            let descriptor = &fragment.descriptor;
            abi.update(text[previous..descriptor.start].as_bytes());
            let patchable = fragment.locally_patchable && counts[descriptor.path.as_str()] == 1;
            if patchable {
                abi.update(text[descriptor.start..descriptor.header_end].as_bytes());
                abi.update(b"\0BODY\0");
            } else {
                abi.update(text[descriptor.start..descriptor.end].as_bytes());
            }
            procedures.insert(
                descriptor.path.clone(),
                ProcedureSource {
                    source: fragment.source.as_ref().map_or_else(
                        || Arc::from(&text[descriptor.start..descriptor.end]),
                        Arc::clone,
                    ),
                    digest: fragment.digest.clone(),
                    patchable,
                },
            );
            previous = descriptor.end;
        }
        abi.update(text[previous..].as_bytes());
        previous_chunk = offset + chunk.source_len;
    }
    abi.update(
        source
            .try_slice(Span::new(previous_chunk, source.len()))?
            .as_bytes(),
    );
    Ok(SourceOutline {
        abi_digest: format!("{:x}", abi.finalize()),
        procedures,
    })
}

/// Resource inventory is a lexical query, independent of declaration/body ASTs.
/// Compact results persist separately, so trimming syntax cannot discard assets.
pub(super) struct ResourceLiteralQueries {
    entries: HashMap<String, Arc<[String]>>,
    bytes: usize,
    store: Option<dm_store::Store>,
    dirty: Vec<dm_store::Change>,
    namespace: String,
}
impl ResourceLiteralQueries {
    pub fn new(root: Option<&std::path::Path>) -> Self {
        Self {
            entries: HashMap::new(),
            bytes: 0,
            store: root
                .and_then(|root| crate::cache_store::open(root.join("resource-literals.redb")).ok()),
            dirty: Vec::new(),
            namespace: format!("resource-literals-v1-{}", env!("DM_EMISSION_FINGERPRINT")),
        }
    }
    pub fn resident_bytes(&self) -> usize {
        self.bytes
            + self
                .dirty
                .iter()
                .map(|change| match change {
                    dm_store::Change::Put(_, bytes) => bytes.len() + 128,
                    _ => 128,
                })
                .sum::<usize>()
    }
    fn query_ranges(&mut self, source: &SegmentedSource, jobs: &[(usize, usize, String)]) -> Result<Vec<String>, String> {
        let missing: Vec<_> = jobs.iter().filter(|job| !self.entries.contains_key(&job.2)).map(|job| dm_store::Key::new(&self.namespace, &job.2)).collect();
        let mut disk = BTreeMap::new();
        // Bound each hydration window. An optional oversized/missing cache node
        // derives from its authoritative source chunk through the same query.
        if let Some(store)=&self.store {
            for keys in missing.chunks(512) {
                if let Ok(records)=store.read_many_bounded(keys,8*1024*1024,8*1024*1024,None) {
                    for (key,bytes) in keys.iter().zip(records.values) {
                        if let Some(values)=bytes.and_then(|bytes|{
                            use serde::de::DeserializeSeed;
                            let mut decoder=serde_json::Deserializer::from_slice(&bytes);
                            let values=dm_store::BoundedTextListSeed{max_items:16*1024,max_item_bytes:16*1024,max_total_bytes:8*1024*1024}.deserialize(&mut decoder).ok()?;
                            decoder.end().ok()?;Some(values)
                        }) {
                            disk.insert(key.clone(),Arc::<[String]>::from(values));
                        }
                    }
                }
            }
        }
        let mut cached: Vec<_> = jobs.iter().map(|job| {
            let cached = self.entries.get(&job.2).cloned().or_else(|| disk.get(&dm_store::Key::new(&self.namespace, &job.2)).cloned());
            cached
        }).collect();
        // Cached lexical nodes are already query results. Schedule only misses;
        // sending every unchanged node through the worker queue adds work in
        // proportion to the whole project even for a single changed chunk.
        let candidates:Vec<_>=jobs.iter().enumerate().filter(|(index,_)|cached[*index].is_none()).collect();
        let results = dm_work::map_ordered(&candidates, dm_work::WorkLimits::configured(),
            |(_, job)| job.1.saturating_mul(2).saturating_add(1024),
            |(index, job)| {
                let text = source.try_slice(Span::new(job.0, job.0+job.1))?;
                let mut values = Vec::new();
                crate::bootstrap::resource_scan::visit_resources(&text, &mut |value| values.push(value.to_owned()));
                Ok::<_, String>((*index, Arc::<[String]>::from(values)))
            }).map_err(|error| format!("resource query worker failure: {error:?}"))?;
        let mut dirty_bytes=self.dirty.iter().map(|row|match row{dm_store::Change::Put(_,bytes)=>bytes.len()+128,_=>128}).sum::<usize>();
        for result in results {
            let (index,values)=result?;
            // Cache admission is optional, but an unpublished window remains
            // bounded and retryable. Failed publication must not pretend that
            // its byte budget became available for more results.
            let mut encoded=dm_store::BoundedBytes::new(8*1024*1024-128);
            if values.len()<=16*1024&&values.iter().all(|value|value.len()<=16*1024)
                &&serde_json::to_writer(&mut encoded,&*values).is_ok() {
                let charge=encoded.len()+128;
                if self.dirty.len()>=1024||dirty_bytes.saturating_add(charge)>8*1024*1024 {
                    if self.flush(){dirty_bytes=0;}
                }
                if self.dirty.len()<1024&&dirty_bytes.saturating_add(charge)<=8*1024*1024 {
                    dirty_bytes+=charge;
                    self.dirty.push(dm_store::Change::Put(dm_store::Key::new(&self.namespace,&jobs[index].2),encoded.into_inner()));
                }
            }
            cached[index]=Some(values);
        }
        let mut output = Vec::new();
        for (job, values) in jobs.iter().zip(cached) {
            let values=values.ok_or("resource query result missing")?;
            output.extend(values.iter().cloned());
            if self.entries.contains_key(&job.2) { continue; }
            let charge = job.2.len()+128+values.len()*std::mem::size_of::<String>()+values.iter().map(String::capacity).sum::<usize>();
            // An overflow node remains a durable query hit on the next request.
            // Preserve existing bounded proofs rather than clearing every node.
            if self.bytes.saturating_add(charge)<=8*1024*1024 { self.entries.insert(job.2.clone(),values); self.bytes+=charge; }
        }
        Ok(output)
    }
    fn flush(&mut self)->bool {
        if self.dirty.is_empty(){return true;}
        if let Some(store) = &self.store {
            if !matches!(store.commit(&[], &self.dirty, None),Ok(dm_store::Commit::Applied)) {
                return false;
            }
        }
        self.dirty.clear();
        true
    }
}
