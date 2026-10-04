//! Maps current expanded spans to authored locations after symbolic cache reuse.
//! This index never enters semantic lowering identity or a portable memo.
use dm_preprocess::{Origin, PreprocessedProject};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub(crate) struct SourceDebugIndex<'a> {
    line_starts: Vec<usize>,
    origins: std::borrow::Cow<'a, [Origin]>,
    origin_map: Option<&'a dm_preprocess::OriginMap>,
    files: HashMap<&'a Path, String>,
    source_len: usize,
    segmented: Option<dm_syntax::SegmentedSource>,
    project_root: PathBuf,
    directory: PathBuf,
}
impl<'a> SourceDebugIndex<'a> {
    pub(crate) fn check_layout_error(&self)->Result<(),String>{self.segmented.as_ref().map_or(Ok(()),|source|source.check_layout_error())}
    pub fn new(project: &'a PreprocessedProject, project_root: &Path) -> Self {
        let mut line_starts = vec![0];
        line_starts.extend(
            project
                .text
                .bytes()
                .enumerate()
                .filter_map(|(at, byte)| (byte == b'\n').then_some(at + 1)),
        );
        let origins = if project.origin_map.is_some() {
            std::borrow::Cow::Borrowed(project.origins.as_slice())
        } else {
            let mut origins = project.origins.clone();
            origins.sort_by_key(|origin| origin.output_line);
            std::borrow::Cow::Owned(origins)
        };
        let directory = std::env::current_dir().unwrap_or_default();
        let project_root = absolute_lexical(project_root, &directory);
        let mut files = HashMap::new();
        // Normalize each unique file once, using the same lexical policy on both
        // sides. Files need not exist and Windows canonicalization cannot add a
        // verbatim prefix to just one side of the comparison.
        for authored in project.origins.iter().map(|origin| origin.path.as_path())
            .chain(project.origin_map.iter().flat_map(|map| map.paths().map(|path| path.as_path()))) {
            files.entry(authored).or_insert_with(|| {
                let path = absolute_lexical(authored, &directory);
                path.strip_prefix(&project_root)
                    .unwrap_or(&path)
                    .to_string_lossy()
                    .replace('\\', "/")
            });
        }
        Self {
            line_starts,
            origins,
            origin_map: project.origin_map.as_deref(),
            files,
            source_len: project.text.len(),
            segmented: None,
            project_root,
            directory,
        }
    }
    pub fn new_segmented(project: &'a PreprocessedProject, project_root: &Path, source: &dm_syntax::SegmentedSource) -> Self {
        // Build only origin/file metadata; avoid scanning or allocating a global
        // expanded line-start vector. Shared piece indexes resolve current spans.
        let directory = std::env::current_dir().unwrap_or_default();
        let project_root = absolute_lexical(project_root, &directory);
        let origins = std::borrow::Cow::Borrowed(project.origins.as_slice());
        let mut files = HashMap::new();
        for authored in project.dependencies.iter().chain(project.units.iter().map(|unit| &unit.path)) {
            files.entry(authored.as_path()).or_insert_with(|| {
                let path = absolute_lexical(authored, &directory);
                path.strip_prefix(&project_root).unwrap_or(&path).to_string_lossy().replace('\\', "/")
            });
        }
        Self { line_starts: Vec::new(), origins, origin_map: project.origin_map.as_deref(), files, source_len: source.len(), segmented: Some(source.clone()), project_root, directory }
    }
    /// Exact authored line mapping for a bounded declaration range. Byte
    /// displacement outside these declarations does not enter the identity.
    /// Equal body descriptors guarantee equal relative debug byte offsets;
    /// this proof covers every line they can resolve, including missing origins.
    pub(crate) fn range_identity(&self, spans:&[(dm_syntax::Span,dm_syntax::Span)])->Option<String> {
        let mut digest=sha2::Sha256::new();
        use sha2::Digest;
        digest.update(b"dm-authored-range-runs-v2");
        digest.update((spans.len() as u64).to_le_bytes());
        for (header,body) in spans {
            for span in [header,body] {
                if span.start>span.end||span.end>self.source_len {return None;}
                let first=self.line_number(span.start)?;
                // Synthetic end-of-body marks can resolve the following line.
                // Include that endpoint as well as every interior line.
                let last=self.line_number(span.end.min(self.source_len.saturating_sub(1)).max(span.start))?;
                digest.update((last.checked_sub(first)? as u64+1).to_le_bytes());
                if let Some(map)=self.origin_map {
                    let end=last.checked_add(1)?;
                    if !map.visit_line_runs(first,end,|output,path,source,count,stride| {
                        // resolve() exposes only u32 authored lines. Invalid
                        // suffixes remain exact absence gaps in this proof.
                        if source>u32::MAX as usize {return;}
                        let count=if stride==0 {count}else {count.min((u32::MAX as usize-source).saturating_add(1))};
                        if count==0 {return;}
                        let file=self.normalized_file(path);
                        digest.update([1]);digest.update(((output-first) as u64).to_le_bytes());
                        digest.update((file.len() as u64).to_le_bytes());digest.update(file.as_bytes());
                        digest.update((source as u32).to_le_bytes());digest.update((count as u64).to_le_bytes());
                        digest.update([if count==1 {0}else {stride as u8}]);
                    }) {return None;}
                    digest.update([0]); // end of this span; gaps are implicit.
                } else {
                    // Explicit legacy source API has a flat origin vector.
                    // Canonical production maps use the compressed path above.
                    for line in first..=last {
                        match self.resolve_line_borrowed(line) {
                            Some((file,source))=> {digest.update([1]);digest.update(((line-first) as u64).to_le_bytes());digest.update((file.len() as u64).to_le_bytes());digest.update(file.as_bytes());digest.update(source.to_le_bytes());digest.update(1u64.to_le_bytes());digest.update([0]);},
                            None=>{},
                        }
                    }
                    digest.update([0]);
                }
            }
        }
        Some(format!("{:x}",digest.finalize()))
    }
    /// Conservative coarse coverage includes every authored mapping in the
    /// complete interval, including gaps between declarations and synthetic
    /// endpoints. Exact expansion leaves prove its internal span partition.
    pub(crate) fn cover_identity(&self,first:dm_syntax::Span,last:dm_syntax::Span)->Option<String>{
        if first.start>first.end||last.start>last.end||first.start>last.start{return None;}
        self.range_identity(&[(first,dm_syntax::Span::new(first.start,last.end))])
    }
    fn line_number(&self,offset:usize)->Option<usize> {
        if offset>=self.source_len {return None;}
        match &self.segmented{Some(source)=>source.line_number(offset),None=>Some(self.line_starts.partition_point(|start|*start<=offset))}
    }
    pub fn resolve(&self, offset: usize) -> Option<(String, u32)> {
        if offset >= self.source_len {
            return None;
        }
        self.resolve_line(self.line_number(offset)?)
    }
    fn normalized_file(&self,path:&Path)->std::borrow::Cow<'_,str> {
        match self.files.get(path) {
            Some(file)=>std::borrow::Cow::Borrowed(file.as_str()),
            None=> {
                let path=absolute_lexical(path,&self.directory);
                std::borrow::Cow::Owned(path.strip_prefix(&self.project_root).unwrap_or(&path).to_string_lossy().replace('\\',"/"))
            }
        }
    }
    fn resolve_line(&self,line:usize)->Option<(String,u32)> {
        self.resolve_line_borrowed(line).map(|(file,line)|(file.into_owned(),line))
    }
    fn resolve_line_borrowed(&self,line:usize)->Option<(std::borrow::Cow<'_,str>,u32)> {
        let origin = if let Some(map) = self.origin_map {
            map.at_line(line)?
        } else {
            let index=self.origins.partition_point(|origin|origin.output_line<=line).checked_sub(1)?;
            let origin=self.origins.get(index)?;
            if origin.output_line!=line {return None;}
            origin.clone()
        };
        // A macro expansion may produce several output lines from one authored
        // line. The producer's exact origin wins; adding an output delta is false.
        let file=self.normalized_file(origin.path.as_path());
        Some((file, u32::try_from(origin.source_line).ok()?))
    }
}

