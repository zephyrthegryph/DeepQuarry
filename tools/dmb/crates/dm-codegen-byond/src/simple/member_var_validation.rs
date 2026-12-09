//! A dot read or write on a receiver of known static type must name a variable
//! that type has, as DreamMaker reports `a.b: undefined var`. A receiver that is
//! a local or parameter declared without a type has no variables at all:
//! DreamMaker 516 reports `x.name: undefined var` for every selector (`vars`,
//! `type` and the built-ins included), whatever value the local was given.
use super::*;
impl Compiler<'_> {
    /// Rejects `object.selector` when `object` has a statically known type that
    /// declares no such variable. Colon access, `global.x`, `x.vars`, built-in
    /// variable spellings (the native inventory is partial) and receivers whose
    /// type cannot be inferred stay accepted.
    pub(super) fn validate_member_var(
        &self,
        expr: &Expr,
        statement: &str,
    ) -> Result<(), LowerError> {
        let ExprKind::Member {
            object,
            selector,
            via_colon: false,
        } = &expr.kind
        else {
            return Ok(());
        };
        // As for an untyped dot call (`member_call_selector`): standalone compatibility APIs without semantic authority keep their contract.
        if self.lookup.is_some() && self.is_untyped_binding(object) {
            let ExprKind::Ident(name) = &object.kind else { unreachable!("an untyped binding is a bare name") };
            let mut failure = error(statement, &format!("{name}.{selector}: undefined var"));
            failure.kind = LowerErrorKind::SourceError;
            return Err(failure);
        }
        let Some(lookup) = self.lookup else {
            return Ok(());
        };
        if dm_syntax::is_global_receiver(object)
            || selector == "vars"
            || dm_ir::builtin_names::is_builtin_var(selector)
            || !assignments::is_reference_chain(object)
        {
            return Ok(());
        }
        let Some(owner) = self.inferred_expression_type(object)? else {
            return Ok(());
        };
        if self.member_global(&owner, selector)?.is_some() {
            return Ok(());
        }
        let present = self.semantic(lookup.presence(dm_ir::ResolveQuery::HasMemberVar {
            owner: SymbolId::of(&owner),
            name: SymbolId::of(selector),
        }))?;
        if present {
            return Ok(());
        }
        let mut failure = error(
            statement,
            &crate::lower_diagnostics::undefined_member_message(statement, selector),
        );
        failure.kind = LowerErrorKind::SourceError;
        Err(failure)
    }

    /// A bare name that resolves to a local or a parameter declared with no type (`var/x`, `proc/f(x)`, `x as num`), the lookup
    /// order of `infer_receiver_type` (`src`/`usr` first, then locals, then parameters).
    pub(super) fn is_untyped_binding(&self, object: &Expr) -> bool {
        let ExprKind::Ident(name) = &object.kind else {
            return false;
        };
        if name == "src" || name == "usr" {
            return false;
        }
        if self.local_slots.contains_key(name.as_str()) {
            return !self.local_types.contains_key(name.as_str());
        }
        self.bindings.parameters.iter().any(|parameter| parameter == name)
            && !self.bindings.parameter_types.contains_key(name.as_str())
    }
}
