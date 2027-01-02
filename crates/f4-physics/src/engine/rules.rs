//! What some surfaces do besides holding on to things and throwing them back.
//!
//! [`Rules`] belong to a material of a body, and [`Engine::set_rules`] gives them to it. No mesh of the game has any. A
//! script can let something be a [belt](Belt), and the others are there for mods.
//!
//! # Order
//!
//! The solver knows nothing of rules but what they change about a contact, and they do so one after the other, as in the
//! original: what is [soft](Soft) gives way, then the contact is prepared and bounces, then its softness makes its pushes
//! weaker, and then belts pull. In each round, [weights](Heft) and the [highest push](Strongest) count.

mod gentle;

use glam::Vec3;
use slotmap::SecondaryMap;

use super::{Engine, body::Place, contact::Found, packed::cut};
use crate::BodyKey;

/// What a surface does besides holding on to things and throwing them back. Without anything here, nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rules {
    /// It moves what lies on it.
    pub belt: Option<Belt>,
    /// Things sink into it.
    pub soft: Option<Soft>,
    /// It counts as lighter or heavier than it is.
    pub heft: Option<Heft>,
    /// It is not pushed harder than this.
    pub strongest: Option<Strongest>,
}

/// A surface that moves what lies on it, although its body stays where it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Belt {
    /// It moves in one direction.
    Straight {
        /// How far it goes in a second, in meters. It is seen from the body, and turns with it.
        velocity: Vec3,
    },
    /// The same, but only along the surface where something lies on it. What is lost of its speed by that is made up for.
    Along {
        /// How far it goes in a second, in meters. It is seen from the body, and turns with it.
        velocity: Vec3,
        /// The axis in the world along which speed does not count, such as upwards. On a slope, something then goes faster,
        /// so that seen from above it is as fast as on level ground.
        unseen: Vec3,
        /// How much faster it can get, for a speed of 1 meter a second.
        most: f32,
    },
    /// It turns around a place in the world.
    Round {
        /// The place, in meters.
        center: Vec3,
        /// The axis, as long as the angle in radians by which it turns in a second.
        spin: Vec3,
    },
}

/// A surface into which things sink, such as mud. Of two soft ones, the one with the lower force counts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Soft {
    /// How much of its depth something in it has to make up for, from 0 to 1, as it is pushed out.
    pub force: f32,
    /// How much of a push it gives, from 0 to 1. With less, something is stopped more slowly.
    pub damping: f32,
    /// How fast it pushes something out at once, in meters a second. The rest of its depth comes out slowly, as of any
    /// surface.
    pub way_out: f32,
}

/// Whether something counts as lighter or heavier where it touches something else. That only changes contacts between
/// [debris](Heft::Debris) and anything that is [heavy](Heft::Heavy).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Heft {
    /// It counts as lighter, so that it moves out of the way of what is heavy.
    Debris,
    /// It counts as heavier.
    Heavy {
        /// How many times as heavy it is then, beside debris.
        factor: f32,
    },
}

/// The hardest push that a surface gives and takes, as if it broke. Of two, the lower one of each number counts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Strongest {
    /// How hard a point of a contact can be pushed in a round of the solver, as kilograms times meters a second.
    pub impulse: f32,
    /// Which part of that is left of a push that would be harder.
    pub left: f32,
}

/// A contact at which the [`Strongest`] push was not enough.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Exceeded {
    /// The bodies, in the order of the contact.
    pub bodies: [BodyKey; 2],
    /// How hard all points would have been pushed in the last round of the step, as kilograms times meters a second.
    pub impulse: f32,
}

/// The rules of all bodies, by the places of their materials.
#[derive(Clone, Debug, Default)]
pub struct Rulebook {
    rules: SecondaryMap<BodyKey, Vec<(u16, Rules)>>,
    /// The bodies that leave heavy ones where they are.
    gentle: SecondaryMap<BodyKey, ()>,
}

/// What the rules of both surfaces of a contact come to.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pact {
    belts: [Option<(Belt, Place)>; 2],
    /// Into what things sink.
    pub soft: Option<Soft>,
    /// By what one divided by the mass of each has to be multiplied.
    pub lightness: Option<[f32; 2]>,
    /// The hardest push.
    pub strongest: Option<Strongest>,
}

/// How a surface slides under another one.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Drag {
    /// How far the first one moves in a second as seen from the second one, although neither body does.
    pub velocity: Vec3,
    /// The same for how it turns.
    pub spin: Vec3,
}

