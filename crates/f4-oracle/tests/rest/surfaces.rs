//! Surfaces with rules of their own, which no mesh of the game has: the same are made up in both worlds.

use std::{cell::RefCell, ffi::c_void};

use f4_core::random::Random;
use f4_oracle::{
    game::{Game, game},
    shading::Memory,
};
use f4_physics::{
    Shape,
    engine::rules::{Belt, Heft, Rules, Soft, Strongest},
};
use glam::Vec3;

use crate::{
    both::{Both, Kind, Sample, any_turn, any_vector, number, samples},
    floors,
    original::{Columns, Material, vector},
    worlds,
};

/// The upper half of a number, which is all that a material keeps of most.
fn half(number: f32) -> u16 {
    (number.to_bits() >> 16) as u16
}

/// A number with only so many digits, so that both worlds have the same.
fn cut(number: f32) -> f32 {
    f32::from_bits(number.to_bits() & 0xffff_0000)
}

/// Writes down rules in a material of the game.
fn write(game: &Game, rules: &Rules, material: &mut Material) {
    if let Some(belt) = rules.belt {
        material.belt = surface_velocity(game, belt).cast();
    }
    if let Some(Soft { force, damping, way_out }) = rules.soft {
        (material.soft_force, material.soft_damping) = (half(force), half(damping));
        material.soft_way_out = small(game, way_out).0;
    }
    match rules.heft {
        Some(Heft::Debris) => material.heft = 1,
        Some(Heft::Heavy { factor }) => (material.heft, material.heaviness) = (2, half(factor)),
        None => {}
    }
    if let Some(Strongest { impulse, left }) = rules.strongest {
        (material.strongest, material.left) = (impulse, left);
    }
}

/// A `hkUFloat8`, which has 8 bits, and what is left of a number in it.
fn small(game: &Game, number: f32) -> (u8, f32) {
    let mut bits = 0;
    // SAFETY: the signatures of its assignment and of its conversion.
    unsafe {
        let write: unsafe extern "win64" fn(*mut u8, *const f32) = game.function(0x1_416a_50f0);
        write(&raw mut bits, &raw const number);
        let read: unsafe extern "win64" fn(*const u8) -> f32 = game.function(0x1_414b_11d0);
        (bits, read(&raw const bits))
    }
}

/// A `hknpSurfaceVelocity`, which stays as long as the process.
fn surface_velocity(game: &Game, belt: Belt) -> *const Memory {
    /// Of a `hknpLinearSurfaceVelocity`.
    const MOST: usize = 0x14;
    const UNSEEN: usize = 0x20;
    /// A velocity that turns with the body, and how it is used.
    const LOCAL: i32 = 0;
    const AS_IT_IS: i32 = 0;
    const ALONG: i32 = 1;

    let made = Box::leak(Memory::new());
    let (velocity, method) = match belt {
        Belt::Straight { velocity } => (velocity, AS_IT_IS),
        Belt::Along { velocity, .. } => (velocity, ALONG),
        Belt::Round { .. } => unreachable!("the game cannot make one"),
    };
    let velocity = vector(velocity);
    // SAFETY: the signature of its constructor.
    unsafe {
        type Create = unsafe extern "win64" fn(*mut Memory, *const Columns<1>, i32, i32);
        game.function::<Create>(0x1_414b_9c20)(made, &raw const velocity, LOCAL, method);
    }
    if let Belt::Along { unseen, most, .. } = belt {
        made.set(MOST, most);
        made.set(UNSEEN, vector(unseen));
    }
    made
}

/// Gives rules to a body in both worlds.
fn set_rules(both: &mut Both, index: usize, rules: &Rules) {
    let key = both.body(index);
    let all = both.ours.world().materials(key).len() as u16;
    for material in 0..all.max(1) {
        both.ours.set_rules(key, material, *rules);
    }
    both.theirs.change_material(number(key), |game, material| write(game, rules, material));
}

