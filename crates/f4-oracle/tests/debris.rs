//! Debris that flies off walls: who makes it, how fast it is, what it falls on and when it goes, compared with the game.
//!
//! The game's own code runs, with [stand-ins](original::Library) for Nvidia's library. How pieces move from there on is
//! ours, and tested beside it in `f4_physics`.

#[path = "debris/original.rs"]
mod original;

use std::collections::HashMap;

use f4_core::random::Random;
use f4_gameplay::debris::{
    Debris, Explosion, ExtraKind, Hit, Kind, List, Model, Moment, Near, Obstruction, Preferences, Shot, Surroundings,
    ray,
};
use f4_oracle::game::{Game, game};
use f4_physics::{Bounds, METER, debris::State};
use glam::{Quat, Vec3};

use original::{Original, library};

/// All kinds, and their names in the list.
const KINDS: [(&str, Kind); 24] = [
    ("DT_BONE", Kind::Bone),
    ("DT_CLOTH", Kind::Cloth),
    ("DT_CREATURE", Kind::Creature),
    ("DT_DIRT", Kind::Dirt),
    ("DT_EGG", Kind::Egg),
    ("DT_GLASS", Kind::Glass),
    ("DT_GLASS_CERAMIC", Kind::Ceramic),
    ("DT_GOO", Kind::Goo),
    ("DT_METAL", Kind::Metal),
    ("DT_PAPER", Kind::Paper),
    ("DT_PLASTIC", Kind::Plastic),
    ("DT_STONE", Kind::Stone),
    ("DT_STONE_BRICK", Kind::Brick),
    ("DT_STONE_CONCRETE", Kind::Concrete),
    ("DT_TIRE", Kind::Tire),
    ("DT_WOOD", Kind::Wood),
    ("DT_EXPLOSION", Kind::Explosion),
    ("DT_DEATHCLAW", Kind::Deathclaw),
    ("DT_EXTRA_A", Kind::Extra(ExtraKind::A)),
    ("DT_EXTRA_B", Kind::Extra(ExtraKind::B)),
    ("DT_EXTRA_C", Kind::Extra(ExtraKind::C)),
    ("DT_EXTRA_D", Kind::Extra(ExtraKind::D)),
    ("DT_EXTRA_E", Kind::Extra(ExtraKind::E)),
    ("DT_EXTRA_F", Kind::Extra(ExtraKind::F)),
];

/// A list of our own in the format of `nvdebris.txt`, which is not among the files for tests.
const LIST: &str = "# kind, model, size, frequency, speed, spread, spacing, lifetime\n\
    \n\
    DT_STONE, debris/s1.nif, 1.0, 0.5, 120, 40, 1, 20\n\
    DT_STONE, debris/stone2.nif, 0.8, 0.3, 90, 30.5, 1.25, 8\n\
    DT_STONE = debris/a stone.nif , 1.5 , 0.2\n\
    DT_METAL,debris/m.nif,1,1,200,100,1,3.5\n\
    \tDT_WOOD , debris/w1.nif, 1, 0.4, 60, 10, 1, 30\r\n\
    DT_WOOD, debris/w2.nif, -1, 0.4f, 60, 10, 1, 30\n\
    DT_EXPLOSION, debris/boom.nif, 2, 1, 0, 0, 2, 12\n\
    DT_GOO, debris/goo.nif, 1, 1, 10, 25\n\
    DT_EXTRA_F, debris/f.nif, 1, 1\n\
    Anything, 0.5, 1.5, 0.75, 1.25, 1, 4\n\
    Fat Man, 2, 3\n\
    Nothing\n\
    CREATURE, Mole Rat, 0, DT_GOO, 0.25, 0.5, 3, 8\n\
    creature, Mirelurk Queen, 4660, DT_GOO\n\
    CREATURE, Ghoul, 0, DT_UNKNOWN, 1, 1, 1, 1\n";

