//! What the camera can run into, as [physics](f4_physics) knows it.

use f4_core::{maths::direction, settings::settings};
use f4_physics::{BodyKey, Filter, Pose, Ray, Shape, Sought, Sweep as Cast, World};
use f4_world::ReferenceKey;
use glam::{Quat, Vec3};

use super::walls::{Sweep, Visibility, Walls};

settings! {
    /// How close to the camera people become invisible.
    pub struct SolidSettings {
        /// How much larger than somebody the ball is in which the camera makes them invisible.
        fade_distance: f32 = Ini("fActorFadeOutLimit:Camera", 30.0),
        /// How large they can count as for that.
        largest: f32 = Ini("fActorFadeOutBoundMax:Camera", 100.0),
    }
}

/// The number of the layer that the camera has.
const LAYER: u8 = 39;
/// The group that the camera belongs to. Nothing else has it.
const GROUP: u16 = 9;
/// The layer of walls and everything else that never moves.
const STATIC: u8 = 1;
/// The layer of the ground, which has no object of its own.
const GROUND: u8 = 17;
/// The layers that bodies of people can have, among other things.
const PEOPLE: [u8; 9] = [5, 8, 19, 20, 25, 30, DEAD, 33, 35];
/// The one of them that never makes anybody invisible.
const DEAD: u8 = 32;
/// The layers that a ray of the camera goes through even though the camera itself does not.
const NOT_FOR_RAYS: u64 = 1 << 30 | 1 << 33;

/// Whose body something is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Owner {
    /// The reference, if it has one.
    pub reference: Option<ReferenceKey>,
    /// Whether that is somebody, and not something.
    pub is_actor: bool,
    /// Whether its object is hidden, so that the camera goes through.
    pub is_hidden: bool,
    /// Where the reference is.
    pub position: Vec3,
    /// The middle of a ball around the object, and the radius of that.
    pub ball: (Vec3, f32),
}

/// What physics does not know about what the camera meets.
pub trait Bystanders {
    /// Whose body this is. Ground has no owner.
    fn owner(&self, body: BodyKey) -> Option<Owner>;

    /// Whether a ball touches the form with which the one whom the camera follows walks.
    fn touches_followed(&self, center: Vec3, radius: f32) -> bool;

    /// How well somebody can be seen.
    fn visibility(&self, person: ReferenceKey) -> Visibility;
}

/// A world of physics as the camera sees it.
pub struct Solid<'a> {
    /// The world.
    pub physics: &'a World,
    /// Whose the bodies are.
    pub bystanders: &'a dyn Bystanders,
    /// See there.
    pub settings: &'a SolidSettings,
    /// What the camera sees past.
    pub ignored: Ignored,
}

/// Whom and what the camera sees past.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Ignored {
    /// The player, who is never in the way.
    pub player: Option<ReferenceKey>,
    /// Whom a dialogue is with, or whom V.A.T.S. is about.
    pub target: Option<ReferenceKey>,
    /// What the player sits on, outside of both.
    pub seat: Option<ReferenceKey>,
    /// Whether V.A.T.S. is on.
    pub is_vats_on: bool,
    /// Whether the camera shows a dialogue.
    pub is_dialogue: bool,
}

/// Something that a ball met on its way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Met {
    /// The number of the layer that it has.
    pub layer: u8,
    /// Where it was met.
    pub point: Vec3,
    /// Whether it is the back of a triangle.
    pub is_back: bool,
    /// Whose it is.
    pub owner: Option<Owner>,
}

/// Somebody whom a ball met.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Near {
    /// Who it is.
    pub person: ReferenceKey,
    /// The point to measure the distance to the camera from.
    pub point: Vec3,
    /// The radius of a ball around them.
    pub radius: f32,
}

impl Ignored {
    /// Whether something stops the camera. Also remembers the first one who is near.
    pub fn is_in_way(&self, settings: &SolidSettings, met: &Met, near: &mut Option<Near>) -> bool {
        let owner = met.owner.as_ref();
        if met.layer != GROUND && owner.is_none_or(|owner| owner.is_hidden) {
            return false;
        }
        let person = owner.and_then(|owner| owner.reference);
        if met.layer == STATIC {
            let is_target = self.is_dialogue && person.is_some() && person == self.target;
            let is_seat = person.is_some() && person == self.seat;
            return !is_target && !is_seat && !met.is_back;
        }
        let Some((owner, person)) = owner.filter(|owner| owner.is_actor && PEOPLE.contains(&met.layer)).zip(person)
        else {
            return true;
        };
        if Some(person) == self.player {
            return false;
        }
        if met.layer == DEAD {
            // The dead are in the way, unless the shot is about them.
            return !((self.is_vats_on || self.is_dialogue) && Some(person) == self.target);
        }
        near.get_or_insert_with(|| {
            let (middle, radius) = owner.ball;
            let point = if radius > settings.largest { owner.position.with_z(middle.z) } else { met.point };
            Near { person, point, radius }
        });
        false
    }
}

