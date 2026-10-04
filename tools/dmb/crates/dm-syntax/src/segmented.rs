//! Shared expanded source with bounded contiguous views at parser boundaries.
use crate::{Span, ChunkReport};
use std::{borrow::Cow, sync::Arc, collections::HashMap, hash::{Hash, Hasher}};

/// An immutable source payload provider. Implementations retain the owning
/// generation and bound their read by the requested authenticated extent.
pub trait SegmentBacking: Send + Sync + std::fmt::Debug + std::any::Any {
    /// Producers may recognize their own immutable transport to reuse whole
    /// addressed pieces. Unknown providers retain the verified read fallback.
    fn as_any(&self)->&dyn std::any::Any;
    fn read(&self, expected_len: usize) -> Result<Arc<str>, String>;
    /// Resident descriptor and lifetime metadata; excludes latent disk bytes.
    fn resident_bytes(&self) -> usize;
}

#[derive(Clone,Debug)]
pub struct FileSegmentBacking { pub path:Arc<std::path::PathBuf> }
impl SegmentBacking for FileSegmentBacking {
    fn as_any(&self)->&dyn std::any::Any {self}
    fn read(&self,expected_len:usize)->Result<Arc<str>,String> {
        let limit=u64::try_from(expected_len).ok().and_then(|len|len.checked_add(1)).ok_or("expanded source extent overflow")?;
        let mut bytes=Vec::new();use std::io::Read;
        std::fs::File::open(self.path.as_ref()).map_err(|error|format!("expanded-cache: {error}"))?.take(limit).read_to_end(&mut bytes).map_err(|error|format!("expanded-cache: {error}"))?;
        if bytes.len()!=expected_len {return Err("expanded-cache: invalid expanded piece length".into());}
        String::from_utf8(bytes).map(Arc::from).map_err(|error|format!("expanded-cache: {error}"))
    }
    fn resident_bytes(&self)->usize {std::mem::size_of::<Self>()+self.path.as_os_str().len()*2+64}
}

pub fn read_verified_segment(backing:&dyn SegmentBacking,len:usize,digest:Option<[u8;32]>)->Result<Arc<str>,String> {
    let text=backing.read(len)?;use sha2::Digest;
    if text.len()!=len || digest.is_some_and(|expected|<[u8;32]>::from(sha2::Sha256::digest(text.as_bytes()))!=expected) {return Err("expanded-cache: invalid backing payload".into());}
    Ok(text)
}

/// Authenticated per-piece layout, independent of text transport. Readers bound
/// decoding and retain the complete owning generation.
pub trait LayoutOffsets: Send + Sync {
    fn lines(&self)->&[usize];
    fn non_boundaries(&self)->&[usize];
}
struct ResidentLayout{lines:Arc<[usize]>,utf8:Arc<[usize]>}
impl LayoutOffsets for ResidentLayout{fn lines(&self)->&[usize]{&self.lines}fn non_boundaries(&self)->&[usize]{&self.utf8}}
pub fn resident_layout(lines:Arc<[usize]>,utf8:Arc<[usize]>)->Arc<dyn LayoutOffsets>{Arc::new(ResidentLayout{lines,utf8})}
pub trait SegmentLayout: Send + Sync + std::fmt::Debug {
    fn line_count(&self) -> usize;
    fn read(&self) -> Result<Arc<dyn LayoutOffsets>, String>;
    fn resident_bytes(&self) -> usize;
    /// Allocation identity is used only to deduplicate live memory charges.
    fn shared_workspace(&self)->Option<(usize,usize)>{None}
}

/// Layout belongs to the producer's authenticated result, independently of
/// whether the text is currently resident.
#[derive(Clone, Debug)]
pub struct SourceSegment {
    pub text: Arc<str>,
    pub len: usize,
    pub lines: Arc<[usize]>,
    pub non_boundaries: Arc<[usize]>,
    pub digest: [u8;32],
    pub backing: Option<Arc<dyn SegmentBacking>>,
    pub layout: Option<Arc<dyn SegmentLayout>>,
}

