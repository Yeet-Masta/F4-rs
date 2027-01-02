//! What physics says about the line that the player looks along.

use f4_physics::{BodyKey, Filter, Physics, Pose, Ray, Shape, Sought, Sweep};
use glam::{Quat, Vec3};

/// A body that a ball met on its way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Met {
    /// Which one.
    pub body: BodyKey,
    /// Its layer, as in [`Filter::layer`].
    pub layer: u8,
    /// Its group, as in [`Filter::group`].
    pub group: u16,
    /// Where it was met.
    pub place: Vec3,
}

/// Questions about what is on a line. `group` is the one of the player, which is not in the way.
pub trait Rays {
    /// What a ball meets on its way, the nearest first. A body can be there more than once.
    fn sweep(&self, from: Vec3, to: Vec3, radius: f32, group: u16) -> Vec<Met>;

    /// Where a line meets a single body, as part of its length.
    fn reach(&self, body: BodyKey, from: Vec3, to: Vec3, group: u16) -> Option<f32>;

    /// The bodies that a line meets, the nearest first. Nothing if nobody can say.
    fn sight(&self, from: Vec3, to: Vec3, group: u16) -> Option<Vec<BodyKey>>;
}

/// A world of physics, in which the player looks around.
#[derive(Clone, Copy)]
pub struct InWorld<'a>(pub &'a dyn Physics);

impl InWorld<'_> {
    /// The layers that can be looked at, one bit for each.
    const SEEN: u64 = 0x3_7c0e_ef7e;

    fn sought(group: u16) -> Sought {
        Sought { filter: Filter { group, ..Filter::default() }, layers: Some(Self::SEEN) }
    }
}

impl Rays for InWorld<'_> {
    fn sweep(&self, from: Vec3, to: Vec3, radius: f32, group: u16) -> Vec<Met> {
        let shape = Shape::Sphere { center: Vec3::ZERO, radius };
        let pose = Pose { position: from, rotation: Quat::IDENTITY };
        let mut hits = Vec::new();
        self.0.sweep_all(&Sweep { shape: &shape, from: pose, to, sought: Self::sought(group) }, &mut hits);
        let met = hits.into_iter().filter_map(|hit| {
            let Filter { layer, group, .. } = self.0.body(hit.body)?.filter;
            Some(Met { body: hit.body, layer, group, place: hit.point })
        });
        met.collect()
    }

    fn reach(&self, body: BodyKey, from: Vec3, to: Vec3, group: u16) -> Option<f32> {
        let mut hits = Vec::new();
        self.0.ray_all(&Ray { from, to, sought: Self::sought(group) }, &mut hits);
        let hit = hits.into_iter().find(|hit| hit.body == body)?;
        Some(hit.distance / from.distance(to))
    }

    fn sight(&self, from: Vec3, to: Vec3, group: u16) -> Option<Vec<BodyKey>> {
        let mut hits = Vec::new();
        self.0.ray_all(&Ray { from, to, sought: Self::sought(group) }, &mut hits);
        Some(hits.into_iter().map(|hit| hit.body).collect())
    }
}
