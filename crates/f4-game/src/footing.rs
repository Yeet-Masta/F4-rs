//! Walks where a person can: walls stop them, and the ground carries them.
//!
//! This is a stand-in, only for looking around. How somebody in the game walks, jumps and slides is not ported yet.

use f4_physics::{Filter, Layers, Pose, Shape, Sought, Sweep, World};
use glam::{Quat, Vec3};

use crate::viewpoint::Viewpoint;

/// How a viewpoint moves.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Footing {
    /// How fast it falls.
    fall: f32,
    flies: bool,
}

/// How far the eyes of a person are above the ground.
const EYES: f32 = Viewpoint::HEIGHT;
/// How far a person reaches to each side.
const RADIUS: f32 = 20.0;
/// How high a step can be that does not stop them.
const STEP: f32 = 36.0;
/// How far a person stays away from walls.
const GAP: f32 = 1.0;

/// A person among bodies.
struct Person<'a> {
    world: &'a World,
    /// What stops them.
    sought: Sought,
}

impl<'a> Person<'a> {
    fn new(world: &'a World) -> Self {
        /// The group of the player in the game.
        const PLAYER: u16 = 8;
        let filter = Filter { layer: Layers::CHARACTER, group: PLAYER, ..Filter::default() };
        // What only notices who comes is in nobody's way.
        let layers = world.layers().collides[usize::from(Layers::CHARACTER)] & !world.layers().triggers;
        Self { world, sought: Sought { filter, layers: Some(layers) } }
    }

    /// Where they get who want to go a way on the level, without a look at the ground.
    fn walk(&self, feet: Vec3, way: Vec3) -> Vec3 {
        /// After so many walls, one is in a corner.
        const MOST_WALLS: usize = 4;
        let ends = [STEP + RADIUS, EYES - RADIUS].map(|height| Vec3::Z * height);
        let body = Shape::Capsule { ends, radius: RADIUS };
        let (mut feet, mut left) = (feet, way);
        for _ in 0..MOST_WALLS {
            let length = left.length();
            if length < f32::EPSILON {
                break;
            }
            let direction = left / length;
            let Some((distance, wall)) = self.first(&body, feet, direction * (length + GAP)) else {
                return feet + left;
            };
            let gone = (distance - GAP).clamp(0.0, length);
            feet += direction * gone;
            // Along the wall, as far as the way leads there.
            let wall = wall.with_z(0.0).try_normalize().unwrap_or(-direction);
            let rest = direction * (length - gone);
            left = rest - wall * rest.dot(wall).min(0.0);
            // Out of a corner there is no way along both walls.
            if left.dot(way) <= 0.0 {
                break;
            }
        }
        feet
    }

    /// How far a shape gets before something stops it, and the direction away from that. What it is in already does not
    /// keep it from going out.
    fn first(&self, shape: &Shape, place: Vec3, way: Vec3) -> Option<(f32, Vec3)> {
        let from = Pose { position: place, rotation: Quat::IDENTITY };
        let mut hits = Vec::new();
        self.world.sweep_all(&Sweep { shape, from, to: place + way, sought: self.sought }, &mut hits);
        hits.iter().find(|hit| hit.normal.dot(way) < 0.0).map(|hit| (hit.distance, hit.normal))
    }

    /// How high the ground is below a person, if it is not further down than `reach`.
    fn ground(&self, feet: Vec3, reach: f32) -> Option<f32> {
        // Two floors can have a gap between them that stops nobody.
        let foot = Shape::Sphere { center: Vec3::Z * (STEP + RADIUS), radius: RADIUS };
        let (distance, _) = self.first(&foot, feet, Vec3::NEG_Z * (STEP + reach))?;
        Some(feet.z + STEP - distance)
    }
}

impl Footing {
    /// Lets it fly through everything, or not any more.
    pub fn fly(&mut self) {
        *self = Self { fall: 0.0, flies: !self.flies };
    }

    /// Whether somebody moves by themselves and through everything.
    pub fn flies(&self) -> bool {
        self.flies
    }

    /// Whether somebody stands or walks on the ground.
    pub fn is_standing(&self) -> bool {
        !self.flies && self.fall == 0.0
    }

