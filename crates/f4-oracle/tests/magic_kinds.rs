//! What each kind of magic effect does from its start to its end, against the game.
//!
//! The scenes of `casting.rs` mix all magic. Here each kind has its turn, with others beside it.

#[path = "casting"]
mod casting {
    #[expect(dead_code, reason = "nobody casts here, effects hit at once")]
    pub mod casters;
    mod made;
    #[expect(dead_code, reason = "this test needs a part of it")]
    pub mod original;
    #[expect(dead_code, reason = "this test needs a part of it")]
    pub mod scene;
    pub mod stage;
}
#[path = "magic_kinds/body.rs"]
mod body;
#[path = "actor_values/buffer.rs"]
mod buffer;
#[path = "magic/made_up.rs"]
mod made_up;
#[path = "magic_kinds/memory.rs"]
mod memory;
#[path = "magic_kinds/signals.rs"]
mod signals;
#[path = "magic_kinds/theirs.rs"]
mod theirs;
#[path = "magic/world.rs"]
#[expect(dead_code, reason = "this test needs no texts")]
mod world;

use std::{
    collections::{BTreeMap, BTreeSet},
    ops::Range,
};

use casting::{
    casters, original,
    scene::{Scene, Theatre, act, address, change_person, has_no_value, hit_anyhow, magic, pick, works_without_player},
    stage::{self, Did},
};
use f4_core::random::Random;
use f4_forms::{FormId, magic::Archetype};
use f4_world::lock::Lock;
use world::World;

/// The numbers of the scenes that each kind gets: 20, or those from `F4_FIRST` on, as many as `F4_CASES` says.
fn scenes() -> Range<u32> {
    let number = |name| std::env::var(name).ok().and_then(|number| number.parse().ok());
    let first = number("F4_FIRST").unwrap_or(0);
    first..first + number("F4_CASES").unwrap_or(20)
}

/// How far effects of one kind came in all scenes.
#[derive(Clone, Copy, Debug, Default)]
struct Life {
    began: bool,
    went_on: bool,
    ended: bool,
}

impl Life {
    /// Looks at the effects of this kind that somebody had before something happened, and has after it.
    fn follow(&mut self, scene: &Scene<'_>, kind: Archetype, before: &[BTreeSet<FormId>]) -> Vec<BTreeSet<FormId>> {
        const STARTED: u32 = 1 << 16;
        let now = (0..scene.people.len()).map(|who| {
            let of_kind = |seen: &original::Seen| scene.archetype_of(seen.magic, seen.place) == kind;
            let seen = scene.before.get(who).into_iter().flatten();
            let started = seen.filter(|seen| of_kind(seen) && seen.marks & STARTED != 0);
            let mut magic = BTreeSet::new();
            for seen in started {
                self.began = true;
                self.went_on |= seen.numbers[0] > 0.5;
                magic.insert(seen.magic);
            }
            magic
        });
        let now: Vec<_> = now.collect();
        self.ended |= before.iter().zip(&now).any(|(before, now)| !before.is_subset(now));
        now
    }
}

/// Lets somebody live through a scene in which one effect hits people again and again.
fn live(scene: &mut Scene<'_>, kind: Archetype, effect: (FormId, usize), random: &mut Random, life: &mut Life) {
    let count = scene.people.len();
    let mut before = vec![BTreeSet::new(); count];
    // In a calm scene, little but time and what the effect itself hears of changes anything, so that it goes on.
    let is_calm = pick(random, &[false, true]);
    let player = scene.stage.player.unwrap_or(0);
    for _ in 0..80 {
        if scene.is_over {
            return;
        }
        let who = if is_calm { player } else { pick(random, &[0, 0, 1, 2]) };
        let what = match random.number() % 16 {
            what if is_calm => [0, 3, 3, 3, 3, 4, 4, 4, 4, 4, 9, 9, 9, 9, 12, 13][what as usize],
            what => what,
        };
        match what {
            0..3 => {
                let caster = pick(random, &[None, Some(0), Some(who), Some(2)]);
                hit_anyhow(scene, who, effect, caster, random);
            }
            4 if is_calm => scene.update(who, pick(random, &[1.0 / 60.0, 0.1, 0.25])),
            3..9 => scene.update(who, pick(random, &[1.0 / 60.0, 0.25, 1.0, 1.5, 7.0, 100.0])),
            9 | 10 => {
                if let signals @ [_, ..] = signals::of_kind(kind) {
                    signals::send(scene, pick(random, signals), who);
                }
            }
            11 => scene.save_and_load(who),
            12 => {
                change_person(scene, who, random);
                change_lock(scene, who, random);
            }
            _ => act(scene, random),
        }
        before = life.follow(scene, kind, &before);
    }
}

