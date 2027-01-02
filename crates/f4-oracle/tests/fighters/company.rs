//! Whom the player fights, how strong people are, and how far they reach.

use std::{cell::RefCell, ffi::c_void};

use f4_ai::combat::{
    actor::{
        player::{ActiveEnemies, Company, EnemiesNear, Neighbor, News, PlayersFights, Pursuer, Pursuers},
        strength::{Arm, Arms, Reaching, combat_strength, would_kill},
    },
    controller::GroupId,
};
use f4_core::random::Random;
use f4_oracle::{game::Game, numbers::same};
use f4_world::{
    ActorKey,
    time::{Clock, TimeStamp},
};

use super::{
    crowd::{Crowd, TIME, place, process},
    enmity::cases,
    entries::{Functions, with_stand_ins},
    town::{Object, call, read, write, zeroed},
};

/// What happened, in either.
#[derive(Clone, Debug, PartialEq)]
enum Note {
    BeganGroup,
    LeftGroup,
    Targeted(usize),
    Told(News),
}

/// What is known of somebody who fights the player.
#[derive(Clone, Copy, Debug, Default)]
struct Facts {
    is_in_combat: bool,
    is_after_player: bool,
    /// How long ago they saw their target, in seconds.
    saw_target: f32,
    can_reach: bool,
    is_noticed: bool,
    distance_squared: f32,
}

/// What the stand-ins see.
#[derive(Default)]
struct Stage {
    addresses: Vec<Object>,
    facts: Vec<Facts>,
    distance: f32,
    is_inside: bool,
    notes: Vec<Note>,
    /// The form of each thing that somebody holds, with its damage, and that of bare hands.
    damages: Vec<(Object, f32)>,
    bare: f32,
    uses_bare: bool,
    best: f32,
    scale: f32,
    health: f32,
}

thread_local! {
    static STAGE: RefCell<Stage> = RefCell::default();
}

fn stage<R>(action: impl FnOnce(&mut Stage) -> R) -> R {
    STAGE.with_borrow_mut(action)
}

fn number(who: Object) -> usize {
    stage(|stage| stage.addresses.iter().position(|&address| address == who)).unwrap()
}

fn facts(who: Object) -> Facts {
    let who = number(who);
    stage(|stage| stage.facts[who])
}

fn note(note: Note) {
    stage(|stage| stage.notes.push(note));
}

/// Where a group has its targets, its members, and whether it searches. Each of the lists has a handle first.
mod group {
    pub const TARGETS: usize = 8;
    pub const TARGET_COUNT: usize = 0x18;
    pub const TARGET_SIZE: usize = 0xd0;
    pub const MEMBERS: usize = 0x20;
    pub const MEMBER_COUNT: usize = 0x30;
    pub const HUNT: usize = 0x98;
    pub const SIZE: usize = 0x180;
}

extern "win64" fn create_group(_manager: Object) -> Object {
    note(Note::BeganGroup);
    zeroed(group::SIZE)
}

extern "win64" fn add_member(_group: Object, _who: Object) -> bool {
    true
}

extern "win64" fn leave_group(_group: Object, _who: Object) {
    note(Note::LeftGroup);
}

extern "win64" fn add_target(own: Object, target: Object) -> bool {
    write(own, group::TARGET_COUNT, read::<u32>(own, group::TARGET_COUNT) + 1);
    note(Note::Targeted(number(target)));
    true
}

extern "win64" fn announce(_: Object, state: u32) {
    const FIGHTS: u32 = 1;
    note(Note::Told(if state == FIGHTS { News::FightBegins } else { News::FightEnds }));
}

extern "win64" fn is_in_combat(who: Object) -> bool {
    facts(who).is_in_combat
}

extern "win64" fn can_reach(who: Object, _player: Object, more: f32) -> bool {
    assert_eq!(more.to_bits(), stage(|stage| stage.distance).to_bits());
    facts(who).can_reach
}

