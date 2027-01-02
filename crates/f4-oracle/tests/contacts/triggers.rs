//! What comes into triggers and goes out of them.

use std::collections::BTreeMap;

use f4_core::random::Random;
use f4_oracle::game::game;
use f4_physics::{Event, METER, Pose, Shape};
use glam::{Quat, Vec3};

use crate::{
    both::{Both, Kind, any_turn, any_vector, number, samples, triggers},
    theirs,
};

const TRIGGERS: [&str; 5] = [
    r"Meshes\Traps\GasTrap01.nif",
    r"Meshes\Effects\FallingDustActivator01.nif",
    r"Meshes\Markers\DummyMarkers\TriggerBoxWedge01.nif",
    r"Meshes\Markers\ActivatorVolumeSphere01.nif",
    r"Meshes\SetDressing\Arcade\ArcadeMoneySlot01.nif",
];

/// A place on a line between two corners of a shape.
fn on_corners(shape: &Shape, random: &mut Random) -> Vec3 {
    match shape {
        Shape::Convex { points, .. } => {
            let [one, other] = [(); 2].map(|()| points[random.below(points.len() as u32) as usize]);
            one.lerp(other, random.unit())
        }
        Shape::Sphere { center, radius } => center + any_vector(random).normalize() * radius,
        _ => Vec3::ZERO,
    }
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn triggers_notice_the_same_bodies() {
    let mut game = game();
    let triggers = triggers(&game, &TRIGGERS);
    let movers: Vec<_> = [Kind::Solid, Kind::Compound].into_iter().flat_map(|kind| samples(&game, 97, kind)).collect();
    theirs::notice_triggers(&mut game);
    theirs::without_solver(&mut game, |game| {
        let mut random = Random::new(5);
        let (mut entered, mut left, mut other) = (0, 0, 0);
        for world in 0..40 {
            let mut both = Both::new(game);
            let trigger = &triggers[world % triggers.len()];
            both.add(trigger, Pose { position: Vec3::ZERO, rotation: Quat::IDENTITY });
            for _ in 0..5 {
                let sample = &movers[random.below(movers.len() as u32) as usize];
                let position = on_corners(&trigger.ours.bodies[0].shape, &mut random);
                let position = position + any_vector(&mut random) * 0.3 * METER;
                both.add(sample, Pose { position, rotation: any_turn(&mut random) });
            }
            // What touches the trigger with how many pieces, in each world.
            let mut touching = [(); 2].map(|()| BTreeMap::<u32, i32>::new());
            for _ in 0..30 {
                for index in 1..6 {
                    if random.below(60) == 0 {
                        both.hide_or_show(index);
                    } else if !both.is_hidden(index) && random.below(6) == 0 {
                        both.set_speed(index, any_vector(&mut random) * 8.0, any_vector(&mut random) * 3.0);
                    }
                }
                let (_, _, events) = both.step();
                for event in events {
                    let (body, change) = match event {
                        Event::Entered { body, .. } => (body, 1),
                        Event::Left { body, .. } => (body, -1),
                        other => panic!("nothing else happens here: {other:?}"),
                    };
                    *(if change > 0 { &mut entered } else { &mut left }) += 1;
                    *touching[0].entry(number(body)).or_default() += change;
                }
                for notice in theirs::notices() {
                    let [one, body] = notice.bodies;
                    let body = if one == 1 { body } else { one };
                    *touching[1].entry(body).or_default() += if notice.enters { 1 } else { -1 };
                }
                touching.iter_mut().for_each(|world| world.retain(|_, count| *count != 0));
                other += usize::from(touching[0] != touching[1]);
            }
        }
        println!("{entered} came in, and {left} went out");
        assert!(entered > 150 && left > 120, "{entered} came in, and {left} went out");
        assert_eq!(other, 0, "steps in which the worlds did not agree");
    });
}
