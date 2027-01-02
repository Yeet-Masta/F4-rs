//! Some people who are the same here and in the game, and what is known of each.

use std::{
    ffi::c_void,
    sync::{LazyLock, Mutex, PoisonError},
};

use f4_ai::{
    combat::actor::enmity::{Person, Society, Territory},
    detection::FightReaction,
};
use f4_core::random::Random;
use f4_gameplay::factions::{
    Attitude, Member,
    relationships::{Level, Values},
};
use f4_oracle::game::Game;
use f4_world::ActorKey;
use slotmap::SlotMap;

use super::{
    player::player,
    town::{Object, PLAYER_BASE, Somebody, Town, call, owners, read, town, write, zeroed},
};

/// Places in an actor of the game.
pub mod place {
    pub const FORM_FLAGS: usize = 0x10;
    pub const NUMBER: usize = 0x14;
    pub const COUNT: usize = 0x28;
    pub const VALUES: usize = 0x58;
    pub const BASE: usize = 0xe0;
    pub const POSTURE: usize = 0x130;
    pub const FLAGS: usize = 0x2d0;
    pub const PROCESS: usize = 0x300;
    pub const CONTROLLER: usize = 0x328;
    pub const KILLER: usize = 0x384;
    pub const OTHER_FLAGS: usize = 0x43c;
    /// Only in the player.
    pub const GROUP_OF_PLAYER: usize = 0xc78;
    pub const PRISON: usize = 0xdfc;
}

/// Places in the process of an actor, and in the parts of it that only those have who are near.
pub mod process {
    pub const MIDDLE: usize = 8;
    pub const HIGH: usize = 0x10;
    pub const PACKAGE: usize = 0x20;
    pub const PACKAGE_INTERRUPTS: usize = 0x40;
    pub const FLAGS: usize = 0xde;
    pub const LEVEL: usize = 0xdf;
    pub const IS_ALARM_OVER: usize = 0xe2;
    pub const COMMANDER_IN_MIDDLE: usize = 0x3b8;
    pub const IS_SET_AGAINST_PLAYER_IN_MIDDLE: usize = 0x4b1;
    pub const ARRESTING_GUARDS_IN_HIGH: usize = 0x478;
    pub const IS_OPEN_IN_HIGH: usize = 0x575;
}

/// A fighter of the game, as far as it is asked about them from outside.
mod controller {
    pub const SIZE: usize = 0x190;
    pub const GROUP: usize = 0x40;
    pub const IS_INACTIVE: usize = 0x18c;
}

/// A group of the game, whose targets each have their handle first.
mod group {
    pub const SIZE: usize = 0x180;
    pub const TARGETS: usize = 8;
    pub const TARGET_COUNT: usize = 0x18;
    pub const TARGET_SIZE: usize = 0xd0;
}

/// Where the game has the seconds since it began.
pub const TIME: usize = 0x1_45ac_7a08;

/// What both sides know of somebody.
#[derive(Clone, Debug, Default)]
pub struct Someone {
    pub person: Person,
    /// Whom their group fights, if they are in one.
    pub targets: Option<Vec<usize>>,
    pub commander: Option<usize>,
    pub killer: Option<usize>,
    pub is_near: bool,
}

/// What the stand-ins answer.
#[derive(Default)]
struct Answers {
    addresses: Vec<Object>,
    handles: Vec<u32>,
    people: Vec<Someone>,
    /// Places of values in the game.
    values: [Object; 4],
    /// Which pairs the perks of the first one decide for, and how.
    perks: Vec<Vec<Option<bool>>>,
    /// The factions whose arrest the player resists.
    resisted: Vec<Object>,
}

static ANSWERS: LazyLock<Mutex<Answers>> = LazyLock::new(Mutex::default);

fn ask<R>(question: impl FnOnce(&Answers) -> R) -> R {
    question(&ANSWERS.lock().unwrap_or_else(PoisonError::into_inner))
}

/// Answers about somebody who is known. Everybody else is as people are usually.
fn about<R: Default>(who: Object, question: impl FnOnce(&Someone) -> R) -> R {
    ask(|answers| {
        let place = answers.addresses.iter().position(|&address| address == who);
        place.map(|place| question(&answers.people[place])).unwrap_or_default()
    })
}