/// How far both worlds are apart after single steps from the same state.
#[derive(Debug, Default)]
struct Differences {
    /// In meters a second.
    velocities: Vec<f32>,
    /// In radians a second.
    spins: Vec<f32>,
    /// How much a push that was too hard differs, as a part of it.
    exceeded: Vec<f32>,
    /// How many were too hard in one world only.
    others: usize,
}

thread_local! {
    /// Each push that was harder than it may be: the bodies, and how hard it was.
    static EXCEEDED: RefCell<Vec<([u32; 2], f32)>> = const { RefCell::new(Vec::new()) };
}

/// The kind of a `hknpContactImpulseClippedEvent`.
const CLIPPED: i32 = 4;

/// Remembers one.
unsafe extern "win64" fn listen(_: *const c_void, event: *const [u32; 9]) {
    // SAFETY: the event has more numbers than that.
    let [_, _, one, other, .., impulse] = unsafe { *event };
    EXCEEDED.with_borrow_mut(|all| all.push(([one, other], f32::from_bits(impulse))));
}

impl Differences {
    /// Compares which pushes were harder than they may be.
    fn add_exceeded(&mut self, both: &Both) {
        let mut theirs = EXCEEDED.take();
        for own in both.ours.exceeded() {
            let bodies = own.bodies.map(number);
            match theirs.iter().position(|(other, _)| *other == bodies) {
                Some(place) => {
                    let (_, impulse) = theirs.remove(place);
                    self.exceeded.push((own.impulse - impulse).abs() / impulse);
                }
                None => self.others += 1,
            }
        }
        self.others += theirs.len();
    }
}

/// The number that so many of some are below.
fn below(all: &mut [f32], part: f32) -> f32 {
    all.sort_by(f32::total_cmp);
    all[((all.len() - 1) as f32 * part) as usize]
}

/// Lets things fall onto a floor in many worlds, with the rules that `rules` gives to the floor first and then to each of
/// them, and compares how they move after each step.
fn compare(name: &str, game: &Game, mut rules: impl FnMut(&mut Random, usize) -> Rules) -> Differences {
    const WORLDS: usize = 24;
    const STEPS: usize = 60;
    const COUNT: usize = 4;
    const PARTS: [f32; 3] = [0.5, 0.9, 0.95];

    thread_local! {
        /// It takes long to read them, and all tests here need the same.
        static SAMPLES: RefCell<Option<&'static [Vec<Sample>; 2]>> = const { RefCell::new(None) };
    }
    let kinds = [Kind::Mesh, Kind::Solid];
    let [floors, movers] = SAMPLES.with_borrow_mut(|known| {
        *known.get_or_insert_with(|| Box::leak(Box::new(kinds.map(|kind| samples(game, 29, kind)))))
    });
    // The original looks for the contacts of two capsules in another way.
    let movers: Vec<_> =
        movers.iter().filter(|sample| !matches!(*sample.ours.bodies[0].shape, Shape::Capsule { .. })).collect();

    let mut random = Random::new(5);
    let mut differences = Differences::default();
    for _ in 0..WORLDS {
        let mut both = floors::on_floor(game, floors, 0.0);
        both.theirs.listen(CLIPPED, listen);
        set_rules(&mut both, 0, &rules(&mut random, 0));
        for index in 1..=COUNT {
            let mover = movers[random.below(movers.len() as u32) as usize];
            let place = any_vector(&mut random) * 0.5 + Vec3::Z * 0.8;
            floors::add(&mut both, mover, place, any_turn(&mut random));
            both.set_speed(index, any_vector(&mut random) * 2.0, any_vector(&mut random) * 2.0);
            set_rules(&mut both, index, &rules(&mut random, index));
        }
        for _ in 0..STEPS {
            worlds::step(&mut both);
            differences.add_exceeded(&both);
            for index in 1..=COUNT {
                let [ours, theirs] = worlds::states(&both, both.body(index));
                differences.velocities.push(ours.velocity.distance(theirs.velocity));
                differences.spins.push(ours.spin.distance(theirs.spin));
            }
            worlds::follow(&mut both);
        }
    }
    let Differences { velocities, spins, .. } = &mut differences;
    println!(
        "{name}: velocities {:?}, spins {:?}",
        PARTS.map(|part| below(velocities, part)),
        PARTS.map(|part| below(spins, part)),
    );
    let [velocity, spin] = [velocities, spins].map(|all| PARTS.map(|part| below(all, part)));
    // Without any rules, it is not less. Where both worlds find another point that is as near, they part more.
    assert!(velocity[0] < 1e-5 && velocity[1] < 3e-4 && velocity[2] < 1e-3, "{name}: {velocity:?}");
    assert!(spin[0] < 1e-4 && spin[1] < 3e-3 && spin[2] < 1e-2, "{name}: {spin:?}");
    differences
}