extern "win64" fn detection(_player: Object, who: Object, _: i32) -> i32 {
    facts(who).is_noticed.into()
}

extern "win64" fn combat_begins(_source: Object, _event: Object) {
    note(Note::Told(News::CombatBegins));
}

extern "win64" fn take_place(_map: Object, _who: Object, _place: Object, _: u32) {
    note(Note::Told(News::TakePlace));
}

extern "win64" fn leave_place(_map: Object, _who: Object, _: u32) {
    note(Note::Told(News::LeavePlace));
}

extern "win64" fn delay_healing(_process: Object, _value: Object, _: f32) {
    note(Note::Told(News::DelayHealing));
}

extern "win64" fn healing_delay(_: Object, _: Object) -> f32 {
    1.0
}

extern "win64" fn forget_arrests(_process: Object, _: i32) {
    note(Note::Told(News::ForgetArrests));
}

extern "win64" fn distance(_player: Object, who: Object, _: bool, _: bool, _: bool) -> f32 {
    facts(who).distance_squared
}

/// Gives the cell of the player, if it is inside.
extern "win64" fn inside(_player: Object) -> Object {
    stage(|stage| stage.is_inside.into())
}

extern "win64" fn item_damage(_: Object, item: &Object, _: u32, _: Object) -> f32 {
    stage(|stage| stage.damages.iter().find(|(form, _)| form == item).map_or(stage.bare, |&(_, damage)| damage))
}

extern "win64" fn uses_bare(_: Object) -> bool {
    stage(|stage| stage.uses_bare)
}

extern "win64" fn best_damage(_: Object, _: Object) -> f32 {
    stage(|stage| stage.best)
}

extern "win64" fn scale(_: Object) -> f32 {
    stage(|stage| stage.scale)
}

/// Any value of somebody: here only the health is asked for.
extern "win64" fn health(_: Object, _: Object) -> f32 {
    stage(|stage| stage.health)
}

extern "win64" fn race(_: Object) -> Object {
    zeroed(0x700)
}

fn functions(crowd: &Crowd, has_health: bool) -> Functions {
    let mut all: Functions = vec![
        (0x1_4108_6f10, create_group as *const c_void),
        (0x1_4102_6550, add_member as *const c_void),
        (0x1_4102_6770, leave_group as *const c_void),
        (0x1_4103_0610, leave_group as *const c_void),
        (0x1_4102_5d50, add_target as *const c_void),
        (0x1_40df_e540, announce as *const c_void),
        (0x1_410b_8420, can_reach as *const c_void),
        (0x1_40da_a580, detection as *const c_void),
        (0x1_4016_4320, combat_begins as *const c_void),
        (0x1_408c_0760, take_place as *const c_void),
        (0x1_408c_08d0, leave_place as *const c_void),
        (0x1_40e4_7140, delay_healing as *const c_void),
        (0x1_40df_90e0, healing_delay as *const c_void),
        (0x1_40e4_3f70, forget_arrests as *const c_void),
        (0x1_4040_f6f0, distance as *const c_void),
        (0x1_410b_7f70, item_damage as *const c_void),
        (0x1_410b_1da0, uses_bare as *const c_void),
        (0x1_4103_efd0, best_damage as *const c_void),
        (0x1_403f_8540, scale as *const c_void),
    ];
    for who in [0, 1] {
        let (table, values): (Object, Object) = (read(crowd.address(who), 0), read(crowd.address(who), place::VALUES));
        let mut own = vec![(table, 0x488, race as *const c_void)];
        if has_health {
            own.push((values, 8, health as *const c_void));
        } else {
            own.push((table, 0x7f0, is_in_combat as *const c_void));
        }
        for (table, place, function) in own {
            let address = read(table, place);
            if all.iter().all(|&(other, _)| other != address) {
                all.push((address, function));
            }
        }
    }
    all
}

const PLAYER_GROUP: GroupId = GroupId(7);

