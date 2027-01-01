//! Leaves out what walls hide from the camera.

use f4_core::maths::{Sphere, Transform};
use f4_formats::visibility::Bounds;
use f4_render::{
    View, is_seen,
    light::{Lamp, Lights},
};
use f4_scene::visibility::{Sight, around_sphere, in_world};
use glam::Vec3;

use super::{clouds::Cloud, draw::Thing};

/// Says what has to be drawn for a camera, and counts the rest.
pub struct Hidden<'a> {
    view: &'a View,
    /// What is known about walls. Without it, everything has to be drawn.
    sight: Option<&'a Sight<'a>>,
    pub left_out: LeftOut,
}

/// How much was not drawn although it is in the direction in which the camera looks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LeftOut {
    /// Parts of things.
    pub parts: usize,
    /// Lamps, in any direction.
    pub lamps: usize,
    /// Particle systems.
    pub clouds: usize,
}

impl<'a> Hidden<'a> {
    pub fn new(view: &'a View, sight: Option<&'a Sight<'a>>) -> Self {
        Self { view, sight, left_out: LeftOut::default() }
    }

    /// Whether a part of a thing has to be drawn that is at `place` for this camera.
    pub fn shows<M, L>(&mut self, thing: &Thing<M, L>, place: &Transform) -> bool {
        let (Some(sight), Some(bounds)) = (self.sight, &thing.bounds) else { return true };
        let shows = sight.sees(thing.id, &in_world(bounds, place));
        if !shows && is_seen(self.view, &thing.mesh, thing.pose(place)) {
            self.left_out.parts += 1;
        }
        shows
    }

    /// Whether water has to be drawn that is in this box, if it is known.
    pub fn shows_water(&self, bounds: Option<&Bounds>) -> bool {
        self.sight.zip(bounds).is_none_or(|(sight, bounds)| sight.sees_box(bounds))
    }

    /// Whether the particles of a system that is in view have to be drawn.
    pub fn shows_cloud(&mut self, Cloud { system, .. }: &Cloud) -> bool {
        let Some(sight) = self.sight else { return true };
        let Sphere { center, radius } = system.bound();
        let place = system.place();
        let shows =
            sight.sees_box(&around_sphere(Sphere { center: place.point(center), radius: radius * place.scale }));
        self.left_out.clouds += usize::from(!shows);
        shows
    }

    /// The light without the lamps that shine on nothing one sees.
    ///
    /// What stands between them and the camera does not matter, as only the place counts that they shine on.
    pub fn lights(&mut self, lights: &Lights) -> Lights {
        let mut lights = lights.clone();
        if let Some(sight) = self.sight {
            let count = lights.lamps.len();
            lights.lamps.retain(|lamp| sight.sees_box(&reach(lamp)));
            self.left_out.lamps += count - lights.lamps.len();
        }
        lights
    }
}

/// The box around all that a lamp shines on.
fn reach(lamp: &Lamp) -> Bounds {
    let shape = lamp.reach(Vec3::ZERO);
    let half_size = [shape.x_axis, shape.y_axis, shape.z_axis].map(|axis| axis.truncate().abs()).iter().sum::<Vec3>();
    let middle = shape.w_axis.truncate();
    Bounds { low: middle - half_size, high: middle + half_size }
}