#[derive(Default)]
pub struct SegmentedChunkSession {
    transitions: HashMap<(PieceIdentity, u64, bool, usize, usize), PieceTransition>,
    bytes: usize,
    pub scanned_bytes: usize,
    pub transition_hits:usize,
    pub transition_misses:usize,
    pub transition_uncached:usize,
}
#[derive(Clone, Copy, Hash, Eq, PartialEq)]
enum PieceIdentity {
    Content([u8;32],usize),
    Resident(usize),
}
struct PieceTransition {
    // Resident-only sources use weak identity to avoid pinning old revisions.
    // Persisted pieces use exact SHA/length provenance across restored handles;
    // exact incoming carry equality guards lexical transition reuse.
    piece: std::sync::Weak<str>,
    carry: Arc<str>,
    boundary: usize,
    spans: Vec<Span>,
    skipped: Vec<Span>,
    digests: Vec<String>,
    outgoing: Arc<str>,
    charge:usize,
}
impl SegmentedChunkSession {
    pub fn resident_bytes(&self) -> usize { self.bytes }
    pub fn clear(&mut self) { self.transitions.clear(); self.bytes = 0; }
}

#[derive(Clone, Debug, Default)]
pub struct SegmentedSource {
    pieces: Arc<[Arc<str>]>,
    offsets: Arc<[usize]>,
    bytes: usize,
    lines: Arc<[Arc<[usize]>]>,
    preceding_lines: Arc<[usize]>,
    disk: Arc<[Option<Arc<std::path::PathBuf>>]>,
    lengths: Arc<[usize]>,
    digests: Arc<[Option<[u8;32]>]>,
    non_boundaries: Arc<[Arc<[usize]>]>,
    providers: Arc<[Option<Arc<dyn SegmentBacking>>]>,
    layouts: Arc<[Option<Arc<dyn SegmentLayout>>]>,
    layout_error: Arc<std::sync::Mutex<Option<String>>>,
}
impl SegmentedSource {
    /// The outer immutable index allocations, excluding shared payload and
    /// producer-owned line/UTF8 arrays already charged by their generation.
    pub fn index_resident_bytes(&self)->usize {
        std::mem::size_of::<Self>()
            +self.pieces.len()*std::mem::size_of::<Arc<str>>()
            +self.offsets.len()*std::mem::size_of::<usize>()
            +self.lines.len()*std::mem::size_of::<Arc<[usize]>>()
            +self.preceding_lines.len()*std::mem::size_of::<usize>()
            +self.disk.len()*std::mem::size_of::<Option<Arc<std::path::PathBuf>>>()
            +self.lengths.len()*std::mem::size_of::<usize>()
            +self.digests.len()*std::mem::size_of::<Option<[u8;32]>>()
            +self.non_boundaries.len()*std::mem::size_of::<Arc<[usize]>>()
            +self.providers.len()*std::mem::size_of::<Option<Arc<dyn SegmentBacking>>>()
            +self.layouts.len()*std::mem::size_of::<Option<Arc<dyn SegmentLayout>>>()+64
    }
    pub fn new(pieces: impl IntoIterator<Item = Arc<str>>) -> Self {
        Self::with_lines(pieces.into_iter().map(|piece| {
            let lines: Arc<[usize]> = piece.match_indices('\n').map(|(at, _)| at+1).collect::<Vec<_>>().into();
            (piece, lines)
        }))
    }
    pub fn with_lines(pieces: impl IntoIterator<Item = (Arc<str>, Arc<[usize]>)>) -> Self {
        let (pieces, lines): (Vec<_>, Vec<_>) = pieces.into_iter().filter(|(piece, _)| !piece.is_empty()).unzip();
        let mut bytes = 0usize;
        let offsets: Vec<_> = pieces.iter().map(|piece| {
            let offset = bytes;
            bytes = bytes.checked_add(piece.len()).expect("expanded source exceeds address space");
            offset
        }).collect();
        let mut count = 0;
        let preceding_lines: Vec<_> = lines.iter().map(|lines| { let before = count; count += lines.len(); before }).collect();
        let lengths=pieces.iter().map(|piece|piece.len()).collect::<Vec<_>>().into();
        let non_boundaries=pieces.iter().map(|piece|piece.bytes().enumerate().filter_map(|(at,byte)|((byte&0xc0)==0x80).then_some(at)).collect::<Vec<_>>().into()).collect::<Vec<Arc<[usize]>>>().into();
        let disk=vec![None;pieces.len()].into();
        let digests=vec![None;pieces.len()].into();
        let providers=vec![None;pieces.len()].into();
        Self { pieces: pieces.into(), offsets: offsets.into(), bytes, lines: lines.into(), preceding_lines: preceding_lines.into(),disk,lengths,digests,non_boundaries,providers,layouts:Default::default(),layout_error:Default::default() }
    }
    /// Immutable disk handles retain source layout while decoded payloads can
    /// be evicted. Each visitor or range request loads only its bounded pieces.
    pub fn with_backings(pieces:impl IntoIterator<Item=(Arc<str>,usize,Arc<[usize]>,Arc<[usize]>,Option<Arc<std::path::PathBuf>>,[u8;32])>) -> Self {
        let mut source=Self::default();let mut text=Vec::new();let mut offsets=Vec::new();let mut lines=Vec::new();let mut preceding=Vec::new();let mut disk=Vec::new();let mut lengths=Vec::new();let mut non_boundaries=Vec::new();let mut count=0;let mut digests=Vec::new();
        for (piece,len,piece_lines,utf8,blob,digest) in pieces {
            offsets.push(source.bytes);source.bytes+=len;preceding.push(count);count+=piece_lines.len();
            text.push(piece);lengths.push(len);lines.push(piece_lines);disk.push(blob);non_boundaries.push(utf8);digests.push(Some(digest));
        }
        source.providers=vec![None;text.len()].into();
        source.pieces=text.into();source.offsets=offsets.into();source.lines=lines.into();source.preceding_lines=preceding.into();source.disk=disk.into();source.lengths=lengths.into();source.digests=digests.into();source.non_boundaries=non_boundaries.into();source
    }
    pub fn with_providers(pieces:impl IntoIterator<Item=SourceSegment>)->Result<Self,String> {
        let mut rows=Vec::new();let mut providers=Vec::new();let mut layouts=Vec::new();let mut counts=Vec::new();let mut total=0usize;
        for piece in pieces {
            total=total.checked_add(piece.len).ok_or("expanded source exceeds address space")?;
            if piece.layout.as_ref().is_some_and(|layout|layout.line_count()>piece.len){return Err("expanded layout line count".into());}
            if piece.len==0 || (piece.text.len()!=piece.len && (!piece.text.is_empty() || piece.backing.is_none()))
                || piece.lines.iter().any(|at|*at==0||*at>piece.len)
                || piece.lines.windows(2).any(|pair|pair[0]>=pair[1])
                || piece.non_boundaries.iter().any(|at|*at>=piece.len)
                || piece.non_boundaries.windows(2).any(|pair|pair[0]>=pair[1]) {
                return Err("invalid expanded source layout".into());
            }
            counts.push(piece.layout.as_ref().map_or(piece.lines.len(),|v|v.line_count()));layouts.push(piece.layout);providers.push(piece.backing);
            rows.push((piece.text,piece.len,piece.lines,piece.non_boundaries,None,piece.digest));
        }
        let mut source=Self::with_backings(rows);source.providers=providers.into();source.layouts=layouts.into();let mut total=0usize;let mut preceding=Vec::with_capacity(counts.len());for count in counts{preceding.push(total);total=total.checked_add(count).ok_or("expanded line count overflow")?;}source.preceding_lines=preceding.into();Ok(source)
    }
    /// Combine producer-validated layouts with both legacy file and query
    /// backings. The provider collection has the exact same row cardinality.
    pub fn with_mixed_backings(pieces:impl IntoIterator<Item=(Arc<str>,usize,Arc<[usize]>,Arc<[usize]>,Option<Arc<std::path::PathBuf>>,[u8;32],Option<Arc<dyn SegmentBacking>>)>) -> Self {
        let mut rows=Vec::new();let mut providers=Vec::new();
        for(text,len,lines,utf8,file,digest,provider)in pieces {
            rows.push((text,len,lines,utf8,file,digest));providers.push(provider);
        }
        let mut source=Self::with_backings(rows);source.providers=providers.into();source
    }
    pub fn with_layout_backings(pieces:impl IntoIterator<Item=(SourceSegment,Option<Arc<std::path::PathBuf>>)>) -> Result<Self,String> {
        let (mut pieces,files):(Vec<_>,Vec<_>)=pieces.into_iter().unzip();
        for (piece,file) in pieces.iter_mut().zip(&files) {if piece.backing.is_none(){if let Some(path)=file{piece.backing=Some(Arc::new(FileSegmentBacking{path:path.clone()}));}}}
        Self::with_providers(pieces)
    }
    fn layout(&self,index:usize)->Result<Arc<dyn LayoutOffsets>,String>{
        if let Some(Some(provider))=self.layouts.get(index){let result=provider.read();if let Err(error)=&result{self.remember_layout_error(error.clone());}return result;}
        Ok(resident_layout(self.lines[index].clone(),self.non_boundaries[index].clone()))
    }
    pub fn check_layout_error(&self)->Result<(),String>{match &*self.layout_error.lock().unwrap_or_else(|e|e.into_inner()){Some(error)=>Err(error.clone()),None=>Ok(())}}
    fn remember_layout_error(&self,error:String){let mut slot=self.layout_error.lock().unwrap_or_else(|e|e.into_inner());if slot.is_none(){*slot=Some(error);}}
    fn content(&self,index:usize)->Result<Arc<str>,String> {
        if self.pieces[index].len()==self.lengths[index] {return Ok(Arc::clone(&self.pieces[index]));}
        if let Some(provider)=&self.providers[index] {
            return read_verified_segment(provider.as_ref(),self.lengths[index],self.digests[index]);
        }
        let path=self.disk[index].as_ref().ok_or("source piece has no disk backing")?;
        read_verified_segment(&FileSegmentBacking{path:Arc::clone(path)},self.lengths[index],self.digests[index])
    }
    pub fn visit_range(&self,span:Span,mut visit:impl FnMut(&str))->Result<(),String> {
        if span.start>span.end || !self.try_is_char_boundary(span.start)? || !self.try_is_char_boundary(span.end)? {return Err("invalid expanded range".into());}
        if span.start==span.end {return Ok(());}
        let first=self.offsets.partition_point(|offset|*offset<=span.start).saturating_sub(1);
        for index in first..self.pieces.len() {
            let offset=self.offsets[index];if offset>=span.end {break;}
            let piece=self.content(index)?;
            visit(&piece[span.start.saturating_sub(offset)..(span.end-offset).min(piece.len())]);
        }
        Ok(())
    }
    pub fn evict_payloads(&mut self) {
        let mut pieces=self.pieces.to_vec();
        for (index,piece) in pieces.iter_mut().enumerate() {if self.disk[index].is_some()||self.providers[index].is_some() {*piece=Arc::from("");}}
        self.pieces=pieces.into();
    }
    pub fn visit_pieces(&self,mut visit:impl FnMut(&str))->Result<(),String> {
        for index in 0..self.pieces.len() {let piece=self.content(index)?;visit(&piece);}Ok(())
    }
    pub fn len(&self) -> usize { self.bytes }
    pub fn is_empty(&self) -> bool { self.bytes == 0 }
    pub fn try_is_char_boundary(&self,offset:usize)->Result<bool,String>{
        if offset==self.bytes{return Ok(true);}if offset>self.bytes{return Ok(false);}
        let Some(index)=self.offsets.partition_point(|at|*at<=offset).checked_sub(1)else{return Ok(false)};
        let local=offset-self.offsets[index];if local==0{return Ok(true);}Ok(self.layout(index)?.non_boundaries().binary_search(&local).is_err())
    }
    pub fn is_char_boundary(&self,offset:usize)->bool{match self.try_is_char_boundary(offset){Ok(value)=>value,Err(error)=>{self.remember_layout_error(error);false}}}
    pub fn resident_pieces(&self) -> &[Arc<str>] { &self.pieces }
    pub fn piece_offsets(&self) -> &[usize] { &self.offsets }
    /// Compatibility range lookup. Fallible consumers must use `try_slice` so
    /// missing or corrupt cache chunks are not mistaken for invalid spans.
    pub fn slice(&self, span: Span) -> Option<Cow<'_, str>> {
        self.try_slice(span).ok()
    }
    pub fn try_slice(&self, span: Span) -> Result<Cow<'_, str>, String> {
        let invalid = || "source span outside segmented expansion".to_owned();
        if span.start > span.end || !self.try_is_char_boundary(span.start)? || !self.try_is_char_boundary(span.end)? { return Err(invalid()); }
        if span.start == span.end { return Ok(Cow::Borrowed("")); }
        let index = self.offsets.partition_point(|offset| *offset <= span.start).checked_sub(1).ok_or_else(invalid)?;
        let first = self.offsets[index];
        if span.end <= first+self.lengths[index] && self.pieces[index].len()==self.lengths[index] {
            return self.pieces[index].get(span.start-first..span.end-first).map(Cow::Borrowed).ok_or_else(invalid);
        }
        let mut result=String::with_capacity(span.end-span.start);
        for index in index..self.pieces.len() {
            let offset=self.offsets[index];if offset>=span.end {break;}
            let piece=self.content(index)?;
            let a=span.start.saturating_sub(offset);let b=(span.end-offset).min(piece.len());
            result.push_str(piece.get(a..b).ok_or_else(invalid)?);
        }
        Ok(Cow::Owned(result))
    }
    /// Explicit compatibility bridge; never substitutes empty text on failure.
    pub fn try_materialize(&self) -> Result<String, String> {
        self.try_slice(Span::new(0, self.bytes)).map(Cow::into_owned)
    }
    pub fn materialize(&self) -> Result<String, String> {
        self.try_materialize()
    }
    pub fn try_line_starts(&self)->Result<Vec<usize>,String>{let mut starts=vec![0];for(index,offset)in self.offsets.iter().enumerate(){starts.extend(self.layout(index)?.lines().iter().map(|at|offset+at));}Ok(starts)}
    pub fn line_starts(&self)->Vec<usize>{match self.try_line_starts(){Ok(value)=>value,Err(error)=>{self.remember_layout_error(error);Vec::new()}}}
    pub fn try_line_number(&self,offset:usize)->Result<Option<usize>,String>{
        if offset>=self.bytes{return Ok(None);}let Some(index)=self.offsets.partition_point(|at|*at<=offset).checked_sub(1)else{return Ok(None)};
        Ok(Some(1+self.preceding_lines[index]+self.layout(index)?.lines().partition_point(|at|*at<=offset-self.offsets[index])))
    }
    pub fn line_number(&self,offset:usize)->Option<usize>{match self.try_line_number(offset){Ok(value)=>value,Err(error)=>{self.remember_layout_error(error);None}}}
    /// Carry the unfinished top-level declaration across piece boundaries.
    /// No scanner invocation receives the whole project. Complete declarations
    /// are emitted before the carry buffer is advanced.
    pub fn for_each_chunk(&self, target: usize, limit: usize, mut visit: impl FnMut(&str, usize)) -> Result<ChunkReport, String> {
        let limit = limit.max(1);
        let mut carry = String::new();
        let mut base = 0usize;
        let mut total = ChunkReport::default();
        for index in 0..self.pieces.len() {
            let piece=self.content(index)?;
            carry.push_str(&piece);
            let final_piece = index+1 == self.pieces.len();
            let mut boundary = 0;
            if final_piece { boundary = carry.len(); }
            else { crate::audit::for_each_top_level_boundary(&carry, |at| boundary = at); }
            if boundary > 0 {
                let report = crate::for_each_source_chunk_with_limits(&carry[..boundary], target, limit, |text, offset| visit(text, base+offset));
                total.parsed_chunks += report.parsed_chunks;
                total.parsed_bytes += report.parsed_bytes;
                total.skipped_declarations += report.skipped_declarations;
                total.skipped_bytes += report.skipped_bytes;
                if total.first_skipped_span.is_none() { total.first_skipped_span = report.first_skipped_span.map(|span| Span::new(base+span.start, base+span.end)); }
                carry.drain(..boundary);
                base += boundary;
            }
            if carry.len() > limit {
                return Err(format!("declaration at expanded offset {base} exceeds the parse chunk limit of {limit} bytes"));
            }
        }
        Ok(total)
    }
    /// Transition memoization uses shared piece identity and exact incoming
    /// unfinished declaration text. An edit rescans through lexical changes
    /// until the incoming state converges with an unchanged piece.
    pub fn for_each_chunk_cached(&self, session: &mut SegmentedChunkSession, target: usize, limit: usize, mut visit: impl FnMut(&str, usize)) -> Result<ChunkReport, String> {
        session.scanned_bytes = 0;session.transition_hits=0;session.transition_misses=0;session.transition_uncached=0;
        let limit = limit.max(1);
        let mut carry = String::new();
        let mut base = 0;
        let mut total = ChunkReport::default();
        for index in 0..self.pieces.len() {
            let piece=self.content(index)?;
            let identity=self.digests[index].map_or_else(||PieceIdentity::Resident(Arc::as_ptr(&self.pieces[index]) as *const () as usize),|digest|PieceIdentity::Content(digest,self.lengths[index]));
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            carry.hash(&mut hasher);
            let key = (identity, hasher.finish(), index+1 == self.pieces.len(), target, limit);
            let hit = session.transitions.get(&key).is_some_and(|entry| (matches!(identity,PieceIdentity::Content(..)) || entry.piece.upgrade().is_some_and(|cached|Arc::ptr_eq(&cached,&self.pieces[index]))) && &*entry.carry == carry);
            let mut uncached=None;
            if hit {session.transition_hits+=1;} else {session.transition_misses+=1;}
            if !hit {
                let incoming: Arc<str> = Arc::from(carry.as_str());
                let mut window = String::with_capacity(carry.len()+piece.len());
                window.push_str(&carry);
                window.push_str(&piece);
                let mut boundaries = Vec::new();
                crate::audit::for_each_top_level_boundary(&window, |at| boundaries.push(at));
                let boundary = if key.2 { window.len() } else { boundaries.last().copied().unwrap_or(0) };
                let mut spans = Vec::new();
                let report = crate::audit::source_chunks_from_boundaries(&window[..boundary], target, limit, &boundaries, |text, offset| spans.push(Span::new(offset, offset+text.len())));
                // The syntax scanner reports a count and first skipped range;
                // no successful production parse can retain skipped input.
                let skipped = report.first_skipped_span.into_iter().collect();
                session.scanned_bytes += window.len();
                use sha2::Digest;
                let digests: Vec<_> = spans.iter().map(|span| format!("{:x}",sha2::Sha256::digest(window[span.range()].as_bytes()))).collect();
                let outgoing: Arc<str> = Arc::from(&window[boundary..]);
                let charge = incoming.len()+outgoing.len()+spans.capacity()*std::mem::size_of::<Span>()+digests.iter().map(|digest|digest.capacity()+std::mem::size_of::<String>()).sum::<usize>()+384;
                let entry=PieceTransition {piece:Arc::downgrade(&self.pieces[index]),carry:incoming,boundary,spans,skipped,digests,outgoing,charge};
                if let Some(old)=session.transitions.remove(&key){session.bytes=session.bytes.saturating_sub(old.charge);}
                // Preserve reusable transitions under pressure instead of clearing
                // the entire source proof mid-scan. Oversized/new overflow rows
                // remain bounded ephemeral work for this piece only.
                if charge<=32*1024*1024&&session.bytes+charge<=32*1024*1024&&session.transitions.len()<65536 {
                    session.bytes+=charge;session.transitions.insert(key,entry);
                } else {session.transition_uncached+=1;uncached=Some(entry);}
            }
            let transition=uncached.as_ref().unwrap_or_else(||&session.transitions[&key]);
            let incoming_len = carry.len();
            if let Some(span) = transition.skipped.first() {
                return Err(format!("declaration at expanded offset {} exceeds the parse chunk limit of {limit} bytes", base+span.start));
            }
            for span in &transition.spans {
                if span.end <= incoming_len { visit(&carry[span.range()], base+span.start); }
                else if span.start >= incoming_len { visit(&piece[span.start-incoming_len..span.end-incoming_len], base+span.start); }
                else {
                    let mut joined = String::with_capacity(span.end-span.start);
                    joined.push_str(&carry[span.start..]);
                    joined.push_str(&piece[..span.end-incoming_len]);
                    visit(&joined, base+span.start);
                }
                total.parsed_chunks += 1;
                total.parsed_bytes += span.end-span.start;
            }
            if transition.boundary >= incoming_len {
                carry.clear();
                carry.push_str(&piece[transition.boundary-incoming_len..]);
            } else {
                carry.drain(..transition.boundary);
                carry.push_str(&piece);
            }
            base += transition.boundary;
            if carry.len() > limit { return Err(format!("declaration at expanded offset {base} exceeds the parse chunk limit of {limit} bytes")); }
        }
        Ok(total)
    }
    /// Replay exact chunk ranges and content identities without opening unchanged
    /// disk-backed pieces. Only cache misses hydrate source; consumers materialize
    /// ranges solely when their semantic query misses.
    pub fn for_each_chunk_identity_cached(&self, session: &mut SegmentedChunkSession, target: usize, limit: usize, mut visit: impl FnMut(Span, &str)) -> Result<ChunkReport, String> {
        session.scanned_bytes = 0;session.transition_hits=0;session.transition_misses=0;session.transition_uncached=0;
        let limit = limit.max(1);
        let mut carry = String::new();
        let mut base = 0;
        let mut total = ChunkReport::default();
        for index in 0..self.pieces.len() {
            let identity=self.digests[index].map_or_else(||PieceIdentity::Resident(Arc::as_ptr(&self.pieces[index]) as *const () as usize),|digest|PieceIdentity::Content(digest,self.lengths[index]));
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            carry.hash(&mut hasher);
            let key = (identity, hasher.finish(), index+1 == self.pieces.len(), target, limit);
            let hit = session.transitions.get(&key).is_some_and(|entry| (matches!(identity,PieceIdentity::Content(..)) || entry.piece.upgrade().is_some_and(|cached|Arc::ptr_eq(&cached,&self.pieces[index]))) && &*entry.carry == carry);
            let mut uncached=None;
            if hit {session.transition_hits+=1;} else {session.transition_misses+=1;}
            if !hit {
                let piece=self.content(index)?;
                let incoming: Arc<str> = Arc::from(carry.as_str());
                let mut window = String::with_capacity(carry.len()+piece.len());
                window.push_str(&carry);
                window.push_str(&piece);
                let mut boundaries = Vec::new();
                crate::audit::for_each_top_level_boundary(&window, |at| boundaries.push(at));
                let boundary = if key.2 { window.len() } else { boundaries.last().copied().unwrap_or(0) };
                let mut spans = Vec::new();
                let report = crate::audit::source_chunks_from_boundaries(&window[..boundary], target, limit, &boundaries, |text, offset| spans.push(Span::new(offset, offset+text.len())));
                // The syntax scanner reports a count and first skipped range;
                // no successful production parse can retain skipped input.
                let skipped = report.first_skipped_span.into_iter().collect();
                session.scanned_bytes += window.len();
                use sha2::Digest;
                let digests: Vec<_> = spans.iter().map(|span| format!("{:x}",sha2::Sha256::digest(window[span.range()].as_bytes()))).collect();
                let outgoing: Arc<str> = Arc::from(&window[boundary..]);
                let charge = incoming.len()+outgoing.len()+spans.capacity()*std::mem::size_of::<Span>()+digests.iter().map(|digest|digest.capacity()+std::mem::size_of::<String>()).sum::<usize>()+384;
                let entry=PieceTransition {piece:Arc::downgrade(&self.pieces[index]),carry:incoming,boundary,spans,skipped,digests,outgoing,charge};
                if let Some(old)=session.transitions.remove(&key){session.bytes=session.bytes.saturating_sub(old.charge);}
                // Preserve reusable transitions under pressure instead of clearing
                // the entire source proof mid-scan. Oversized/new overflow rows
                // remain bounded ephemeral work for this piece only.
                if charge<=32*1024*1024&&session.bytes+charge<=32*1024*1024&&session.transitions.len()<65536 {
                    session.bytes+=charge;session.transitions.insert(key,entry);
                } else {session.transition_uncached+=1;uncached=Some(entry);}
            }
            let transition=uncached.as_ref().unwrap_or_else(||&session.transitions[&key]);
            if let Some(span) = transition.skipped.first() {
                return Err(format!("declaration at expanded offset {} exceeds the parse chunk limit of {limit} bytes", base+span.start));
            }
            for (span,digest) in transition.spans.iter().zip(&transition.digests) {
                visit(Span::new(base+span.start,base+span.end),digest);
                total.parsed_chunks += 1;
                total.parsed_bytes += span.end-span.start;
            }
            carry.clear();
            carry.push_str(&transition.outgoing);
            base += transition.boundary;
            if carry.len() > limit { return Err(format!("declaration at expanded offset {base} exceeds the parse chunk limit of {limit} bytes")); }
        }
        Ok(total)
    }
}
