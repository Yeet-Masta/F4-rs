//! What objects collide with, and what they are made of.

use f4_formats::plugin::Tag;
use glam::Vec3;

use crate::{Any, FormType, Forms, Link, impact::ImpactSet, record::Field};

/// A group of objects that collide with the same others.
#[derive(Clone, Debug, PartialEq)]
pub struct CollisionLayer {
    /// The name that shapes and scripts use.
    pub name: String,
    /// The number that meshes use. The highest one if it has none.
    pub index: u32,
    /// The color for showing its objects, for finding errors.
    pub debug_color: [u8; 4],
    /// Bits whose meaning the original does not show here.
    pub flags: u32,
    /// The layers whose objects it collides with.
    pub collides_with: Vec<Option<Link<CollisionLayer>>>,
}

impl Default for CollisionLayer {
    fn default() -> Self {
        Self { name: String::new(), index: u32::MAX, debug_color: [0; 4], flags: 0, collides_with: Vec::new() }
    }
}

impl FormType for CollisionLayer {
    const TAG: Tag = Tag(*b"COLL");

    // The original resets nothing else.
    fn again(&self) -> Self {
        Self { collides_with: Vec::new(), ..self.clone() }
    }

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"MNAM" => self.name = field.text(),
            b"BNAM" => field.set(&mut self.index),
            b"FNAM" => field.set(&mut self.debug_color),
            b"GNAM" => field.set(&mut self.flags),
            b"CNAM" => self.collides_with = field.links(),
            // How many links there are, and what it is for, which only the editor shows.
            b"INTV" | b"DESC" => field.skip(),
            _ => {}
        }
    }

    fn link(&mut self, forms: &Forms) {
        forms.keep(&mut self.collides_with);
    }
}

/// What the surface of an object is made of. It decides sounds and marks of hits and steps.
#[derive(Clone, Debug, PartialEq)]
pub struct MaterialType {
    /// The material whose effects it has if it has none.
    pub parent: Option<Link<MaterialType>>,
    /// The name, whose hash is in meshes.
    pub name: String,
    /// The color for showing it.
    pub color: Vec3,
    /// How well it swims.
    pub buoyancy: f32,
    /// Bits whose meaning the original does not show here.
    pub flags: u32,
    /// What happens if something hits it.
    pub impacts: Option<Link<Any>>,
    /// The mesh of its pieces if it breaks.
    pub breaking_model: Option<String>,
}

impl Default for MaterialType {
    fn default() -> Self {
        Self {
            parent: None,
            name: String::new(),
            color: Vec3::ONE,
            buoyancy: 1.0,
            flags: 0,
            impacts: None,
            breaking_model: None,
        }
    }
}

impl FormType for MaterialType {
    const TAG: Tag = Tag(*b"MATT");

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"PNAM" => self.parent = field.link(),
            b"MNAM" => self.name = field.text(),
            b"CNAM" => self.color.as_mut().iter_mut().for_each(|value| field.set(value)),
            b"BNAM" => field.set(&mut self.buoyancy),
            b"FNAM" => field.set(&mut self.flags),
            b"HNAM" => self.impacts = field.link(),
            b"ANAM" => self.breaking_model = Some(field.text()),
            // Hashes of the mesh's textures. The original ignores them here.
            b"MODT" => field.skip(),
            _ => {}
        }
    }

    fn link(&mut self, forms: &Forms) {
        forms.only(&mut self.impacts, &[ImpactSet::TAG]);
    }
}