    /// Whether a ball touches the body of somebody whose feet are at a place.
    pub fn touches(&self, feet: Vec3, center: Vec3, radius: f32) -> bool {
        let height = (center.z - feet.z).clamp(RADIUS, EYES - RADIUS);
        center.distance(feet + Vec3::Z * height) < radius + RADIUS
    }

    /// Stands still at another place.
    pub fn arrive(&mut self) {
        self.fall = 0.0;
    }

    /// Moves a viewpoint forward, to the right and up for some seconds.
    pub fn go_on(
        &mut self,
        viewpoint: &mut Viewpoint,
        world: &World,
        [ahead, side, up]: [f32; 3],
        speed: f32,
        seconds: f32,
    ) {
        /// How much faster everything falls each second.
        const GRAVITY: f32 = 686.0;
        /// No world is higher.
        const DEEPEST: f32 = 200_000.0;
        if seconds == 0.0 {
            return;
        }
        if self.flies {
            viewpoint.walk([ahead, side, up], speed * seconds);
            return;
        }
        let person = Person::new(world);
        // Where one looks up or down, one does not walk slower.
        let mut level = Viewpoint { place: Vec3::ZERO, pitch: 0.0, ..*viewpoint };
        level.walk([ahead, side, 0.0], speed * seconds);
        let mut feet = person.walk(viewpoint.feet(), level.place);

        // Who stands also gets down a step.
        let reach = if self.fall == 0.0 { STEP } else { 0.0 };
        self.fall += GRAVITY * seconds;
        let way = self.fall * seconds;
        if let Some(ground) = person.ground(feet, reach.max(way)) {
            feet.z = ground;
            self.fall = 0.0;
        } else if person.ground(feet, DEEPEST).is_some() {
            feet.z -= way;
        } else {
            // Nobody falls out of the world, or through ground that is not there yet.
            self.fall = 0.0;
        }
        viewpoint.place = feet + Vec3::Z * EYES;
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::{
        f32::consts::{FRAC_PI_2, PI},
        sync::Arc,
    };

    use f4_core::maths::Transform;
    use f4_physics::{
        Body, Motion, System,
        body::{Damping, Mass, TopSpeed},
    };

    use super::*;

    const SPEED: f32 = 400.0;
    const PICTURE: f32 = 1.0 / 60.0;
    const STATIC: u8 = 1;
    const TRIGGER: u8 = 12;

    pub(crate) fn add(world: &mut World, layer: u8, low: [f32; 3], high: [f32; 3]) {
        let [low, high] = [low, high].map(Vec3::from_array);
        let body = Body {
            shape: Arc::new(Shape::block((high - low) * 0.5)),
            materials: Vec::new(),
            pose: Pose { position: (low + high) * 0.5, rotation: Quat::IDENTITY },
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
        world.add(&System { bodies: vec![body], joints: Vec::new() }, &Transform::IDENTITY);
    }

    /// A floor of 2000 by 2000 at a height of 0, and what `more` adds to it.
    fn room(more: impl FnOnce(&mut World)) -> World {
        let mut world = World::new(Layers { collides: [u64::MAX; 64], triggers: 1 << TRIGGER });
        add(&mut world, STATIC, [-1000.0, -1000.0, -10.0], [1000.0, 1000.0, 0.0]);
        more(&mut world);
        world
    }

    /// Where the feet of somebody who begins there are after some seconds on the way ahead.
    fn walk(world: &World, from: [f32; 3], heading: f32, seconds: f32) -> Vec3 {
        go_on(&mut Footing::default(), world, from, heading, seconds)
    }

    fn go_on(footing: &mut Footing, world: &World, from: [f32; 3], heading: f32, seconds: f32) -> Vec3 {
        let place = Vec3::from_array(from) + Vec3::Z * EYES;
        let mut viewpoint = Viewpoint { place, heading, pitch: 0.5 };
        for _ in 0..(seconds / PICTURE).round() as u32 {
            footing.go_on(&mut viewpoint, world, [1.0, 0.0, 0.0], SPEED, PICTURE);
        }
        viewpoint.place - Vec3::Z * EYES
    }

    #[track_caller]
    fn assert_at(place: Vec3, expected: [f32; 3]) {
        assert!(place.abs_diff_eq(Vec3::from_array(expected), 0.5), "{place}, not {expected:?}");
    }

    #[test]
    fn walls_stop_and_lead_along() {
        let wall = |world: &mut World| add(world, STATIC, [-500.0, 200.0, 0.0], [500.0, 210.0, 300.0]);
        assert_at(walk(&room(wall), [0.0; 3], 0.0, 1.0), [0.0, 179.0, 0.0]);
        // Half to the right, one gets on as far as that part of the way is.
        let along = SPEED * (PI / 4.0).sin();
        assert_at(walk(&room(wall), [0.0; 3], PI / 4.0, 1.0), [along, 179.0, 0.0]);
        let corner = |world: &mut World| {
            wall(world);
            add(world, STATIC, [100.0, -500.0, 0.0], [110.0, 500.0, 300.0]);
        };
        assert_at(walk(&room(corner), [0.0; 3], PI / 4.0, 2.0), [79.0, 179.0, 0.0]);
    }

    #[test]
    fn steps_carry_and_high_ones_stop() {
        let step = |height| move |world: &mut World| add(world, STATIC, [-50.0, 100.0, 0.0], [50.0, 300.0, height]);
        let low = room(step(30.0));
        assert_at(walk(&low, [0.0; 3], 0.0, 0.5), [0.0, 200.0, 30.0]);
        // And down again on the other side.
        assert_at(walk(&low, [0.0, 200.0, 30.0], 0.0, 0.5), [0.0, 400.0, 0.0]);
        assert_at(walk(&room(step(80.0)), [0.0; 3], 0.0, 0.5), [0.0, 79.0, 0.0]);
    }

    #[test]
    fn one_falls_to_the_ground_and_not_out_of_the_world() {
        let floor = room(|_| {});
        let mut footing = Footing::default();
        let mut viewpoint = Viewpoint { place: Vec3::Z * (EYES + 343.0), heading: 0.0, pitch: 0.0 };
        let mut fall = |footing: &mut Footing, seconds: f32| {
            for _ in 0..(seconds / PICTURE).round() as u32 {
                footing.go_on(&mut viewpoint, &floor, [0.0; 3], SPEED, PICTURE);
            }
            viewpoint.place.z - EYES
        };
        // 343 units take a second.
        let height = fall(&mut footing, 0.5);
        assert!((height - 257.0).abs() < 5.0, "{height}");
        assert!(fall(&mut footing, 0.6).abs() < 0.5);
        // Beyond the floor, there is nothing. One only gets around its edge a bit.
        let place = walk(&floor, [0.0, 900.0, 0.0], 0.0, 1.0);
        assert!((place.y - 1300.0).abs() < 0.5 && (-RADIUS..=0.0).contains(&place.z), "{place}");
    }

    #[test]
    fn what_only_notices_stops_nobody_and_who_flies_passes_all() {
        let notice = |world: &mut World| add(world, TRIGGER, [-50.0, 100.0, 0.0], [50.0, 110.0, 300.0]);
        assert_at(walk(&room(notice), [0.0; 3], 0.0, 0.5), [0.0, 200.0, 0.0]);
        let wall = |world: &mut World| add(world, STATIC, [100.0, -50.0, 0.0], [110.0, 50.0, 300.0]);
        let (world, mut footing) = (room(wall), Footing::default());
        footing.fly();
        let place = go_on(&mut footing, &world, [0.0; 3], FRAC_PI_2, 0.5);
        assert!(place.x > 170.0 && place.z < -90.0, "{place}");
        footing.fly();
        assert_at(go_on(&mut footing, &world, [0.0; 3], FRAC_PI_2, 0.5), [79.0, 0.0, 0.0]);
    }

    /// A picture of a place shows it from there, even if nobody could stand at that height.
    #[test]
    fn nothing_moves_while_no_time_goes_by() {
        let viewpoint = Viewpoint { place: Vec3::Z * (EYES + 20.0), heading: 0.0, pitch: 0.0 };
        let (floor, mut now) = (room(|_| {}), viewpoint);
        Footing::default().go_on(&mut now, &floor, [1.0, 0.0, 0.0], SPEED, 0.0);
        assert_eq!(now, viewpoint);
    }

    /// Who starts in something can leave it.
    #[test]
    fn nobody_is_stuck_in_a_wall() {
        let wall = |world: &mut World| add(world, STATIC, [-500.0, -5.0, 0.0], [500.0, 15.0, 300.0]);
        assert!(walk(&room(wall), [0.0, 20.0, 0.0], 0.0, 0.5).y > 190.0);
    }
}
