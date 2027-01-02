//! Movement types by the names that animations use for them.

use std::collections::HashMap;

use f4_core::name::Name;

use crate::{Forms, Link, movement::MovementType};

/// Finds [movement types](MovementType) by their [names](MovementType::name).
///
/// Several can share a name, as those of some creatures do. Then the last one in the order of the plugins counts.
#[derive(Clone, Debug, Default)]
pub struct MovementNames(HashMap<Name, Option<Link<MovementType>>>);

impl MovementNames {
    /// Collects the names of all movement types.
    pub fn new(forms: &Forms) -> Self {
        let types = forms.movement_types.iter();
        // One that a plugin took out of the game still keeps its name from others.
        Self(types.map(|form| (Name::new(&form.data.name), (!form.is_deleted()).then(|| Link::new(form.id)))).collect())
    }

    /// The movement type with this name.
    pub fn get(&self, name: Name) -> Option<Link<MovementType>> {
        self.0.get(&name).copied().flatten()
    }
}
