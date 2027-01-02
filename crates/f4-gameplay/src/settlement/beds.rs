//! Whether a bed of a settlement is under a roof. Without one it is a worse bed.

use f4_core::{maths::transform::Transform, settings::settings};
use f4_physics::{Filter, Physics, Pose, Shape, Sought, Sweep};
use glam::{Mat3, Quat, Vec3};

use super::changes::ResourceChange;

settings! {
    /// Where a roof over a bed is looked for.
    pub struct ShelterSearch {
        /// How far above the bed, in game units.
        height: f32 = Ini("fWorkshopShelterCheckHeight:Workshop", 500.0),
    }
}

/// Four balls over the quarters of a bed that are moved upwards to find a roof. Lengths are in game units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Probe {
    /// Where the balls are, in relation to the bed.
    pub balls: [Vec3; 4],
    /// How large each of them is.
    pub radius: f32,
    /// How the bed is turned.
    pub rotation: Mat3,
    /// Where the middle of the balls begins.
    pub from: Vec3,
    /// How far they are moved.
    pub way: Vec3,
}

impl Probe {
    /// What to cast for a bed. `bounds` are the lowest and the highest corner of a box around the first body of its
    /// model that has a shape, not turned.
    pub fn over(bounds: [Vec3; 2], bed: &Transform, search: &ShelterSearch) -> Self {
        let [low, high] = bounds;
        let size = high - low;
        let (x, y) = (size.x * 0.5, size.y * 0.5);
        let radius = x.min(y) * 0.5;
        // As in the original, the height of the bed counts twice: here, and where the balls begin.
        let z = radius + size.z;
        let balls =
            [[low.x + x, low.y + y], [high.x - x, low.y + y], [low.x + x, high.y - y], [high.x - x, high.y - y]];
        Self {
            balls: balls.map(|[x, y]| Vec3::new(x, y, z)),
            radius,
            rotation: bed.rotation,
            from: bed.translation + Vec3::Z * size.z,
            way: Vec3::Z * search.height,
        }
    }

    /// Whether there is a roof: at least three of the balls meet something that never moves.
    pub fn is_under_roof(&self, physics: &(impl Physics + ?Sized)) -> bool {
        const NEEDED: usize = 3;
        /// The layer of what never moves, such as walls.
        const STATIC: u64 = 1 << 1;
        /// The group that the original gives the balls. No body has it.
        const GROUP: u16 = 6;
        let sought = Sought { filter: Filter { group: GROUP, ..Filter::default() }, layers: Some(STATIC) };
        let from = Pose { position: self.from, rotation: Quat::from_mat3(&self.rotation) };
        let meets = |center: &&Vec3| {
            let shape = Shape::Sphere { center: **center, radius: self.radius };
            physics.sweep(&Sweep { shape: &shape, from, to: self.from + self.way, sought }).is_some()
        };
        self.balls.iter().filter(meets).count() >= NEEDED
    }
}

/// What becomes of the actor value `Bed` of a bed. `value` is what it has now, and `base` without damage. Beds indoors
/// always count as sheltered.
pub fn bed_after(is_sheltered: bool, value: f32, base: f32) -> Option<ResourceChange> {
    /// More than any bed can lose.
    const ALL: f32 = 1_000.0;
    const LOSS: f32 = 1.0;
    if is_sheltered {
        Some(ResourceChange::Regain(ALL))
    } else {
        // It only loses something once.
        (value == base).then_some(ResourceChange::Lose(LOSS))
    }
}