/// Our side.
struct Ours {
    keys: Vec<ActorKey>,
    facts: Vec<Facts>,
    pursuers: Vec<Pursuers>,
    targets: usize,
    notes: Vec<Note>,
    clock: Clock,
}

impl Ours {
    fn facts(&self, who: ActorKey) -> Facts {
        self.facts[self.place(who)]
    }
    fn place(&self, who: ActorKey) -> usize {
        self.keys.iter().position(|&key| key == who).unwrap()
    }
}

impl Company for Ours {
    fn begin_group(&mut self) -> GroupId {
        self.notes.push(Note::BeganGroup);
        PLAYER_GROUP
    }
    fn leave_group(&mut self, _: GroupId) {
        self.targets = 0;
        self.notes.push(Note::LeftGroup);
    }
    fn add_target(&mut self, _: GroupId, target: ActorKey) {
        self.targets += 1;
        self.notes.push(Note::Targeted(self.place(target)));
    }
    fn count_targets(&self, _: GroupId) -> usize {
        self.targets
    }
    fn pursuers(&self) -> Vec<Pursuers> {
        self.pursuers.clone()
    }
    fn pursuer(&self, who: ActorKey) -> Option<Pursuer> {
        let Facts { is_in_combat, is_after_player, saw_target, .. } = self.facts(who);
        Some(Pursuer { is_in_combat, is_after_player, saw_target_at: TimeStamp::from_now(-saw_target, self.clock) })
    }
    fn can_reach_player(&self, who: ActorKey, _: f32) -> bool {
        self.facts(who).can_reach
    }
    fn is_noticed(&mut self, who: ActorKey) -> bool {
        self.facts(who).is_noticed
    }
    fn tell(&mut self, news: News) {
        self.notes.push(Note::Told(news));
    }
}

fn make_up(random: &mut Random) -> Facts {
    let mut is = |percent: u32| random.below(100) < percent;
    let (is_in_combat, is_after_player, can_reach, is_noticed) = (is(80), is(80), is(70), is(40));
    Facts {
        is_in_combat,
        is_after_player,
        can_reach,
        is_noticed,
        saw_target: random.between(0.0, 10.0),
        distance_squared: random.between(0.0, 16_000.0).powi(2),
    }
}

/// Runs `action` with the stand-ins.
fn with_game<R>(crowd: &mut Crowd, has_health: bool, action: &mut dyn FnMut(&Game) -> R) -> R {
    let functions = functions(crowd, has_health);
    let pointer: *mut Game = &mut *crowd.town.game;
    // SAFETY: nobody else uses the game now.
    with_stand_ins(pointer, &functions, &mut || action(unsafe { &*pointer }))
}

/// Gives the game groups that fight the player.
fn write_groups(crowd: &Crowd, pursuers: &[Pursuers]) {
    /// Where the game has the manager of all groups.
    const MANAGER: usize = 0x1_459d_9dc8;
    let list = zeroed(8 * 8);
    for (place, pursuers) in pursuers.iter().enumerate() {
        let own = zeroed(group::SIZE);
        let targets = zeroed(group::TARGET_SIZE);
        write(targets, 0, crowd.handle(0));
        write(own, group::TARGETS, targets);
        write(own, group::TARGET_COUNT, 1_u32);
        /// How far apart two members are.
        const MEMBER_SIZE: usize = 0x18;
        let members = zeroed(MEMBER_SIZE * 8);
        for (place, &member) in pursuers.members.iter().enumerate() {
            write(members, place * MEMBER_SIZE, crowd.handle(crowd.place(member)));
        }
        write(own, group::MEMBERS, members);
        write(own, group::MEMBER_COUNT, pursuers.members.len() as u32);
        write(own, group::HUNT, u32::from(pursuers.is_searching));
        write(list, place * 8, own);
    }
    let manager = zeroed(0x100);
    write(manager, 0x10, list);
    write(manager, 0x1a, pursuers.len() as u16);
    // SAFETY: a pointer of the game.
    unsafe { *crowd.town.game.global::<Object>(MANAGER) = manager };
}

