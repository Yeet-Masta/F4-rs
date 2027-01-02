//! Cloth that is new, and after the body moved that it hangs on.

use f4_core::random::Random;
use f4_oracle::{game::game, havok};
use f4_physics::cloth::{Mode, Rule};
use f4_scene::cloth::{Garment, Limits};
use glam::Affine3A;

use super::{
    CLOTHING, STEP, any_place, any_rotation, any_vector,
    pair::{Apart, Most, Pair, furthest},
};

/// How far bones are apart at most, in units. Places are up to 500 units from the middle of the world.
const PRECISION: f32 = 0.01;

/// Looks whether cloth that the game's operators moved is where the game has it.
///
/// Each step begins with the same state, but for the rounding of bones. Where triangles are as thin as a thread or
/// colliders touch, operators make much of that, which happens in few frames.
#[derive(Default)]
struct Differences {
    frames: u32,
    /// In how many of them a cloth was further apart than [`Self::NEAR`].
    large: u32,
}

impl Differences {
    const NEAR: f32 = 0.1;
    /// What it cannot be at all.
    const FAR: f32 = 5.0;
    /// In which part of all frames it can be more than near.
    const RARELY: f32 = 0.03;

    fn add(&mut self, apart: &Apart, name: &str) {
        let Most(cloth) = apart.cloth;
        assert!(cloth < Self::FAR, "{name} is {cloth} away");
        self.frames += 1;
        self.large += u32::from(cloth > Self::NEAR);
    }