/// Gives a value of somebody. It gets the part of an actor that has values.
extern "win64" fn value(owner: Object, info: Object) -> f32 {
    let kind = ask(|answers| answers.values.iter().position(|&value| value == info));
    about(owner - place::VALUES, |Someone { person, .. }| match kind {
        Some(0) => person.aggression,
        Some(1) => person.assistance,
        Some(2) => person.morality,
        Some(3) => person.spares_player,
        _ => 0.0,
    })
}

extern "win64" fn is_angry(who: Object) -> bool {
    about(who, |someone| someone.person.is_angry)
}

extern "win64" fn is_fleeing(who: Object) -> bool {
    about(who, |someone| someone.person.is_fleeing)
}

extern "win64" fn is_combatant(who: Object) -> bool {
    about(who, |someone| someone.person.is_combatant)
}

extern "win64" fn is_child(who: Object) -> bool {
    about(who, |someone| someone.person.is_child)
}

extern "win64" fn is_player_in_combat(who: Object) -> bool {
    about(who, |someone| someone.person.is_in_combat)
}

/// Says whether the player resists an arrest for crimes against a faction.
extern "win64" fn is_resisted(faction: Object) -> bool {
    ask(|answers| answers.resisted.contains(&faction))
}

/// Lets perks change whether somebody attacks somebody else.
extern "win64" fn perks(entry_point: u32, who: Object, whom: &Object, attacks: &mut bool) -> bool {
    /// What perks change here.
    const SHOULD_ATTACK: u32 = 7;
    assert_eq!(entry_point, SHOULD_ATTACK);
    let find = |address: Object| ask(|answers| answers.addresses.iter().position(|&other| other == address));
    if let (Some(who), Some(whom)) = (find(who), find(*whom)) {
        *attacks = ask(|answers| answers.perks[who][whom]).unwrap_or(*attacks);
    }
    true
}

/// Lets the game answer with these, in place of what would ask much more of it.
fn replace_all(game: &mut Game, people: &[Somebody]) {
    /// Where each has a function of their own, in the table of an actor and in that of their values.
    const IS_CHILD: usize = 0x3f0;
    const IS_IN_COMBAT: usize = 0x7f0;
    const VALUE: usize = 8;
    let mut stand_ins: Vec<(usize, *const c_void)> = vec![
        (0x1_40d9_6510, is_angry as *const c_void),
        (0x1_40d9_7220, is_fleeing as *const c_void),
        (0x1_40df_e140, is_combatant as *const c_void),
        (0x1_405a_60f0, is_resisted as *const c_void),
        (0x1_4056_0d00, perks as *const c_void),
    ];
    for (who, somebody) in people.iter().enumerate() {
        stand_ins.push((read(read(somebody.address, 0), IS_CHILD), is_child as *const c_void));
        stand_ins.push((read(read(somebody.address, place::VALUES), VALUE), value as *const c_void));
        if who == 0 {
            stand_ins.push((read(read(somebody.address, 0), IS_IN_COMBAT), is_player_in_combat as *const c_void));
        }
    }
    for (address, stand_in) in stand_ins {
        // SAFETY: the stand-ins have the signatures of the originals.
        unsafe { game.replace(address, stand_in) };
    }
}

/// People who may fight each other. The player is the first.
pub struct Crowd {
    pub town: Town,
    pub keys: Vec<ActorKey>,
    pub people: Vec<Someone>,
    perks: Vec<Vec<Option<bool>>>,
    /// The factions whose arrest the player resists.
    resisted: Vec<Object>,
    liking: Values,
    is_player_escaping: bool,
    is_alarm_over: bool,
}

