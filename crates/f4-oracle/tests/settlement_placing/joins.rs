//! What is at a point where parts are snapped to each other.

use f4_core::random::Random;
use f4_gameplay::settlement::placing::{Joined, joined_at};
use glam::Vec3;

use crate::{
    grounds::Both,
    original::{Object, call, read, room},
    stage::prepare,
    world::{PARTS, load},
};

#[test]
#[ignore = "needs the game's executable and files"]
fn the_same_thing_is_at_a_point() {
    /// What the game says about a place where there is a joined mesh.
    const IS_PART: u32 = 3;
    let mut random = Random::new(14);
    let parts = load(&PARTS);
    let game = prepare();
    // How often there is a thing, a joined mesh, or neither, and how often the game takes another one of several.
    let (mut seen, mut choices, mut forgotten, mut total) = ([0; 3], 0, 0, 0);
    for scene in 0..60 {
        let mut both = Both::new(&game);
        for number in 0..8 {
            let mut what = parts[random.below(parts.len() as u32) as usize].clone();
            what.traits.shares_power = random.below(2) == 0;
            let place =
                Vec3::new(random.signed_unit() * 200.0, random.signed_unit() * 200.0, random.between(0.0, 60.0));
            both.add(&what, place, random.between(0.0, 6.0), number > 0 && random.below(4) == 0);
        }
        for _ in 0..40 {
            let any = |random: &mut Random| random.below(both.placed.len() as u32) as usize;
            let (own, other) = (any(&mut random), any(&mut random));
            let thing = &both.ours.things[other];
            let points = thing.points();
            if points.is_empty() {
                continue;
            }
            let point = points[random.below(points.len() as u32) as usize];
            let noise = Vec3::from_array(std::array::from_fn(|_| random.signed_unit() * 6.0));
            let place = thing.place.point(point.place) + if random.below(2) == 0 { noise } else { Vec3::ZERO };
            let reach = random.between(0.5, 10.0);
            let ours = joined_at(&both.ours, own, place, reach);
            let status = room(0x10);
            let theirs = call!(
                &game,
                0x1_401f_ee00,
                fn(Object, &[f32; 3], Object, Object, f32) -> Object,
                both.placed[own].reference,
                &place.to_array(),
                both.stage.world,
                status,
                reach
            );
            total += 1;
            match (ours.thing, both.number(theirs)) {
                (Some(ours), Some(theirs)) => {
                    seen[0] += 1;
                    choices += usize::from(ours != theirs);
                }
                (None, None) => {
                    let is_part = read::<u32>(status, 0) == IS_PART;
                    if ours.is_part && !is_part {
                        // The game forgets a joined mesh once it meets a thing that does not share power after it.
                        assert!(both.ours.things[own].shares_power(), "{scene}: {own} {other} {place} {reach}");
                        forgotten += 1;
                    } else {
                        assert_eq!(ours, Joined { thing: None, is_part }, "{scene}: {own} {other} {place} {reach}");
                    }
                    seen[if is_part { 1 } else { 2 }] += 1;
                }
                (ours, theirs) => panic!("{scene}: {ours:?}, theirs {theirs:?} {own} {other} {place} {reach}"),
            }
        }
    }
    println!("{total} places, {seen:?}, {choices} with another one of several, {forgotten} forgotten");
    assert!(seen.iter().all(|&count| count > 50), "{seen:?}");
    // The nearest counts for us, and the first in its tree of boxes for the game.
    assert!(choices * 20 < seen[0] && forgotten * 5 < seen[1], "{choices} {forgotten}");
}