    fn check(&self) {
        let Self { frames, large } = self;
        println!("{large} of {frames} frames with a larger difference");
        assert!(*large as f32 <= *frames as f32 * Self::RARELY, "{large} of {frames} are too many");
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn new_cloth_is_like_that_of_the_game() {
    let game = game();
    let mut random = Random::new(1);
    let strange = CLOTHING.iter().find(|clothing| clothing.path.contains("Mirelurk")).unwrap().skeleton;
    for (number, clothing) in CLOTHING.iter().enumerate() {
        // Some get a body that has next to none of their bones.
        let skeleton = if number % 4 == 0 { strange } else { clothing.skeleton };
        let mut pair = Pair::on(skeleton, &game, clothing, any_place(&mut random));
        let (name, bones, cloth) = (pair.name, pair.bones_apart(), pair.cloth_apart());
        assert!(bones < PRECISION && cloth < PRECISION, "{name} is {bones} and {cloth} away");
        for (ours, theirs) in pair.ours.iter().zip(&mut pair.game.cloths) {
            theirs.update_bounds();
            let [theirs, ..] = theirs.bounds();
            let ours = ours.cloth().bounds();
            let apart = furthest(&[ours.min, ours.max], &[theirs.low, theirs.high]);
            assert!(apart < PRECISION, "the box of {name}: {ours:?} and not {theirs:?}");
        }
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn cloth_goes_where_the_body_goes() {
    let game = game();
    let limits: Limits = game.settings(0);
    let mut random = Random::new(2);
    let mut differences = Differences::default();
    let strange = CLOTHING.iter().find(|clothing| clothing.path.contains("Mirelurk")).unwrap().skeleton;
    for (number, clothing) in CLOTHING.iter().enumerate() {
        let mut place = any_place(&mut random);
        let skeleton = if number % 8 == 0 { strange } else { clothing.skeleton };
        let mut pair = Pair::on(skeleton, &game, clothing, place);
        if number % 3 == 0 {
            pair.scale(&mut random);
        }
        for _ in 0..8 {
            place.translation += any_vector(&mut random) * 2.0;
            pair.pose(place, 0.05, &mut random);
            let apart = pair.frame(STEP * (0.5 + random.unit() * 2.5), 1.0, &limits);
            assert!(apart.bones.0 < PRECISION, "{} is {apart:?} away", pair.name);
            differences.add(&apart, pair.name);
        }
        // Ours has no matrices of its own for normals, as bones only turn and move. One
        // cloth also asks for a bone that it moves itself, after these were made.
        let bones = pair.game.cloths[0].bones();
        for (bone, matrix) in
            bones.matrices.iter().enumerate().filter(|(bone, _)| bones.read[*bone] && !bones.written[*bone])
        {
            let [one, other] =
                [matrix, &bones.normal_matrices[bone]].map(|matrix| Affine3A::from_mat4(*matrix).matrix3);
            assert!(one.abs_diff_eq(other, PRECISION), "{}, bone {bone}: {one} and {other}", pair.name);
        }
    }
    differences.check();
}

/// Also with other limits, in slow motion and quickly, and far away from the middle of the world.
#[test]
#[ignore = "needs the game's executable and files"]
fn cloth_is_taken_along_when_somebody_jumps() {
    /// For places that are this far away: 16 times as far as in the other tests, or more.
    const FAR: f32 = 40_000.0;
    const PRECISION: f32 = 0.1;

    let game = game();
    let mut random = Random::new(3);
    let mut differences = Differences::default();
    let (mut slow, mut stiff) = (0, 0);
    for (number, clothing) in CLOTHING.iter().enumerate() {
        let mut place = any_place(&mut random);
        let mut pair = Pair::new(&game, clothing, place);
        let limits: Limits = game.settings(number as u32 % 3);
        pair.restart(&limits);
        for _ in 0..8 {
            let way = [0.0, 30.0, 70.0, 200.0, FAR][random.below(5) as usize];
            place.translation += any_vector(&mut random).normalize() * way;
            if random.below(3) == 0 {
                place.rotation = any_rotation(&mut random);
            }
            pair.pose(place, 0.05, &mut random);
            let slowdown = [1.0, 4.0, 0.5][random.below(3) as usize];
            let steps = if random.below(2) == 0 { 1.0 } else { 0.5 + random.unit() * 7.0 };
            let apart = pair.frame(STEP * steps, slowdown, &limits);
            assert!(apart.bones.0 < PRECISION, "{} is {apart:?} away", pair.name);
            differences.add(&apart, pair.name);
            if slowdown > 1.0 {
                slow += 1;
                stiff += u32::from(pair.ours[0].cloth().slowdown == 1.0);
            }
        }
    }
    game.settings::<Limits>(0);
    println!("{stiff} of {slow} were too fast for slow motion");
    assert!(stiff > 10 && slow - stiff > 100, "both must happen");
    differences.check();
}

#[test]
#[ignore = "needs the game's executable and files"]
fn cloth_falls_or_follows() {
    let game = game();
    let limits: Limits = game.settings(0);
    let mut random = Random::new(4);
    let mut differences = Differences::default();
    let mut modes = [0; 2];
    for clothing in &*CLOTHING {
        let mut place = any_place(&mut random);
        let mut pair = Pair::new(&game, clothing, place);
        for _ in 0..10 {
            place.translation += any_vector(&mut random) * 2.0;
            pair.pose(place, 0.05, &mut random);
            match random.below(6) {
                0 | 1 => pair.set_mode(Mode::Following),
                2 | 3 => pair.set_mode(Mode::Falling),
                4 => pair.restart(&limits),
                _ => {}
            }
            let apart = pair.frame(STEP * (0.5 + random.unit() * 2.5), 1.0, &limits);
            assert!(apart.bones.0 < PRECISION, "{} is {apart:?} away", pair.name);
            differences.add(&apart, pair.name);
            modes[usize::from(pair.ours[0].cloth().mode() == Mode::Falling)] += 1;
        }
    }
    println!("{modes:?} frames in which the cloth follows and falls");
    assert!(modes.iter().all(|&frames| frames > 300), "both must happen");
    differences.check();
}

/// This does not keep both together, as the game does all steps at once.
#[test]
#[ignore = "needs the game's executable and files"]
fn cloth_hangs_still_at_first_if_it_is_to() {
    let game = game();
    let limits: Limits = game.settings(0);
    let mut random = Random::new(5);
    let mut differences = Differences::default();
    for clothing in &*CLOTHING {
        let mut pair = Pair::new(&game, clothing, any_place(&mut random));
        pair.set_settles(true);
        pair.keeps_together = false;
        let start = pair.ours[0].cloth().particles.positions.clone();
        let apart = pair.frame(STEP * 1.5, 1.0, &limits);
        differences.add(&apart, pair.name);
        let moved = furthest(&start, &pair.ours[0].cloth().particles.positions);
        assert!(moved > 0.01, "{} did not move", pair.name);
    }
    differences.check();
}

#[test]
#[ignore = "needs the game's executable and files"]
fn cloth_follows_a_bone_that_was_elsewhere() {
    /// The game uses this one.
    const SKIN_OF_HEAD: &str = "head_skin";
    const FAR: f32 = 40_000.0;
    /// A bone that is turned a bit less than another puts the far end of a cloth elsewhere.
    const PRECISION: f32 = 0.25;

    let game = game();
    let limits: Limits = game.settings(0);
    let mut random = Random::new(6);
    let mut followed = 0;
    for (number, clothing) in CLOTHING.iter().enumerate() {
        let mut place = any_place(&mut random);
        if number % 4 == 0 {
            place.translation.x += FAR;
        }
        let mut pair = Pair::new(&game, clothing, place);
        pair.pose(place, 0.2, &mut random);
        pair.frame(STEP * 3.0, 1.0, &limits);
        pair.pose(place, 0.2, &mut random);
        let known = pair.game.cloths[0].bones().nodes.into_iter().flatten().map(|node| node.name).collect::<Vec<_>>();
        let bone = if number % 2 == 0 && known.iter().any(|name| name.eq_ignore_ascii_case(SKIN_OF_HEAD)) {
            SKIN_OF_HEAD
        } else {
            &known[random.below(known.len() as u32) as usize]
        };
        let before = pair.ours[0].cloth().particles.positions.clone();
        pair.follow(bone);
        let (bones, cloth) = (pair.bones_apart(), pair.cloth_apart());
        assert!(bones < PRECISION && cloth < PRECISION, "{} with {bone} is {bones} and {cloth} away", pair.name);
        followed += u32::from(furthest(&before, &pair.ours[0].cloth().particles.positions) > 1.0);
        let apart = pair.frame(STEP, 1.0, &limits);
        assert!(apart.bones.0 < PRECISION, "{} with {bone} is {apart:?} away after it", pair.name);
    }
    println!("{followed} went somewhere");
    assert!(followed > 50, "only {followed} went somewhere");
}

#[test]
#[ignore = "needs the game's executable and files"]
fn torn_cloth_follows_the_bones() {
    let game = game();
    let limits: Limits = game.settings(0);
    let mut random = Random::new(7);
    let mut count = 0;
    for clothing in CLOTHING.iter().step_by(4) {
        let place = any_place(&mut random);
        let mut pair = Pair::new(&game, clothing, place);
        for _ in 0..4 {
            pair.frame(STEP, 1.0, &limits);
        }
        for cloth in &mut pair.game.cloths {
            assert!(cloth.bones().states[0] != Some(cloth.state()), "{} falls by now", clothing.path);
            let mut particles = cloth.particles();
            particles.positions.iter_mut().for_each(|position| position.x = f32::NAN);
            cloth.set_particles(&particles);
        }
        // Ours gets the state of the game's after the step.
        pair.frame(STEP, 1.0, &limits);
        let moved = pair.bones_apart();
        assert!(moved < PRECISION, "bones of {} are {moved} away", clothing.path);
        pair.frame(STEP, 1.0, &limits);
        // This says what both do.
        pair.bones_apart();
        for cloth in pair.ours.iter().filter(|cloth| cloth.cloth().fabric().following.is_some()) {
            assert_eq!(cloth.cloth().mode(), Mode::Following, "{}", clothing.path);
            count += 1;
        }
    }
    assert!(count > 20, "only {count}");
}

#[test]
#[ignore = "needs the game's executable and files"]
fn rules_get_softer_with_more_parts() {
    /// Cloth in slow motion, which the game says for all of it in each frame.
    const MODEL: i32 = 2;

    let game = game();
    let mut kinds = std::collections::BTreeMap::new();
    for clothing in &*CLOTHING {
        let garment = Garment::read(&clothing.cloth).unwrap();
        let cloths = clothing.wear(&game, &Default::default()).cloths;
        for (fabric, cloth) in garment.fabrics.iter().zip(&cloths) {
            let found = cloth.rule_kinds();
            assert_eq!(fabric.rules.len(), found.len(), "the rules of {}", clothing.path);
            for (rule, kind) in fabric.rules.iter().zip(found) {
                let known: &mut (_, Rule) = kinds.entry(kind).or_insert_with(|| (0, rule.clone()));
                assert_eq!(std::mem::discriminant(&known.1), std::mem::discriminant(rule), "kind {kind}");
                known.0 += 1;
            }
        }
    }
    for (kind, (count, rule)) in &kinds {
        println!("{count} rules of kind {kind}");
        for parts in 1..=8 {
            for part in 0..parts {
                for slowdown in [1.0, 1.25, 4.0, 20.0] {
                    let theirs = havok::Cloth::stiffness_of(
                        game.havok(),
                        *kind,
                        MODEL,
                        part as i32,
                        parts as i32,
                        [slowdown, 1.0],
                    );
                    let ours = rule.softened(part, parts, slowdown);
                    assert_eq!(ours.to_bits(), theirs.to_bits(), "kind {kind}, part {part} of {parts}: {slowdown}");
                }
            }
        }
    }
    assert_eq!(kinds.len(), 8, "every kind of rule in the files");
}