impl Crowd {
    /// The player and two to five others, of whom some belong to the same factions.
    pub fn new(random: &mut Random) -> Self {
        let mut town = town();
        let address = player(&mut town);
        let person = owners().people.get(PLAYER_BASE).unwrap();
        town.people.push(Somebody { person, actor: f4_world::actor::Actor::default(), address });
        for _ in 0..2 + random.below(4) {
            let who = town.anybody(random);
            for _ in 0..random.below(3) {
                town.change_factions(who, random);
            }
        }
        let count = town.people.len();
        for _ in 0..random.below(4) {
            let pair = [random.below(count as u32) as usize, random.below(count as u32) as usize];
            if town.people[pair[0]].person.id != town.people[pair[1]].person.id {
                town.relate(pair, Level::ALL[random.below(9) as usize]);
            }
        }
        let people: Vec<_> = (0..count).map(|place| make_up(place, count, random)).collect();
        let mut keys = SlotMap::with_key();
        let perk = |random: &mut Random| (random.below(8) == 0).then(|| random.below(2) == 0);
        let perks = (0..count).map(|_| (0..count).map(|_| perk(random)).collect()).collect();
        let mut crowd = Self {
            liking: town.game.settings(0),
            keys: (0..count).map(|_| keys.insert(())).collect(),
            is_player_escaping: random.below(8) == 0,
            is_alarm_over: random.below(4) == 0,
            resisted: Vec::new(),
            town,
            people,
            perks,
        };
        for who in 1..count {
            if let Some(faction) = crowd.crime_faction(who).filter(|_| random.below(3) == 0) {
                crowd.resisted.push(faction);
            }
        }
        crowd.share_bases();
        crowd.fill_game();
        crowd
    }

    /// People with the same base defend their place alike.
    fn share_bases(&mut self) {
        for who in 1..self.people.len() {
            let base: Object = read(self.address(who), place::BASE);
            let same = (1..who).find(|&other| read::<Object>(self.address(other), place::BASE) == base);
            if let Some(same) = same {
                self.people[who].person.territory.attack_radii = self.people[same].person.territory.attack_radii;
            }
        }
    }

    /// The faction that hears of crimes against somebody, in the game.
    pub fn crime_faction(&self, who: usize) -> Option<Object> {
        Some(self.town.game_faction(self.member(who).crime_faction()?))
    }

    fn member(&self, who: usize) -> Member<'_> {
        let mut member = self.town.member(who);
        member.is_commanded = self.people[who].commander.is_some();
        member
    }

    pub fn address(&self, who: usize) -> Object {
        self.town.people[who].address
    }

    pub fn place(&self, who: ActorKey) -> usize {
        self.keys.iter().position(|&key| key == who).unwrap()
    }

    /// Lets time pass in the game, which remembers some answers for as long as no time passes.
    pub fn pass_time(&self) {
        // SAFETY: a number in the image.
        unsafe { *self.town.game.global::<f32>(TIME) += 1.0 };
    }

    /// Makes the people of the game like ours.
    pub fn fill_game(&mut self) {
        replace_all(&mut self.town.game, &self.town.people);
        let game = &self.town.game;
        let handles: Vec<_> = (0..self.people.len()).map(|who| prepare(game, self.address(who), who)).collect();
        for (who, someone) in self.people.iter().enumerate() {
            fill(self.address(who), who == 0, someone, &handles);
        }
        /// Where the game has the handle of the player, and the menu for conversations.
        const PLAYER_HANDLE: usize = 0x1_45aa_4390;
        const CONVERSATION: usize = 0x1_458c_eb30;
        /// Where that menu says that hits of friends count less.
        const FORGIVES_ONCE: usize = 0x4c;
        let conversation = zeroed(0x400);
        write(conversation, FORGIVES_ONCE, true);
        // SAFETY: a number and a pointer of the game.
        unsafe {
            *game.global::<u32>(PLAYER_HANDLE) = handles[0];
            *game.global::<Object>(CONVERSATION) = conversation;
        }
        write(self.address(0), place::PRISON, if self.is_player_escaping { 0x80_u8 } else { 0 });
        let process: Object = read(self.address(0), place::PROCESS);
        write(process, process::IS_ALARM_OVER, self.is_alarm_over);
        /// Aggression, assistance, morality, and sparing the player.
        const VALUES: [usize; 4] = [0x10, 0x40, 0x158, 0x418];
        let all_values = call!(game, 0x1_4006_b1f0, fn(usize) -> Object, 0);
        *ANSWERS.lock().unwrap_or_else(PoisonError::into_inner) = Answers {
            addresses: self.town.people.iter().map(|somebody| somebody.address).collect(),
            handles,
            people: self.people.clone(),
            values: VALUES.map(|place| read(all_values, place)),
            perks: self.perks.clone(),
            resisted: self.resisted.clone(),
        };
    }

    /// The handle by which the game knows somebody.
    pub fn handle(&self, who: usize) -> u32 {
        ask(|answers| answers.handles[who])
    }
}

