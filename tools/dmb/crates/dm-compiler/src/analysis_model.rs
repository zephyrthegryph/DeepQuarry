//! Native semantic query adapter; evaluation reuses recorded compiler reads.
use super::*;
impl dm_analysis::ResolvedModel for SemanticDeclarations {
    fn owners(&self)->Result<Vec<dm_analysis::ResolvedOwner>,String>{
        let paths:BTreeSet<_>=self.owners.keys().chain(self.recipes.keys()).cloned().collect();
        let mut owners=Vec::with_capacity(paths.len());
        for path in paths{if let Some(owner)=self.owner_required(&path)?{owners.push(dm_analysis::ResolvedOwner{owner:path,parent:owner.parent.clone()});}}
        self.check_source_error()?;owners.sort_by(|left,right|left.owner.cmp(&right.owner));Ok(owners)
    }
    fn fields(&self,owner:&str)->Result<Vec<dm_analysis::ResolvedField>,String> {
        let scope=if owner.is_empty(){None}else{self.owner_required(owner)?};
        let mut output=Vec::new();
        let mut add=|name:&str,field:&Field|{output.push(dm_analysis::ResolvedField{owner:owner.to_owned(),name:name.to_owned(),constant:field.constant,override_only:field.override_only,expression:field.expression.clone()});Ok(())};
        if owner.is_empty(){self.globals.visit(&mut add)?;}else if let Some(scope)=scope.as_ref(){for(name,field)in &scope.fields{add(name,field)?;}}
        self.check_source_error()?;output.sort_by(|left,right|left.name.cmp(&right.name));Ok(output)
    }
    fn resolve_value(&self,owner:&str,name:&str)->Result<dm_analysis::ResolvedValue,String> {
        self.check_source_error()?;
        let reads=RefCell::new(BTreeMap::new());
        let value=self.field(owner,name,true,&mut HashSet::new(),&reads)
            .or_else(|| if owner.is_empty() {self.global_field(name).and_then(|field|self.value("",name,&field,&mut HashSet::new(),&reads))}else{None});
        self.check_source_error()?;
        Ok(dm_analysis::ResolvedValue {value:value.and_then(|value|serde_json::to_value(value).ok()),witnesses:reads.into_inner().into_iter().map(|(key,identity)|(serde_json::to_string(&key).unwrap_or_default(),identity)).collect()})
    }
}


pub(crate) fn build_fragments(fragments:&[dm_analysis::FrontendFragment],modified:&[Item],builtin:&Dmb,builtin_image:&[u8],previous:Option<&Arc<SemanticDeclarations>>,workers:usize,artifacts:Option<Arc<semantic_declarations::SemanticArtifactContext>>)->Result<Arc<SemanticDeclarations>,String> {
    owner_dag::build_fragments(fragments,modified,builtin,builtin_image,previous,workers,artifacts)
}
