//! Whole fights: several groups, for which the same happens on both sides. After each step, both have asked for the same
//! things to be done in the same order, have used as many random numbers, and would write the same save.

use f4_ai::combat::{
    controller::{Fights, Group, GroupId, Joining, Saved},
    group::{ClusterSettings, HuntSettings, Moment, Squad, SquadSettings},
    state::Place,
};
use f4_core::random::Random;
use f4_oracle::game::{Game, game};
use f4_save::{FormNumbers, Writer};
use f4_world::time::Clock;
use glam::Vec3;
use proptest::prelude::*;

use super::{
    buffers::{Saving, prepare},
    original::{Original, at, listed, next_number, play, squad},
    stage::{Object, Shared, set_time},
    world::{DOORS, PEOPLE, PLAYER, Store, World, actor, awareness, door, who},
};

/// Nothing about groups in saves has changed since this version.
pub const NEWEST: u8 = 24;

type One = unsafe extern "win64" fn(usize);
type Two = unsafe extern "win64" fn(usize, usize) -> bool;
type Three = unsafe extern "win64" fn(usize, usize, usize) -> bool;
type Four = unsafe extern "win64" fn(usize, usize, usize, usize) -> u32;

/// Runs as many cases, or as many as `PROPTEST_CASES` says.
pub fn cases(count: u32) -> ProptestConfig {
    let cases = std::env::var("PROPTEST_CASES").ok().and_then(|cases| cases.parse().ok()).unwrap_or(count);
    ProptestConfig { failure_persistence: None, cases, max_shrink_iters: 200, ..ProptestConfig::default() }
}