/// Somebody of whom both sides will know the same.
fn make_up(place: usize, count: usize, random: &mut Random) -> Someone {
    let is_player = place == 0;
    let mut is = |percent: u32| random.below(100) < percent;
    let (is_commanded, is_fighting, is_inactive) = (!is_player && is(15), is(50), is(20));
    let mut person = Person {
        is_companion: !is_player && is(25),
        is_guard: !is_player && is(25),
        is_child: is(10),
        is_dead: !is_player && is(10),
        is_in_combat: is_fighting && !is_inactive,
        is_fleeing: is(20),
        is_aggressor: is(40),
        is_combatant: is(15),
        is_attacked_on_sight: is(30),
        was_angered: !is_player && is(25),
        is_angry: !is_player && is(30),
        is_being_arrested: is(15),
        is_set_against_player: is(10),
        ..Person::default()
    };
    let has_radii = is(40);
    person.territory = Territory { attack_radii: None, is_open: is(25), is_ignored_by_package: is(25) };
    let is_near = is_player || is(75);
    if has_radii {
        person.territory.attack_radii = Some([0; 2].map(|_| (random.below(2) * 300) as u16));
    }
    let mut value = || random.integer_between(-3, 9) as f32 / 2.0;
    [person.aggression, person.assistance, person.morality] = [value(), value(), value()];
    person.spares_player = random.below(2) as f32;
    let other = |random: &mut Random| random.below(count as u32) as usize;
    let targets = is_fighting.then(|| (0..random.below(4)).map(|_| other(random)).collect());
    Someone {
        commander: (is_commanded && place > 0).then(|| random.below(place as u32) as usize),
        killer: (person.is_dead && random.below(4) != 0).then(|| other(random)),
        person,
        targets,
        is_near,
    }
}

/// Gives somebody of the game a process and a handle.
fn prepare(game: &Game, who: Object, number: usize) -> u32 {
    write(who, place::NUMBER, 0x1000 + number as u32);
    write(who, place::COUNT, read::<u32>(who, place::COUNT) | 0x100);
    // The player also gets new ones, as the old ones know what the player thought of people in an earlier crowd.
    let process = zeroed(0xf0);
    call!(game, 0x1_40e2_8120, fn(Object) -> Object, process);
    write(who, place::PROCESS, process);
    game.havok();
    call!(game, 0x1_40e3_4d00, fn(Object), process);
    let mut handle = 0_u32;
    call!(game, 0x1_4002_29c0, fn(&mut u32, Object) -> Object, &mut handle, who);
    assert_ne!(handle, 0);
    handle
}