/// Magic that locks or opens something hits a door again and again.
///
/// The original never lets it, as it asks the wrong question: see `can_be_placed` in `theirs.rs`.
fn lock_and_open(scene: &mut Scene<'_>, effects: &[(FormId, usize)], random: &mut Random) -> [u32; 2] {
    /// A thing, which is never the player.
    const THING: usize = 1;
    let [mut locked, mut opened] = [0; 2];
    scene.change(|stage| stage.people[THING].is_thing = true);
    for _ in 0..60 {
        match random.number() % 8 {
            0..3 => hit_anyhow(scene, THING, pick(random, effects), pick(random, &[None, Some(0), Some(2)]), random),
            3..6 => scene.update(THING, pick(random, &[1.0 / 60.0, 0.25, 1.0])),
            6 => change_lock(scene, THING, random),
            _ => scene.save_and_load(THING),
        }
        let did = |what| {
            u32::from(scene.last.iter().any(|did| matches!(did, Did::Deed { what: other, .. } if *other == what)))
        };
        (locked, opened) = (locked + did("is locked"), opened + did("is unlocked"));
    }
    [locked, opened]
}

/// Changes the lock of something, and what came out of an explosion.
fn change_lock(scene: &mut Scene<'_>, who: usize, random: &mut Random) {
    let lock = Lock {
        level: pick(random, &[0, 25, 50, 90, 255]),
        key: None,
        flags: pick(random, &[0, Lock::IS_LOCKED, 2, 2 | Lock::IS_LOCKED, Lock::IS_LEVELED | Lock::IS_LOCKED]),
        failed_tries: pick(random, &[0, 3]),
    };
    let lock = pick(random, &[false, true, true]).then_some(lock);
    let came_out = pick(random, &[None, Some(who), Some(who), Some(2)]);
    scene.change(|stage| {
        stage.people[who].body.lock = lock;
        stage.around.came_out = came_out;
    });
}

/// Each kind of effect, from all plugins and with made-up records, hits people who change all the time. Everything that
/// it does and remembers is the same, and so is what a save has of it.
#[test]
#[ignore = "needs the game's executable and files"]
fn each_kind_lives_the_same() {
    /// How many effects of one kind are tried at most.
    const MOST: usize = 12;
    let mut lives: BTreeMap<u32, (Archetype, Life)> = BTreeMap::new();
    for world in [World::real(), World::made_up()] {
        let theatre = Theatre::new(world);
        let mut kinds: BTreeMap<u32, (Archetype, Vec<(FormId, usize)>)> = BTreeMap::new();
        for (id, item) in magic(world) {
            for (place, effect) in item.effects.iter().enumerate() {
                if let (Some(kind), false) = (effect.base.data.archetype, has_no_value(effect, &world.forms)) {
                    kinds.entry(kind as u32).or_insert((kind, Vec::new())).1.push((id, place));
                }
            }
        }
        for (number, (kind, effects)) in kinds {
            if matches!(kind, Archetype::Lock | Archetype::Open) {
                // They do not work on people, and have a test of their own.
                continue;
            }
            let life = &mut lives.entry(number).or_insert((kind, Life::default())).1;
            for scene in scenes() {
                let seed = number * 10_000 + scene;
                theatre.play(seed, |scene, random| {
                    let (id, place) = effects[random.number() as usize % effects.len().min(MOST)];
                    if scene.stage.player.is_some() || works_without_player(id, scene.rules, world) {
                        live(scene, kind, (id, place), random, life);
                    }
                });
            }
        }
    }
    let short: Vec<_> = lives.values().filter(|(_, life)| !(life.began && life.went_on && life.ended)).collect();
    // Other numbers, or fewer, can miss the end of a rare kind.
    if scenes() == (0..20) {
        assert!(short.is_empty(), "{short:?}");
    }
    println!("{} kinds", lives.len());
}