/// The existing output witness records authored debug observations, separately
/// from dense string IDs. Expanded offsets only select current observations;
/// shifting an unchanged procedure in the expansion does not change identity.
pub(crate) fn authored_debug_identity(
    index: Option<&SourceDebugIndex<'_>>, header: usize, body_base: usize,
    resolved: impl IntoIterator<Item=usize>, unresolved: impl IntoIterator<Item=usize>,
) -> String {
    use sha2::{Digest,Sha256};
    let mut hash=Sha256::new();
    hash.update(b"dm-authored-debug-observations-v1\0");
    let Some(index)=index else {
        hash.update([0]);
        return format!("{:x}",hash.finalize());
    };
    hash.update([1]);
    fn origin(hash:&mut Sha256,index:&SourceDebugIndex<'_>,offset:Option<usize>) {
        match offset.and_then(|offset|index.resolve(offset)) {
            Some((file,line))=>{
                hash.update([1]);hash.update((file.len() as u64).to_le_bytes());
                hash.update(file.as_bytes());hash.update(line.to_le_bytes());
            }
            None=>hash.update([0]),
        }
    }
    hash.update([0]);origin(&mut hash,index,Some(header));
    let mut count=0u64;
    for relative in resolved {
        hash.update([1]);hash.update((relative as u64).to_le_bytes());
        origin(&mut hash,index,body_base.checked_add(relative));count+=1;
    }
    hash.update([2]);hash.update(count.to_le_bytes());count=0;
    for relative in unresolved {
        hash.update([3]);hash.update((relative as u64).to_le_bytes());
        origin(&mut hash,index,body_base.checked_add(relative));count+=1;
    }
    hash.update([4]);hash.update(count.to_le_bytes());
    format!("{:x}",hash.finalize())
}

