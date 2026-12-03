//! Effective profile keys are compiled once when installing a profile.
use super::keys::normalize_profile_key;
use riina_core::key_bindings::Mapping;
use std::collections::{HashMap, hash_map::Entry};

pub(crate) struct Bindings {
    mappings: Vec<Mapping>,
    by_key: HashMap<String, usize>,
    order: Vec<usize>,
}

impl Bindings {
    pub(crate) fn new(mappings: Vec<Mapping>) -> Self {
        let mut by_key = HashMap::new();
        let mut order = Vec::new();
        for (index, mapping) in mappings.iter().enumerate() {
            let key = normalize_profile_key(&mapping.key);
            if key.is_empty() {
                continue;
            }
            match by_key.entry(key) {
                Entry::Occupied(slot) => order[*slot.get()] = index,
                Entry::Vacant(slot) => {
                    slot.insert(order.len());
                    order.push(index);
                }
            }
        }
        // A duplicate replaces its action without moving its first position in
        // the menu preference order, matching the pinned profile contract.
        Self {
            mappings,
            by_key,
            order,
        }
    }

    pub(crate) fn get(&self, key: &str) -> Option<&Mapping> {
        self.by_key
            .get(key)
            .map(|&slot| &self.mappings[self.order[slot]])
    }

    pub(super) fn effective(&self) -> impl Iterator<Item = &Mapping> {
        self.order.iter().map(|&index| &self.mappings[index])
    }

    #[cfg(any(target_os = "macos", test))]
    pub(crate) fn same_actions(&self, other: &Self) -> bool {
        self.by_key.len() == other.by_key.len()
            && self.by_key.keys().all(|key| {
                self.get(key)
                    .zip(other.get(key))
                    .is_some_and(|(left, right)| {
                        left.kind == right.kind && left.action == right.action
                    })
            })
    }
}
