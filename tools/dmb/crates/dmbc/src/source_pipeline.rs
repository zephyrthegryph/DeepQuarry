//! Cache admission and lexical work use the build executor. Blocking input
//! reads have a separate bounded window, only opened for a substantial miss
//! set. A worker receives bytes only after the provider recorded their proof.
use super::*;
use crate::input_snapshot::{RecordingInputs, SnapshotProvider};

pub(super) fn read<P: SnapshotProvider + Sync>(
    provider: &RecordingInputs<P>,
    executor: &dm_exec::BuildExecutor,
    paths: &[PathBuf],
) -> Result<Vec<Option<Arc<PreparedSource>>>, NativeInputError> {
    if !provider.has_source_owner() || paths.len() < 128 {
        return NativeInputs::batch(provider, executor, paths);
    }
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut rows = vec![None; paths.len()];
        let mut pending = vec![false; paths.len()];
        let stride = paths.len().div_ceil(executor.workers() * 8);
        {
            let _lookup = dm_profile::detail_timer("inputs.admit_sources");
            executor.scope(|scope| {
                for ((names, slots), flags) in paths
                    .chunks(stride)
                    .zip(rows.chunks_mut(stride))
                    .zip(pending.chunks_mut(stride))
                {
                    scope.spawn(move |_| {
                        for ((path, slot), miss) in names.iter().zip(slots).zip(flags) {
                            match provider.lookup_source(path) {
                                Ok(Some(source)) => *slot = Some(source),
                                Ok(None) => *miss = true,
                                Err(_) => {} // speculative, defer to the ordered provider
                            }
                        }
                    });
                }
            });
        }
        let misses: Vec<_> = pending
            .into_iter()
            .enumerate()
            .filter_map(|(i, miss)| miss.then_some(i))
            .collect();
        let _pipeline = dm_profile::detail_timer("inputs.read_pipeline");
        let output = Mutex::new(rows);
        executor.read_pipeline(
            misses.len(),
            |index| provider.read_source_bytes(&paths[misses[index]]),
            |index, result| {
                let i = misses[index];
                if let Ok(source) =
                    result.and_then(|bytes| provider.finish_source(&paths[i], bytes))
                {
                    output.lock().unwrap()[i] = Some(source);
                }
            },
        );
        output.into_inner().unwrap()
    }))
    .map_err(|_| NativeInputError::InternalPreparation {
        message: "source pipeline worker panicked".into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input_snapshot::{FileSystemInputs, PreparedInputArtifacts};

    #[test]
    fn batch_preserves_slots_and_rechecks_bytes_across_revisions() {
        let dir = std::env::temp_dir().join(format!(
            "source-pipeline-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&dir).unwrap();
        let paths: Vec<_> = (0..150).map(|n| dir.join(format!("{n}.dm"))).collect();
        for (n, p) in paths.iter().enumerate().skip(1) {
            std::fs::write(p, format!("return {n}\r\n")).unwrap();
        }
        for workers in [1, 4] {
            let owner = Arc::new(PreparedInputArtifacts::default());
            let executor = dm_exec::BuildExecutor::new(workers).unwrap();
            for replacement in [21, 99] {
                std::fs::write(&paths[21], format!("return {replacement}\r\n")).unwrap();
                let provider = RecordingInputs::new(FileSystemInputs, u128::MAX)
                    .with_exact_reuse(true)
                    .with_prepared_sources(Some(owner.clone()));
                let rows = read(&provider, &executor, &paths).unwrap();
                assert!(rows[0].is_none());
                for (n, source) in rows.iter().enumerate().skip(1) {
                    let expected = if n == 21 { replacement } else { n };
                    assert_eq!(
                        source.as_ref().unwrap().original().as_str(),
                        format!("return {expected}\n")
                    );
                }
                provider.finish_prepared().unwrap();
            }
        }
        for path in paths.iter().skip(1) {
            std::fs::remove_file(path).unwrap();
        }
        std::fs::remove_dir(dir).unwrap();
    }
}
