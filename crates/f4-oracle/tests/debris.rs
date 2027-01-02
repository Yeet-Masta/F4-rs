//! Debris that flies off walls: who makes it, how fast it is, what it falls on and when it goes, compared with the game.
//!
//! The game's own code runs, with [stand-ins](original::Library) for Nvidia's library. How pieces move from there on is
//! ours, and tested beside it in `f4_physics`.

#[path = "debris/original.rs"]
mod original;
#[path = "debris/world.rs"]
mod world;

use std::collections::{HashMap, HashSet};

use f4_core::{
    maths::{Plane, Transform},
    random::Random,
};
use f4_formats::{
    archive::{Archive, Entry},
    nif::{Block, Nif},
};
use f4_gameplay::debris::{
    Clock, Debris, Explosion, ExtraKind, Hit, Kind, List, Model, Moment, Near, Obstruction, Preferences, RULES, Shapes,
    Shot, Surroundings, ray,
};
use f4_oracle::{
    data,
    game::{Game, game},
};
use f4_physics::{
    Bounds, Filter, METER, Polyhedron, Shape,
    debris::{Form, Obstacle, PieceKey, State},
    shape::{Heights, Part},
};
use f4_scene::collision;
use glam::{Mat3, Quat, Vec2, Vec3};

use original::{Given, Original, Solid, library};
use world::{Bodies, Originals};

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
    creature, Sentry, 4660, DT_METAL, 1, 2, 1, 4\n\
    CREATURE, Ghoul, 0, DT_UNKNOWN, 1, 1, 1, 1\n";

