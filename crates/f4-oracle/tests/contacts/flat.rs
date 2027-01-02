//! Solid bodies that lie on each other with a side, as things on a shelf do and as joints press them together.

use f4_core::random::Random;
use f4_oracle::game::{Game, game};
use f4_physics::{METER, Pose, Shape};
use glam::{Mat3, Quat, Vec3};

use crate::{
    both::{Both, Kind, Own, Sample, any_turn, number, samples},
    theirs,
};

/// How the upper body moves.
#[derive(Clone, Copy, Debug)]
enum Way {
    Rests,
    Slides,
    Turns,
}

/// What came out of some pairs.
#[derive(Debug, Default)]
struct Counts {
    /// Contacts that both worlds worked out anew.
    contacts: usize,
    /// Those with the same points in the same order.
    same: usize,
    /// Those with the same points in another order.
    other_order: usize,
    /// Contacts that stay on the same sides, and those of them with the same normal to the last digit but one. The game
    /// packs such normals, which changes them by up to 0.00003.
    staying: usize,
    same_normal: usize,
    /// How many of them have four points.
    with_four: usize,
}

/// A flat side of a solid: where its middle is, and where it looks.
#[derive(Clone, Copy, Debug)]
struct Side {
    middle: Vec3,
    normal: Vec3,
    /// How far its first corner is from the middle.
    size: f32,
}

/// Any side of a solid that is made of flat ones. Lengths are in units of the game.
fn any_side(sample: &Sample, random: &mut Random) -> Option<(Side, f32)> {
    let Shape::Convex { points, sides, corners, radius } = &*sample.ours.bodies[0].shape else { return None };
    let index = random.below(corners.len() as u32) as usize;
    let corners: Vec<_> = corners.get(index)?.corners.iter().map(|&corner| points[usize::from(corner)]).collect();
    let middle = corners.iter().sum::<Vec3>() / corners.len() as f32;
    Some((Side { middle, normal: sides[index].normal, size: corners[0].distance(middle) }, *radius))
}

/// Puts a body onto another one, so that they are in each other by up to a centimeter or as far apart.
fn on(lower: (Side, f32), upper: (Side, f32), place: Pose, random: &mut Random) -> Pose {
    const MOST_GAP: f32 = 0.01;

    let normal = place.rotation * lower.0.normal;
    let onto = Quat::from_rotation_arc(upper.0.normal, -normal);
    let rotation = Quat::from_axis_angle(normal, random.signed_unit() * 3.0) * onto;
    let aside = Mat3::from_quat(Quat::from_rotation_arc(Vec3::Z, normal));
    let offset = (aside.x_axis * random.signed_unit() + aside.y_axis * random.signed_unit()) * lower.0.size * 0.5;
    let gap = lower.1 + upper.1 + random.signed_unit() * MOST_GAP * METER;
    let touched = place.position + place.rotation * lower.0.middle + offset + normal * gap;
    Pose { position: touched - rotation * upper.0.middle, rotation }
}

/// Takes the motions of ours to where they are in the game, so that the next step begins from the same state.
fn follow(both: &mut Both) {
    let Both { ours, theirs, .. } = both;
    ours.go(|motion| {
        let theirs = theirs.motion(theirs.body(number(motion.bodies[0])).motion);
        motion.center = theirs.center.vector();
        motion.axes = theirs.axes.rotation();
    });
}

fn compare(game: &mut Game, way: Way) -> Counts {
    const PAIRS: usize = 400;
    const STEPS: usize = 12;

    let movers = samples(game, 17, Kind::Solid);
    let mut counts = Counts::default();
    theirs::without_solver(game, |game| {
        let mut random = Random::new(5);
        for _ in 0..PAIRS {
            let [lower, upper] = [(); 2].map(|()| &movers[random.below(movers.len() as u32) as usize]);
            let sides = [lower, upper].map(|sample| any_side(sample, &mut random));
            let [Some(below), Some(above)] = sides else { continue };
            let mut both = Both::new(game);
            let place = Pose { position: Vec3::ZERO, rotation: any_turn(&mut random) };
            both.add(lower, place);
            both.add(upper, on(below, above, place, &mut random));
            let normal = place.rotation * below.0.normal;
            let along = normal.any_orthonormal_vector() * (0.2 + random.unit());
            let (velocity, spin) = match way {
                Way::Rests => (Vec3::ZERO, Vec3::ZERO),
                Way::Slides => (along, Vec3::ZERO),
                Way::Turns => (Vec3::ZERO, normal * (random.signed_unit() * 3.0)),
            };
            follow(&mut both);
            both.set_speed(0, Vec3::ZERO, Vec3::ZERO);
            both.set_speed(1, velocity, spin);
            for _ in 0..STEPS {
                let (ours, theirs, _) = both.step();
                counts.add(&ours, &theirs);
                follow(&mut both);
            }
        }
    });
    counts
}

impl Counts {
    fn add(&mut self, ours: &[Own], theirs: &[theirs::Contact]) {
        for own in ours.iter().filter(|own| !own.found.is_kept) {
            let bodies = own.found.bodies.map(number);
            let Some(wanted) = theirs.iter().find(|contact| contact.bodies == bodies) else { continue };
            let points: Vec<_> = own.found.contact.points().iter().map(|point| point.position).collect();
            let is_near = |own: &Vec3, wanted: &Vec3| own.distance(*wanted) < 1e-3;
            self.contacts += 1;
            if !wanted.is_new_side {
                self.staying += 1;
                self.same_normal += usize::from(own.found.contact.normal.abs_diff_eq(wanted.normal, 2e-7));
            }
            self.with_four += usize::from(wanted.positions.len() == 4);
            if points.len() == wanted.positions.len() {
                let is_same = points.iter().zip(&wanted.positions).all(|(own, wanted)| is_near(own, wanted));
                let has_all = points.iter().all(|own| wanted.positions.iter().any(|wanted| is_near(own, wanted)));
                self.same += usize::from(is_same);
                self.other_order += usize::from(has_all && !is_same);
                if is_same {
                    continue;
                }
            }
        }
    }
}

/// Stops if more contacts have other points, or the same in another order, than is known to be so.
///
/// On sides that are flat on each other, all distances are the same but for the last digits. Most of these are those of the
/// game. But one in twenty of our lengths loses its last digit on the way from meters to units of the game and back, and
/// the original divides with fast instructions whose last digits depend on the processor.
fn check(way: Way) {
    let counts = compare(&mut game(), way);
    println!("{way:?}: {counts:?}");
    assert!(counts.contacts > 1000 && counts.with_four * 3 > counts.contacts * 2, "{counts:?}");
    assert!(counts.same * 100 > counts.contacts * 90, "{counts:?}");
    assert!(counts.same_normal * 100 > counts.staying * 90, "{counts:?}");
    assert!((counts.same + counts.other_order) * 100 > counts.contacts * 96, "{counts:?}");
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn sides_that_rest_have_the_points_of_the_game() {
    check(Way::Rests);
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn sides_that_slide_have_the_points_of_the_game() {
    check(Way::Slides);
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn sides_that_turn_have_the_points_of_the_game() {
    check(Way::Turns);
}
