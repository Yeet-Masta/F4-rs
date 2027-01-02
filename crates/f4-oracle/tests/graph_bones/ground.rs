//! Feet and hands after a graph has played, and ground for the feet.

use std::cell::{Cell, RefCell};

use f4_animation::{
    Placement,
    feet::Ground,
    graph::{Played, Stand},
};
use f4_oracle::havok::{Bone, Character};
use glam::{Quat, Vec3};

use super::{BENT, Happened, Inputs, Ours, Plan, Tolerance, distance, reals};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Limbs {
    Feet,
    Hands,
}

/// The height of the ground and the direction away from it. Each square is a slope of its own, and some are not there.
fn ground(at: Vec3) -> Option<(f32, Vec3)> {
    const SIZE: f32 = 60.0;
    let square = (at / SIZE).floor();
    // Numbers that look random, from 0 to 1.
    let number = |seed: f32| (square.x * 12.9898 + square.y * 78.233 + seed).sin().abs() * 43.758 % 1.0;
    let slope = |seed: f32| if number(seed) < 0.3 { 0.0 } else { number(seed + 0.5) - 0.5 };
    let (ahead, aside) = (slope(1.0), slope(2.0));
    let inside = at - square * SIZE;
    let height = inside.x * ahead + inside.y * aside + (number(3.0) - 0.5) * 15.0;
    (number(4.0) > 0.05).then(|| (height, Vec3::new(-ahead, -aside, 1.0).normalize()))
}

fn cast(start: Vec3, end: Vec3) -> Option<(f32, Vec3)> {
    let (height, normal) = ground(start)?;
    let part = (start.z - height) / (start.z - end.z);
    (0.0..=1.0).contains(&part).then_some((part, normal))
}

fn bone(place: &Placement) -> Bone {
    let Placement { translation, rotation, scale } = *place;
    Bone { name: String::new(), translation, rotation, scale }
}

/// Lets feet stand on the ground in both, and gives the pose of the game and what ours says about it. There is nothing if
/// neither has feet that can.
pub fn stand(
    ours: &mut Ours,
    theirs: &mut Character,
    played: &mut Played,
    place: &Placement,
    seconds: f32,
    tolerance: Tolerance,
) -> Result<Option<(Vec<Bone>, Stand)>, String> {
    // At the edge of a square, rounding could decide which one is hit, so both get the same answers.
    let casts = RefCell::new(Vec::new());
    let stood = theirs.stand(&bone(place), seconds, &|start, end| {
        let hit = cast(start, end);
        casts.borrow_mut().push((start, end, hit));
        hit
    });
    let casts = casts.into_inner();
    let Some((pose, shift, turn)) = stood else {
        assert!(ours.feet.is_none(), "only ours has feet");
        return Ok(None);
    };
    let Some(feet) = &mut ours.feet else {
        // The game refuses them as well.
        assert!(casts.is_empty(), "only the game has feet");
        return Ok(None);
    };
    let (next, other) = (Cell::new(0), RefCell::new(None));
    let stand = feet.stand(played, place, seconds, |start, end| {
        let Some((from, to, hit)) = casts.get(next.replace(next.get() + 1)) else {
            *other.borrow_mut() = Some(format!("one more at {start}"));
            return None;
        };
        if !(from.abs_diff_eq(start, 0.5) && to.abs_diff_eq(end, 0.5)) {
            other.borrow_mut().get_or_insert_with(|| format!("{start} to {end}, not {from} to {to}"));
        }
        hit.map(|(part, normal)| Ground { part, normal })
    });
    if next.get() < casts.len() {
        return Err(format!("only {} of {} casts", next.get(), casts.len()));
    }
    if let Some(other) = other.into_inner() {
        return Err(format!("another cast: {other}"));
    }
    if !stand.shift.abs_diff_eq(shift, 0.05) || !super::angle(stand.turn, turn).le(&tolerance.turn) {
        return Err(format!("{stand:?}, not {shift} and {turn}"));
    }
    Ok(Some((pose, stand)))
}

/// A place on the ground for somebody who is about there.
pub fn somewhere(place: Placement) -> Placement {
    let height = ground(place.translation).map_or(0.0, |(height, _)| height);
    Placement { translation: place.translation.with_z(height), ..place }
}

/// Lets a graph and then the feet or hands work in both, and gives what differs first.
pub fn compare(
    ours: &mut Ours,
    limbs: Limbs,
    theirs: &mut Character,
    inputs: &mut Inputs,
    plan: &Plan,
    happened: &mut Happened,
) -> Result<(), String> {
    let size = inputs.random.between(0.8, 1.2);
    let mut place = Placement { scale: Vec3::splat(size), ..Placement::IDENTITY };
    let mut log = Vec::new();
    happened.modifiers += 1;
    for step in 0..plan.steps {
        inputs.tell(&mut ours.graph, theirs, step, &mut log, &mut Vec::new())?;
        if step == 0 || inputs.random.below(30) == 0 {
            place.translation = inputs.point(300.0);
            place.rotation = Quat::from_rotation_z(inputs.random.between(-3.1, 3.1));
        }
        // It walks, and floats or sinks a little.
        place.translation += place.rotation * Vec3::Y * inputs.random.between(0.0, 5.0);
        place.translation.z =
            ground(place.translation).map_or(0.0, |(height, _)| height) + inputs.random.between(-4.0, 4.0);
        let seconds = inputs.seconds();
        log.push(format!("{step}: {seconds} seconds at {place:?}"));
        let mut played = ours.graph.play(seconds);
        theirs.step(seconds);
        let plain = played.pose.clone();
        // Alone, an animation that is only added to others has most bones at one place. Ours leaves limbs without a length as
        // they are, and the original divides by 0.
        let has_length = |bone: &&Placement| bone.translation.length() > 1.0;
        if plain.bones.iter().filter(has_length).count() < plain.bones.len() / 2 {
            return Ok(());
        }
        let when = |log: &[String]| log[log.len().saturating_sub(14)..].join("\n");
        let pose = match limbs {
            Limbs::Feet => {
                let stood = stand(ours, theirs, &mut played, &place, seconds, plan.tolerance);
                let Some((pose, stand)) = stood.map_err(|problem| format!("{problem}\n{}", when(&log)))? else {
                    return Ok(());
                };
                happened.events += usize::from(stand.is_grounded);
                pose
            }
            Limbs::Hands => {
                let held = theirs.hold(seconds);
                let Some(pose) = held else {
                    assert!(ours.hands.is_none(), "only ours has hands");
                    return Ok(());
                };
                ours.hands.as_mut().expect("the game has hands").hold(&mut played, seconds);
                pose
            }
        };
        for (index, (our, their)) in played.pose.bones.iter().zip(&pose).enumerate() {
            let off = distance(our, their, plan.tolerance);
            if off > 1.0 {
                return Err(format!("bone {index} is off by {off}: {our:?}, not {their:?}\n{}", when(&log)));
            }
            happened.worst = happened.worst.max(off);
        }
        for name in reals(&ours.graph, theirs).keys() {
            assert_eq!(ours.graph.integer(name), theirs.integer(name), "{name}");
        }
        happened.steps += 1;
        happened.bent +=
            plain.bones.iter().zip(&pose).filter(|(plain, bone)| distance(plain, bone, BENT) > 1.0).count();
    }
    Ok(())
}
