//! Positional arguments at a call can bind different parameter names in different
//! overrides. Keep all spellings at each position, only for divergent signatures.
use std::collections::HashMap;

#[derive(Default)]
pub(super) struct Alternatives(HashMap<String, Vec<Vec<String>>>);

impl Alternatives {
    pub(super) fn contains(&self, name: &str) -> bool {
        self.0.contains_key(name)
    }

    pub(super) fn record(&mut self, name: &str, order: &mut Vec<String>, next: Vec<String>) {
        let common = order.len().min(next.len());
        if !self.contains(name) && order[..common] == next[..common] {
            if next.len() > order.len() {
                *order = next;
            }
            return;
        }
        let positions = self.0.entry(name.to_owned()).or_insert_with(|| order.iter().cloned().map(|p| vec![p]).collect());
        if next.len() > positions.len() {
            positions.resize_with(next.len(), Vec::new);
        }
        for (names, param) in positions.iter_mut().zip(next) {
            if !names.contains(&param) {
                names.push(param);
            }
        }
    }

    pub(super) fn at(&self, name: &str, pos: usize) -> &[String] {
        self.0.get(name).and_then(|slots| slots.get(pos)).map(Vec::as_slice).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn compatible_extensions_keep_one_order() {
        let mut alternatives = Alternatives::default();
        let mut order = names(&["x"]);
        alternatives.record("f", &mut order, names(&["x", "y"]));
        alternatives.record("f", &mut order, vec![]);
        assert_eq!(order, ["x", "y"]);
        assert!(!alternatives.contains("f"));
    }

    #[test]
    fn divergent_overrides_keep_every_possible_binding_without_crossing_positions() {
        let mut alternatives = Alternatives::default();
        let mut order = names(&["src", "amount", "item"]);
        alternatives.record("f", &mut order, names(&["src", "item", "amount"]));
        alternatives.record("f", &mut order, names(&["src", "count"]));
        alternatives.record("f", &mut order, names(&["src", "amount", "item", "extra"]));
        assert_eq!(alternatives.at("f", 0), ["src"]);
        assert_eq!(alternatives.at("f", 1), ["amount", "item", "count"]);
        assert_eq!(alternatives.at("f", 2), ["item", "amount"]);
        assert_eq!(alternatives.at("f", 3), ["extra"]);
        assert!(alternatives.at("f", 4).is_empty());
    }
}