impl Belt {
    /// How the surface of a body at a place moves where something touches it.
    fn drag(&self, body: &Place, point: Vec3, normal: Vec3) -> Drag {
        match *self {
            Self::Straight { velocity } => Drag { velocity: body.rotation * velocity, spin: Vec3::ZERO },
            Self::Along { velocity, unseen, most } => {
                let velocity = body.rotation * velocity;
                let along = velocity - normal * normal.dot(velocity);
                let seen = along - unseen * unseen.dot(along);
                let stretch = seen.length_recip().min(most) * velocity.length();
                Drag { velocity: along * stretch, spin: Vec3::ZERO }
            }
            Self::Round { center, spin } => Drag { velocity: spin.cross(point - center), spin },
        }
    }
}

impl Soft {
    /// Which part of a push out of it is left. What is stopped more slowly is also pushed back more slowly.
    pub fn part_out(&self) -> f32 {
        (self.force / self.damping).min(1.0)
    }
}

impl Rulebook {
    fn rules(&self, body: BodyKey, material: u16) -> Rules {
        let known = self.rules.get(body).and_then(|all| all.iter().find(|(known, _)| *known == material));
        known.map(|(_, rules)| *rules).unwrap_or_default()
    }

    /// Forgets the rules of a body that is gone.
    pub fn forget(&mut self, body: BodyKey) {
        self.rules.remove(body);
        self.gentle.remove(body);
    }
}

impl Pact {
    fn new(rules: [Rules; 2], places: [Place; 2]) -> Self {
        let [one, other] = rules;
        let mut belts = [one.belt, other.belt].into_iter().zip(places).map(|(belt, place)| Some((belt?, place)));
        let soft = match (one.soft, other.soft) {
            (Some(one), Some(other)) => Some(if other.force <= one.force { other } else { one }),
            (one, other) => one.or(other),
        };
        let strongest = match (one.strongest, other.strongest) {
            (Some(one), Some(other)) => {
                Some(Strongest { impulse: one.impulse.min(other.impulse), left: one.left.min(other.left) })
            }
            (one, other) => one.or(other),
        };
        let strongest = strongest.map(|Strongest { impulse, left }| {
            /// The original keeps the part that is left in so many steps.
            const STEPS: f32 = 255.0;
            Strongest { impulse: cut(impulse), left: (left * STEPS).trunc() / STEPS }
        });
        Self {
            belts: [belts.next().flatten(), belts.next().flatten()],
            soft,
            lightness: lightness(one.heft, other.heft),
            strongest,
        }
    }

    /// Whether anything of it moves what lies on it.
    pub fn has_belt(&self) -> bool {
        self.belts.iter().any(Option::is_some)
    }

    /// How the first surface slides over the second one where they touch.
    pub fn drag(&self, point: Vec3, normal: Vec3) -> Drag {
        let [first, second] =
            self.belts.map(|belt| belt.map_or(Drag::default(), |(belt, place)| belt.drag(&place, point, normal)));
        Drag { velocity: first.velocity - second.velocity, spin: first.spin - second.spin }
    }
}

/// By what one divided by the mass of each of two has to be multiplied. Together, both stay as light as they are.
fn lightness(one: Option<Heft>, other: Option<Heft>) -> Option<[f32; 2]> {
    let of = |factor: f32| {
        let more = (factor - 1.0) / (factor + 1.0);
        [1.0 + more, 1.0 - more]
    };
    match (one, other) {
        (Some(Heft::Debris), Some(Heft::Heavy { factor })) => Some(of(factor)),
        (Some(Heft::Heavy { factor }), Some(Heft::Debris)) => {
            let [debris, heavy] = of(factor);
            Some([heavy, debris])
        }
        (Some(Heft::Debris), Some(Heft::Debris))
        | (Some(Heft::Heavy { .. }), Some(Heft::Heavy { .. }))
        | (None, _)
        | (_, None) => None,
    }
}

impl Engine {
    /// Gives rules to one of the materials of a body, by its place in the [description](crate::Body::materials), or takes them
    /// away.
    ///
    /// All contacts of the body are found anew, and what rests on it wakes. Only if a belt becomes another one, nothing else
    /// happens: what lies on it is awake anyway.
    pub fn set_rules(&mut self, body: BodyKey, material: u16, rules: Rules) {
        if !self.bodies.contains_key(body) {
            return;
        }
        let known = self.rulebook.rules(body, material);
        if let Some(entry) = self.rulebook.rules.entry(body) {
            let all = entry.or_default();
            all.retain(|(known, _)| *known != material);
            if rules != Rules::default() {
                all.push((material, rules));
            }
        }
        let is_only_another_belt =
            known.belt.is_some() && rules.belt.is_some() && Rules { belt: known.belt, ..rules } == known;
        if known != rules && !is_only_another_belt {
            self.renew_contacts(body);
        }
    }

    /// What one of the materials of a body does besides the usual.
    pub fn rules(&self, body: BodyKey, material: u16) -> Rules {
        self.rulebook.rules(body, material)
    }

