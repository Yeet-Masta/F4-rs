//! The mark that an explosion leaves on the nearest surface.

use f4_core::random::Random;
use f4_forms::{Link, impact::Impact, material::Decal, physics::MaterialType};
use f4_physics::BodyKey;
use glam::Vec3;

use super::{Event, Explosion, Moment, State, Thing, Touched};
use crate::impact::{Contact, impact_on};

/// A mark, with what one sees and hears of it. What it looks like is in the [impact](Impact).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mark {
    /// What happens there, for the sound and the rest.
    pub impact: Link<Impact>,
    /// Where.
    pub place: Vec3,
    /// The direction away from the surface.
    pub normal: Vec3,
    /// The body of the surface. Others near it with the same material are marked as well.
    pub body: BodyKey,
    /// What it is made of.
    pub material: Link<MaterialType>,
    /// The decal, if there is one.
    pub decal: Option<Scorch>,
    /// Where the effect points to, if there is one.
    pub effect: Option<Vec3>,
}

/// How a decal lies on a surface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scorch {
    /// How wide and high it is.
    pub size: f32,
    /// How it is turned around the normal, in radians.
    pub angle: f32,
    /// Which quarter of the picture it shows, unless it shows all of it.
    pub quarter: u8,
}

impl Scorch {
    fn any([least, most]: [f32; 2], random: &mut Random) -> Self {
        const QUARTERS: i32 = 4;
        Self {
            size: random.between(least, most),
            angle: random.angle(),
            quarter: random.integer_between(0, QUARTERS) as u8,
        }
    }
}

impl Explosion {
    /// Marks the first surface among what it touches that is large enough and open to it.
    pub(super) fn mark(&mut self, moment: &mut Moment<'_>) {
        let least_size = moment.rules.explosions.least_marked_size;
        let found = self.touched.iter().find_map(|touched| {
            let (normal, material) = self.surface_of(touched, least_size, moment)?;
            Some((*touched, normal, material))
        });
        let Some((touched, normal, material)) = found else { return };
        self.surface[0] = touched.place;
        if self.surface[1] == Vec3::ZERO {
            let is_known = normal != Vec3::ZERO && normal.is_finite();
            self.surface[1] = if is_known { normal } else { touched.normal };
        }
        let [place, normal] = self.surface;
        let Some((set, material)) = self.design.impacts.zip(material) else { return };
        let Some(link) = impact_on(moment.forms, set, material) else { return };
        let Some(impact) = moment.forms.get(link).map(|form| &form.data) else { return };
        let decal = impact.textures.map(|textures| {
            let of_textures = moment.forms.get(textures).and_then(|textures| textures.data.decal.as_ref());
            let width = if impact.uses_decal_of_textures {
                of_textures.map_or(Decal::default().width, |decal| decal.width)
            } else {
                impact.decal.width
            };
            Scorch::any(width, moment.random)
        });
        let shows_effect =
            !self.state.contains(State::UNDER_WATER) && impact.model.path.as_ref().is_some_and(|path| !path.is_empty());
        let effect = shows_effect.then(|| {
            let contact = Contact { path: self.place - place, normal, is_from_behind: false };
            contact.effect_direction(impact.direction)
        });
        moment.events.push(Event::Marked(Mark {
            impact: link,
            place,
            normal,
            body: touched.body,
            material,
            decal,
            effect,
        }));
    }

    /// The direction away from a surface and its material, if nothing but people is between it and the explosion.
    fn surface_of(
        &self,
        touched: &Touched,
        least_size: f32,
        moment: &Moment<'_>,
    ) -> Option<(Vec3, Option<Link<MaterialType>>)> {
        /// What is as near as this is looked at along its normal, from this far outside.
        const NEAR: f32 = 1.0;
        const OUTSIDE: f32 = 16.0;

        let is_large = touched.size > least_size || touched.is_ground && touched.size == 0.0;
        if !is_large || matches!(touched.thing, Thing::Person(_) | Thing::Passing(_)) {
            return None;
        }
        let mut start = self.place;
        // The line goes on as far behind the surface.
        let mut way = (touched.place - start) * 2.0;
        if way.length() < NEAR {
            start -= touched.normal * OUTSIDE;
            way = touched.normal * (OUTSIDE * 2.0);
        }
        let length = way.length();
        let direction = if length > 0.0 { way / length } else { Vec3::ZERO };
        for seen in moment.surroundings.look(start, direction, length) {
            if seen.body == touched.body {
                return Some((if seen.is_inside { -seen.normal } else { seen.normal }, seen.material));
            }
            if !seen.is_person {
                return None;
            }
        }
        None
    }
}
