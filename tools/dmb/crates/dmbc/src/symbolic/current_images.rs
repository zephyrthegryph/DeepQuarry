//! Immutable image linking on the existing request executor, in canonical order.
use super::*;
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Mutex,
};

struct Job<'a> {
    frozen: &'a Arc<FrozenProc>,
    origins: &'a crate::debug_sources::FrozenDebugOrigins,
    features: BytecodeFeatures,
    owner: &'a Arc<latest_image::LatestImage>,
    /// The tally of the job's kind (units, helpers, initializers).
    tally: &'a latest_image::ImageTally,
}
fn image(job: &Job<'_>, tables: &LinkTables) -> Result<CurrentImage, IntegrationError> {
    CurrentImage::issue(job.frozen, job.origins, tables, job.features, job.owner, job.tally)
}
fn images(
    jobs: &[Job<'_>],
    tables: &LinkTables,
    executor: Option<&dm_exec::BuildExecutor>,
) -> Result<Vec<CurrentImage>, IntegrationError> {
    let Some(executor) = executor.filter(|executor| executor.workers() > 1 && jobs.len() > 1)
    else {
        return jobs.iter().map(|job| image(job, tables)).collect();
    };
    // Workers take the jobs in chunks: one claim and one result slot per chunk, not per image.
    const CHUNK: usize = 512;
    let chunks: Vec<&[Job<'_>]> = jobs.chunks(CHUNK).collect();
    let next = AtomicUsize::new(0);
    let results: Vec<_> = (0..chunks.len()).map(|_| Mutex::new(None)).collect();
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        executor.scope(|scope| {
            for _ in 0..executor.workers().min(chunks.len()) {
                let next = &next;
                let results = &results;
                let chunks = &chunks;
                scope.spawn(move |_| {
                    let _profile = dm_profile::stage("linking.current_images");
                    loop {
                        let index = next.fetch_add(1, Ordering::Relaxed);
                        let Some(chunk) = chunks.get(index) else {
                            break;
                        };
                        let images: Vec<_> = chunk.iter().map(|job| image(job, tables)).collect();
                        *results[index]
                            .lock()
                            .expect("current image result lock poisoned") = Some(images);
                    }
                });
            }
        })
    }))
    .map_err(|_| IntegrationError::CurrentImageWorker("worker panicked".into()))?;
    let mut images = Vec::with_capacity(jobs.len());
    for result in results {
        let chunk = result
            .into_inner()
            .map_err(|_| IntegrationError::CurrentImageWorker("result lock poisoned".into()))?
            .ok_or_else(|| IntegrationError::CurrentImageWorker("worker omitted image".into()))?;
        for image in chunk {
            images.push(image?);
        }
    }
    Ok(images)
}

pub(super) fn issue(
    units: &mut [FrozenUnit],
    helpers: &mut [FrozenHelper],
    initializers: &mut [FrozenInitializer],
    tables: &LinkTables,
    executor: Option<&dm_exec::BuildExecutor>,
) -> Result<(), IntegrationError> {
    // One tally per kind, so the detail line says which kind was bound again.
    // Initializers by identity kind: global, class, map, modified.
    let tallies: [latest_image::ImageTally; 6] = Default::default();
    let jobs: Vec<_> = units
        .iter()
        .map(|unit| Job {
            frozen: &unit.frozen,
            origins: &unit.lowered.debug_origins,
            features: unit.features,
            owner: &unit.image_owner,
            tally: &tallies[0],
        })
        .chain(helpers.iter().map(|unit| Job {
            frozen: &unit.frozen,
            origins: &unit.debug_origins,
            features: unit.features,
            owner: &unit.image_owner,
            tally: &tallies[1],
        }))
        .chain(initializers.iter().map(|unit| Job {
            frozen: &unit.frozen,
            origins: &unit.debug_origins,
            features: unit.features,
            owner: &unit.image_owner,
            tally: &tallies[match unit.identity {
                dm_link::InitializerIdentity::Global => 2,
                dm_link::InitializerIdentity::Class(_) => 3,
                dm_link::InitializerIdentity::Map { .. } => 4,
                dm_link::InitializerIdentity::Modified(_) => 5,
            }],
        }))
        .collect();
    // Scope joins all workers. Ordered collect returns the same first error as
    // the serial units -> helpers -> initializers traversal, without publishing
    // any partial certificate set to the caller.
    let images = images(&jobs, tables, executor);
    {
        use std::sync::atomic::Ordering::Relaxed;
        let sum = |field: fn(&latest_image::ImageTally) -> &std::sync::atomic::AtomicUsize| {
            tallies.iter().map(|tally| field(tally).load(Relaxed)).sum::<usize>()
        };
        let (same, carried, bound) = (sum(|t| &t.same), sum(|t| &t.carried), sum(|t| &t.bound));
        dm_profile::detail_note(format_args!(
            "detail link.images same={same} carried={carried} bound={bound} (units {}, helpers {}, initializers: global {}, class {}, map {}, modified {}) moved={} removed={}",
            tallies[0].bound.load(Relaxed),
            tallies[1].bound.load(Relaxed),
            tallies[2].bound.load(Relaxed),
            tallies[3].bound.load(Relaxed),
            tallies[4].bound.load(Relaxed),
            tallies[5].bound.load(Relaxed),
            tables.delta().map_or(0, |delta| delta.moved.len()),
            tables.delta().map_or(0, |delta| delta.removed.len()),
        ));
        if super::link_sources::verify_enabled() {
            crate::daemon_eprintln!(
                "native link image verify: {carried} carried, {} mismatches",
                sum(|t| &t.mismatches)
            );
        }
    }
    let images = images?;
    drop(jobs);
    let slots = units
        .iter_mut()
        .map(|unit| &mut unit.current_image)
        .chain(helpers.iter_mut().map(|unit| &mut unit.current_image))
        .chain(initializers.iter_mut().map(|unit| &mut unit.current_image));
    for (slot, image) in slots.zip(images) {
        *slot = Some(image);
    }
    Ok(())
}