#[test]
#[ignore = "needs the game's files"]
fn the_player_fights_the_same_people() {
    let random = &mut Random::new(4);
    let mut kinds = std::collections::BTreeMap::<_, u32>::new();
    for _ in 0..cases(1_000) {
        let mut crowd = Crowd::new(random);
        let others = crowd.people.len() - 1;
        let settings: ActiveEnemies = crowd.town.game.settings(0);
        stage(|stage| {
            *stage = Stage {
                addresses: (0..=others).map(|who| crowd.address(who)).collect(),
                distance: settings.distance,
                ..Stage::default()
            };
        });
        let player = crowd.address(0);
        /// Where the player has whether they are in combat, for how long they fought, and how many attack them.
        const IS_IN_COMBAT: usize = 0xdff;
        const SECONDS: usize = 0xcb4;
        const ATTACKERS: usize = 0xcc4;
        write(player, place::GROUP_OF_PLAYER, 0_usize);
        write(player, IS_IN_COMBAT, 0_u8);
        write(player, SECONDS, 0.0_f32);
        let mut clock = Clock::default();
        clock.advance(1_000.0);
        let mut fights = PlayersFights::default();
        let mut ours = Ours {
            keys: crowd.keys.clone(),
            facts: Vec::new(),
            pursuers: Vec::new(),
            targets: 0,
            notes: Vec::new(),
            clock,
        };
        let mut time = 1_000.0_f32;
        for _ in 0..10 {
            let facts: Vec<_> = (0..=others).map(|_| make_up(random)).collect();
            let mut group = || {
                let members = crowd.keys[1..].iter().filter(|_| random.below(2) == 0).copied().collect();
                Pursuers { members, is_searching: random.below(3) == 0 }
            };
            let pursuers: Vec<_> = (0..2).map(|_| group()).filter(|group| !group.members.is_empty()).collect();
            let pursuers = if random.below(3) == 0 { Vec::new() } else { pursuers };
            write_groups(&crowd, &pursuers);
            time += 0.25;
            // SAFETY: a number in the image.
            unsafe { *crowd.town.game.global::<f32>(TIME) = time };
            for (who, facts) in facts.iter().enumerate().skip(1) {
                let address = crowd.address(who);
                /// Where somebody has the handle of their target, and a fighter its state with when it saw the target.
                const TARGET: usize = 0x380;
                const STATE: usize = 0x48;
                const SAW_TARGET: usize = 0x48;
                write(address, TARGET, if facts.is_after_player { crowd.handle(0) } else { 0 });
                let (controller, state) = (zeroed(0x190), zeroed(0x200));
                write(controller, STATE, state);
                write(state, SAW_TARGET, time - facts.saw_target);
                write(address, place::CONTROLLER, controller);
            }
            (ours.facts, ours.pursuers) = (facts.clone(), pursuers.clone());
            stage(|stage| stage.facts = facts);
            let (what, enemy) = (random.below(6), 1 + random.below(others as u32) as usize);
            let address = crowd.address(enemy);
            let seconds = random.between(0.0, 0.1);
            // Now and then all targets of the player are gone.
            if random.below(3) == 0 && fights.group().is_some() {
                ours.targets = 0;
                write(read::<Object>(player, place::GROUP_OF_PLAYER), group::TARGET_COUNT, 0_u32);
            }
            match what {
                0 => fights.fight(crowd.keys[enemy], &mut ours),
                1 => fights.stop(&mut ours),
                _ => fights.update(seconds, ours.clock, true, &mut ours, &settings),
            }
            with_game(&mut crowd, false, &mut |game| match what {
                0 => call!(game, 0x1_40ef_bc40, fn(Object, Object), player, address),
                1 => call!(game, 0x1_40ef_be80, fn(Object), player),
                _ => call!(game, 0x1_40ef_bcc0, fn(Object, f32), player, seconds),
            });
            let theirs = stage(|stage| std::mem::take(&mut stage.notes));
            let own = std::mem::take(&mut ours.notes);
            assert_eq!(own, theirs, "{what}: {pursuers:?} {:?}", ours.facts);
            for note in own {
                *kinds.entry(format!("{note:?}").split('(').take(2).collect::<String>()).or_default() += 1;
            }
            assert_eq!(fights.is_in_combat(), read::<u8>(player, IS_IN_COMBAT) & 2 != 0);
            assert_eq!(fights.group().is_some(), read::<Object>(player, place::GROUP_OF_PLAYER) != 0);
            if what > 1 {
                assert!(same(fights.seconds, read(player, SECONDS)));
                assert_eq!(fights.attackers, read::<u32>(player, ATTACKERS) as usize);
            }
        }
    }
    assert!(kinds.len() > 8 && kinds.values().all(|&count| count > 50), "{kinds:?}");
}

