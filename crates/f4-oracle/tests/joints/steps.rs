//! One step from the same state in both worlds, for each kind of joint that the owner's files have.

use f4_core::random::Random;
use f4_oracle::game::{Game, game};
use f4_scene::collision;
use glam::{Quat, Vec3};

use crate::{
    samples::{self, Sample},
    twins::Twins,
};

pub fn any_vector(random: &mut Random) -> Vec3 {
    Vec3::from_array(std::array::from_fn(|_| random.signed_unit()))
}

pub fn any_turn(random: &mut Random) -> Quat {
    Quat::from_scaled_axis(any_vector(random) * 3.0)
}

/// How far both worlds are apart after steps from the same state.
#[derive(Debug, Default)]
pub struct Differences {
    velocities: Vec<f32>,
    spins: Vec<f32>,
    centers: Vec<f32>,
}

/// How large the difference is that so many parts of all are below.
fn below(differences: &mut [f32], part: f32) -> f32 {
    differences.sort_by(f32::total_cmp);
    differences.get((differences.len() as f32 * part) as usize).copied().unwrap_or(0.0)
}

impl Differences {
    fn add(&mut self, twins: &Twins) {
        let joints = &twins.ours.group(twins.system).unwrap().joints;
        for body in twins.moving().into_iter().filter(|body| joints.iter().any(|joint| joint.holds(*body))) {
            let [ours, theirs] = twins.states(body);
            self.velocities.push(ours.velocity.distance(theirs.velocity));
            self.spins.push(ours.spin.distance(theirs.spin));
            self.centers.push(ours.center.distance(theirs.center));
        }
    }

    /// Stops if more differs than is known to do.
    ///
    /// The original divides and takes roots with fast instructions, which are right to 12 or 23 bits, and has an arc tangent
    /// of its own. What is a millionth of a meter away from its place gets 144 times as much speed.
    pub fn check(mut self) {
        let parts = |all: &mut [f32]| [0.5, 0.9, 0.98].map(|part| below(all, part));
        let count = self.velocities.len();
        let [velocity, spin, center] = [&mut self.velocities, &mut self.spins, &mut self.centers].map(|all| parts(all));
        println!("of {count}, parts differ by {velocity:?}, {spin:?}, {center:?}");
        assert!(count > 200, "nothing was compared");
        assert!(velocity[0] < 1.5e-4 && velocity[1] < 5e-4 && velocity[2] < 2e-3, "{velocity:?}");
        assert!(spin[0] < 2e-3 && spin[1] < 1e-2 && spin[2] < 5e-2, "{spin:?}");
        assert!(center[0] < 5e-6 && center[1] < 1e-5 && center[2] < 3e-5, "{center:?}");
    }
}

/// Lets both worlds go on from the same state again and again, after all bodies were pushed in some way.
pub fn compare_twins(twins: &mut Twins, random: &mut Random, differences: &mut Differences) {
    compare_steps(twins, random, differences, |_| ());
}

/// The same with something that happens before each step.
pub fn compare_steps(
    twins: &mut Twins,
    random: &mut Random,
    differences: &mut Differences,
    mut before: impl FnMut(&mut Twins),
) {
    const STEPS: usize = 20;

    for body in twins.moving() {
        twins.set_speed(body, any_vector(random), any_vector(random) * 2.0);
    }
    for _ in 0..STEPS {
        before(twins);
        twins.step();
        differences.add(twins);
        twins.follow();
    }
}