    /// What the rules of both surfaces of a contact come to, if there are any.
    pub(super) fn pact(&self, found: &Found) -> Option<Pact> {
        let has_rules = |body: &BodyKey| self.rulebook.rules.get(*body).is_some_and(|all| !all.is_empty());
        let gentleness = self.gentleness(found.bodies);
        if gentleness.is_none() && !found.bodies.iter().any(has_rules) {
            return None;
        }
        let [one, other] = found.bodies;
        let places = [self.bodies.get(one)?.place, self.bodies.get(other)?.place];
        let rules = [self.rulebook.rules(one, found.materials[0]), self.rulebook.rules(other, found.materials[1])];
        let pact = Pact::new(rules, places);
        Some(Pact { lightness: gentleness.or(pact.lightness), ..pact })
    }

    /// The contacts at which something would have been pushed harder in the last step than [it may be](Strongest), in the
    /// order of [`Contacts::found`](super::contact::Contacts::found).
    pub fn exceeded(&self) -> &[Exceeded] {
        &self.exceeded
    }
}

#[cfg(test)]
mod tests {
    use glam::Mat3;

    use super::*;

    const HERE: Place = Place { rotation: Mat3::IDENTITY, position: Vec3::ZERO };

    #[test]
    fn belts_move_along_slopes_as_fast_as_on_level_ground() {
        let turned = Place { rotation: Mat3::from_rotation_z(std::f32::consts::FRAC_PI_2), ..HERE };
        let straight = Belt::Straight { velocity: Vec3::X * 2.0 };
        assert!(straight.drag(&turned, Vec3::ZERO, Vec3::Z).velocity.abs_diff_eq(Vec3::Y * 2.0, 1e-6));
        // On a slope of 45 degrees, half of the speed is along it in each direction, and the level part has to be 1 again.
        let along = Belt::Along { velocity: Vec3::X, unseen: Vec3::Z, most: 4.0 };
        let slope = Vec3::new(1.0, 0.0, 1.0).normalize();
        let drag = along.drag(&HERE, Vec3::ZERO, slope);
        assert!(drag.velocity.abs_diff_eq(Vec3::new(1.0, 0.0, -1.0), 1e-6), "{drag:?}");
        // On a wall nothing of it is left, whatever makes up for it.
        assert_eq!(along.drag(&HERE, Vec3::ZERO, Vec3::X).velocity, Vec3::ZERO);
        let round = Belt::Round { center: Vec3::X, spin: Vec3::Z * 3.0 };
        let drag = round.drag(&HERE, Vec3::X * 3.0, Vec3::Z);
        assert_eq!(drag, Drag { velocity: Vec3::Y * 6.0, spin: Vec3::Z * 3.0 });
    }

    #[test]
    fn two_belts_against_each_other_go_twice_as_fast() {
        let belt = |speed: f32| Rules { belt: Some(Belt::Straight { velocity: Vec3::X * speed }), ..Rules::default() };
        let pact = Pact::new([belt(1.0), belt(-2.0)], [HERE; 2]);
        assert!(pact.has_belt() && !Pact::new([Rules::default(); 2], [HERE; 2]).has_belt());
        assert_eq!(pact.drag(Vec3::ZERO, Vec3::Z).velocity, Vec3::X * 3.0);
    }

    #[test]
    fn debris_gives_way_to_what_is_heavy() {
        let heavy = Some(Heft::Heavy { factor: 3.0 });
        assert_eq!(lightness(Some(Heft::Debris), heavy), Some([1.5, 0.5]));
        assert_eq!(lightness(heavy, Some(Heft::Debris)), Some([0.5, 1.5]));
        assert_eq!([lightness(heavy, heavy), lightness(heavy, None), lightness(None, Some(Heft::Debris))], [None; 3]);
    }

    #[test]
    fn of_two_the_weaker_rule_counts() {
        let rules = |force: f32, impulse: f32, left: f32| Rules {
            soft: Some(Soft { force, damping: 0.5, way_out: force }),
            strongest: Some(Strongest { impulse, left }),
            ..Rules::default()
        };
        let pact = Pact::new([rules(0.4, 3.0, 0.1), rules(0.25, 2.0, 0.5)], [HERE; 2]);
        assert_eq!(pact.soft.map(|soft| (soft.way_out, soft.part_out())), Some((0.25, 0.5)));
        assert_eq!(pact.strongest, Some(Strongest { impulse: 2.0, left: 25.0 / 255.0 }));
        let pact = Pact::new([Rules::default(), rules(1.0, 2.0, 0.5)], [HERE; 2]);
        assert_eq!(pact.soft.map(|soft| soft.part_out()), Some(1.0));
    }
}