/// Where pieces of the stand-in have their balls, as a model that our own grains come out of.
fn load(path: &str) -> Option<Model> {
    // One small triangle around each of them would do, but only the number of balls has to be the same.
    let count = path.len() as f32;
    let spacing = 0.05 * METER * 0.75;
    let (long, wide) = (count * spacing * 0.999, 0.01);
    let points = [[0.0, 0.0], [long, 0.0], [long, wide], [0.0, wide]].map(|[x, y]| Vec3::new(x, y, 0.0));
    Some(Model { points: points.to_vec(), triangles: vec![[0, 1, 2], [0, 2, 3]] })
}

/// Nothing is anywhere.
struct Nowhere;

impl Surroundings for Nowhere {
    fn each_body(&self, _: Bounds, _: &mut dyn FnMut(Near<'_>)) {}
}

fn vector(random: &mut Random, size: f32) -> Vec3 {
    Vec3::from_array(std::array::from_fn(|_| random.between(-size, size)))
}

fn direction(random: &mut Random) -> Vec3 {
    vector(random, 1.0).normalize()
}

fn pick<'a, T>(random: &mut Random, items: &'a [T]) -> &'a T {
    &items[random.below(items.len() as u32) as usize]
}

/// Settings that the game has, too. Seed 0 is for the usual ones.
fn preferences(game: &Game, seed: u32) -> Preferences {
    Preferences { is_on: true, ..game.settings(seed) }
}

#[track_caller]
fn assert_close(ours: Vec3, theirs: Vec3, tolerance: f32, what: &str) {
    assert!(ours.distance(theirs) <= tolerance, "{what}: {ours} here and {theirs} in the game");
}

#[test]
#[ignore = "needs the game"]
fn kinds_match() {
    const EFFECTS: [&str; 12] =
        ["Dirt", "Glass", "Metal", "Generic", "Stone", "Wood", "Blood", "generic", "", "GLASS", "Water", "Sto"];
    const MATERIALS: [&str; 17] = [
        "MaterialPlastic",
        "MaterialBone",
        "MaterialCloth",
        "Tire",
        "Papers",
        "MaterialWoodHeavy",
        "stone",
        "CONCRETE",
        "MaterialBrick",
        "MaterialCeramicMed",
        "MaterialMetalSolid",
        "MaterialGlass",
        "MaterialConcreteBrick",
        "",
        "MaterialClothPlastic",
        "BoneMetal",
        "MaterialWater",
    ];
    let mut game = game();
    let original = Original::new(&mut game);
    let numbers: HashMap<i32, Kind> = KINDS.iter().map(|&(name, kind)| (original.kind_named(name), kind)).collect();
    assert_eq!(numbers.len(), KINDS.len());
    for (name, kind) in KINDS {
        assert_eq!(Kind::named(name), Some(kind));
        assert_eq!(original.kind_named(&name.to_lowercase()), 25);
    }
    let mut found = 0;
    for effect in EFFECTS {
        for prefix in
            [r"Effects\ImpactBallistic", r"effects\impactballistic", r"Effects\ImpactEnergy", "Effects/ImpactBallistic"]
        {
            for material in MATERIALS {
                for thing in ["", "Mirelurk Egg", "eggs", "Bottle"] {
                    let names = [&*format!("{prefix}{effect}01.nif"), material, thing];
                    let ours = Kind::of_hit(names[0], names[1], names[2]);
                    assert_eq!(ours, numbers.get(&original.kind_of_hit(names)).copied(), "{names:?}");
                    found += u32::from(ours.is_some());
                }
            }
        }
    }
    println!("{found} hits make debris");
}

