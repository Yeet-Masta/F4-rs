//! Places to avoid, and things on the meshes.

use std::collections::HashMap;

use f4_core::{maths::Sphere, random::Random};
use f4_navigation::{Hazard, HazardKind};
use f4_oracle::game::game;
use glam::Vec3;

use crate::{
    Both, Counts, Wish, some_places,
    world::{Maps, show_things},
};

/// Where a request has the places to avoid.
pub const PLACE: usize = 0x98;

/// `BSPathingAvoidNode`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct GameHazard {
    position: [f32; 3],
    end: [f32; 3],
    radius: f32,
    cost: f32,
    kind: u32,
}

const _: () = assert!(size_of::<GameHazard>() == 0x24);

/// A list of the game that counts its users. Without any hazards, there is none.
pub fn list(hazards: &[Hazard]) -> usize {
    const MANY_USERS: usize = 1 << 30;
    if hazards.is_empty() {
        return 0;
    }
    let to_game = |hazard: &Hazard| {
        let (kind, end) = match hazard.kind {
            HazardKind::Sphere => (0, Vec3::ZERO),
            HazardKind::Line(end) => (1, end),
            HazardKind::Blocked => (2, Vec3::ZERO),
        };
        let Hazard { position, radius, cost, .. } = *hazard;
        GameHazard { position: position.into(), end: end.into(), radius, cost, kind }
    };
    let all: Vec<_> = hazards.iter().map(to_game).collect();
    let count = all.len();
    vec![all.leak().as_ptr().expose_provenance(), count, count, MANY_USERS].leak().as_ptr().expose_provenance()
}

fn any_offset(random: &mut Random, far: f32) -> Vec3 {
    Vec3::new(random.signed_unit(), random.signed_unit(), random.signed_unit() * 0.1) * far
}

/// Some places to avoid, around the ends of a way and between them.
pub fn any_hazards([start, goal]: [Vec3; 2], random: &mut Random) -> Vec<Hazard> {
    let count = 1 + random.below(4);
    let hazard = |_| {
        let part = [0.0, 1.0, random.unit(), random.unit(), random.unit()][random.below(5) as usize];
        let far = [0.0, 20.0, 200.0, 200.0][random.below(4) as usize];
        let position = start + (goal - start) * part + any_offset(random, far);
        let kind = match random.below(5) {
            0 | 1 => HazardKind::Blocked,
            2 => HazardKind::Line(position + any_offset(random, 500.0)),
            _ => HazardKind::Sphere,
        };
        Hazard { position, radius: random.between(5.0, 300.0), cost: random.between(0.0, 20.0), kind }
    };
    (0..count).map(hazard).collect()
}

/// Up to three things on each of some meshes.
pub fn any_things(both: &Both, random: &mut Random) -> HashMap<u32, Vec<Sphere>> {
    let things = both.places.iter().map(|&(key, _)| {
        let count = random.below(4);
        let thing = |_| Sphere { center: both.any_place(key, random).position, radius: random.between(5.0, 120.0) };
        (Maps::id(both.info(key)), (0..count).map(thing).collect())
    });
    things.collect()
}

impl Wish {
    pub fn add_hazards(&mut self, both: &Both, random: &mut Random) {
        let things = if random.below(3) == 0 { any_things(both, random) } else { HashMap::new() };
        self.world = show_things(things);
        if random.below(5) != 0 {
            self.hazards = any_hazards([self.starts[0].position, self.goal.place.position], random);
        }
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn ways_around_hazards_are_the_same() {
    let mut counts = Counts { has_hazards: true, ..Counts::default() };
    for seed in some_places(120) {
        let mut random = Random::new(seed);
        let mut both = Both::new(game());
        both.load_around(seed, 4);
        if !both.places.is_empty() {
            counts.compare(&both, 30, &mut random);
        }
    }
    show_things(HashMap::new());
    println!("{counts:?}");
    assert!(counts.lines > 100 && counts.lines_without_way > 10 && counts.second_tries > 0, "{counts:?}");
}