/// A thin strip that gets as many balls as the stand-in for the library gives a piece: one for each letter of its path.
fn load(path: &str) -> Option<Model> {
    let list = List::read(LIST);
    let piece = list.pieces.iter().find(|piece| piece.model == path)?;
    let apart = 0.05 * METER * 0.75 * piece.spacing / piece.scale.abs();
    let (long, wide) = (path.len() as f32 * apart * 0.999, 0.01);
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

/// The usual settings, but for this quality, which the game gets, too.
fn preferences(game: &Game, quality: i32) -> Preferences {
    let usual = game.settings(0);
    // SAFETY: a number that nothing else uses now.
    unsafe { *game.global::<i32>(original::at::QUALITY) = quality };
    Preferences { is_on: true, quality, ..usual }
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
                    // The clock of the tests stands still.
                    let picture = Kind::picture_name(names[0], names[1], names[2], 0);
                    assert_eq!(picture, original.picture_of_hit(names));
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
    assert_eq!((list.pieces.len(), list.explosions.len(), list.creatures.len()), (9, 2, 3));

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
        Self::with_quality(game, seed, Preferences::default().quality)
    }

    fn with_quality(game: &'a mut Game, seed: u32, quality: i32) -> Self {
        let usual = preferences(game, quality);
        let mut theirs = Original::new(game);
        theirs.read_list(LIST);
        let mut ours = Debris::new(usual, List::read(LIST), load);
        // Here the limit of the game counts, however slow the computer is.
        ours.limit_time(f32::MAX);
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
        let ours: Vec<(PieceKey, usize, State)> = self.ours.states().collect();
        let theirs = self.theirs.instances();
        assert_eq!(ours.len(), theirs.len());
        for ((_, design, state), piece) in ours.iter().zip(&theirs).skip(first) {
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
        let has_walls = seed % 2 == 0;
        both.player = vector(&mut chance, if has_walls { 1000.0 } else { 20_000.0 });
        both.theirs.place_player(both.player);
        for _ in 0..12 {
            let names = [
                &*format!(r"Effects\ImpactBallistic{}01.nif", pick(&mut chance, &EFFECTS)),
                pick(&mut chance, &MATERIALS),
                "",
            ];
            let force = *pick(&mut chance, &[0.0, 0.9, 1.0, 2.5, 6.0, 17.0, -3.0]);
            let mark = *pick(&mut chance, &[0.0, 12.0, 20.0, 20.5, 30.0, 31.0, 64.0]);
            // Some are too far from the player. Where walls are near, the game forgets the place of the hit, which only
            // makes no difference at the origin.
            let place = both.player + direction(&mut chance) * chance.between(0.0, 4300.0);
            let place = if has_walls { Vec3::ZERO } else { place };
            let normal = direction(&mut chance);
            both.theirs.hit(names, force, mark, place, normal);
            if let Some(hit) = Hit::by_projectile(names, force, mark, place, normal, false) {
                both.ours.hit(hit);
            }
        }
        // What is behind a surface is at any place, and faces anywhere.
        let answers: Vec<_> = (0..300)
            .map(|_| (has_walls && chance.below(3) != 0).then(|| (chance.between(0.05, 0.99), direction(&mut chance))))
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

#[test]
#[ignore = "needs the game"]
fn explosions_and_shots_make_the_same_pieces() {
    const LIFT: f32 = 0.5;
    /// The explosion of a fusion core, which the game knows by its number.
    const FUSION_CORE: u32 = 0x49193;
    let mut game = game();
    let mut chance = Random::new(3);
    let (mut made, mut pushes) = (0, 0);
    for seed in 1..60 {
        let mut both = Both::new(&mut game, seed);
        for _ in 0..3 {
            let weapon = *pick(&mut chance, &[Some("Fat Man"), Some("fat,man"), Some("Pipe Gun"), None]);
            let form = *pick(&mut chance, &[FUSION_CORE, 0x1234]);
            let force = *pick(&mut chance, &[0.0, 30.0, 500.0, -1.0]);
            let (place, radius) = (vector(&mut chance, 2000.0), chance.between(50.0, 900.0));
            both.theirs.explode(weapon, form, place, radius, force, LIFT);
            let weapon = Explosion::weapon_of(weapon, form == FUSION_CORE).to_owned();
            both.ours.explode(Explosion { weapon, place, radius, force, lift: LIFT });
        }
        for _ in 0..2 {
            let class = *pick(&mut chance, &["Mole Rat", "molerat", "Mirelurk Queen", "Ghoul", "Sentry"]);
            let projectile = *pick(&mut chance, &[4660, 77]);
            let (heading, pitch) = (chance.between(-3.0, 3.0), chance.between(-1.5, 1.5));
            let (place, speed) = (vector(&mut chance, 2500.0), chance.between(100.0, 900.0));
            both.theirs.shoot(class, projectile, speed, place, [heading, -pitch]);
            let velocity = Shot::velocity(heading, pitch, speed);
            both.ours.shoot(Shot { class: class.to_owned(), projectile, place, velocity });
        }
        both.frame(1.0 / 60.0, &[]);
        both.theirs.add_all();
        made += both.compare_from(0);

        both.theirs.step(1.0 / 60.0, false);
        let fields = std::mem::take(&mut library().fields);
        let ours = both.ours.pushes();
        assert_eq!(ours.len(), fields.len());
        for (push, field) in ours.iter().zip(&fields) {
            assert_eq!(
                (push.center.to_array(), push.radius, push.speeds),
                (field.position, field.radius, field.strengths)
            );
            // An impulse, which gets weaker up to the border.
            assert_eq!(([0.0, 0.0, push.lift], 1, true), (field.bias, field.mode, field.is_linear));
        }
        pushes += fields.len();
        // Each explosion pushes once.
        both.theirs.step(1.0 / 60.0, false);
        assert!(library().fields.is_empty());
    }
    println!("{made} pieces, {pushes} explosions");
    assert!(made > 200 && pushes > 50);
}

#[test]
#[ignore = "needs the game"]
fn debris_goes_when_it_does_in_the_game() {
    let mut game = game();
    let mut chance = Random::new(8);
    let (mut most, mut gone) = (0, 0);
    let any: &[f32] = &[1.0 / 60.0, 1.0 / 30.0, 0.05, 0.011];
    // While the player stands still, pieces get old, in the last round to the very frame in which their time is up.
    for (seed, way, lengths) in [(1, 60.0, any), (2, 60.0, any), (3, 60.0, any), (4, 0.0, any), (5, 0.0, &[1.0 / 64.0])]
    {
        // On low there is less debris.
        let mut both = Both::with_quality(&mut game, seed, 0);
        for frame in 0..400 {
            let seconds = *pick(&mut chance, lengths);
            both.player += vector(&mut chance, way);
            both.theirs.place_player(both.player);
            let hits = if way > 0.0 { chance.below(4) } else { u32::from(chance.below(20) == 0) };
            for _ in 0..hits {
                let of = if way > 0.0 { "Stone" } else { "Metal" };
                let names = [&*format!(r"Effects\ImpactBallistic{of}01.nif"), "", ""];
                let place = both.player + direction(&mut chance) * chance.between(0.0, 2050.0);
                both.theirs.hit(names, 20.0, 0.0, place, Vec3::Z);
                both.ours.hit(Hit::by_projectile(names, 20.0, 0.0, place, Vec3::Z, false).unwrap());
            }
            let old: Vec<_> = both.ours.states().map(|(key, ..)| key).collect();
            let their_old: Vec<_> = both.theirs.instances().iter().map(|piece| piece.group).collect();
            both.frame(seconds, &[]);
            let now: HashMap<_, _> = both.ours.states().map(|(key, _, state)| (key, state.pose)).collect();
            // Ours have moved already. The game gets their places, and decides by the old ones what goes.
            let place = |key| now.get(key).map_or((Vec3::NAN, Quat::IDENTITY), |pose| (pose.position, pose.rotation));
            let seconds = both.theirs.begin(seconds);
            both.theirs.update(seconds, &old.iter().map(place).collect::<Vec<_>>());
            let stays = old.iter().zip(&their_old).filter(|(key, _)| now.contains_key(key)).map(|(_, &group)| group);
            let theirs: Vec<_> = both.theirs.instances().iter().map(|piece| piece.group).collect();
            assert_eq!(stays.collect::<Vec<_>>(), theirs, "frame {frame}");
            gone += old.len() - theirs.len();

            both.theirs.add_all();
            let theirs = both.theirs.instances();
            assert_eq!(both.ours.states().count(), theirs.len(), "frame {frame}");
            for ((_, _, state), piece) in both.ours.states().zip(&theirs) {
                // What hardly moves stays where it is seen in the game, up to five thousandths of a unit in each frame.
                assert_close(state.pose.position, Vec3::from_array(piece.position), 0.1, "place");
            }
            most = most.max(both.theirs.balls());
        }
    }
    println!("{gone} pieces went, and there were up to {most} balls");
    assert!(gone > 1000 && most > 5_000);
}

#[test]
#[ignore = "needs the game"]
fn steps_come_when_they_do_in_the_game() {
    let mut game = game();
    let mut chance = Random::new(21);
    let mut original = Original::new(&mut game);
    original.read_list(LIST);
    for _ in 0..3 {
        original.hit([r"Effects\ImpactBallisticMetal01.nif", "", ""], 1.0, 0.0, Vec3::ZERO, Vec3::Z);
    }
    original.add_all();
    original.place_player(Vec3::ZERO);
    library().moves_pieces = true;
    let mut clock = Clock::default();
    let (mut steps, mut between) = (0, 0);
    let mut last: Vec<_> = original.instances().iter().map(|piece| Vec3::from_array(piece.position)).collect();
    let mut before = last.clone();
    for round in 0..40 {
        let usual = *pick(&mut chance, &[0.002, 0.004, 0.0069, 0.0099, 0.0101, 0.016, 0.05]);
        for frame in 0..60 {
            let seconds = usual * chance.between(0.8, 1.2);
            // In between there are more frames than it remembers.
            let is_new = frame == 0 && round % 5 == 0;
            if is_new {
                clock.forget();
            }
            let tick = clock.tick(seconds);
            original.step(seconds, is_new);
            let taken = library().steps[steps..].to_vec();
            let steps_now = taken.len();
            steps += steps_now;
            assert_eq!(tick.step.as_slice(), taken, "frame {frame} of round {round}");
            let shown = original.shown();
            if steps_now > 0 {
                before.clone_from(&last);
            }
            for (index, &(place, _)) in shown.iter().enumerate() {
                let after = original::place_after(index, steps).0;
                let ours = tick.part.map_or(after, |part| before[index].lerp(after, part));
                assert_close(ours, place, steps as f32 * 0.01, "place between two steps");
            }
            between += u32::from(tick.part.is_some());
            last = shown.iter().map(|(place, _)| *place).collect();
            // The game goes on from where it shows pieces, and ours from where they are.
            original.update(0.0, &shown);
        }
    }
    println!("{steps} steps, and {between} frames between two of them");
    assert!(steps > 1000 && between > 800);
}

#[test]
#[ignore = "needs the game"]
fn numbers_of_the_solver_match() {
    let mut game = game();
    for quality in [-1, 0, 1, 2, 9] {
        let limits = preferences(&game, quality).limits();
        drop(Original::new(&mut game));
        let parameters = library().parameters.clone();
        let size = library().size;
        assert_eq!(limits.1, size[0] as usize);

        let gravity = Vec3::new(parameters[1], parameters[2], parameters[3]);
        assert_eq!(gravity, RULES.gravity);
        // `mRadius`, `mSolidRestDistance` and `mCollisionDistance`.
        assert_eq!(
            [parameters[4], parameters[5], parameters[44]],
            [RULES.radius * 2.0, RULES.radius * 2.0, RULES.radius]
        );
        // `mDynamicFriction`, `mStaticFriction`, `mParticleFriction` and `mRestitution`.
        let [holds, slides] = RULES.friction;
        assert_eq!(parameters[7..11], [slides, holds, RULES.friction_between, RULES.bounce]);
        // `mAdhesion`, which ours does not have, `mSleepThreshold` and `mMaxSpeed`.
        assert_eq!(parameters[11..14], [0.0, RULES.rest_speed, RULES.top_speed]);
        assert_eq!(parameters[16], RULES.damping);
    }
}

#[test]
#[ignore = "needs the game and its meshes"]
fn models_have_the_same_triangles() {
    let archive = Archive::open(data::folder().join("Fallout4 - Nvflex.ba2")).unwrap();
    let mut game = game();
    let mut original = Original::new(&mut game);
    let mut chance = Random::new(12);
    let (mut models, mut moved) = (0, 0);
    for entry in archive.entries() {
        let path = data::path_of(entry).to_ascii_lowercase();
        if !path.contains("debris") || !path.ends_with(".nif") {
            continue;
        }
        let file = archive.read(entry).unwrap();
        let mesh = Nif::read(&file).unwrap();
        let shapes: Vec<_> = mesh.blocks.iter().filter_map(Block::shape).collect();
        library().shapes = shapes.iter().map(|it| (it.vertices.clone(), it.triangles.clone())).collect();
        library().next_shape = 0;
        let root = original.game.load_scene(file, |class| matches!(class, "NiNode" | "BSFadeNode" | "BSTriShape"));
        // The game only takes shapes that the graphics card has, and asks that for how their corners are laid out.
        for object in root.all().into_iter().filter(|object| object.is("BSTriShape")) {
            const ON_THE_CARD: usize = 0x148;
            const LAYOUT: usize = 0x150;
            // SAFETY: a `BSTriShape` has an address and a number here.
            unsafe {
                let layout = object.get::<u64>(LAYOUT);
                object.set(ON_THE_CARD, std::ptr::from_ref(Box::leak(Box::new([layout; 4]))));
            }
        }
        let (scale, spacing) = (chance.between(0.5, 2.0), chance.between(0.5, 2.0));
        let (points, triangles, apart) = original.form(root.address(), scale, spacing).unwrap();
        let model = Model::of(&mesh);
        assert_eq!(model.triangles.len(), triangles.len(), "{path}");
        for (ours, theirs) in model.triangles.iter().zip(&triangles) {
            assert_eq!(*ours, theirs.map(|corner| corner as u32), "{path}");
        }
        // The game forgets that a shape can be moved and turned in its mesh, so that only its form is the same then.
        let is_moved = mesh
            .blocks
            .iter()
            .filter(|block| block.shape().is_some())
            .any(|block| block.placed().is_some_and(|placed| placed.transform != Transform::IDENTITY));
        for (ours, theirs) in model.points.iter().zip(&points) {
            if is_moved {
                let [own, other] = [ours.distance(model.points[0]) * scale, theirs.distance(points[0])];
                assert!((own - other).abs() < 1e-3 * (1.0 + other), "{path}: {own} and {other}");
            } else {
                assert_close(*ours * scale, *theirs, 1e-4, &path);
            }
        }
        moved += u32::from(is_moved);
        assert!((apart - 0.05 * METER * 0.75 * spacing).abs() < 1e-5);
        models += 1;
    }
    println!("{models} models, {moved} of them with moved shapes");
    assert!(models >= 15);
}

#[test]
#[ignore = "needs the game"]
fn ground_has_the_same_triangles() {
    /// How far apart neighbors are in the world.
    const SPACING: Vec2 = Vec2::new(128.0, 96.0);
    let mut game = game();
    let mut original = Original::new(&mut game);
    let mut chance = Random::new(2);
    let (width, rows) = (7, 5);
    let mut raw: Vec<u16> = (0..width * rows).map(|_| chance.below(900) as u16).collect();
    let height = 8.0;
    // In the shape, the ground stands upright: the first axis is from west to east, the second up, and the third north.
    let steps = [SPACING.y / METER, height / METER, SPACING.x / METER];
    let theirs = original.ground(width, &mut raw, steps);
    let heights = Heights {
        width: width as u32,
        spacing: SPACING,
        materials: Vec::new(),
        heights: raw.iter().map(|&raw| f32::from(raw) * height).collect(),
        materials: Vec::new(),
    };
    let solids = f4_gameplay::debris::solids(&Shape::Heights(heights), 1.0);
    let [solid] = &solids[..] else { panic!("one surface") };
    let Form::Surface { surface, .. } = &solid.form else { panic!("a surface") };
    assert_eq!(surface.triangles().len(), theirs.len());
    assert_eq!(theirs.len(), (width - 1) * (rows - 1) * 2);
    let upright = |corner: Vec3| Vec3::new(corner.x, corner.z, corner.y);
    for ours in surface.triangles() {
        let is_same = |theirs: &[Vec3; 3]| {
            ours.iter().all(|own| theirs.iter().any(|corner| upright(*corner).distance(*own) < 0.01))
        };
        assert!(theirs.iter().any(is_same), "{ours:?}");
    }
}

/// How many solids of each form were the same.
#[derive(Debug, Default)]
struct Found {
    balls: u32,
    balls_elsewhere: u32,
    capsules: u32,
    boxes: u32,
    solids: u32,
    solids_of_triangles: u32,
    blurred: u32,
    wafers: u32,
    meshes: u32,
    triangles: u32,
    sheets: u32,
    thin: u32,
    sized: u32,
}

impl Found {
    /// Compares a solid with what the library gets from the game.
    fn compare(&mut self, ours: &Obstacle, theirs: &Given, shape: &Shape) {
        // Havok's rotations have errors in the last digits, and the world is up to some thousand units large.
        const NEAR: f32 = 0.05;
        // The game makes the rotation of a part that has another size from axes that are as long as its size, so that it is
        // a wrong one. Such parts are only compared in their own space.
        let rotation = if has_sized_parts(shape) { ours.pose.rotation } else { theirs.rotation };
        let turn = |vector: Vec3| rotation * vector;
        assert_eq!(theirs.last, (theirs.position, theirs.rotation));
        // Around the triangles of a mesh, the game has the box of its solids, too.
        let is_surface = matches!(ours.form, Form::Surface { .. });
        if ours.pose.position.distance(theirs.position) < NEAR && !has_sized_parts(shape) && !is_surface {
            // Ours may be larger, but debris would fall through what is outside of its box.
            let ([min, max], own) = (theirs.bounds, ours.bounds.grown(near(ours, theirs)));
            assert!(
                own.min.cmple(min).all() && own.max.cmpge(max).all(),
                "{own:?} is not around {min} to {max}: {ours:?}"
            );
        }
        match (&ours.form, &theirs.form) {
            (Form::Ball { radius }, Solid::Ball(their_radius)) => {
                assert!((radius - their_radius).abs() < 1e-3);
                let is_same = ours.pose.position.distance(theirs.position) < NEAR;
                // The game leaves out where the center of a ball is in its body.
                let Shape::Sphere { center, .. } = shape else { return self.balls += u32::from(is_same) };
                assert!(is_same || center.length() > NEAR);
                *if is_same { &mut self.balls } else { &mut self.balls_elsewhere } += 1;
            }
            (Form::Capsule { half_length, radius }, Solid::Capsule(their_radius, their_half)) => {
                // Of a part that is stretched along one axis, the game takes that of x for all.
                let exact = if has_sized_parts(shape) { 0.05 } else { 1e-3 };
                let is_same = |ours: f32, theirs: f32| (ours - theirs).abs() <= 1e-3 + theirs * exact;
                // Havok takes a hundredth off the radius of a capsule when it makes one, as it does for those in meshes.
                // Those with a shape of their own are stored without it.
                let of_mesh = if matches!(shape, Shape::Mesh(_)) { 0.99 } else { 1.0 };
                assert!(
                    is_same(*radius * of_mesh, *their_radius) && is_same(*half_length, *their_half),
                    "{ours:?} and {theirs:?}"
                );
                assert_close(ours.pose.position, theirs.position, NEAR, "capsule");
                let along = (ours.pose.rotation * Vec3::X).dot(turn(Vec3::X)).abs();
                assert!(along > 0.9999 || *half_length < 0.01, "{along}");
                self.capsules += 1;
            }
            (Form::Solid(sides), Solid::Planes(their_sides)) => {
                assert_close(ours.pose.position, theirs.position, NEAR, "solid");
                let back = ours.pose.rotation.inverse();
                let their_sides: Vec<_> =
                    their_sides.iter().map(|side| Plane { normal: back * turn(side.normal), ..*side }).collect();
                if !is_same_solid(sides, &their_sides) {
                    // Of wedges that are sharp like a needle, the last digits decide where they end.
                    self.blurred += 1;
                    return;
                }
                self.solids += 1;
            }
            (Form::Capsule { half_length, radius }, Solid::Planes(their_sides)) => {
                // Of a capsule that is stretched, the game takes the box around it.
                assert!(matches!(shape, Shape::Capsule { .. }));
                for end in [-half_length, *half_length] {
                    let end = ours.pose.position + ours.pose.rotation * Vec3::X * end;
                    let end = rotation.inverse() * (end - theirs.position);
                    let depth = their_sides.iter().map(|side| -side.distance_to(end)).fold(f32::INFINITY, f32::min);
                    assert!((depth - radius).abs() < radius * 0.02 + NEAR, "{depth} and {radius}");
                }
                self.boxes += 1;
            }
            (Form::Surface { surface, scale }, Solid::Mesh(mesh, their_scale)) => {
                assert_eq!(scale, their_scale);
                assert_close(ours.pose.position, theirs.position, NEAR, "mesh");
                // Of two triangles that the file has as one piece, the game mostly takes the second one twice.
                let (center, own_box) = (ours.pose.position, ours.bounds);
                let bits = |corners: &[Vec3; 3]| corners.map(|corner| corner.to_array().map(f32::to_bits));
                let mut seen = HashSet::new();
                let theirs: Vec<_> = library().meshes[mesh]
                    .iter()
                    .filter(|corners| seen.insert(bits(corners)))
                    .map(|corners| corners.map(|corner| theirs.position + turn(corner * their_scale)))
                    .collect();
                let mut seen = HashSet::new();
                let ours: Vec<_> = surface
                    .triangles()
                    .filter(|corners| seen.insert(bits(corners)))
                    .map(|corners| corners.map(|corner| ours.pose.position + ours.pose.rotation * corner * *scale))
                    .collect();
                let own_box = own_box.grown(0.01 + center.length() * 1e-6);
                assert!(ours.iter().flatten().all(|&corner| own_box.touches(&Bounds::around([corner]))));
                self.compare_triangles(&ours, &theirs, matches!(shape, Shape::Mesh(_) | Shape::Compound(_)), center);
            }
            (Form::Solid(sides), Solid::Mesh(mesh, their_scale)) => {
                // A solid with a size of its own becomes triangles in the game, but it takes the first side for each of them.
                assert!(has_sized_parts(shape));
                assert_close(ours.pose.position, theirs.position, NEAR, "solid of triangles");
                let triangles = library().meshes[mesh].clone();
                // They are on a side of ours, or below it by the radius, which the game does not add everywhere.
                let radius = widest_radius(shape);
                for corner in triangles.iter().flatten() {
                    let out = sides.iter().map(|side| side.distance_to(*corner * *their_scale));
                    let out = out.fold(f32::NEG_INFINITY, f32::max);
                    assert!(
                        out < NEAR && out > -radius - NEAR,
                        "{corner} is {out} outside of {sides:?}, radius {radius}"
                    );
                }
                self.solids_of_triangles += 1;
            }
            (ours, theirs) => panic!("{ours:?} here and {theirs:?} in the game"),
        }
    }

    /// Checks that everything that the game hands over for a shape with thin parts is also there in ours.
    fn compare_thin(&mut self, ours: &[Obstacle], theirs: &[Given]) {
        const NEAR: f32 = 0.1;
        let distance = |point: Vec3| -> f32 {
            let to = |own: &Obstacle| {
                let point = own.pose.rotation.inverse() * (point - own.pose.position);
                match &own.form {
                    Form::Ball { radius } => point.length() - radius,
                    Form::Capsule { half_length, radius } => {
                        point.distance(Vec3::X * point.x.clamp(-half_length, *half_length)) - radius
                    }
                    Form::Solid(sides) => {
                        sides.iter().map(|side| side.distance_to(point)).fold(f32::NEG_INFINITY, f32::max)
                    }
                    Form::Surface { surface, scale } => surface
                        .triangles()
                        .flatten()
                        .map(|corner| (corner * *scale).distance(point))
                        .fold(f32::INFINITY, f32::min),
                }
            };
            let here = Bounds::around([point]).grown(NEAR);
            ours.iter().filter(|own| own.bounds.touches(&here)).map(to).fold(f32::INFINITY, f32::min)
        };
        for given in theirs {
            let place = |point: Vec3| given.position + given.rotation * point;
            match &given.form {
                // The game leaves out where the center of a ball is, so that only its size can be found again.
                Solid::Ball(their_radius) => {
                    let is_same = |own: &Obstacle| matches!(own.form, Form::Ball { radius } if (radius - their_radius).abs() < 1e-3);
                    assert!(ours.iter().any(is_same), "no ball is as large as {given:?}");
                }
                Solid::Capsule(radius, half) => {
                    for end in [-half, *half] {
                        assert!(distance(place(Vec3::X * end)) < NEAR - radius, "a capsule stands out: {given:?}");
                    }
                }
                Solid::Planes(sides) => {
                    let is_same = |own: &&Obstacle| {
                        let Form::Solid(own_sides) = &own.form else { return false };
                        own.pose.position.distance(given.position) < NEAR && is_same_solid(own_sides, sides)
                    };
                    // Corners that are almost on a plane are a solid as thin as a wafer there, and a sheet with two sides here.
                    let is_sheet_in_it = |own: &Obstacle| {
                        let Form::Surface { surface, scale } = &own.form else { return false };
                        surface.triangles().flatten().all(|corner| {
                            let corner = own.pose.position + own.pose.rotation * corner * *scale;
                            let corner = given.rotation.inverse() * (corner - given.position);
                            sides.iter().all(|side| side.distance_to(corner) < NEAR)
                        })
                    };
                    if !ours.iter().any(|own| is_same(&own)) {
                        let is_wafer = ours.iter().any(is_sheet_in_it);
                        *if is_wafer { &mut self.wafers } else { &mut self.blurred } += 1;
                    }
                }
                Solid::Mesh(mesh, scale) => {
                    let triangles = library().meshes[mesh].clone();
                    let every = triangles.len() / 20 + 1;
                    for corner in triangles.iter().step_by(every).flatten() {
                        assert!(distance(place(*corner * *scale)) < NEAR, "a triangle stands out");
                    }
                }
            }
        }
    }

    fn compare_triangles(&mut self, ours: &[[Vec3; 3]], theirs: &[[Vec3; 3]], is_mesh: bool, center: Vec3) {
        let area = |triangles: &[[Vec3; 3]]| -> Vec3 {
            triangles.iter().map(|[a, b, c]| (*b - *a).cross(*c - *a).abs() * 0.5).sum()
        };
        let (own_area, their_area) = (area(ours), area(theirs));
        assert!(own_area.distance(their_area) < 1e-3 * their_area.length() + 0.1, "{own_area} and {their_area}");
        let middle = |[a, b, c]: &[Vec3; 3]| (*a + *b + *c) / 3.0;
        // The game makes the rotation from a matrix with a root that is only known to 12 bits. Measured, that turns a mesh by
        // up to 0.0007 more or less, which moves what is far from its center.
        let near = |place: Vec3| 0.05 + place.distance(center) * 7.5e-4;
        if is_mesh {
            let wide = |[a, b, c]: &&[Vec3; 3]| (*b - *a).cross(*c - *a).length() > 1e-2;
            let (ours, theirs): (Vec<_>, Vec<_>) =
                (ours.iter().filter(wide).collect(), theirs.iter().filter(wide).collect());
            // Which triangles count as wide depends on the last digits of very narrow ones.
            assert!(ours.len().abs_diff(theirs.len()) <= 2 + ours.len() / 100, "{} and {}", ours.len(), theirs.len());
            if ours.len() == theirs.len() {
                for (ours, theirs) in ours.iter().zip(&theirs) {
                    assert_close(middle(ours), middle(theirs), near(middle(ours)), "triangle");
                }
                self.triangles += ours.len() as u32;
            }
            self.meshes += 1;
        } else {
            // A flat shape: other triangles can make up the same sides.
            for corner in theirs.iter().flatten() {
                let nearest = ours.iter().flatten().map(|own| own.distance(*corner)).fold(f32::INFINITY, f32::min);
                assert!(nearest < 0.05, "{nearest}");
            }
            self.sheets += 1;
        }
    }
}

/// How far a box can be off in the world.
///
/// The game makes rotations from matrices with a root that is only known to 12 bits. Measured, that turns things by up to
/// 0.0007 more or less, which moves what is far from their center.
fn near(ours: &Obstacle, theirs: &Given) -> f32 {
    let [min, max] = theirs.bounds;
    0.05 + (max - ours.pose.position).abs().max((min - ours.pose.position).abs()).length() * 7.5e-4
}

/// Whether a shape has solids that are known by their points only, and are flat or nearly so.
///
/// The game turns these into triangles on both sides and capsules along the edges. Ours do that only if they have no
/// thickness at all, and are solid otherwise.
fn has_thin_parts(shape: &Shape) -> bool {
    /// How many times longer than thick a shape is that the game takes for flat.
    const THIN: f32 = 42.0;
    /// What is not thicker than this is flat, too, however it is turned.
    const FLAT: f32 = 0.2;
    match shape {
        Shape::Convex { points, sides, .. } if sides.is_empty() => {
            let size = Bounds::around(points.iter().copied());
            let size = size.max - size.min;
            let thickness = Polyhedron::around(points).map_or(0.0, |hull| {
                let low = |side: &Plane| points.iter().map(|&point| side.distance_to(point)).fold(0.0, f32::min);
                hull.sides().map(|side| -low(&side)).fold(f32::INFINITY, f32::min)
            });
            size.max_element() >= size.min_element() * THIN || thickness < FLAT
        }
        Shape::Mesh(mesh) => mesh.solids.iter().any(|part| has_thin_parts(&part.shape)),
        Shape::Compound(parts) => parts.iter().any(|part| has_thin_parts(&part.shape)),
        Shape::Convex { .. } | Shape::Sphere { .. } | Shape::Capsule { .. } | Shape::Heights(_) => false,
    }
}

/// The largest radius that solids of a compound have around their points.
fn widest_radius(shape: &Shape) -> f32 {
    let Shape::Compound(parts) = shape else { return 0.0 };
    let radius = |part: &Part| match &*part.shape {
        Shape::Convex { radius, .. } => radius * part.place.scale,
        _ => 0.0,
    };
    parts.iter().map(radius).fold(0.0, f32::max)
}

/// Whether a shape is made of parts with a size of their own.
fn has_sized_parts(shape: &Shape) -> bool {
    let Shape::Compound(parts) = shape else { return false };
    parts.iter().any(|part| (part.place.scale - 1.0).abs() > 1e-3)
}

/// Whether what is behind some planes is the same. Havok joins sides that are almost one in another order, so that not every
/// side has to be there.
fn is_same_solid(ours: &[Plane], theirs: &[Plane]) -> bool {
    /// How far a solid reaches from a place in it.
    fn reach(sides: &[Plane], from: Vec3, way: Vec3) -> f32 {
        let to = |side: &Plane| -side.distance_to(from) / side.normal.dot(way);
        sides.iter().filter(|side| side.normal.dot(way) > 1e-4).map(to).fold(f32::INFINITY, f32::min)
    }
    // A place deep in it, found by going away from the nearest side in ever smaller steps.
    let mut inside = Vec3::ZERO;
    for step in 0..400 {
        let farthest = theirs.iter().max_by(|a, b| a.distance_to(inside).total_cmp(&b.distance_to(inside))).unwrap();
        let least = farthest.distance_to(inside).max(0.0);
        inside -= farthest.normal * (least + 20.0 * 0.97_f32.powi(step));
    }
    let mut random = Random::new(1);
    // Along thin solids, a side that looks a bit elsewhere makes a large difference.
    let mut others = 0;
    (0..60).all(|_| {
        let way = direction(&mut random);
        let [ours, theirs] = [ours, theirs].map(|sides| reach(sides, inside, way));
        let apart = (ours - theirs).abs();
        others += u32::from(apart > 0.1 + 0.02 * theirs.abs());
        others <= 3 && apart < 2.5 + 0.1 * theirs.abs()
    })
}

/// Calls `each` for the collision of a part of all meshes: every so many, without the first ones.
fn each_collision(every: usize, skipped: usize, mut each: impl FnMut(&str, &[u8])) {
    for name in ["Fallout4 - Meshes.ba2", "Fallout4 - MeshesExtra.ba2"] {
        let archive = Archive::open(data::folder().join(name)).unwrap();
        let is_mesh = |entry: &&Entry| data::path_of(entry).to_ascii_lowercase().ends_with(".nif");
        for entry in archive.entries().iter().filter(is_mesh).skip(skipped).step_by(every) {
            // Some are of newer versions, which the game does not read either.
            let Ok(mesh) = Nif::read(&archive.read(entry).unwrap()) else { continue };
            for block in &mesh.blocks {
                if let Block::BhkPhysicsSystem(system) = block {
                    each(data::path_of(entry), &system.data);
                }
            }
        }
    }
}

#[test]
#[ignore = "needs the game and its meshes"]
fn debris_gets_the_same_solids() {
    /// How many meshes are in one world.
    const TOGETHER: usize = 8;
    // The game never frees what it reads, so that all meshes are too many for one process. With a number from 0 to 47, this
    // takes one of 48 parts of them.
    let part = std::env::var("F4_ALL_DEBRIS").ok().map(|part| part.parse().expect("a number from 0 to 47"));
    let (every, skipped) = part.map_or((197, 5), |part: usize| (48, part));
    let mut files = Vec::new();
    each_collision(every, skipped, |_, data| files.push(data.to_vec()));

    let mut game = game();
    let mut chance = Random::new(4);
    let mut found = Found::default();
    let (mut taken, mut left) = (0, 0);
    for files in files.chunks(TOGETHER) {
        let mut original = Original::new(&mut game);
        let mut theirs = Originals::new(original.game);
        let (mut ours, mut our_world) = (Bodies::default(), world::empty());
        let mut numbers = Vec::new();
        for file in files {
            let system = collision::system(file).unwrap();
            let rotation = Mat3::from_quat(Quat::from_scaled_axis(vector(&mut chance, 2.0)));
            let place = Transform { rotation, translation: vector(&mut chance, 1500.0), scale: 1.0 };
            let added = theirs.add(file, &place);
            let filters: Vec<_> = added
                .iter()
                .map(|&number| {
                    // Mostly walls.
                    let layer = if chance.below(3) == 0 { chance.below(64) as u8 } else { 1 };
                    let filter = Filter { layer, is_off: chance.below(20) == 0, ..Filter::default() };
                    theirs.set_filter(number, filter);
                    (theirs.place(number), filter, chance.below(20) == 0)
                })
                .collect();
            let triggers = added.iter().zip(&filters).filter(|(_, (.., is_trigger))| *is_trigger);
            library().triggers.extend(triggers.map(|(&number, _)| number));
            ours.add(&mut our_world, &system, |index| filters[index]);
            numbers.extend(added);
        }
        library().world = theirs.address();
        let bounds = world::around(vector(&mut chance, 500.0), chance.between(500.0, 2500.0));
        original.set_bounds(bounds.min, bounds.max);
        let given: HashMap<_, _> = original.collect_solids().into_iter().collect();

        let mut obstacles: HashMap<usize, Vec<Obstacle>> = HashMap::new();
        let indices = ours.indices();
        for obstacle in Shapes::default().obstacles(&ours, &[bounds]) {
            obstacles.entry(indices[&obstacle.id.thing]).or_default().push(obstacle);
        }
        for (index, number) in numbers.iter().enumerate() {
            let (own, theirs) = (obstacles.get(&index), given.get(number));
            let (Some(own), Some(theirs)) = (own, theirs) else {
                let has_solids = own.is_some_and(|own| !own.is_empty());
                assert!(!has_solids, "the game does not have body {index}: {:?}", ours.shape(index));
                // The game's boxes are larger than ours, and on a grid.
                let is_here = theirs.is_some_and(|theirs| !theirs.is_empty()) && ours.bounds(index).touches(&bounds);
                // A stretched solid that one can see through stops debris there, and here no such solid does.
                let is_pane = ours.filter(index).layer == 3 && matches!(ours.shape(index), Shape::Convex { .. });
                assert!(
                    !is_here || is_pane,
                    "only the game has body {index}, {:?}: {:?}",
                    ours.filter(index),
                    ours.shape(index)
                );
                left += 1;
                continue;
            };
            taken += 1;
            let shape = ours.shape(index);
            if has_thin_parts(shape) {
                found.compare_thin(own, theirs);
                found.thin += 1;
                continue;
            }
            found.sized += u32::from(has_sized_parts(shape));
            assert_eq!(own.len(), theirs.len(), "{shape:?}");
            for (own, theirs) in own.iter().zip(theirs) {
                found.compare(own, theirs, shape);
            }
        }
    }
    println!("{taken} bodies, and {left} that do not count: {found:?}");
    assert!(found.blurred * 200 <= found.solids, "too many solids are others");
    assert!(taken > 300 && found.meshes > 100 && found.solids > 50);
}
