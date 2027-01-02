//! Shots and spells that will kill somebody in the middle of a fight, and the camera that shows them.

use std::{cell::RefCell, ffi::c_void};

use f4_ai::values::Action;
use f4_core::random::Random;
use f4_forms::Link;
use f4_gameplay::vats::{
    Vats, VatsSettings,
    command::{Command, Deed, Hit},
    kill::{Curse, CurseReach, Doom, Hunt, Prey},
    news::Blow,
    playback::Quit,
};
use f4_oracle::shading::{Memory, nothing};
use f4_world::ReferenceKey;

use super::{
    functions, kept, layout,
    original::{self, REPLACED, Theirs},
    owned::owned,
    prepared, with_all,
    world::{Ours, PEOPLE, PLAYER, STRANGER, Said, THING, World, key, person},
};

/// What matters for such shots only.
#[derive(Clone, Debug, Default)]
pub struct Facts {
    is_steady: [bool; 2],
    is_testing: bool,
    count: u32,
    enemies: Vec<usize>,
    /// Whom the game helps to aim at: now, and if it looks farther.
    aimed: [Option<usize>; 2],
    near: Option<usize>,
    struck: Option<usize>,
    range: f32,
    power: Option<f32>,
    people: Vec<Fact>,
    damage: f32,
    met: Option<usize>,
}

#[derive(Clone, Debug, Default)]
struct Fact {
    level: u16,
    size: u32,
    is_boss: bool,
    has_own_kill: bool,
    death_waits: bool,
    fights: bool,
    is_essential: bool,
    life: u32,
    kills_in: Option<f32>,
    damage: f32,
}

impl Facts {
    fn change(&mut self, world: &World, random: &mut Random) {
        let mut one_in = |count: u32| random.below(count) == 0;
        self.is_steady = [!one_in(20), !one_in(20)];
        self.is_testing = one_in(20);
        let there: Vec<_> = (0..PEOPLE).filter(|&who| who != PLAYER && !world.people[who].is_gone).collect();
        let actors: Vec<_> = there.iter().copied().filter(|&who| who != THING).collect();
        let pick = |random: &mut Random, list: &[usize]| {
            (!list.is_empty() && random.below(3) != 0).then(|| list[random.below(list.len() as u32) as usize])
        };
        self.aimed = [(); 2].map(|()| pick(random, &actors));
        self.near = pick(random, &there);
        self.struck = pick(random, &actors);
        self.met = self.aimed[0].filter(|_| random.below(4) != 0).or_else(|| pick(random, &there));
        self.count = random.below(3);
        self.enemies = (1..PEOPLE - 1).filter(|_| random.below(3) != 0).collect();
        self.range = random.unit() * 12_000.0 - 500.0;
        self.power = (random.below(2) == 0).then(|| random.unit() * 1.5);
        self.damage = random.unit() * 300.0;
        self.people = (0..PEOPLE)
            .map(|_| Fact {
                level: random.below(60) as u16,
                size: if random.below(6) == 0 { random.below(5) } else { 0 },
                is_boss: random.below(8) == 0,
                has_own_kill: random.below(8) == 0,
                death_waits: random.below(8) == 0,
                fights: random.below(2) == 0,
                is_essential: random.below(8) == 0,
                life: if random.below(3) == 0 { random.below(10) } else { 0 },
                kills_in: (random.below(5) != 0).then(|| if random.below(4) == 0 { random.unit() } else { 0.0 }),
                damage: random.unit() * 300.0,
            })
            .collect();
    }
}

thread_local! {
    static FACTS: RefCell<Facts> = RefCell::default();
}

fn facts<R>(action: impl FnOnce(&Facts) -> R) -> R {
    FACTS.with_borrow(action)
}

/// What the game knows of somebody by their address.
fn fact<R>(address: usize, action: impl FnOnce(&Fact) -> R) -> R {
    facts(|facts| action(&facts.people[original::who_of(address)]))
}

