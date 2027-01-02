//! Changing what a collection of objects is made of.

use glam::Vec3;

use super::{Placement, StaticCollection};
use crate::{Any, Link};

impl StaticCollection {
    /// Adds an object that stands somewhere in the world. `middle` is the place that the collection counts from.
    pub fn add(&mut self, object: Link<Any>, in_world: Placement, middle: Vec3) {
        let position = (Vec3::from(in_world.position) - middle).to_array();
        let placement = Placement { position, ..in_world };
        match self.objects.iter_mut().find(|(other, _)| *other == object) {
            Some((_, placements)) => placements.push(placement),
            None => self.objects.push((object, vec![placement])),
        }
    }

    /// Takes an object out, at all places where it stands.
    pub fn remove(&mut self, object: Link<Any>) {
        self.objects.retain(|(other, _)| *other != object);
    }
}