/// Writes what is known of somebody into the game.
fn fill(who: Object, is_player: bool, someone: &Someone, handles: &[u32]) {
    let bit = |is: bool, place: u32| u32::from(is) << place;
    let Someone { person, targets, commander, killer, is_near, .. } = someone;
    let is_commanded = commander.is_some();
    // New people do not count until the game has them in the world.
    const IS_NOT_READY: u32 = 1 << 21;
    write(who, place::FORM_FLAGS, read::<u32>(who, place::FORM_FLAGS) & !(1 << 11 | 1 << 5 | IS_NOT_READY));
    const DEAD: u32 = 2;
    const LIFE: u32 = 0x1e_0000;
    let posture = read::<u32>(who, place::POSTURE) & !LIFE;
    write(who, place::POSTURE, posture | if person.is_dead { DEAD << 17 } else { 0 });
    write(who, place::FLAGS, bit(person.is_companion, 26) | bit(person.is_guard, 30));
    let other_flags = bit(person.was_angered, 11) | bit(person.is_attacked_on_sight, 15) | bit(is_commanded, 16);
    write(who, place::OTHER_FLAGS, other_flags);
    write(who, place::KILLER, killer.map_or(0, |killer| handles[killer]));

    let process: Object = read(who, place::PROCESS);
    let [middle, high]: [Object; 2] = [process::MIDDLE, process::HIGH].map(|part| read(process, part));
    write(process, process::LEVEL, u8::from(!is_near));
    write(process, process::FLAGS, u8::from(person.is_aggressor) << 2);
    write(process, process::PACKAGE, usize::from(person.territory.is_ignored_by_package));
    write(process, process::PACKAGE_INTERRUPTS, u8::from(!person.territory.is_ignored_by_package) << 6);
    write(middle, process::COMMANDER_IN_MIDDLE, commander.map_or(0, |commander| handles[commander]));
    write(middle, process::IS_SET_AGAINST_PLAYER_IN_MIDDLE, person.is_set_against_player);
    write(high, process::ARRESTING_GUARDS_IN_HIGH, i32::from(person.is_being_arrested));
    write(high, process::IS_OPEN_IN_HIGH, person.territory.is_open);

    /// Where a base has whether its radii count, and the last two of them.
    const HAS_RADII: usize = 0x100;
    const ATTACK_RADII: usize = 0x106;
    let (base, radii) = (read(who, place::BASE), person.territory.attack_radii);
    write(base, HAS_RADII, bit(radii.is_some(), 20));
    write(base, ATTACK_RADII, radii.unwrap_or_default());

    let group = targets.as_ref().map_or(0, |targets| {
        let list = zeroed(group::TARGET_SIZE * targets.len().max(1));
        for (place, &target) in targets.iter().enumerate() {
            write(list, place * group::TARGET_SIZE, handles[target]);
        }
        let group = zeroed(group::SIZE);
        write(group, group::TARGETS, list);
        write(group, group::TARGET_COUNT, targets.len() as u32);
        group
    });
    if is_player {
        write(who, place::GROUP_OF_PLAYER, group);
    } else {
        let controller = if group == 0 { 0 } else { zeroed(controller::SIZE) };
        if controller != 0 {
            write(controller, controller::GROUP, group);
            write(controller, controller::IS_INACTIVE, !person.is_in_combat);
        }
        write(who, place::CONTROLLER, controller);
    }
}

fn as_reaction(attitude: Attitude) -> FightReaction {
    match attitude {
        Attitude::Neutral => FightReaction::Neutral,
        Attitude::Enemy => FightReaction::Enemy,
        Attitude::Ally => FightReaction::Ally,
        Attitude::Friend => FightReaction::Friend,
    }
}

impl Society for Crowd {
    fn player(&self) -> ActorKey {
        self.keys[0]
    }

    fn person(&self, who: ActorKey) -> Person {
        let Someone { person, killer, .. } = &self.people[self.place(who)];
        Person { killer: killer.map(|killer| self.keys[killer]), ..*person }
    }

    fn reaction(&self, who: ActorKey, whom: ActorKey) -> FightReaction {
        let [who, whom] = [who, whom].map(|key| self.place(key));
        if whom == 0 {
            // `factions` compares what people think of the player, which depends on all their crimes.
            let game = &self.town.game;
            let (here, there) = (self.address(who), self.address(0));
            let number = call!(game, 0x1_40da_3190, fn(Object, Object, bool) -> i32, here, there, false);
            return as_reaction(Attitude::from_number(number));
        }
        let [one, other] = [who, whom].map(|place| self.member(place));
        let level = self.town.relationships.level([who, whom].map(|place| self.town.people[place].person.id));
        as_reaction(one.attitude(&other, self.liking.value(level), &self.liking, owners()))
    }

    fn commander(&self, who: ActorKey) -> Option<ActorKey> {
        Some(self.keys[self.people[self.place(who)].commander?])
    }

    fn is_fighting(&self, who: ActorKey, whom: ActorKey) -> bool {
        self.targets(who).contains(&whom)
    }

    fn targets(&self, who: ActorKey) -> Vec<ActorKey> {
        let targets = self.people[self.place(who)].targets.iter().flatten();
        targets.map(|&target| self.keys[target]).collect()
    }

    fn is_resisted_by_player(&self, who: ActorKey) -> bool {
        self.crime_faction(self.place(who)).is_some_and(|faction| self.resisted.contains(&faction))
    }

    fn is_player_escaping(&self) -> bool {
        self.is_player_escaping
    }

    fn is_alarm_over(&self) -> bool {
        self.is_alarm_over
    }

    fn with_perks(&self, who: ActorKey, whom: ActorKey, attacks: bool) -> bool {
        self.perks[self.place(who)][self.place(whom)].unwrap_or(attacks)
    }
}
