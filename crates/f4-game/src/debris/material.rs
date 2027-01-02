//! What surfaces are made of.

use std::collections::HashMap;

use f4_core::crc::crc32;
use f4_forms::{Forms, Link, physics::MaterialType};

/// The materials of all plugins, by the numbers that bodies have for them.
#[derive(Clone, Debug, Default)]
pub struct Materials(HashMap<u32, Link<MaterialType>>);

impl Materials {
    /// Takes all materials. If two have the same name, the later one counts, as in the original.
    pub fn new(forms: &Forms) -> Self {
        Self(forms.material_types.iter().map(|form| (number(&form.data.name), Link::new(form.id))).collect())
    }

    /// The material with a [number](f4_physics::Hit::surface).
    pub fn of_surface(&self, surface: u32) -> Option<Link<MaterialType>> {
        self.0.get(&surface).copied()
    }
}

/// The number that meshes have for the name of a material.
fn number(name: &str) -> u32 {
    crc32(0, name.bytes().map(|letter| letter.to_ascii_lowercase()))
}