/// The game's list of things of a fight that the save has already.
pub struct Written(#[expect(dead_code, reason = "they only have to stay")] [Object; 2]);

impl Written {
    pub fn new(game: &Game) -> Self {
        /// Where the end of each list in a hash table points to.
        const END: usize = 0x1_4378_9d2c;
        const SHARED: usize = 0x1_45a7_3640;
        const OWN: usize = 0x8e8;

        let mut lists = [Object::new(0x40), Object::new(0x40)];
        let [own, shared] = &mut lists;
        own.set(0x18, END);
        shared.set(8 + 0x18, END);
        // SAFETY: a variable of the thread and a pointer in the image.
        unsafe {
            *game.thread_local::<usize>(OWN) = own.address();
            *game.global::<usize>(SHARED) = shared.address();
        }
        Self(lists)
    }
}

/// Both sides of the same fights.
pub struct Both {
    pub world: World,
    pub fights: Fights<Squad>,
    pub store: Store,
    pub settings: SquadSettings,
    pub random: Random,
    pub theirs: Original,
    pub now: f32,
    ticks: u32,
}

impl Both {
    pub fn new(game: &mut Game, seed: u32) -> Self {
        prepare(game);
        let mut dice = Random::new(seed);
        let mut shared = Shared::default();
        // Each setting is its own or a made-up value.
        let is_varied = dice.below(2) == 0;
        // The game divides by some of them, or by what comes of them.
        let seed = loop {
            let seed = if is_varied { dice.number() } else { 0 };
            let hunt: HuntSettings = game.settings(seed);
            let HuntSettings { alert_score, lost_score, event_score, attack_score, center_score, .. } = hunt;
            let scores = [alert_score, lost_score, event_score, attack_score, center_score];
            let weight = game.settings::<ClusterSettings>(seed).gaze_weight;
            if scores.iter().all(|&score| score > 0.0) && hunt.member_distance != 0.0 && weight > 0.0 {
                break seed;
            }
        };
        let mut settings = SquadSettings {
            times: shared.vary(game, seed),
            knowledge: shared.vary(game, seed),
            notice: shared.vary(game, seed),
            stealth: shared.vary(game, seed),
            hunt: shared.vary(game, seed),
            clusters: shared.vary(game, seed),
            strength: shared.vary(game, seed),
            lines: shared.vary(game, seed),
        };
        shared.adjust(&mut settings.times);
        shared.adjust(&mut settings.knowledge);
        shared.adjust(&mut settings.stealth);
        let world = World::new(&mut dice);
        let theirs = Original::new(game, &world);
        // SAFETY: nobody else uses the game's random numbers now.
        let random = game.random(dice.number());
        Self { world, fights: Fights::default(), store: Store::default(), settings, random, theirs, now: 1.0, ticks: 0 }
    }

    /// Lets time pass, and changes the world.
    pub fn go_on(&mut self, game: &Game, seconds: f32, dice: &mut Random) {
        self.now += seconds;
        self.world.clock = set_time(game, self.now);
        self.world.change(dice);
        self.sync(game);
    }

    /// Makes the world the same for both. Whoever is not in their group any more has stopped to fight.
    pub fn sync(&mut self, game: &Game) {
        for (who, person) in self.world.people.iter_mut().enumerate() {
            let group = person.group.and_then(|id| self.fights.group(GroupId(id)));
            if !group.is_some_and(|squad| squad.is_member(actor(who))) {
                (person.group, person.has_fighter) = (None, false);
                self.theirs.leave(who);
            }
        }
        self.store.gone = self.world.gone();
        self.theirs.arrange(game, &self.world);
    }

    pub fn clock(&self) -> Clock {
        self.world.clock
    }

    /// Does something with our side.
    pub fn with<R>(
        &mut self,
        action: impl FnOnce(&mut Fights<Squad>, &mut Moment<'_, World>, &mut dyn FnMut() -> f32) -> R,
    ) -> R {
        let clock = self.clock();
        let Self { world, fights, store, settings, random, ticks, .. } = self;
        let mut moment = Moment { scene: world, clusters: &mut store.clusters, settings, random, clock };
        action(fights, &mut moment, &mut || {
            *ticks += 1;
            // A little slower, as the game cuts parts of a hundredth off.
            *ticks as f32 * 0.00999
        })
    }

    pub fn ids(&self) -> Vec<GroupId> {
        self.fights.groups().map(|(id, _)| id).collect()
    }

    /// What we save for a group.
    pub fn save(&self, id: GroupId) -> Vec<u8> {
        save(self.fights.group(id).unwrap(), &self.store, self.clock())
    }

    /// Whether both are the same now.
    fn compare(&mut self, game: &mut Game, step: &str) -> Result<(), TestCaseError> {
        prop_assert_eq!(&std::mem::take(&mut self.world.deeds), &self.theirs.take_deeds(), "deeds of {}", step);
        let groups = self.theirs.groups();
        // SAFETY: groups of the game begin with their number.
        let numbers: Vec<_> = groups.iter().map(|&group| GroupId(unsafe { *at::<u32>(group + squad::ID) })).collect();
        prop_assert_eq!(self.ids(), numbers, "groups after {}", step);
        for (id, &group) in self.ids().into_iter().zip(&groups) {
            // Nobody asks an empty group for anything any more. The original leaves some things in it.
            if self.fights.group(id).unwrap().is_empty() {
                continue;
            }
            let mut theirs = save_theirs(game, group);
            let mut ours = self.save(id);
            let squad = self.fights.group(id).unwrap();
            [&mut ours, &mut theirs].into_iter().for_each(|data| sort_board(data, squad, &self.store, self.clock()));
            if ours != theirs {
                let (members, targets) = {
                    let squad = self.fights.group(id).unwrap();
                    (squad.members().map(who).collect::<Vec<_>>(), squad.targets().map(who).collect::<Vec<_>>())
                };
                let first = ours.iter().zip(&theirs).position(|(one, other)| one != other);
                prop_assert!(
                    false,
                    "group {} after {}: {} and {} bytes, other from {:?} on; members {:?}, targets {:?}\n{}",
                    id.0,
                    step,
                    ours.len(),
                    theirs.len(),
                    first,
                    members,
                    targets,
                    describe(&ours, &theirs),
                );
            }
        }
        for who in 0..PEOPLE {
            prop_assert_eq!(self.world.people[who].group, self.theirs.group_of(who), "group of {} after {}", who, step);
        }
        prop_assert_eq!(self.world.areas, self.theirs.areas());
        prop_assert_eq!(self.random.number(), next_number(game), "random numbers of {}", step);
        Ok(())
    }
}

/// The bytes around the first difference, and as numbers.
pub fn describe(ours: &[u8], theirs: &[u8]) -> String {
    let first = ours.iter().zip(theirs).position(|(one, other)| one != other);
    let start = first.unwrap_or(0).saturating_sub(12);
    let part = |bytes: &[u8]| {
        let bytes = &bytes[start.min(bytes.len())..(start + 32).min(bytes.len())];
        format!("{bytes:02x?}")
    };
    format!("{}\n{}", part(ours), part(theirs))
}

pub fn save(squad: &Squad, store: &Store, clock: Clock) -> Vec<u8> {
    let mut forms = FormNumbers::default();
    let mut writer = Writer::new(&mut forms);
    squad.save(store, store, &mut Saved::default(), clock, &mut writer);
    writer.finish()
}

/// Puts what is on the board at the end of a saved group in order, as the game has it in that of its memory.
pub fn sort_board(data: &mut Vec<u8>, squad: &Squad, store: &Store, clock: Clock) {
    let mut forms = FormNumbers::default();
    let mut writer = Writer::new(&mut forms);
    squad.board.save(store, &mut Saved::default(), clock, &mut writer);
    let start = data.len() - writer.finish().len();
    // None of these counts is larger than what fits into the six bits of a byte.
    let count = |byte: u8| {
        assert_eq!(byte & 3, 0);
        usize::from(byte >> 2)
    };
    let mut rest = &data[start + 1..];
    let mut values = Vec::new();
    for _ in 0..count(data[start]) {
        let name = 2 + usize::from(u16::from_le_bytes([rest[0], rest[1]]));
        let (value, others) = rest.split_at(name + 1 + count(rest[name]));
        let mut value = value.to_vec();
        if value[2..name] == *b"CombatGroupMemberKilledSet" {
            // The numbers of people, behind the length and the count.
            let mut people: Vec<[u8; 3]> = value[name + 2..].as_chunks().0.to_vec();
            people.sort_unstable();
            value.splice(name + 2.., people.into_flattened());
        }
        values.push(value);
        rest = others;
    }
    values.sort_unstable();
    let sorted = [values.concat(), rest.to_vec()].concat();
    data.truncate(start + 1);
    data.extend(sorted);
}

/// What the game saves for a group, with the numbers that ours has for clusters instead of their addresses.
pub fn save_theirs(game: &mut Game, group: usize) -> Vec<u8> {
    let _written = Written::new(game);
    let mut buffer = Saving::new();
    // SAFETY: `CombatGroup::SaveGame`, and lists of a group of the game.
    let clusters = unsafe {
        play(game, |game| {
            game.function::<unsafe extern "win64" fn(usize, *mut Saving)>(0x1_4102_ef20)(group, &mut buffer);
        });
        let of_members = listed::<[usize; 3]>(group, squad::MEMBERS).into_iter().map(|[_, _, cluster]| cluster);
        of_members.chain(listed(group, squad::CLUSTERS)).filter(|&cluster| cluster != 0).collect::<Vec<_>>()
    };
    let mut data = buffer.written().to_vec();
    let mut known: Vec<usize> = Vec::new();
    for cluster in clusters {
        if !known.contains(&cluster) {
            known.push(cluster);
        }
    }
    for (index, cluster) in known.into_iter().enumerate() {
        let number = (index as u64 + 1) * 2;
        let mut place = 0;
        while place + 8 <= data.len() {
            let word = u64::from_le_bytes(data[place..place + 8].try_into().unwrap());
            if word & !1 == cluster as u64 {
                data[place..place + 8].copy_from_slice(&(number | word & 1).to_le_bytes());
                place += 8;
            } else {
                place += 1;
            }
        }
    }
    data
}

/// Somebody, but not that one.
fn other_than(one: usize, dice: &mut Random) -> usize {
    (one + 1 + dice.below(PEOPLE as u32 - 1) as usize) % PEOPLE
}

/// Does one thing on both sides. Gives its name.
#[expect(clippy::too_many_lines, reason = "it is a list of steps, which have nothing to do with each other")]
fn step(both: &mut Both, game: &mut Game, dice: &mut Random) -> Result<String, TestCaseError> {
    let one = dice.below(PEOPLE as u32) as usize;
    let other = other_than(one, dice);
    let ids = both.ids();
    let pick = dice.below(ids.len().max(1) as u32) as usize;
    let is_empty = |id: GroupId| both.fights.group(id).unwrap().is_empty();
    let chosen = ids.get(pick).copied().zip(both.theirs.groups().get(pick).copied()).filter(|&(id, _)| !is_empty(id));
    let (manager, first, second) = (both.theirs.manager(), both.theirs.person(one), both.theirs.person(other));
    let kind = dice.below(42);
    let own = both.world.people[one].group.map(GroupId).filter(|_| both.world.people[one].has_fighter);

    // SAFETY: the methods of `CombatGroup` and `CombatManager` that are named, for groups and people that there are.
    unsafe {
        let name = match (kind, chosen) {
            (0..3, _) | (_, None) => {
                if one == PLAYER || !both.world.people[one].is_there || !both.world.people[other].is_there {
                    return Ok("nothing".into());
                }
                let theirs = play(game, |game| game.function::<Three>(0x1_4108_4ba0)(manager, first, second));
                let joining = both.with(|fights, moment, _| fights.fight(actor(one), own, actor(other), moment));
                if let Joining::Begins(id) = joining {
                    both.world.people[one].group = Some(id.0);
                    both.world.people[one].has_fighter = true;
                }
                prop_assert_eq!(joining != Joining::Refused, theirs, "AddCombatant {} {}", one, other);
                "AddCombatant"
            }
            (3..9, Some((id, group))) => {
                // Nobody is in two groups.
                let group_of = both.world.people[one].group;
                if !both.world.people[one].is_there || group_of.is_some_and(|own| own != id.0) {
                    return Ok("nothing".into());
                }
                let theirs = play(game, |game| {
                    let is_in = game.function::<Two>(0x1_4102_6550)(group, first);
                    if is_in {
                        both.theirs.join(one, group);
                    }
                    is_in
                });
                let ours = both.with(|fights, moment, _| fights.enlist(id, actor(one), moment.scene));
                if ours {
                    both.world.people[one].group = Some(id.0);
                    both.world.people[one].has_fighter = one != PLAYER;
                }
                prop_assert_eq!(ours, theirs, "AddMember {}", one);
                "AddMember"
            }
            (9..13, Some((id, group))) => {
                if !both.world.people[one].is_there {
                    return Ok("nothing".into());
                }
                let theirs = play(game, |game| game.function::<Two>(0x1_4102_5d50)(group, first));
                let ours = both.with(|fights, moment, _| fights.target(id, actor(one), moment));
                prop_assert_eq!(ours, theirs, "AddTarget {}", one);
                "AddTarget"
            }
            (13, Some((id, group))) => {
                let is_target = dice.below(2) == 0;
                play(game, |game| {
                    game.function::<Two>(if is_target { 0x1_4102_5f10 } else { 0x1_4102_6770 })(group, first);
                });
                let squad = both.fights.group_mut(id).unwrap();
                if is_target {
                    squad.remove_target(actor(one));
                } else {
                    squad.remove_member(actor(one));
                }
                "RemoveMember or RemoveTarget"
            }
            (14, Some((id, group))) => {
                let is_more = dice.below(2) == 0;
                play(game, |game| {
                    game.function::<Two>(if is_more { 0x1_4102_6d20 } else { 0x1_4102_6d70 })(group, first);
                });
                let squad = both.fights.group_mut(id).unwrap();
                if is_more {
                    squad.add_attacker(actor(one));
                } else {
                    squad.remove_attacker(actor(one));
                }
                "IncrementAttackerCount"
            }
            (15..23, Some((id, group))) => {
                let squad = both.fights.group(id).unwrap();
                let (members, targets): (Vec<_>, Vec<_>) = (squad.members().collect(), squad.targets().collect());
                if members.is_empty() || targets.is_empty() {
                    return Ok("nothing".into());
                }
                let member = who(members[dice.below(members.len() as u32) as usize]);
                let target = who(targets[dice.below(targets.len() as u32) as usize]);
                if !both.world.people[member].is_there || !both.world.people[target].is_there {
                    return Ok("nothing".into());
                }
                let look = awareness(dice);
                both.world.looks.insert((member, target), Some(look));
                both.sync(game);
                let look_address = both.theirs.look(member, target);
                let people = [member, target].map(|who| both.theirs.person(who));
                let theirs =
                    play(game, |game| game.function::<Four>(0x1_4102_7800)(group, people[0], people[1], look_address));
                let ours = both.with(|fights, moment, _| {
                    fights.group_mut(id).unwrap().hear(actor(member), actor(target), &look, moment)
                });
                prop_assert_eq!(ours.map_or(0, |priority| priority as u32 + 1), theirs, "UpdateDetection");
                "UpdateDetection"
            }
            (23, Some((id, group))) => {
                if !both.world.people[one].is_there || !both.world.people[other].is_there {
                    return Ok("nothing".into());
                }
                play(game, |game| game.function::<Three>(0x1_4102_91b0)(group, first, second));
                both.with(|fights, moment, _| {
                    fights.group_mut(id).unwrap().be_attacked(actor(one), actor(other), moment);
                });
                "NotifyMemberAttacked"
            }
            (24, Some((id, group))) => {
                if !both.world.people[one].is_there || !both.world.people[other].is_there {
                    return Ok("nothing".into());
                }
                let has_attacker = dice.below(4) != 0;
                let attacker = if has_attacker { second } else { 0 };
                play(game, |game| game.function::<Three>(0x1_4102_9300)(group, first, attacker));
                let attacker = has_attacker.then(|| actor(other));
                both.with(|fights, moment, _| {
                    fights.group_mut(id).unwrap().be_bereaved(actor(one), attacker, moment);
                });
                "NotifyMemberKilled"
            }
            (25 | 26, Some((id, group))) => {
                let pick = dice.below(ids.len() as u32) as usize;
                let (with, other_group) = (ids[pick], both.theirs.groups()[pick]);
                if with == id || is_empty(with) {
                    return Ok("nothing".into());
                }
                let theirs = play(game, |game| game.function::<Two>(0x1_4102_6dc0)(group, other_group));
                let ours = both.with(|fights, moment, _| fights.merge(id, with, moment));
                prop_assert_eq!(ours.is_some(), theirs, "MergeGroups");
                "MergeGroups"
            }
            (27, _) => {
                play(game, |game| game.function::<Two>(0x1_4108_4740)(manager, 1));
                both.with(|fights, moment, _| fights.remove_empty(moment));
                "UpdateMainThread"
            }
            (28, Some((id, group))) => {
                if both.fights.group(id).unwrap().hunt().is_none() {
                    return Ok("nothing".into());
                }
                let position = both.world.people[one].position + Vec3::splat(dice.between(-300.0, 300.0));
                let place = Place { position, ..both.world.people[one].place() };
                let theirs = both.theirs.place(&place);
                play(game, |game| {
                    game.function::<unsafe extern "win64" fn(usize, *const ([f32; 4], usize))>(0x1_4102_d5a0)(
                        group, &theirs,
                    );
                });
                let settings = both.settings.hunt;
                both.fights.group_mut(id).unwrap().finish_place(&place, &settings);
                "InvestigatedSearchLocation"
            }
            (29 | 30, Some((id, group))) => {
                let Some(hunt) = both.fights.group_mut(id).unwrap().hunt_mut() else { return Ok("nothing".into()) };
                let index = dice.below(DOORS as u32) as usize;
                let address = match dice.below(4) {
                    0 => 0x1_4102_df60,
                    1 => 0x1_4102_df80,
                    2 => 0x1_4102_dfa0,
                    _ => 0x1_4102_dfc0,
                };
                if !both.world.doors[index].1 {
                    return Ok("nothing".into());
                }
                let their_door = both.theirs.door(index);
                play(game, |game| game.function::<Two>(address)(group, their_door));
                match address {
                    0x1_4102_df60 => hunt.finish_door(door(index)),
                    0x1_4102_df80 => hunt.fail_door(door(index)),
                    0x1_4102_dfa0 => hunt.reserve_door(door(index), true),
                    _ => hunt.reserve_door(door(index), false),
                }
                "InvestigatedSearchDoor and its like"
            }
            (31, Some((id, group))) => {
                if !both.world.people[one].is_there {
                    return Ok("nothing".into());
                }
                play(game, |game| game.function::<Two>(0x1_4102_d290)(group, first));
                both.fights.group_mut(id).unwrap().set_searcher(Some(actor(one)));
                "SetSearchingMember"
            }
            (32, Some((id, group))) => {
                let level = dice.below(2);
                if !both.world.people[one].is_there || (level == 0) != (both.world.people[one].level == 0) {
                    return Ok("nothing".into());
                }
                play(game, |game| game.function::<Four>(0x1_4102_ef00)(group, first, 1, level as usize));
                both.with(|fights, moment, _| fights.group(id).unwrap().watch_targets(actor(one), moment.scene));
                "ChangeMemberProcessLevel"
            }
            (34 | 35, Some(_)) => {
                let (Some(own), true) = (own, both.world.people[one].is_there) else { return Ok("nothing".into()) };
                // Now and then somebody turns against the player, with whom they may be.
                let target = if dice.below(2) == 0 { PLAYER } else { other };
                if one == PLAYER || target == one || !both.world.people[target].is_there {
                    return Ok("nothing".into());
                }
                let people = (both.theirs.controller(one), both.theirs.person(target));
                play(game, |game| game.function::<Two>(0x1_4089_de40)(people.0, people.1));
                let new = both.with(|fights, moment, _| fights.turn_against(actor(one), own, actor(target), moment));
                both.world.people[one].group = Some(new.0);
                both.theirs.note_group(one);
                "AddTarget of CombatController"
            }
            (33, _) => {
                // Who comes back gets into nobody's lists by that.
                let person = &mut both.world.people[one];
                let is_in_list = |squad: &Squad| squad.is_member(actor(one)) || squad.is_target(actor(one));
                let is_known = both.fights.groups().any(|(_, squad)| is_in_list(squad));
                if person.is_there && is_known && one != PLAYER {
                    person.is_there = false;
                }
                both.sync(game);
                "nobody"
            }
            (38, Some((id, group))) => {
                let person = &both.world.people[one];
                if one == PLAYER || !person.is_there || person.group.is_some() {
                    return Ok("nothing".into());
                }
                let target = person.target.filter(|&target| both.world.people[target].is_there);
                // No group is at the second address.
                let (id, group) = if dice.below(2) == 0 { (id, group) } else { (GroupId(0), 8) };
                both.theirs.enter(one, group);
                let controller = both.theirs.controller(one);
                play(game, |game| game.function::<Two>(0x1_4089_fd00)(controller, 0));
                let new = both.with(|fights, moment, _| fights.return_to(id, actor(one), target.map(actor), moment));
                both.world.people[one].group = Some(new.0);
                both.world.people[one].has_fighter = true;
                both.theirs.note_group(one);
                "InitLoadGame of CombatController"
            }
            (36 | 37, Some(_)) => {
                play(game, |game| game.function::<Two>(0x1_4108_4610)(manager, 0));
                both.with(|fights, moment, milliseconds| fights.update_squads(moment, milliseconds));
                "Update of CombatManager"
            }
            (_, Some(_)) => {
                let groups = both.theirs.groups();
                for (id, group) in ids.into_iter().zip(groups) {
                    if both.fights.group(id).unwrap().is_empty() {
                        continue;
                    }
                    play(game, |game| game.function::<One>(0x1_4102_5c00)(group));
                    both.with(|fights, moment, milliseconds| {
                        fights.group_mut(id).unwrap().update(moment, milliseconds);
                    });
                }
                "Update"
            }
        };
        Ok(format!("{name} ({one}, {other})"))
    }
}

/// Lets so many things happen, and compares both sides after each.
pub fn go_through(both: &mut Both, game: &mut Game, dice: &mut Random, steps: usize) -> Result<(), TestCaseError> {
    let mut history = Vec::new();
    for _ in 0..steps {
        let seconds = [0.0, 0.1, dice.between(0.0, 2.0), dice.between(0.0, 15.0)][dice.below(4) as usize];
        both.go_on(game, seconds, dice);
        let name = step(both, game, dice)?;
        history.push(name.clone());
        // Where clues have no weight at all, the game divides by 0. Ours takes the place of one of them.
        if both.theirs.searches_nowhere() {
            return Err(TestCaseError::reject("the game searches nowhere"));
        }
        both.compare(game, &name).map_err(|error| TestCaseError::fail(format!("{error}\nafter {history:?}")))?;
    }
    Ok(())
}

proptest! {
    #![proptest_config(cases(1_000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn whole_fights_go_the_same_way(seed: u32, steps in 1_usize..60) {
        let mut game = game();
        let mut dice = Random::new(seed);
        let mut both = Both::new(&mut game, seed);
        go_through(&mut both, &mut game, &mut dice, steps)?;
    }
}