#[test]
#[ignore = "needs the game's files"]
fn the_same_enemies_are_near() {
    let random = &mut Random::new(5);
    let mut near = 0;
    let cases = cases(2_000);
    for case in 0..cases {
        let mut crowd = Crowd::new(random);
        crowd.pass_time();
        let facts: Vec<_> = crowd.people.iter().map(|_| make_up(random)).collect();
        let settings: EnemiesNear = crowd.town.game.settings(if case % 2 == 0 { 0 } else { case });
        let count = crowd.people.len();
        stage(|stage| {
            *stage = Stage {
                addresses: (0..count).map(|who| crowd.address(who)).collect(),
                facts: facts.clone(),
                ..Stage::default()
            };
        });
        let handles: Vec<_> = (1..count).map(|who| crowd.handle(who)).collect();
        let lists = zeroed(0x200);
        write(lists, 0x40, handles.clone().leak().as_ptr().expose_provenance());
        write(lists, 0x50, handles.len() as u32);
        let is_inside = random.below(2) == 0;
        stage(|stage| stage.is_inside = is_inside);
        let mut expected = Vec::new();
        for who in 1..count {
            let flight = random.below(7);
            const FLIGHT: u32 = 7 << 14;
            let address = crowd.address(who);
            let posture = read::<u32>(address, place::POSTURE) & !FLIGHT;
            write(address, place::POSTURE, posture | flight << 14);
        }
        for who in (1..count).filter(|&who| !crowd.people[who].person.is_dead) {
            // Who is commanded counts as their commander.
            let counts = crowd.people[who].commander.unwrap_or(who);
            let flight = read::<u32>(crowd.address(counts), place::POSTURE) >> 14 & 7;
            let neighbor = Neighbor {
                key: crowd.keys[counts],
                distance_squared: facts[counts].distance_squared,
                is_flying: !matches!(flight, 0 | 5),
            };
            if settings.is_enemy(&neighbor, is_inside, &crowd) {
                expected.push((who, counts, neighbor, flight));
            }
        }
        let functions: Functions =
            vec![(0x1_4040_f6f0, distance as *const c_void), (0x1_4040_f230, inside as *const c_void)];
        let pointer: *mut Game = &mut *crowd.town.game;
        let is_any = with_stand_ins(pointer, &functions, &mut || {
            // SAFETY: nobody else uses the game now.
            let game = unsafe { &*pointer };
            call!(game, 0x1_40f0_e900, fn(Object, Object) -> bool, lists, 0)
        });
        assert_eq!(!expected.is_empty(), is_any, "case {case}: {settings:?} {expected:?} {:?}", crowd.people);
        near += u32::from(is_any);
    }
    assert!(near * 10 > cases && near * 10 < cases * 9, "{near} of {cases}");
}