#[test]
#[ignore = "needs the game"]
fn lists_are_read_as_in_the_game() {
    let mut game = game();
    let mut original = Original::new(&mut game);
    original.read_list(LIST);
    let list = List::read(LIST);
    assert_eq!((list.pieces.len(), list.explosions.len(), list.creatures.len()), (9, 2, 2));

    let loaded = std::mem::take(&mut library().loaded);
    let ours: Vec<_> = list.pieces.iter().map(|it| (it.model.clone(), it.scale, it.spacing)).collect();
    assert_eq!(ours, loaded);
    for (name, kind) in KINDS {
        let designs = original.designs(original.kind_named(name) as usize);
        let theirs: Vec<_> =
            designs.iter().map(|it| [it.scale, it.frequency, it.speed, it.spread, it.lifetime]).collect();
        let ours = list.pieces.iter().filter(|piece| piece.kind == kind);
        let ours: Vec<_> = ours.map(|it| [it.scale, it.frequency, it.speed, it.spread, it.lifetime]).collect();
        assert_eq!(ours, theirs, "{name}");
    }

    let word = |low: u32, high: u32| {
        // SAFETY: the address of a name that the game has read from the list.
        unsafe { f4_oracle::game::text((u64::from(high) << 32 | u64::from(low)) as *const u8) }
    };
    let explosions = original.listed::<8>(0x1_458e_1100).into_iter().map(|it| {
        let [least, most, lift, radius] = [it[0], it[1], it[2], it[3]].map(f32::from_bits);
        (word(it[4], it[5]), [least, most], lift, radius, [it[6], it[7]].map(u32::cast_signed))
    });
    let ours = list.explosions.iter().map(|it| (it.weapon.clone(), it.strengths, it.lift, it.radius, it.count));
    assert_eq!(ours.collect::<Vec<_>>(), explosions.collect::<Vec<_>>());

    let creatures = original.listed::<8>(0x1_458e_1118).into_iter().map(|it| {
        (word(it[2], it[3]), it[7], it[6], [it[0], it[1]].map(f32::from_bits), [it[4], it[5]].map(u32::cast_signed))
    });
    let ours = list.creatures.iter().map(|it| {
        let name = KINDS.iter().find(|(_, kind)| *kind == it.kind).unwrap().0;
        (it.class.clone(), it.projectile, original.kind_named(name) as u32, it.speeds, it.count)
    });
    let creatures: Vec<_> = creatures.collect();
    assert_eq!(ours.collect::<Vec<_>>(), creatures);
}

/// Both sides of debris, with the same settings, list, and random numbers.
struct Both<'a> {
    ours: Debris,
    theirs: Original<'a>,
    random: Random,
    player: Vec3,
}

impl<'a> Both<'a> {
    fn new(game: &'a mut Game, seed: u32) -> Self {
        // Only some of them, as others would leave no debris at all.
        let usual = preferences(game, 0);
        let mut theirs = Original::new(game);
        theirs.read_list(LIST);
        let ours = Debris::new(usual, List::read(LIST), load);
        let random = theirs.random(seed);
        Self { ours, theirs, random, player: Vec3::ZERO }
    }

    /// Lets a frame pass on our side only, with these answers to the rays of new pieces.
    fn frame(&mut self, seconds: f32, answers: &[Option<(f32, Vec3)>]) -> Vec<(Vec3, Vec3)> {
        let rays = std::cell::RefCell::new(Vec::new());
        let look = |from: Vec3, to: Vec3| {
            let mut rays = rays.borrow_mut();
            let answer = answers.get(rays.len()).copied().flatten();
            rays.push((from, to));
            answer.map(|(fraction, normal)| Obstruction { fraction, normal })
        };
        self.ours.frame(Moment {
            seconds,
            time_scale: 1.0,
            player: self.player,
            surroundings: &Nowhere,
            look: &look,
            random: &mut self.random,
        });
        rays.into_inner()
    }

