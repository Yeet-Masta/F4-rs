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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Passage,
        test_floor::Floor,
        test_world::{TestWorld, door},
    };

    #[test]
    fn locks_decide_what_doors_cost() {
        let (mut meshes, settings) = (Meshes::default(), PathSettings::default());
        let mesh = Floor::new(1, 1).add(&mut meshes, 0x800);
        let [at, other] = [0, 1].map(|triangle| meshes.triangle_at(mesh, triangle).unwrap());
        let locks = [(2, Passage::LastResort), (3, Passage::Locked)];
        let world = TestWorld { locks: locks.into(), ..TestWorld::default() };
        let toll = |meshes: &Meshes, closed_doors| {
            let walker = Walker { closed_doors, ..Walker::default() };
            Doorkeeper { meshes, settings: &settings, walker: &walker, surroundings: Some(&world) }.toll(at)
        };
        let all = [ClosedDoors::Avoid, ClosedDoors::Open, ClosedDoors::IfAllowed];
        assert_eq!(all.map(|mode| toll(&meshes, mode)), [Some(0.0); 3]);
        meshes.close_door(door(1), [at, other]);
        let easy = toll(&meshes, ClosedDoors::IfAllowed).unwrap();
        assert_eq!(all.map(|mode| toll(&meshes, mode)), [None, Some(0.0), Some(easy)]);
        meshes.close_door(door(2), [at]);
        assert_eq!(toll(&meshes, ClosedDoors::IfAllowed), Some(easy + settings.last_resort));
        meshes.close_door(door(3), [at]);
        assert_eq!(all.map(|mode| toll(&meshes, mode)), [None, Some(0.0), None]);
        // Each of them has to be opened again.
        for number in 1..=3 {
            assert!(meshes.surface(at).contains(Surface::CLOSED_DOOR));
            meshes.open_door(door(number));
        }
        assert!(!meshes.surface(at).contains(Surface::CLOSED_DOOR));
    }

    #[test]
    fn doors_go_away_with_their_mesh() {
        let mut meshes = Meshes::default();
        let mesh = Floor::new(1, 1).add(&mut meshes, 0x800);
        let at = meshes.triangle_at(mesh, 0).unwrap();
        meshes.close_door(door(1), [at]);
        meshes.remove(crate::test_world::mesh(0x800));
        assert!(meshes.doors_on(at).is_empty());
    }
}
