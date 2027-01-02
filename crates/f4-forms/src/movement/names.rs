//! Movement types by the names that animations use for them.

use std::collections::HashMap;

use f4_core::name::Name;

use crate::{Forms, Link, movement::MovementType};

/// Finds [movement types](MovementType) by their [names](MovementType::name).
///
/// Several can share a name, as those of some creatures do. Then the last one in the order of the plugins counts. Those
/// that a plugin takes out of the game do not.
#[derive(Clone, Debug, Default)]
pub struct MovementNames(HashMap<Name, Link<MovementType>>);

impl MovementNames {
    /// Collects the names of all movement types.
    pub fn new(forms: &Forms) -> Self {
        let types = forms.movement_types.iter().filter(|form| !form.is_deleted());
        Self(types.map(|form| (Name::new(&form.data.name), Link::new(form.id))).collect())
    }

    /// The movement type with this name.
    pub fn get(&self, name: Name) -> Option<Link<MovementType>> {
        self.0.get(&name).copied()
    }
}
