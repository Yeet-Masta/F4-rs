//! Hits, and the marks that they leave around the player.

use f4_core::random::Random;
use f4_forms::{FormId, Forms, Link, impact::Impact};
use f4_physics::{Ray, Sought, World};
use f4_platform::settings::current::CurrentSettings;
use f4_scene::decals::{
    Decal, Hit, look,
    marks::{Limits, Mark, Marks, Need},
};
use f4_world::ReferenceKey;
use glam::Vec3;

/// The marks of hits on walls and things.
pub struct Hits {
    /// All of them.
    pub marks: Marks<ReferenceKey>,
    limits: Limits,
    dice: Random,
}

/// Where something flies that can hit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flight {
    /// Where it begins.
    pub from: Vec3,
    /// The way that it goes, with the length 1.
    pub way: Vec3,
}

impl Hits {
    /// No hits yet.
    pub fn new(settings: &mut CurrentSettings) -> Self {
        const SEED: u32 = 1;
        Self { marks: Marks::default(), limits: settings.group(), dice: Random::new(SEED) }
    }

    /// Lets something fly until it hits a body in the world, and leaves its mark there. Says whether there is one now:
    /// not each impact leaves any, and the way can lead to nowhere. `cell_at` finds the cell of a point.
    pub fn add(
        &mut self,
        impact: Link<Impact>,
        Flight { from, way }: Flight,
        cell_at: impl Fn(Vec3) -> Option<FormId>,
        (world, forms): (&World, &Forms),
    ) -> bool {
        /// Nobody sees a mark that is farther away.
        const FARTHEST: f32 = 20_000.0;
        let Some((_, decal)) = forms.get(impact).and_then(|impact| look(forms, &impact.data)) else { return false };
        // What only notices who comes stops nothing.
        let sought = Sought { layers: Some(!world.layers().triggers), ..Sought::default() };
        let Some(hit) = world.ray(&Ray { from, to: from + way * FARTHEST, sought }) else { return false };
        let decal = Decal::of_effect(&decal, Hit { place: hit.point, normal: hit.normal }, &mut self.dice);
        // Nothing that can be hit moves yet.
        let mark = Mark { decal, impact, cell: cell_at(hit.point), on: None };
        // Marks are as close to each other as their hits.
        self.marks.add(mark, hit.point, 0.0, from, Need::Required, &self.limits).is_some()
    }
}