/// Locks change in the same way.
#[test]
#[ignore = "needs the game's executable and files"]
fn magic_locks_and_opens_the_same() {
    let world = World::made_up();
    let theatre = Theatre::new(world);
    let effects: Vec<_> = magic(world)
        .iter()
        .flat_map(|(id, item)| {
            let is_meant = |kind| matches!(kind, Some(Archetype::Lock | Archetype::Open));
            let places =
                item.effects.iter().enumerate().filter(move |(_, effect)| is_meant(effect.base.data.archetype));
            places.map(|(place, _)| (*id, place))
        })
        .collect();
    let mut done = [0; 2];
    for seed in scenes() {
        theatre.play(seed, |scene, random| {
            let [locked, opened] = lock_and_open(scene, &effects, random);
            done = [done[0] + locked, done[1] + opened];
        });
    }
    assert!(done.iter().all(|&count| count > 10), "{done:?}");
}

/// What keeps people from casting magic of some kinds.
#[test]
#[ignore = "needs the game's executable and files"]
fn the_same_keeps_from_casting() {
    use f4_gameplay::magic::effects::{Obstacle, keeps_from_casting};

    let theatre = Theatre::new(World::made_up());
    let mut found = BTreeSet::new();
    for seed in scenes().start..scenes().start + 20 * scenes().len() as u32 {
        theatre.play(seed, |scene, random| {
            casters::begin(scene.game, scene.people);
            for who in [0, 1, 2] {
                change_person(scene, who, random);
                let held = pick(random, &[None, None, Some(0)]);
                let slowdown = pick(random, &[0.0, 0.0, 3.0]);
                scene.change(|stage| (stage.around.held, stage.around.slowdown) = (held, slowdown));
                let goes_on = pick(random, &[false, false, true]);
                for kind in [Archetype::SlowTime, Archetype::Telekinesis, Archetype::EnhanceWeapon] {
                    if kind == Archetype::Telekinesis && scene.stage.player.is_none() {
                        continue;
                    }
                    let ours = keeps_from_casting(&scene.stage, scene.stage.keys[who], kind, goes_on);
                    let theirs = signals::obstacle(casters::of(scene.people[who], 0), kind, goes_on);
                    assert_eq!(ours, theirs, "{kind:?} by {who}, {:?}", scene.stage.people[who].body);
                    found.extend(ours.map(|obstacle: Obstacle| obstacle as u32));
                }
            }
        });
    }
    assert_eq!(found.len(), 4);
}

/// Whether somebody sees how the player puts on a disguise can take a while to find out.
#[test]
#[ignore = "needs the game's executable and files"]
fn late_answers_reach_disguises() {
    let world = World::made_up();
    let theatre = Theatre::new(world);
    let is_disguise = |(id, item): (FormId, f4_gameplay::magic::MagicItem<'_>)| {
        let kinds = item.effects.iter().map(|effect| effect.base.data.archetype);
        kinds.enumerate().filter(|(_, kind)| *kind == Some(Archetype::Disguise)).map(|(at, _)| (id, at)).next()
    };
    let disguises: Vec<_> = magic(world).into_iter().filter_map(is_disguise).collect();
    let mut answers = 0;
    for seed in scenes().start..scenes().start + 20 * scenes().len() as u32 {
        theatre.play(seed, |scene, random| {
            let Some(player) = scene.stage.player else { return };
            scene.change(|stage| stage.around.sight = None);
            hit_anyhow(scene, 0, pick(random, &disguises), Some(player), random);
            scene.update(0, 1.0);
            scene.save_and_load(0);
            scene.update(0, 0.25);
            answers += u32::from(signals::answer(scene, 0, seed % 2 == 0));
            for _ in 0..3 {
                scene.update(0, 1.0);
            }
        });
    }
    assert!(answers > 10, "{answers}");
}
