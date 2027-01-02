//! On which triangle somebody stands, which is asked so often that it is remembered.

use f4_forms::{Link, navigation::Navigation};
use f4_navigation::{Moves, Surface};
use glam::Vec3;

use crate::movement::agents::saved::Spot;

/// How far above a triangle somebody can be who is on it, in game units. It is also how deep below it they can be.
const STEP: f32 = 64.0;

/// How somebody is looked for on the meshes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stance {
    /// Where they are.
    pub position: Vec3,
    /// How they get along.
    pub moves: Moves,
    /// How high the water is at which they are, if they are in it. Then triangles at the surface count, too.
    pub water: Option<f32>,
    /// How far below and above them a triangle can be.
    pub reach: [f32; 2],
}

impl Stance {
    /// Somebody who stands or swims somewhere. `water` is how high the water is there.
    pub fn new(position: Vec3, moves: Moves, water: f32) -> Self {
        let water = (water > position.z).then_some(water);
        Self { position, moves, water, reach: [0.0, STEP] }
    }
}

/// Who knows the meshes around somebody.
pub trait Ground {
    /// Finds the triangle of somebody anew, in the cell where they are.
    fn find(&self, stance: &Stance) -> Spot;

    /// How high the triangle of a spot is there, and up to where somebody is on it.
    fn span(&self, spot: &Spot) -> Option<[f32; 2]>;

    /// How much higher the triangle of a spot is at another position than that is, if it is above or below it. Nothing if
    /// the triangle is gone.
    fn rise(&self, spot: &Spot, position: Vec3) -> Option<f32>;

    /// What the triangle of a spot is like.
    fn surface(&self, spot: &Spot) -> Option<Surface>;

    /// Tells a mesh that is loaded from the same one after it was loaded again. Nothing if it is not loaded.
    fn loading(&self, mesh: Link<Navigation>) -> Option<u64>;
}

/// What is known about where somebody stands.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct KnownSpot {
    spot: Spot,
    /// What [`Ground::loading`] said about its mesh.
    loading: Option<u64>,
}

impl KnownSpot {
    /// Forgets it, as something has changed about the meshes.
    pub fn forget(&mut self) {
        *self = Self::default();
    }

    /// Where somebody stands now. The triangle is only looked up again if they have left it.
    pub fn get(&mut self, stance: &Stance, ground: &impl Ground) -> Spot {
        /// Who was lifted or fell less than this has not moved.
        const SAME_HEIGHT: f32 = 8.0;

        let (new, old) = (stance.position, self.spot.position);
        let is_there = new.truncate() == old.truncate() && (old.z - new.z).abs() <= SAME_HEIGHT;
        let is_same_mesh = self.spot.mesh.is_some_and(|mesh| ground.loading(mesh) == self.loading);
        if is_there && is_same_mesh {
            let holds = |[low, high]: [f32; 2]| new.z >= low - STEP && new.z <= high;
            if ground.span(&self.spot).is_some_and(holds) {
                return self.spot;
            }
        } else if ground.rise(&self.spot, new).is_some_and(|rise| (-STEP..=0.0).contains(&rise)) {
            self.spot.position = new;
            return self.spot;
        }
        self.spot = ground.find(stance);
        self.loading = self.spot.mesh.and_then(|mesh| ground.loading(mesh));
        self.spot
    }
}

/// Whether somebody is in water, and on a triangle below it.
pub fn is_over_water(stance: &Stance, ground: &impl Ground) -> bool {
    let is_wet = |spot| ground.surface(&spot).is_some_and(|surface| surface.contains(Surface::WATER));
    stance.water.is_some() && is_wet(ground.find(stance))
}

/// Whether somebody large, who is beside all meshes that they can use, is on a triangle that is too narrow for them.
/// `now` is where they stand as far as that is known.
pub fn is_too_narrow(stance: &Stance, now: &Spot, ground: &impl Ground) -> bool {
    if !stance.moves.contains(Moves::LARGE) || now.triangle.is_some() {
        return false;
    }
    let anyone = Stance { moves: stance.moves - Moves::LARGE, water: None, ..*stance };
    ground.surface(&ground.find(&anyone)).is_some_and(|surface| surface.contains(Surface::NOT_FOR_LARGE))
}