fn straight(random: &mut Random) -> Option<Belt> {
    Some(Belt::Straight { velocity: any_vector(random) * 3.0 })
}

fn soft(game: &Game, random: &mut Random) -> Option<Soft> {
    let [force, damping] = [(); 2].map(|()| cut(0.1 + random.unit() * 0.9));
    let (_, way_out) = small(game, random.unit() * 2.0);
    Some(Soft { force, damping, way_out })
}

fn heft(random: &mut Random, is_heavy: bool) -> Option<Heft> {
    Some(if is_heavy { Heft::Heavy { factor: cut(1.0 + random.unit() * 9.0) } } else { Heft::Debris })
}

fn strongest(random: &mut Random) -> Option<Strongest> {
    Some(Strongest { impulse: random.unit() * 20.0, left: random.unit() })
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn belts_move_things_as_in_the_game() {
    let game = game();
    compare("no rules", &game, |_, _| Rules::default());
    compare("belts", &game, |random, _| Rules { belt: straight(random), ..Rules::default() });
    compare("belts along their surface", &game, |random, _| Rules {
        belt: Some(Belt::Along { velocity: any_vector(random) * 2.0, unseen: Vec3::Z, most: 2.0 }),
        ..Rules::default()
    });
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn soft_surfaces_give_way_as_in_the_game() {
    let game = game();
    compare("soft", &game, |random, _| Rules { soft: soft(&game, random), ..Rules::default() });
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn debris_gives_way_as_in_the_game() {
    let game = game();
    compare("heft", &game, |random, index| Rules { heft: heft(random, index % 2 == 0), ..Rules::default() });
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn no_push_is_harder_than_in_the_game() {
    let game = game();
    let mut differences =
        compare("strongest", &game, |random, _| Rules { strongest: strongest(random), ..Rules::default() });
    let Differences { exceeded, others, .. } = &mut differences;
    println!("{} pushes were too hard in both worlds, and {others} in one only", exceeded.len());
    let parts = [0.5, 0.9].map(|part| below(exceeded, part));
    assert!(exceeded.len() > 100 && *others * 20 < exceeded.len() && parts[0] < 1e-3 && parts[1] < 0.02, "{parts:?}");
}

/// Each surface has some rules, and not all have the same, so that their order counts and what is there for one only.
#[test]
#[ignore = "needs the game's executable and its archives"]
fn all_rules_together_do_the_same_as_in_the_game() {
    let game = game();
    compare("all", &game, |random, index| {
        let rules = Rules {
            belt: straight(random),
            soft: soft(&game, random),
            heft: heft(random, index % 2 == 0),
            strongest: strongest(random),
        };
        let mut has = || random.unit() < 0.5;
        Rules {
            belt: rules.belt.filter(|_| has()),
            soft: rules.soft.filter(|_| has()),
            heft: rules.heft.filter(|_| has()),
            strongest: rules.strongest.filter(|_| has()),
        }
    });
}
