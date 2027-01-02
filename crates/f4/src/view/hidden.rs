//! Leaves out what walls hide from the camera.

use std::borrow::Cow;

use f4_core::maths::{Sphere, Transform};
use f4_formats::visibility::Bounds;
use f4_render::{
    View, is_seen,
    light::{Lamp, Lights},
    visibility::Visible,
};
use f4_scene::visibility::of_sphere;
use glam::Vec3;

use super::{
    clouds::{Cloud, Shape},
    draw::{Placed, Thing},
};

/// Says what has to be drawn for a camera, and counts the rest.
pub struct Hidden<'a> {
    view: &'a View,
    /// What is known about walls. Without it, everything has to be drawn.
    sight: Option<&'a Visible>,
    /// What had not to be drawn so far.
    pub left_out: LeftOut,
}

/// How much walls hide of a picture.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LeftOut {
    /// Parts of things, without those that are beside the view anyway.
    pub parts: usize,
    /// Lamps in any direction whose light falls on nothing that one sees.
    pub lamps: usize,
    /// Particle systems and other things that change with time, without those that are beside the view anyway.
    pub clouds: usize,
}

impl<'a> Hidden<'a> {
    /// Nothing is left out yet.
    pub fn new(view: &'a View, sight: Option<&'a Visible>) -> Self {
        Self { view, sight, left_out: LeftOut::default() }
    }

    /// Whether something in this box has to be drawn.
    fn shows_box(&self, bounds: &Bounds) -> bool {
        self.sight.is_none_or(|sight| sight.sees(bounds))
    }

    /// Whether something has to be drawn that is at this place. It has to if its box is not known.
    pub fn shows(&self, place: &Placed) -> bool {
        self.sight.is_none() || place.bounds(&place.seen_from(self.view)).is_none_or(|bounds| self.shows_box(&bounds))
    }

    /// Whether something solid has to be drawn, which is known to be in view. It has to if its box is not known.
    pub fn shows_solid(&mut self, bounds: Option<&Bounds>) -> bool {
        let shows = bounds.is_none_or(|bounds| self.shows_box(bounds));
        self.left_out.parts += usize::from(!shows);
        shows
    }

    /// Whether a part of a thing has to be drawn that is at this place for the camera.
    pub fn shows_part<M, L>(&mut self, thing: &Thing<M, L>, place: &Transform) -> bool {
        is_seen(self.view, &thing.mesh, thing.pose(place)) && self.shows_solid(thing.place.bounds(place).as_ref())
    }

    /// Whether what changes with time has to be drawn, which is known to be in view.
    pub fn shows_cloud(&mut self, cloud: &Cloud) -> bool {
        let shows = match &cloud.shape {
            Shape::Particles { system, .. } => {
                let (Sphere { center, radius }, place) = (system.bound(), system.place());
                self.shows_box(&of_sphere(Sphere { center: place.point(center), radius: radius * place.scale }))
            }
            Shape::Triangles { place, .. } => self.shows(place),
        };
        self.left_out.clouds += usize::from(!shows);
        shows
    }

    /// The light without the lamps that shine on nothing one sees.
    pub fn lights<'l>(&mut self, lights: &'l Lights) -> Cow<'l, Lights> {
        if self.sight.is_none() {
            return Cow::Borrowed(lights);
        }
        let lamps: Vec<_> = lights.lamps.iter().filter(|lamp| self.shows_box(&reach(lamp))).copied().collect();
        self.left_out.lamps += lights.lamps.len() - lamps.len();
        Cow::Owned(Lights { lamps, masks: lights.masks.clone(), ..*lights })
    }
}

/// The box around all that a lamp shines on.
fn reach(lamp: &Lamp) -> Bounds {
    /// Corners of the cube that [`Lamp::reach`] puts around the light. In a cone, they are not as far apart at its tip.
    const SIDES: [f32; 2] = [-1.0, 1.0];
    let shape = lamp.reach(Vec3::ZERO);
    let corners = SIDES.iter().flat_map(|&x| SIDES.iter().flat_map(move |&y| SIDES.map(|z| Vec3::new(x, y, z))));
    let nothing = Bounds { low: Vec3::INFINITY, high: Vec3::NEG_INFINITY };
    corners
        .map(|corner| shape.project_point3(corner))
        .fold(nothing, |Bounds { low, high }, corner| Bounds { low: low.min(corner), high: high.max(corner) })
}

#[cfg(test)]
mod tests;
