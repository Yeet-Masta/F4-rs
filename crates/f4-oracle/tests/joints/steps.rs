//! One step from the same state in both worlds, for each kind of joint.

use f4_core::random::Random;
use f4_oracle::game::{Game, game};
use glam::{Quat, Vec3};

use crate::{
    samples::{self, Sample},
    twins::Twins,
};

fn any_vector(random: &mut Random) -> Vec3 {
    Vec3::from_array(std::array::from_fn(|_| random.signed_unit()))
}

/// How large the difference is that so many parts of all are below.
fn below(differences: &mut [f32], part: f32) -> f32 {
    differences.sort_by(f32::total_cmp);
    differences.get((differences.len() as f32 * part) as usize).copied().unwrap_or(0.0)
}

/// How far both worlds are apart after steps from the same state: velocities, spins and places.
fn compare(game: &Game, samples: &[Sample], rounds: usize) -> [Vec<f32>; 3] {
    let mut random = Random::new(3);
    let mut all = [const { Vec::new() }; 3];
    for sample in samples {
        for _ in 0..rounds {
            let mut twins = Twins::new(game, sample, Quat::from_scaled_axis(any_vector(&mut random) * 3.0));
            for body in twins.moving() {
                twins.set_speed(body, any_vector(&mut random), any_vector(&mut random) * 2.0);
            }
            for step in 0..20 {
                twins.step();
                let cells = twins.ours.cells().filter(|(_, all)| !all.is_empty()).count();
                let worst = twins.moving().iter().map(|&b| { let [o, t] = twins.states(b); o.velocity.distance(t.velocity) }).fold(0.0, f32::max);
                if std::env::var("WORST").is_ok() && worst > 1e-3 { println!("{} {} step {step} cells {cells} joints {} worst {worst}", sample.name, twins.bodies().len(), twins.ours.group(twins.system).unwrap().joints.len()); }
                for body in twins.moving() {
                    let [ours, theirs] = twins.states(body);
                    all[0].push(ours.velocity.distance(theirs.velocity));
                    all[1].push(ours.spin.distance(theirs.spin));
                    all[2].push(ours.center.distance(theirs.center));
                }
                twins.follow();
            }
        }
    }
    all
}

fn report(kind: &str) {
    let game = game();
    let samples = samples::with(kind, 20);
    let mut all = compare(&game, &samples, 2);
    println!("{kind}: {} samples", samples.len());
    for (name, all) in ["velocity", "spin", "center"].iter().zip(&mut all) {
        println!("{name} of {}: {:?}", all.len(), [0.5, 0.9, 0.98, 1.0].map(|part| below(all, part * 0.9999)));
    }
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn balls() {
    report(samples::BALL);
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn hinges() {
    report(samples::HINGE);
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn limited_hinges() {
    report(samples::LIMITED_HINGE);
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn limbs() {
    report(samples::LIMB);
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn sliders() {
    report(samples::SLIDER);
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn rods() {
    report(samples::ROD);
}

#[test]
#[ignore = "debug"]
fn debug() {
    let game = game();
    let kind = std::env::var("KIND").unwrap_or(samples::BALL.to_owned());
    let samples = samples::with(&kind, 1);
    let sample = &samples[0];
    let mut twins = Twins::with_joint(&game, sample, 0, Quat::IDENTITY);
    if let Ok(spin) = std::env::var("SPIN") {
        let mut random = Random::new(3);
        for body in twins.moving() {
            twins.set_speed(body, any_vector(&mut random), any_vector(&mut random) * spin.parse::<f32>().unwrap());
        }
    }
    println!("{} {:?}", sample.name, sample.kinds());
    let group = twins.ours.group(twins.system).unwrap().clone();
    for held in &group.joints {
        println!("{:?}", held);
    }
    for body in twins.bodies().into_iter().filter(|b| group.joints[0].holds(*b)) {
        println!(
            "{:?} {:?} {:?}",
            body,
            twins.ours.motion(body).map(|m| (m.inverse_mass, m.inverse_inertia, m.center)),
            twins.theirs.body(crate::twins::number(body)).motion
        );
    }
    for s in 0..3 {
        twins.step();
        for body in twins.moving().into_iter().filter(|b| group.joints[0].holds(*b)) {
            let [ours, theirs] = twins.states(body);
            println!("{s} {body:?}\n  {ours:?}\n  {theirs:?}");
        }
        twins.follow();
    }
}