impl Hunt for Ours<'_> {
    fn is_steady(&self) -> bool {
        facts(|facts| facts.is_steady == [true; 2])
    }
    fn enemies(&self) -> u32 {
        facts(|facts| facts.count)
    }
    fn aimed_at(&mut self, within: Option<f32>, is_wide: bool) -> Option<ReferenceKey> {
        let Some(range) = within else { return facts(|facts| facts.aimed[0]).map(key) };
        self.said.push(Said::AimWithin(range, is_wide));
        facts(|facts| facts.aimed[1]).map(key)
    }
    fn looked_at_near(&self) -> Option<ReferenceKey> {
        facts(|facts| facts.near).map(key)
    }
    fn struck(&self) -> Option<ReferenceKey> {
        facts(|facts| facts.struck).map(key)
    }
    fn range(&self) -> f32 {
        facts(|facts| facts.range)
    }
    fn power(&self) -> Option<f32> {
        facts(|facts| facts.power)
    }
    fn prey(&self, key: ReferenceKey) -> Prey {
        let who = person(key);
        facts(|facts| {
            let Fact { level, size, is_boss, has_own_kill, death_waits, fights, .. } = facts.people[who];
            Prey {
                level,
                is_large: (2..=3).contains(&size),
                is_boss,
                has_own_kill,
                death_waits,
                attacks: fights && self.world.people[who].is_attacking,
                is_stalked: self.world.people[PLAYER].sneaks,
            }
        })
    }
    fn would_die(&self, key: ReferenceKey, damage: f32) -> bool {
        let who = person(key);
        let can_die = facts(|facts| !facts.people[who].is_essential && [0, 3, 8].contains(&facts.people[who].life));
        can_die && damage >= self.world.people[who].body.health
    }
    fn damage_of(&mut self, _: &Command) -> f32 {
        facts(|facts| facts.damage)
    }
    fn test_flight(&mut self, target: ReferenceKey) -> Option<ReferenceKey> {
        self.said.push(Said::TestFlight(person(target)));
        facts(|facts| facts.met).map(key)
    }
    fn end_test(&mut self) {
        self.said.push(Said::EndTest);
    }
    fn is_testing(&self) -> bool {
        facts(|facts| facts.is_testing)
    }
}

mod stand_ins {
    use super::*;

