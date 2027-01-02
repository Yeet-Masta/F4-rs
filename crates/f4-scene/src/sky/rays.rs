//! Beams of light in dusty air.

use f4_forms::{Forms, light::GodRays};
use glam::Vec3;

use super::Sky;

/// How light goes through the air. The colors are not limited to 1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rays {
    /// What the air itself scatters.
    pub air: Vec3,
    /// What dust scatters forward.
    pub forward: Vec3,
    /// What dust scatters back.
    pub back: Vec3,
    /// How narrow the light that goes on is.
    pub forward_phase: f32,
    /// How narrow the light that goes back is.
    pub back_phase: f32,
    /// How bright beams are.
    pub intensity: f32,
}

impl Rays {
    /// Those of a record.
    pub fn of(rays: Option<&GodRays>) -> Self {
        /// The color of air, whatever the record says.
        const AIR: Vec3 = Vec3::new(0.18, 0.46, 1.0);
        /// Without a record.
        const USUAL: Rays = Rays {
            air: Vec3::new(0.6, 1.52, 3.31),
            forward: Vec3::splat(2.0),
            back: Vec3::ONE,
            forward_phase: 0.75,
            back_phase: 0.0,
            intensity: 1.0,
        };
        let Some(rays) = rays else { return USUAL };
        let [air, back, forward] = rays.scatter;
        Self {
            air: AIR * air,
            forward: Vec3::from(rays.forward) * forward,
            back: Vec3::from(rays.back) * back,
            forward_phase: rays.forward_phase,
            back_phase: rays.back_phase,
            intensity: rays.intensity,
        }
    }
}

impl Sky<'_> {
    /// The beams outside. In rooms, those of the cell count.
    pub fn rays(&self, forms: &Forms) -> Rays {
        self.parts().fold(Rays::default(), |sum, (weather, time, part)| {
            let record = weather.god_rays[time].and_then(|rays| forms.get(rays));
            let rays = Rays::of(record.map(|record| &record.data));
            Rays {
                air: sum.air + rays.air * part,
                forward: sum.forward + rays.forward * part,
                back: sum.back + rays.back * part,
                forward_phase: sum.forward_phase + rays.forward_phase * part,
                back_phase: sum.back_phase + rays.back_phase * part,
                intensity: sum.intensity + rays.intensity * part,
            }
        })
    }
}
