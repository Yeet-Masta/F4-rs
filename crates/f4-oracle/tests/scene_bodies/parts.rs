//! Parts of things that come off, bodies that get another object, and things that are joined to others.

use f4_core::random::Random;
use f4_oracle::game::game;
use f4_physics::{Motion, Physics};
use f4_world::body;

use super::{
    commands::{Both, Pair, Sample, any_place, is_alike, number, samples},
    original::tie,
};

/// Things with several bodies in one system, as limbs and what is broken have them.
fn several(every: usize) -> Vec<Sample> {
    let mut samples = samples(every);
    samples.retain(|sample| matches!(&*sample.blueprint.systems, [system] if system.bodies.len() > 1));
    samples
}

/// Gives both some commands, and lets them update.
fn live(both: &mut Both, random: &mut Random) {
    for _ in 0..6 {
        both.command(random);
        both.compare();
        both.update();
        both.compare();
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn parts_come_off_with_their_bodies_as_in_the_game() {
    let game = game();
    let samples = several(11);
    let mut random = Random::new(11);
    let (mut done, mut jointed) = (0, 0);
    for _ in 0..150 {
        let sample = &samples[random.below(samples.len() as u32) as usize];
        let mut both = Both::new(&game);
        let size = [1.0, 2.0][random.below(2) as usize];
        let goes_along = random.below(2) == 0;
        both.add(sample, any_place(&mut random, size), goes_along);
        both.compare();
        let Pair { ours, theirs, parts } = &mut both.things[0];
        for index in 0..parts.len() {
            let ours = [ours.first_tied(parts[index]), Some(ours.highest_tied(parts[index], 0))];
            let place = |index: Option<usize>| index.map(|index| parts[index]);
            assert_eq!(ours, theirs.outer_ties(index).map(place), "object {index} of {}", sample.name);
        }
        let has_body = |index: &usize| {
            let count = theirs.objects[*index].all().into_iter().filter(|&object| tie(&game, object).is_some()).count();
            count > 0 && count < theirs.ties().len()
        };
        // In the game, a thing that goes along with its first body still does that if this one comes off.
        let leads = |index: &usize| goes_along && ours.first_tied(0) == ours.first_tied(parts[*index]);
        let limbs: Vec<_> = (1..parts.len()).filter(|index| has_body(index) && !leads(index)).collect();
        if limbs.is_empty() {
            continue;
        }
        let index = limbs[random.below(limbs.len() as u32) as usize];
        both.done.push(format!("object {} comes off", parts[index]));
        let their_limb = theirs.split_off(index);
        let limb = ours.split_off(&mut both.physics, parts[index]);
        let (first, count) = (parts[index], their_limb.objects.len());
        let limb_parts: Vec<_> = parts.drain(index..index + count).map(|part| part - first).collect();
        both.was_put = true;
        both.came_off = true;
        both.compare();
        jointed += (0..limb.parts().len()).filter(|&part| limb.is_jointed(part)).count();
        // Only the first object of a mesh says that the thing can go along with its body.
        both.enter(Pair { ours: limb, theirs: their_limb, parts: limb_parts }, false);
        both.compare();
        live(&mut both, &mut random);
        done += 1;
    }
    println!("{done} parts came off, in which {jointed} bodies have joints");
    assert!(done > 50 && jointed > 10, "there are too few");
}

#[test]
#[ignore = "needs the game's executable and files"]
fn bodies_get_the_objects_that_they_get_in_the_game() {
    let game = game();
    let samples = samples(41);
    let mut random = Random::new(12);
    let (mut moved, mut handed) = (0, 0);
    for round in 0..100 {
        let sample = &samples[random.below(samples.len() as u32) as usize];
        let size = [1.0, 0.5][random.below(2) as usize];
        let place = any_place(&mut random, size);
        let mut both = Both::new(&game);
        let mut thing = sample.load(&game, size);
        both.done.push(format!("{} in size {size}", sample.name));
        if round % 2 == 0 {
            moved += usize::from(thing.ours.first_tied(0) != Some(0));
            thing.ours.tie_first_to_root();
            thing.theirs.tie_first_to_root();
        } else {
            let mut other = sample.load(&game, size);
            thing.ours.hand_over(&mut both.physics, &mut other.ours);
            thing.theirs.hand_over(&other.theirs);
            assert!(thing.theirs.ties().is_empty() && thing.ours.first_tied(0).is_none());
            thing = other;
            handed += 1;
        }
        thing.ours.set_place(0, place);
        thing.theirs.root.place(&place);
        thing.theirs.root.update(None);
        both.enter(thing, random.below(2) == 0);
        both.compare();
        live(&mut both, &mut random);
    }
    println!("{moved} times the first body was not that of the first object, and {handed} things handed theirs over");
    assert!(moved > 10 && handed > 10, "there are too few");
}

#[test]
#[ignore = "needs the game's executable and files"]
fn things_are_joined_to_others_as_in_the_game() {
    let game = game();
    let samples = samples(41);
    let mut random = Random::new(13);
    let mut joined = 0;
    for _ in 0..150 {
        let mut both = Both::new(&game);
        // Two of the same are as dense.
        let sample = &samples[random.below(samples.len() as u32) as usize];
        for _ in 0..2 {
            both.add(sample, any_place(&mut random, 1.0), random.below(2) == 0);
        }
        both.compare();
        let physics = &both.physics;
        let [target, others] = [0, 1].map(|thing| both.things[thing].ours.bodies_below(physics, 0));
        let falls = |body| physics.body(body).is_some_and(|state| state.motion == Motion::Dynamic);
        // The game weighs all by the density of the first one, and takes what never moves for fixed after that, too.
        let [one, other] = &both.things[..] else { unreachable!("there are two") };
        let is_plain = is_alike(&one.ours, physics, &target) && is_alike(&other.ours, physics, &others);
        if !is_plain || !others.iter().chain(&target).all(|&body| falls(body)) {
            continue;
        }
        both.done.push("join the second to the first".into());
        body::attach(&mut both.physics, target[0], &others);
        let others: Vec<_> = others.into_iter().map(number).collect();
        both.stage.attach(number(target[0]), &others);
        both.is_weighed = true;
        both.compare();
        joined += 1;
    }
    println!("{joined} things were joined to others");
    assert!(joined > 20, "there are too few");
}