fn absolute_lexical(path: &Path, directory: &Path) -> PathBuf {
    let absolute = if path.is_absolute() {
        path.to_owned()
    } else {
        directory.join(path)
    };
    let mut output = PathBuf::new();
    for component in absolute.components() {
        match component {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                if output.file_name().is_some() {
                    output.pop();
                }
            }
            _ => output.push(component.as_os_str()),
        }
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn relative_origin_and_relative_project_use_the_same_lexical_namespace() {
        let project = PreprocessedProject {
            text: "statement\n".into(),
            origins: vec![Origin {
                output_line: 1,
                path: PathBuf::from("project/code/../code/test.dm").into(),
                source_line: 7,
            }],
            ..Default::default()
        };
        let index = SourceDebugIndex::new(&project, Path::new("project/./nested/.."));
        assert_eq!(index.resolve(0), Some(("code/test.dm".into(), 7)));
    }
    #[test]
    fn inserted_source_and_macro_lines_use_current_authored_origins() {
        let owned_root = std::env::current_dir().unwrap().join("project");
        let root = owned_root.as_path();
        let project = PreprocessedProject {
            text: "first\nmacro-a\nmacro-b\nlast\n".into(),
            origins: vec![
                Origin {
                    output_line: 1,
                    path: root.join("code/a.dm").into(),
                    source_line: 4,
                },
                Origin {
                    output_line: 2,
                    path: root.join("code/a.dm").into(),
                    source_line: 8,
                },
                Origin {
                    output_line: 3,
                    path: root.join("code/a.dm").into(),
                    source_line: 8,
                },
                Origin {
                    output_line: 4,
                    path: root.join("code/b.dm").into(),
                    source_line: 17,
                },
            ],
            ..Default::default()
        };
        let index = SourceDebugIndex::new(&project, root);
        assert_eq!(index.resolve(0), Some(("code/a.dm".into(), 4)));
        assert_eq!(index.resolve(14), Some(("code/a.dm".into(), 8)));
        assert_eq!(index.resolve(22), Some(("code/b.dm".into(), 17)));
        assert_eq!(index.resolve(project.text.len()), None);
        let sparse = PreprocessedProject {
            text: "first\nsecond\n".into(),
            origins: vec![Origin {
                output_line: 1,
                path: root.join("code/a.dm").into(),
                source_line: 4,
            }],
            ..Default::default()
        };
        assert_eq!(SourceDebugIndex::new(&sparse, root).resolve(6), None);
    }
}
