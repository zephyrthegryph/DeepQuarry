//! Semantic expansion identity excludes the consumed-input license. A source
//! edit may change that license while preserving every observable emitted effect.
use super::*;

#[derive(Serialize)]
struct Effects<'a> {
    maps: &'a [PathBuf], skins: &'a [PathBuf],
    manifests: &'a [(String, PathBuf, usize)], origins: &'a DiskOrigins,
    units: Vec<(&'a Path, usize, usize, usize)>,
    unit_digests: Vec<[u8;32]>, parents: &'a [Option<usize>],
    diagnostics: &'a [Diagnostic], macros: &'a BTreeMap<String, Option<Macro>>,
    directories: &'a [FileDirChange],
}
struct HashWriter(Sha256);
impl std::io::Write for HashWriter {
    fn write(&mut self, bytes:&[u8])->std::io::Result<usize>{self.0.update(bytes);Ok(bytes.len())}
    fn flush(&mut self)->std::io::Result<()>{Ok(())}
}
impl CachedUnit {
    /// Hash authored output and all ordered side effects, never source/readset
    /// digests. Text segmentation is deliberately absent from the identity.
    pub(super) fn effect_identity(&self,pieces:Option<&[Arc<str>]>)->Option<[u8;32]> {
        let emission=self.output_emission.as_ref()?;
        if self.unit_emissions.len()!=self.units.len(){return None;}
        let text_len=self.output_extent;
        let mut hash=HashWriter(Sha256::new());hash.0.update(b"dm-expansion-effects-v2-canonical\0");
        hash.0.update((text_len as u64).to_le_bytes());
        let _=pieces;hash.0.update(emission.digest);
        // Metadata is bounded by the existing producer receipt admission. Only
        // compact borrowed unit extents are staged; text/maps/macros are streamed.
        let effects=Effects{maps:&self.map_includes,skins:&self.skin_includes,
            manifests:&self.manifest_lines,origins:&self.origins,
            units:self.units.iter().map(|unit|(unit.path.as_path(),unit.output_span.start,unit.output_span.end,unit.source_lines)).collect(),
            unit_digests:self.unit_emissions.iter().map(|unit|unit.digest).collect(),parents:&self.unit_parents,
            diagnostics:&self.diagnostics,macros:&self.macro_changes,directories:&self.file_dir_changes};
        serde_json::to_writer(&mut hash,&effects).ok()?;Some(hash.0.finalize().into())
    }
}