    pub extern "win64" fn is_mounted(_: usize) -> bool {
        facts(|facts| !facts.is_steady[0])
    }
    pub extern "win64" fn controller(_: usize) -> usize {
        const IS_ON_GROUND: u32 = 1 << 8;
        thread_local!(static CONTROLLER: RefCell<&'static mut Memory> = RefCell::new(kept()));
        CONTROLLER.with_borrow_mut(|controller| {
            controller.set(0x300, if facts(|facts| facts.is_steady[1]) { IS_ON_GROUND } else { 0 });
            controller.address()
        })
    }
    pub extern "win64" fn count(_: usize, _: usize) -> u32 {
        facts(|facts| facts.count)
    }
    thread_local!(static LOOKS_FAR: RefCell<bool> = const { RefCell::new(false) });
    pub extern "win64" fn look_far(_: usize, range: f32, is_wide: bool) {
        let was_far = LOOKS_FAR.take();
        // The second call only puts all back.
        if !was_far {
            original::say(Said::AimWithin(range, is_wide));
            LOOKS_FAR.set(true);
        }
    }
    pub extern "win64" fn aimed_at(_: usize, out: &mut usize) {
        let place = usize::from(LOOKS_FAR.with_borrow(|looks_far| *looks_far));
        *out = original::address_of(facts(|facts| facts.aimed[place]));
    }
    pub extern "win64" fn looked_at_near(_: usize, out: &mut u32) -> *const u32 {
        *out = facts(|facts| facts.near).map_or(0, |near| near as u32 + 1);
        out
    }
    pub extern "win64" fn struck(_: usize, _: usize) -> usize {
        original::address_of(facts(|facts| facts.struck))
    }
    pub extern "win64" fn projectile() -> usize {
        const RANGE: usize = 0xcc;
        thread_local!(static PROJECTILE: RefCell<&'static mut Memory> = RefCell::new(kept()));
        PROJECTILE.with_borrow_mut(|projectile| {
            projectile.set(RANGE, facts(|facts| facts.range));
            projectile.address()
        })
    }
    pub extern "win64" fn has_power() -> bool {
        facts(|facts| facts.power.is_some())
    }
    pub extern "win64" fn power() -> f32 {
        facts(|facts| facts.power.unwrap_or(0.0))
    }
    pub extern "win64" fn zero() -> f32 {
        0.0
    }
    pub extern "win64" fn death_waits(person: usize) -> bool {
        fact(person, |fact| fact.death_waits)
    }
    pub extern "win64" fn is_essential(person: usize, _: bool) -> bool {
        fact(person, |fact| fact.is_essential)
    }
    pub extern "win64" fn damage(_: usize) -> f32 {
        facts(|facts| facts.damage)
    }
    pub extern "win64" fn with_difficulty(_: usize, damage: f32) -> f32 {
        damage
    }
    pub extern "win64" fn would_die(person: usize, damage: f32) -> bool {
        damage >= original::health_of(person)
    }
    pub extern "win64" fn has_own_kill(person: usize, _: usize) -> bool {
        fact(person, |fact| fact.has_own_kill)
    }
    pub extern "win64" fn level(person: usize) -> u16 {
        fact(person, |fact| fact.level)
    }
    pub extern "win64" fn is_boss(person: usize) -> bool {
        fact(person, |fact| fact.is_boss)
    }
    pub extern "win64" fn fights(person: usize, _: usize) -> bool {
        fact(person, |fact| fact.fights)
    }
    pub extern "win64" fn test_flight(_: usize, target: usize) -> usize {
        original::say(Said::TestFlight(original::who_of(target)));
        original::address_of(facts(|facts| facts.met))
    }
    pub extern "win64" fn end_test(_: usize) {
        original::say(Said::EndTest);
    }
    #[expect(clippy::too_many_arguments, reason = "the original has them")]
    pub extern "win64" fn would_spell_kill(
        person: usize,
        _: usize,
        _: usize,
        _: bool,
        delay: &mut f32,
        damage: &mut f32,
        _: bool,
    ) -> bool {
        fact(person, |fact| {
            (*delay, *damage) = (fact.kills_in.unwrap_or(0.0), fact.damage);
            fact.kills_in.is_some()
        })
    }
    thread_local!(pub static SPELL: RefCell<[u32; 3]> = const { RefCell::new([0; 3]) });
    pub extern "win64" fn casting_type(_: usize) -> u32 {
        SPELL.with_borrow(|spell| spell[0])
    }
    pub extern "win64" fn delivery(_: usize) -> u32 {
        SPELL.with_borrow(|spell| spell[1])
    }
    pub extern "win64" fn has_area(_: usize) -> bool {
        SPELL.with_borrow(|spell| spell[2] != 0)
    }
}

const FOR_HUNTS: [(usize, *const c_void); 30] = [
    (0x1_4002_4370, stand_ins::is_mounted as *const c_void),
    (0x1_40d7_3a00, stand_ins::controller as *const c_void),
    (0x1_4108_4ef0, stand_ins::count as *const c_void),
    (0x1_40ef_d420, stand_ins::look_far as *const c_void),
    (0x1_40ef_e5b0, stand_ins::aimed_at as *const c_void),
    (0x1_409d_ddf0, stand_ins::looked_at_near as *const c_void),
    (0x1_40e0_14e0, stand_ins::struck as *const c_void),
    (0x1_4034_c870, stand_ins::projectile as *const c_void),
    (0x1_4007_8040, stand_ins::projectile as *const c_void),
    (0x1_4006_fea0, stand_ins::projectile as *const c_void),
    (0x1_4066_3530, stand_ins::has_power as *const c_void),
    (0x1_4066_0720, stand_ins::power as *const c_void),
    (0x1_4065_fa90, stand_ins::zero as *const c_void),
    (0x1_40f4_3c10, stand_ins::zero as *const c_void),
    (0x1_40e0_3ea0, stand_ins::death_waits as *const c_void),
    (0x1_40d7_1fa0, stand_ins::is_essential as *const c_void),
    (0x1_40fb_f390, stand_ins::damage as *const c_void),
    (0x1_40d8_cd20, stand_ins::with_difficulty as *const c_void),
    (0x1_40e0_3c50, stand_ins::would_die as *const c_void),
    (0x1_40df_eab0, stand_ins::has_own_kill as *const c_void),
    (0x1_40d7_9e90, stand_ins::level as *const c_void),
    (0x1_4037_f2a0, stand_ins::is_boss as *const c_void),
    (0x1_40df_f960, stand_ins::fights as *const c_void),
    (0x1_40fe_6510, stand_ins::test_flight as *const c_void),
    (0x1_40fe_6690, stand_ins::end_test as *const c_void),
    (0x1_40e1_40f0, stand_ins::would_spell_kill as *const c_void),
    (0x1_4007_8b20, stand_ins::has_area as *const c_void),
    (0x1_40e1_3a10, nothing as *const c_void),
    (0x1_4102_5f90, original::yes as *const c_void),
    (0x1_4002_3870, original::resolve as *const c_void),
];

/// Where V.A.T.S. has what flies to test a shot.
const TEST: usize = 0xa8;
/// Where the game has `bVATSDisable`.
const IS_OFF: usize = 0x1_437b_30c0;
const HUNT: usize = 0x1_40fe_10d0;
const HUNT_WITH_SPELL: usize = 0x1_40fe_15b0;
const CAN_START: usize = 0x1_40fe_64a0;
const HEAR_IMPACT: usize = 0x1_40fe_8750;
const HEAR_BLOW: usize = 0x1_40fe_55d0;
const START: usize = 0x1_40fe_0780;
const QUIT: usize = 0x1_40fe_20e0;
const UPDATE: usize = 0x1_40fe_23e0;

/// What the game has for fights: a manager with a group of enemies.
struct Fight {
    members: &'static mut Memory,
    group: &'static mut Memory,
    races: Vec<&'static mut Memory>,
    caster: &'static mut Memory,
}

impl Fight {
    fn new(theirs: &mut Theirs<'_>) -> Self {
        const MANAGER: usize = 0x1_459d_9dc8;
        let [manager, groups, group, members, caster, spell] = [(); 6].map(|()| kept());
        manager.set(0x10, groups.address());
        manager.set(0x1a, 1u16);
        groups.set(0, group.address());
        group.set(0x20, members.address());
        caster.set(0, functions(&[(0xb0, nothing as *const c_void)]));
        caster.set(0x28, spell.address());
        spell.set(
            0,
            functions(&[
                (0x348, stand_ins::casting_type as *const c_void),
                (0x358, stand_ins::delivery as *const c_void),
            ]),
        );
        // SAFETY: the game has a pointer there.
        unsafe { *theirs.game.global::<usize>(MANAGER) = manager.address() };
        Self { members, group, races: (0..PEOPLE).map(|_| kept()).collect(), caster }
    }

    fn show(&mut self, theirs: &mut Theirs<'_>) {
        /// Where somebody has their race, how they live, and where a race has its size.
        const RACE: usize = 0x418;
        const LIFE: usize = 0x130;
        const SIZE: usize = 0x1ac;
        facts(|facts| {
            self.group.set(0x30, facts.enemies.len() as u32);
            for (place, &enemy) in facts.enemies.iter().enumerate() {
                self.members.set(place * 0x18, enemy as u32 + 1);
            }
            for (who, (race, fact)) in self.races.iter_mut().zip(&facts.people).enumerate() {
                race.set(SIZE, fact.size);
                original::change(who, |person| {
                    person.set(RACE, race.address());
                    let state: u32 = person.get(LIFE);
                    person.set(LIFE, state | fact.life << 17);
                });
            }
            theirs.vats.set(TEST, usize::from(facts.is_testing));
        });
    }
}

/// What can happen here, and what the player does then.
const KINDS: [&str; 5] = ["a shot", "a shot that is shown anyway", "a spell", "a test that hits", "a deadly hit"];

/// Lets one thing happen on both sides.
fn happen(
    kind: usize,
    walk: &mut Random,
    (ours, settings, stage): (&mut Vats, &VatsSettings, &mut Ours<'_>),
    theirs: impl FnOnce(&mut dyn FnMut(&mut Theirs<'_>, &Fight)),
) {
    let mut call: Box<dyn FnMut(&mut Theirs<'_>, &Fight)> = match kind {
        0 | 1 => {
            let is_forced = kind == 1;
            let target = (walk.below(3) != 0).then(|| 1 + walk.below(PEOPLE as u32 - 1) as usize);
            let target = target.filter(|&target| !stage.world.people[target].is_gone);
            ours.hunt(settings, stage, target.map(key), is_forced);
            Box::new(move |theirs, _| {
                theirs.call(HUNT, [usize::from(is_forced), original::address_of(target), 0]);
            })
        }
        2 => {
            let (reach, spell) = [
                (CurseReach::Around, [1, 0, 1]),
                (CurseReach::Held, [2, 2, 0]),
                (CurseReach::Flies, [1, 0, 0]),
                (CurseReach::Flies, [1, 2, 1]),
                (CurseReach::Flies, [2, 1, 1]),
            ][walk.below(5) as usize];
            let curse = Curse { reach, range: stage.range() };
            let enemies: Vec<_> = facts(|facts| facts.enemies.iter().map(|&who| key(who)).collect());
            ours.hunt_with_spell(settings, stage, &curse, &enemies, |_, who| {
                facts(|facts| {
                    let Fact { kills_in, damage, .. } = facts.people[person(who)];
                    Doom { kills_in, damage }
                })
            });
            Box::new(move |theirs, fight| {
                stand_ins::SPELL.set(spell);
                theirs.call(HUNT_WITH_SPELL, [fight.caster.address(), 0, 0]);
            })
        }
        3 => {
            let met: Vec<_> = (0..walk.below(4)).map(|_| walk.below(PEOPLE as u32) as usize).collect();
            ours.hear_test(settings, stage, met.iter().map(|&who| key(who)));
            Box::new(move |theirs, _| theirs.hear_impacts(HEAR_IMPACT, &met))
        }
        _ => {
            let cause = (walk.below(6) != 0).then_some(PLAYER);
            let target = (walk.below(8) != 0).then(|| walk.below(PEOPLE as u32) as usize);
            let target = target.filter(|&target| !stage.world.people[target].is_gone);
            let hit = Hit::from_bits_truncate(walk.below(8) << 3);
            let blow = Blow { cause: cause.map(key), target: target.map(key), command: None, hit };
            ours.hear_blow(settings, stage, &blow);
            Box::new(move |theirs, _| {
                /// Where an event says whether it is about a hit in a fight, and where that has its flags.
                const IS_HIT: usize = 0x100;
                const FLAGS: usize = 0xc4;
                let mut event = Memory::new();
                event.set(0, [target, cause].map(original::address_of));
                event.set(IS_HIT, 1u8);
                event.set(FLAGS, hit.bits());
                theirs.call_part(layout::SINKS[2], HEAR_BLOW, &*event);
            })
        }
    };
    theirs(&mut *call);
}

fn compare(seeds: std::ops::Range<u32>, steps: u32) -> [u32; 5] {
    let mut game = prepared();
    let paths: Vec<_> = owned().forms.camera_paths.iter().map(|path| Link::new(path.id)).collect();
    let all: Vec<_> = REPLACED.iter().copied().chain(FOR_HUNTS).collect();
    let mut counts = [0; 5];
    // SAFETY: the stand-ins take the arguments of the originals that they look at.
    unsafe {
        with_all(&mut game, &all, |game| {
            for seed in seeds {
                let mut walk = Random::new(seed + 1);
                let mut world = World::new(&mut walk, &paths);
                let mut theirs = Theirs::new(game, &world);
                let mut fight = Fight::new(&mut theirs);
                let mut ours = Vats::default();
                ours.stranger = Some(key(STRANGER));
                for step in 0..steps {
                    let mut settings: VatsSettings = game.settings(if seed % 3 == 0 { 0 } else { seed * 1000 + step });
                    // Most of the time, it is on here. The game has it turned off.
                    settings.kill.is_off = walk.below(20) == 0;
                    *game.global::<u8>(IS_OFF) = u8::from(settings.kill.is_off);
                    world.change(&mut walk, &paths);
                    // So that each step can end what it began.
                    world.people[PLAYER].is_paired = false;
                    FACTS.with_borrow_mut(|facts| facts.change(&world, &mut walk));
                    theirs.show(&world, 0.01);
                    fight.show(&mut theirs);
                    // What is planned already counts for whether somebody dies.
                    for _ in 0..walk.below(4) {
                        let target = facts(|facts| facts.aimed[0].or(facts.struck)).filter(|_| walk.below(4) != 0);
                        let command = Command::new(Deed::Act(Action::Shot), target.map(key));
                        theirs.push(&command);
                        ours.queue.push(command);
                    }
                    let (kind, seed) = (walk.below(5) as usize, walk.number());
                    let mut stage = Ours::new(&world, Random::new(seed), None, false);
                    let can_start = ours.can_start(&settings, &stage);
                    assert_eq!(
                        can_start,
                        theirs.call(CAN_START, [0; 3]),
                        "step {step} of {seed} {:?}",
                        FACTS.with_borrow(Clone::clone)
                    );
                    game.random(seed);
                    happen(kind, &mut walk, (&mut ours, &settings, &mut stage), |call| call(&mut theirs, &fight));
                    let (said, mut heard) = (stage.said, theirs.hear());
                    if kind == 4 {
                        // The game ends a test there too, although there cannot be any.
                        heard.retain(|said| *said != Said::EndTest);
                    }
                    assert_eq!(said, heard, "{} in step {step}: {:?}", KINDS[kind], FACTS.with_borrow(Clone::clone));
                    assert_eq!(ours.is_on(), theirs.vats.get::<u32>(layout::IS_ON) == 1);
                    assert_eq!(ours.queue.len(), theirs.commands().len());
                    counts[kind] += u32::from(ours.is_on());

                    // Nothing is left for the next step.
                    theirs.vats.set(TEST, 0usize);
                    let quit = Quit { even_in_death: true, ..Quit::default() };
                    let mut stage = Ours::new(&world, Random::new(seed), None, false);
                    if !ours.is_on() {
                        ours.start(&settings, &mut stage);
                        theirs.call(START, [1, 0, 0]);
                    }
                    while ours.is_on() {
                        ours.quit(quit, &mut stage);
                        ours.update(&settings, &owned().forms, &mut stage, 0.01);
                        theirs.call(QUIT, [1, 0, 0]);
                        theirs.call(UPDATE, [0; 3]);
                    }
                    theirs.hear();
                    assert_eq!(theirs.vats.get::<u32>(layout::IS_ON), 0);
                }
            }
        });
    }
    counts
}

#[test]
#[ignore = "needs the game's executable and plugins"]
fn the_same_kills_are_shown() {
    let counts = compare(0..60, 200);
    println!("{counts:?} times shown: {KINDS:?}");
    assert!(counts.iter().all(|&count| count > 50), "{counts:?}");
}
