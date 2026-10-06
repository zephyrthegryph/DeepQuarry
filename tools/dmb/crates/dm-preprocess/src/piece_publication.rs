//! Bounded mixed resident/addressed output publication through one store graph.
use super::*;
const PAGE:usize=512*1024;
pub(super) struct Published{pub descriptors:Vec<dm_store::QueryResultDescriptor>,pub layouts:Vec<output_segments::PieceLayout>,pub bytes:usize,pub complete:Vec<dm_store::Key>,pub stage:dm_store::ProducerStage}
pub(super) fn publish(store:&dm_store::Store,result:&ordered_blocks::BlockResult)->Result<Published,String>{let stage=store.begin_producer_stage(None).map_err(|e|e.to_string())?;publish_into(store,result,&stage).map_err(String::from)}
pub(super) fn publish_into(store:&dm_store::Store,result:&ordered_blocks::BlockResult,stage:&dm_store::ProducerStage)->Result<Published,PublicationError>{
 let segments=if !result.segments.is_empty(){result.segments.clone()}else if result.layouts.len()==result.backing.len()&&!result.backing.is_empty(){let pin=result.pin.as_ref().ok_or("addressed block lacks pin")?;result.layouts.iter().zip(&result.backing).map(|(layout,descriptor)|output_segments::addressed(layout,Arc::from(""),descriptor,store,pin)).collect()}else{
  let mut rows=Vec::new();for piece in &result.pieces{let mut at=0;while at<piece.len(){let mut end=(at+PAGE).min(piece.len());while !piece.is_char_boundary(end){end-=1;}let text:Arc<str>=Arc::from(&piece[at..end]);rows.push(output_segments::PieceLayout::from_text(&text).segment(text,None));at=end;}}rows
 };
 publish_segments_into(store,&segments,result.receipt.output_extent,stage)
}
pub(super) fn publish_segments(store:&dm_store::Store,segments:&[dm_syntax::SourceSegment],extent:usize)->Result<Published,String>{let stage=store.begin_producer_stage(None).map_err(|e|e.to_string())?;publish_segments_into(store,segments,extent,&stage).map_err(String::from)}
pub(super) fn publish_segments_into(store:&dm_store::Store,segments:&[dm_syntax::SourceSegment],extent:usize,stage:&dm_store::ProducerStage)->Result<Published,PublicationError>{
 let mut pending=query_results::Pending::new(store,"preprocess-ordered-pieces-v1")?;let result=publish_segments_pending(store,segments,extent,stage,&mut pending)?;pending.flush(stage)?;Ok(result)
}
pub(super) fn publish_segments_pending(store:&dm_store::Store,segments:&[dm_syntax::SourceSegment],extent:usize,stage:&dm_store::ProducerStage,queue:&mut query_results::Pending)->Result<Published,PublicationError>{
 if segments.len()>1022{return Err("ordered piece fanout bound".into());}let bytes=segments.iter().try_fold(0usize,|total,row|total.checked_add(row.len)).ok_or("ordered piece extent overflow")?;if bytes>8*1024*1024||bytes!=extent{return Err("ordered piece extent bound".into());}
 let stage=stage.clone();
 let mut complete=Vec::new();let mut descriptors=vec![None;segments.len()];let mut reused=Vec::new();let mut pending=Vec::<dm_store::QueryResultRecord>::new();let mut positions=Vec::new();let mut pending_bytes=0usize;
 fn flush(queue:&mut query_results::Pending,stage:&dm_store::ProducerStage,pending:&mut Vec<dm_store::QueryResultRecord>,positions:&mut Vec<usize>,descriptors:&mut[Option<dm_store::QueryResultDescriptor>],complete:&mut Vec<dm_store::Key>,segments:&[dm_syntax::SourceSegment])->Result<(),PublicationError>{if pending.is_empty(){return Ok(());}let rows=pending.drain(..).map(|row|queue.row(row,stage)).collect::<Result<Vec<_>,_>>()?;for(index,descriptor)in positions.drain(..).zip(rows){if *descriptor.digest().as_bytes()!=segments[index].digest{return Err("published piece disagrees with producer receipt".into());}complete.push(descriptor.locator());descriptors[index]=Some(descriptor);}pending.clear();Ok(())}
 for(index,segment)in segments.iter().enumerate(){let layout=output_segments::layout(segment);if segment.len>PAGE||!layout.valid(){return Err("ordered piece shape bound".into());}
  if let Some(descriptor)=output_segments::owned_piece(segment,store){reused.push(descriptor.locator());descriptors[index]=Some(descriptor);continue;}
  let text=if segment.text.len()==segment.len{Arc::clone(&segment.text)}else{let backing=segment.backing.as_ref().ok_or("deferred piece lacks provider")?;dm_syntax::read_verified_segment(backing.as_ref(),segment.len,Some(segment.digest))?};
  if pending_bytes.saturating_add(text.len()+512)>2*1024*1024{flush(queue,&stage,&mut pending,&mut positions,&mut descriptors,&mut complete,segments)?;pending_bytes=0;}
  pending_bytes+=text.len()+512;positions.push(index);pending.push(dm_store::QueryResultRecord{key:segment.digest.iter().map(|byte|format!("{byte:02x}")).collect(),payload:text.as_bytes().to_vec(),dependencies:Vec::new()});
 }
 flush(queue,&stage,&mut pending,&mut positions,&mut descriptors,&mut complete,segments)?;
 reused.sort();reused.dedup();for keys in reused.chunks(256){let witnesses=store.witness_many(keys,1024*1024,None).map_err(|error|error.to_string())?;if witnesses.iter().any(|row|row.value_digest.is_none()){return Err("reused piece locator missing".into());}match stage.retain_named(&witnesses,None).map_err(PublicationError::from)?{dm_store::Commit::Applied=>{},dm_store::Commit::Conflict=>return Err("reused piece ownership conflict".into())}}
 Ok(Published{descriptors:descriptors.into_iter().collect::<Option<Vec<_>>>().ok_or("piece publication incomplete")?,layouts:segments.iter().map(output_segments::layout).collect(),bytes,complete,stage})
}