    /// Compares the newest pieces, from the one with this number on.
    fn compare_from(&self, first: usize) -> usize {
        let ours: Vec<(usize, State)> = self.ours.states().collect();
        let theirs = self.theirs.instances();
        assert_eq!(ours.len(), theirs.len());
        for ((design, state), piece) in ours.iter().zip(&theirs).skip(first) {
            let design = &self.ours.list().pieces[*design];
            // SAFETY: the piece refers to a design that stays, and that to its path.
            let (theirs, path) = unsafe { (*piece.design, f4_oracle::game::text((*piece.design).path.cast())) };
            assert_eq!((&*design.model, design.scale), (&*path, theirs.scale));
            let place = Vec3::from_array(piece.position);
            let size = place.abs().max_element().max(1.0);
            assert_close(state.pose.position, place, size * 1e-6, "place");
            let turn = Quat::from_array(piece.rotation);
            assert!(state.pose.rotation.angle_between(turn) < 2e-3, "{} and {turn}", state.pose.rotation);
            // The game gives speeds to balls, and we to pieces. They turn around their center here, and move with it.
            let form = load(&design.model).unwrap();
            let center = form.points.iter().sum::<Vec3>() / 4.0 * design.scale.abs();
            for (index, (ball, velocity)) in self.theirs.balls_of(piece).into_iter().enumerate() {
                let arm = turn * original::ball(index);
                assert_close(place + arm, ball, size * 1e-5, "ball");
                let ours = state.velocity.linear + state.velocity.angular.cross(arm - turn * center);
                let fastest = velocity.length().max(100.0);
                assert_close(ours, velocity, fastest * 1e-3, "speed");
            }
        }
        ours.len() - first
    }
}

#[test]
#[ignore = "needs the game"]
fn hits_make_the_same_pieces() {
    const EFFECTS: [&str; 5] = ["Stone", "Metal", "Generic", "Wood", "Glass"];
    const MATERIALS: [&str; 5] =
        ["MaterialStone", "MaterialMetal", "MaterialWood", "MaterialConcrete", "MaterialCloth"];
    let mut game = game();
    let mut chance = Random::new(77);
    let (mut made, mut turned) = (0, 0);
    for seed in 1..120 {
        let mut both = Both::new(&mut game, seed);
        // Something that only stands for a world, as the stand-in for its rays needs none.
        let world = f4_oracle::shading::Memory::new();
        let mut world = world;
        world.set(0x6d0, 1_usize);
        library().world = world.address();
        both.player = vector(&mut chance, 20_000.0);
        both.theirs.place_player(both.player);
        for _ in 0..12 {
            let names = [
                &*format!(r"Effects\ImpactBallistic{}01.nif", pick(&mut chance, &EFFECTS)),
                pick(&mut chance, &MATERIALS),
                "",
            ];
            let force = *pick(&mut chance, &[0.0, 0.9, 1.0, 2.5, 6.0, 17.0, -3.0]);
            let mark = *pick(&mut chance, &[0.0, 12.0, 20.0, 20.5, 30.0, 31.0, 64.0]);
            // Some are too far from the player.
            let place = both.player + direction(&mut chance) * chance.between(0.0, 4300.0);
            let normal = direction(&mut chance);
            both.theirs.hit(names, force, mark, place, normal);
            if let Some(hit) = Hit::by_projectile(names, force, mark, place, normal, false) {
                both.ours.hit(hit);
            }
        }
        // What is behind a surface is at any place, and faces anywhere.
        let answers: Vec<_> = (0..300)
            .map(|_| (chance.below(3) == 0).then(|| (chance.between(0.05, 0.99), direction(&mut chance))))
            .collect();
        library().answers = answers.iter().rev().copied().collect();
        let first = both.theirs.instances().len();
        let rays = both.frame(1.0 / 60.0, &answers);
        both.theirs.add_all();
        let theirs = std::mem::take(&mut library().rays);
        assert_eq!(rays.len(), theirs.len());
        for (&(from, to), &(their_from, their_to, filter, layers)) in rays.iter().zip(&theirs) {
            assert_eq!((from, to), (their_from, their_to));
            let sought = ray(from, to).sought;
            assert_eq!(
                (u32::from(sought.filter.group) << 16 | u32::from(sought.filter.layer), sought.layers),
                (filter, Some(layers))
            );
        }
        turned += answers[..rays.len()].iter().flatten().count();
        made += both.compare_from(first);
    }
    println!("{made} pieces, {turned} of them behind something");
    assert!(made > 900 && turned > 300);
}
