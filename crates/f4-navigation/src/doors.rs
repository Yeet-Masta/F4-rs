//! Closed doors that stand on meshes.

use f4_forms::{Any, Link};

use crate::{
    meshes::{Meshes, TriangleAt},
    surroundings::Surroundings,
    walker::{ClosedDoors, PathSettings, Surface, Walker},
};

/// Decides which closed doors a walker gets through.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Doorkeeper<'a> {
    pub(crate) meshes: &'a Meshes,
    pub(crate) settings: &'a PathSettings,
    pub(crate) walker: &'a Walker,
    /// Without it, doors with locks stay closed.
    pub(crate) surroundings: Option<&'a dyn Surroundings>,
}

impl Doorkeeper<'_> {
    /// What it costs to open all doors on a triangle, if the walker can do that.
    pub(crate) fn toll(&self, at: TriangleAt) -> Option<f32> {
        if !self.meshes.surface(at).contains(Surface::CLOSED_DOOR) {
            return Some(0.0);
        }
        match self.walker.closed_doors {
            ClosedDoors::Avoid => None,
            ClosedDoors::Open => Some(0.0),
            ClosedDoors::IfAllowed => {
                let surroundings = self.surroundings?;
                let doors = self.meshes.doors_on(at).iter();
                doors.map(|&door| self.settings.toll(surroundings.passage(door))).sum()
            }
        }
    }
}

impl Meshes {
    /// Closes a door that stands on these triangles.
    ///
    /// # Panics
    ///
    /// If the mesh of a triangle is no longer loaded.
    pub fn close_door(&mut self, door: Link<Any>, triangles: impl IntoIterator<Item = TriangleAt>) {
        for at in triangles {
            let doors = self.doors_on_mut(at);
            if !doors.contains(&door) {
                doors.push(door);
            }
        }
    }

    /// Opens a door again. Triangles on which others are closed stay closed.
    pub fn open_door(&mut self, door: Link<Any>) {
        self.retain_doors(|other| other != door);
    }
}