/// The same for all joints of some samples together, each several times.
pub fn compare(game: &Game, samples: &[Sample], times: usize) -> Differences {
    let mut random = Random::new(3);
    let mut differences = Differences::default();
    for sample in samples.iter().flat_map(|sample| std::iter::repeat_n(sample, times)) {
        let mut twins = Twins::new(game, sample, any_turn(&mut random));
        compare_twins(&mut twins, &mut random, &mut differences);
    }
    differences
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn balls_hold_as_in_the_game() {
    compare(&game(), &samples::with(samples::BALL, 9), 1).check();
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn hinges_hold_as_in_the_game() {
    compare(&game(), &samples::with(samples::HINGE, 6), 2).check();
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn limited_hinges_hold_as_in_the_game() {
    compare(&game(), &samples::with(samples::LIMITED_HINGE, 20), 1).check();
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn limbs_hold_as_in_the_game() {
    compare(&game(), &samples::with(samples::LIMB, 20), 1).check();
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn sliders_hold_as_in_the_game() {
    compare(&game(), &samples::with(samples::SLIDER, 4), 3).check();
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn rods_hold_as_in_the_game() {
    compare(&game(), &samples::with(samples::ROD, 1), 4).check();
}

/// Its joint presses wide sides together, so the order of their points shows in the speeds: another one changes them by up
/// to half a meter a second.
///
/// In some directions the sides are so flat on each other that the game itself comes to other speeds if all is turned by
/// a millionth of a radian. So ours have to be those of the game in one of these worlds.
#[test]
#[ignore = "needs the game's executable and its archives"]
fn a_lunch_box_has_the_speeds_of_the_game() {
    const DIRECTIONS: usize = 16;
    const WORLDS: usize = 60;
    const LIMIT: f32 = 5e-4;

    let game = game();
    let sample = samples::of_mesh("LunchBoxKids01Dest");
    let mut random = Random::new(1);
    let mut same_at_once = 0;
    for direction in 0..DIRECTIONS {
        let rotation = any_turn(&mut random);
        let speeds = random.clone();
        let apart = (0..WORLDS).map(|world| {
            let more = if world == 0 { Vec3::ZERO } else { any_vector(&mut random) * 1e-6 };
            let more = Quat::from_scaled_axis(more);
            let mut twins = Twins::that_touch_turned(&game, &sample, [rotation, more * rotation]);
            let mut speeds = speeds.clone();
            for body in twins.moving() {
                twins.set_speed(body, any_vector(&mut speeds), any_vector(&mut speeds) * 2.0);
            }
            twins.step();
            assert!(twins.ours.contacts().found().len() > 1);
            let apart = twins.moving().into_iter().map(|body| {
                let [ours, theirs] = twins.states(body);
                ours.velocity.distance(theirs.velocity)
            });
            apart.fold(0.0, f32::max)
        });
        let apart: Vec<_> = apart.collect();
        same_at_once += usize::from(apart[0] < LIMIT);
        assert!(apart.iter().any(|&apart| apart < LIMIT), "direction {direction}: {apart:?}");
    }
    println!("{same_at_once} of {DIRECTIONS} are the same in the first world");
    assert!(same_at_once * 4 >= DIRECTIONS * 3, "only {same_at_once}");
}

/// Joined bodies overlap in many files, so their joint pulls one way and their contact pushes the other way. Who comes
/// last in a round wins.
///
/// Seven of ten bodies have to be the same. As the joint presses them together all the time, it shows if the last digits
/// let one world begin with another point. Skeletons are left out, as their bones are so deep in each other that a millionth
/// of a radian changes the speeds in the game itself by a meter a second.
#[test]
#[ignore = "needs the game's executable and its archives"]
fn joints_hold_what_touches_as_in_the_game() {
    const MOST_BODIES: usize = 4;

    let fits = |sample: &Sample| collision::system(&sample.data).unwrap().bodies.len() <= MOST_BODIES;
    let game = game();
    let mut random = Random::new(31);
    let mut differences = Differences::default();
    let mut touched = 0;
    for kind in samples::KINDS {
        for sample in samples::with(kind, usize::MAX).iter().filter(|sample| fits(sample)) {
            let mut twins = Twins::that_touch(&game, sample, any_turn(&mut random));
            compare_twins(&mut twins, &mut random, &mut differences);
            touched += twins.ours.contacts().found().len();
        }
    }
    assert!(touched > 20, "only {touched} contacts");
    let most = [differences.velocities, differences.spins, differences.centers].map(|mut all| below(&mut all, 0.7));
    println!("seven of ten differ by less than {most:?}");
    assert!(most[0] < 1.5e-4 && most[1] < 2e-3 && most[2] < 5e-6, "{most:?}");
}
