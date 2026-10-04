//! Per-pass producer inventory for inherited mob records. No persisted validity
//! state: every parent/path and first mob row comes from the actual current image.
use dm_output::assembly::AssemblyImage;
use byond_dmb::dmb::MobType;
const ROW_LIMIT:usize=100256;
const SCRATCH:usize=8*1024*1024;
pub(super) fn initialize(image:&mut impl AssemblyImage)->Result<(),String>{
    let count=image.class_count();let mob_count=image.mob_count();
    let per_class=std::mem::size_of::<Option<MobType>>() + std::mem::size_of::<u32>() + 5 + 2*std::mem::size_of::<usize>();
    if count>ROW_LIMIT||mob_count>ROW_LIMIT||count.checked_mul(per_class).is_none_or(|bytes|bytes>SCRATCH){return Err("mob producer inventory exceeds physical domain budget".into());}
    let mut first=vec![None;count];
    for start in (0..mob_count).step_by(1024){
        let end=(start+1024).min(mob_count);let rows=image.mob_rows(start,end).map_err(|error|error.to_string())?;
        if rows.len()!=end-start{return Err("incomplete mob producer descriptor window".into());}
        for row in rows{if let Some(slot)=first.get_mut(row.class as usize){if slot.is_none(){*slot=Some(row);}}}
    }
    let mut parents=Vec::with_capacity(count);let mut roots=Vec::with_capacity(count);
    for class in 0..count{
        let row=image.class(class).map_err(|error|error.to_string())?;
        parents.push(row.parent_class_id());
        roots.push(image.string_value(row.path_string_id()).map_err(|error|error.to_string())?.as_ref().is_some_and(|value|value.as_ref()==b"/mob"));
    }
    let mut state=vec![0u8;count];let mut belongs=vec![false;count];let mut path=Vec::with_capacity(count);
    // A functional parent graph is resolved once. Cycles without /mob are false,
    // exactly like the old bounded inheritance walk; native sentinel is out of range.
    for origin in 0..count{
        if state[origin]==2{continue;}
        path.clear();let mut cursor=origin;
        let result=loop{
            if cursor>=count{break false;}
            if roots[cursor]{state[cursor]=2;belongs[cursor]=true;break true;}
            if state[cursor]==2{break belongs[cursor];}
            if state[cursor]==1{break false;}
            state[cursor]=1;path.push(cursor);cursor=parents[cursor] as usize;
        };
        for class in path.drain(..).rev(){belongs[class]=result;state[class]=2;}
    }
    let mut active=vec![false;count];let mut appended=0usize;
    // Outer order and recursive parent precedence are retained. Existing duplicate
    // rows remain untouched; only their first occurrence supplies inherited values.
    for origin in 0..count{
        if !belongs[origin]||first[origin].is_some(){continue;}
        path.clear();let mut cursor=origin;
        loop{
            if active[cursor]{return Err("cyclic mob inheritance cannot produce a missing record".into());}
            if first[cursor].is_some(){break;}
            active[cursor]=true;path.push(cursor);
            let parent=parents[cursor] as usize;
            if parent>=count||!belongs[parent]{break;}
            cursor=parent;
        }
        while let Some(class)=path.pop(){
            let parent=parents[class] as usize;
            let mut row=if parent<count&&belongs[parent]{first[parent].clone().ok_or("mob parent producer missing")?}else{MobType{class:class as u32,key:0xffff,sight:0,extended_sight:None}};
            row.class=class as u32;
            if image.mob_count()>=ROW_LIMIT{return Err("mob output exceeds physical domain budget".into());}
            let before=image.mob_count();image.append_mob(row.clone()).map_err(|error|error.to_string())?;
            if image.mob_count()!=before+1{return Err("mob producer append extent mismatch".into());}
            first[class]=Some(row);active[class]=false;appended+=1;
        }
    }
    if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE mob producer: classes={} original_rows={} appended={} bounded_inventory_bytes={}",count,mob_count,appended,count*per_class);}
    Ok(())
}