#[test]
#[ignore = "needs the game's files"]
fn people_are_as_strong() {
    let random = &mut Random::new(6);
    let mut crowd = Crowd::new(random);
    let reaching: Reaching = crowd.town.game.settings(0);
    /// Where the game has V.A.T.S., with what it does now.
    const VATS: usize = 0x1_458e_2a30;
    const VATS_MODE: usize = 0x40;
    let vats = zeroed(0x200);
    // SAFETY: a pointer of the game.
    unsafe { *crowd.town.game.global::<Object>(VATS) = vats };
    let addresses = [0, 1].map(|who| crowd.address(who));
    with_game(&mut crowd, true, &mut |game| {
        for _ in 0..cases(10_000) {
            let is_player = random.below(4) == 0;
            let who = addresses[usize::from(!is_player)];
            let middle: Object = read(read(who, place::PROCESS), process::MIDDLE);
            let forms: Vec<_> = (0..random.below(4)).map(|_| zeroed(0x40)).collect();
            let list = zeroed(0x28 * 4);
            for (place, &form) in forms.iter().enumerate() {
                // Weapons, and lights, which do no damage but are asked about as well.
                write(form, 0x1a, if random.below(3) == 0 { 0x22_u8 } else { 0x2b });
                write(list, place * 0x28, form);
            }
            write(middle, 0x288, list);
            write(middle, 0x298, forms.len() as u32);
            let damages: Vec<_> = forms.iter().map(|&form| (form, random.between(0.0, 90.0))).collect();
            let (is_fighting, uses_bare) = (!is_player && random.below(2) == 0, random.below(3) == 0);
            let (bare, best) = (random.between(0.0, 30.0), random.between(0.0, 200.0));
            let (health, scale) = (random.between(-10.0, 500.0), random.between(0.2, 3.0));
            write(who, place::CONTROLLER, if is_fighting { zeroed(0x190) } else { 0 });
            stage(|stage| {
                (stage.damages, stage.uses_bare) = (damages.clone(), uses_bare);
                (stage.bare, stage.best, stage.health, stage.scale) = (bare, best, health, scale);
            });
            let arms = Arms {
                held: damages.iter().map(|&(_, damage)| damage).collect(),
                bare: uses_bare.then_some(bare),
                best: is_fighting.then_some(best),
            };
            let damage = call!(game, 0x1_40df_e6f0, fn(Object, Object) -> f32, who, addresses[0]);
            assert_eq!(arms.damage_per_second().to_bits(), damage.to_bits(), "{arms:?}");
            let strength = call!(game, 0x1_40df_ea20, fn(Object, Object) -> f32, who, 0);
            let cached = call!(game, 0x1_40df_e680, fn(Object, Object) -> f32, who, 0);
            assert_eq!(combat_strength(health, cached).to_bits(), strength.to_bits());
            let harm = if random.below(4) == 0 { health } else { random.between(0.0, 500.0) };
            let dies = call!(game, 0x1_40e0_3c50, fn(Object, f32) -> bool, who, harm);
            assert_eq!(would_kill(health, harm), dies, "{health} {harm}");

            let arm = Arm {
                reach: random.between(0.1, 3.0),
                scale,
                is_bashing: random.below(4) == 0,
                is_in_vats: is_player && random.below(2) == 0,
            };
            const BASHES: u32 = 6 << 25;
            const STRIKE: u32 = 7 << 25;
            let posture = read::<u32>(who, place::POSTURE) & !STRIKE;
            write(who, place::POSTURE, posture | if arm.is_bashing { BASHES } else { 0 });
            write(vats, VATS_MODE, u32::from(arm.is_in_vats));
            let weapon = zeroed(0x400);
            const REACH: usize = 0x264;
            write(weapon, REACH, arm.reach);
            let instance: [usize; 2] = [weapon, 0];
            let reach = call!(game, 0x1_40df_cc00, fn(Object, *const [usize; 2]) -> f32, who, &raw const instance);
            assert_eq!(arm.attack_reach(&reaching).to_bits(), reach.to_bits(), "{arm:?}");
        }
    });
}
