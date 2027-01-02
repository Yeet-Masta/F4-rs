//! Making stances from skeletons, as the editor does it for its files.

use super::{Body, Grid, Hold, Joint, Shot, Stance, Stances};
use crate::pose::Placement;

/// The directions of a [`Grid`], without its places.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Directions {
    /// How many there are from side to side, and how many up and down for each.
    pub size: [u8; 2],
    /// The first direction, to the side and up, in degrees.
    pub start: [f32; 2],
    /// How far it is from one direction to the next, to the side and up, in degrees.
    pub step: [f32; 2],
}

impl Joint {
    /// What grids have for directions that nobody has given a place.
    const EMPTY: Self = Self { translation: glam::Vec3::ZERO, rotation: glam::Quat::from_xyzw(0.0, 0.0, 0.0, 0.0) };

    /// The joint at the end of a chain of bones, each of which is in the space of the one before.
    pub fn at_end_of(bones: &[Placement]) -> Self {
        let Placement { translation, rotation, .. } =
            bones.iter().fold(Placement::default(), |parent, &bone| parent * bone);
        Self { translation, rotation }
    }
}

impl Stances {
    /// Adds a stance with the bones that lead to the head, to the torso, and to what is turned to where somebody aims.
    /// If it is there already, it stays as it is.
    pub fn add_body(&mut self, stance: Stance, [head, torso, aim]: [&[Placement]; 3]) {
        let [head, torso, aim] = [head, torso, aim].map(Joint::at_end_of);
        self.bodies.entry(stance.key().into()).or_insert(Body { head, torso, aim });
    }

    /// Adds where a weapon is in a stance, with the bones that lead to it while somebody aims straight ahead. The places
    /// for other directions come later, with [`Self::set_direction`]. Returns whether it was not there.
    pub fn add_shot(&mut self, stance: Stance, hold: Hold, ahead: &[Placement], directions: Directions) -> bool {
        if self.shot(stance, hold).is_some() {
            return false;
        }
        let Directions { size, start, step } = directions;
        let count = usize::from(size[0]) * usize::from(size[1]);
        // The place ahead says as much as a single one.
        let grid = (count > 1).then(|| Grid { size, start, step, joints: vec![Joint::EMPTY; count] });
        self.shots.push((shot_key(stance, hold), Shot { ahead: Joint::at_end_of(ahead), grid }));
        true
    }

    /// Says where a weapon is while somebody aims in one of the directions of its grid: the number of the one to the side,
    /// and of the one up. Returns whether there is such a direction.
    pub fn set_direction(&mut self, stance: Stance, hold: Hold, [side, up]: [u8; 2], bones: &[Placement]) -> bool {
        let key = shot_key(stance, hold);
        let shot = self.shots.iter_mut().find(|(there, _)| *there == key);
        let Some(Grid { size, joints, .. }) = shot.and_then(|(_, shot)| shot.grid.as_mut()) else { return false };
        if side >= size[0] || up >= size[1] {
            return false;
        }
        let place = usize::from(side) * usize::from(size[1]) + usize::from(up);
        joints.get_mut(place).map(|joint| *joint = Joint::at_end_of(bones)).is_some()
    }
}

/// The number of a weapon in a stance in files.
pub(super) fn shot_key(stance: Stance, hold: Hold) -> u32 {
    u32::from(hold.key()) << 16 | u32::from(stance.key())
}