impl Near {
    /// Whether the camera is so close that they have to become invisible.
    pub fn is_close(&self, settings: &SolidSettings, camera: Vec3) -> bool {
        let radius = settings.fade_distance + self.radius.min(settings.largest);
        (self.point - camera).length_squared() < radius * radius
    }
}

impl Solid<'_> {
    fn sought(&self, layers: Option<u64>) -> Sought {
        Sought { filter: Filter { layer: LAYER, group: GROUP, ..Filter::default() }, layers }
    }

    /// What a ball meets on its way, with how far away it is, the nearest first.
    fn cast(&self, from: Vec3, to: Vec3, radius: f32, sought: Sought) -> Vec<(f32, Met)> {
        let way = to - from;
        let length = way.length();
        let shape = Shape::Sphere { center: Vec3::ZERO, radius };
        let pose = Pose { position: from, rotation: Quat::IDENTITY };
        let mut hits = Vec::new();
        self.physics.sweep_all(&Cast { shape: &shape, from: pose, to, sought }, &mut hits);
        let met = hits.into_iter().filter_map(|hit| {
            let (layer, is_back) = (self.physics.filter(hit.body)?.layer, self.physics.is_back(&hit));
            let owner = self.bystanders.owner(hit.body);
            Some((hit.distance.min(length), Met { layer, point: hit.point, is_back, owner }))
        });
        met.collect()
    }
}

impl Walls for Solid<'_> {
    fn sweep(&self, from: Vec3, to: Vec3, radius: f32) -> Sweep {
        let way = to - from;
        let mut closest = way.length();
        let mut near = None;
        let mut stop = None;
        for (distance, met) in self.cast(from, to, radius, self.sought(None)) {
            if self.ignored.is_in_way(self.settings, &met, &mut near) && distance < closest {
                closest = distance;
                stop = Some(from + direction(way) * distance);
            }
        }
        let camera = stop.unwrap_or(to);
        let person = near.filter(|near| near.is_close(self.settings, camera)).map(|near| near.person);
        Sweep { stop, person }
    }

    fn ray(&self, from: Vec3, to: Vec3) -> Option<Vec3> {
        let layers = self.physics.layers().collides[usize::from(LAYER)];
        let sought = self.sought(Some(layers & !NOT_FOR_RAYS));
        self.physics.ray(&Ray { from, to, sought }).map(|hit| hit.point)
    }

    fn is_way_free(&self, from: Vec3, to: Vec3, radius: f32, ignored: Option<ReferenceKey>) -> bool {
        let ignored = ignored.or(self.ignored.player);
        let met = self.cast(from, to, radius, self.sought(None));
        // Somebody does not stop what belongs to them, whoever's layer it is.
        met.iter().all(|(_, met)| ignored.is_some() && met.owner.and_then(|owner| owner.reference) == ignored)
    }

    fn touches_followed(&self, center: Vec3, radius: f32) -> bool {
        self.bystanders.touches_followed(center, radius)
    }

    fn visibility(&self, person: ReferenceKey) -> Visibility {
        self.bystanders.visibility(person)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use f4_core::maths::Transform;
    use f4_physics::{
        Body, Layers, Motion, System,
        body::{Damping, Mass, TopSpeed},
    };

    use super::*;

    struct Nobody;

    impl Bystanders for Nobody {
        fn owner(&self, _: BodyKey) -> Option<Owner> {
            None
        }

        fn touches_followed(&self, _: Vec3, _: f32) -> bool {
            false
        }

        fn visibility(&self, _: ReferenceKey) -> Visibility {
            Visibility::Visible
        }
    }

    /// Whether something of a layer stops a ray of the camera, if the camera collides with these.
    fn stops_ray(layer: u8, of_camera: u64) -> bool {
        let mut collides = [0; 64];
        collides[usize::from(LAYER)] = of_camera;
        let mut world = World::new(Layers { collides, triggers: 0 });
        let block = Body {
            shape: Arc::new(Shape::block(Vec3::splat(10.0))),
            materials: Vec::new(),
            pose: Pose { position: Vec3::Y * 50.0, rotation: Quat::IDENTITY },
            motion: Motion::Fixed,
            mass: Mass::default(),
            shape_mass: None,
            damping: Damping::default(),
            top_speed: TopSpeed::default(),
            filter: Filter { layer, ..Filter::default() },
            is_trigger: false,
            reports_hits: false,
            starts_held: false,
        };
        world.add(&System { bodies: vec![block], joints: Vec::new() }, &Transform::IDENTITY);
        let (settings, ignored) = (SolidSettings::default(), Ignored::default());
        let solid = Solid { physics: &world, bystanders: &Nobody, settings: &settings, ignored };
        solid.ray(Vec3::ZERO, Vec3::Y * 100.0).is_some()
    }

    #[test]
    fn rays_meet_what_stops_the_camera_but_not_all_of_it() {
        let found = [STATIC, GROUND, 30, 33].map(|layer| stops_ray(layer, u64::MAX));
        assert_eq!(found, [true, true, false, false]);
        assert!(!stops_ray(STATIC, !(1 << STATIC)));
    }
}
