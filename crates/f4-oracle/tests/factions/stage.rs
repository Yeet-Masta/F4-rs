//! People who see crimes: the same ones here and in the game, who notice, attack and help each other alike.

use std::{
    ffi::c_void,
    mem, ptr,
    sync::{LazyLock, Mutex, MutexGuard, PoisonError},
};

use f4_core::random::Random;
use f4_forms::{Form, FormId, FormType, Link, faction::Faction, global::Global, person::Person};
use f4_gameplay::{
    crime::{
        Consequence, CrimeKey, CrimeKind, Date, Law, Now, People,
        law::{Happening, Message, Rules, Scene, Warnings},
        people::{Cause, Condition, Warning},
    },
    factions::{Factions, Member, relationships::Level},
};
use f4_oracle::{
    game::{Game, text},
    records::GameForm,
};
use f4_world::{ActorKey, Reference, ReferenceKey, References, ownership::Who};

use super::{
    player::player,
    town::{Object, PLAYER_BASE, PROCESS_LISTS, Town, call, clear_table, owners, read, town, write, zeroed},
};

/// What somebody did or was told, in numbers that both sides have. People are numbered by their places on the stage.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// Somebody says a line about a target to or about somebody.
    Said {
        who: usize,
        line: i32,
        target: usize,
        partner: Option<usize>,
    },
    Noticed(usize, usize),
    Fought(usize, usize),
    Alarmed(usize),
    CalledForHelp(usize),
    Warned(usize, Option<FormId>),
    /// The kind of message, and the number in it.
    Read(&'static str, u32),
    Bounty(FormId, u32, u32),
    Attacked(usize, usize, bool),
    Killed(usize, Option<usize>, bool, i32),
    Trespassed(usize),
    Assaulted,
    Murdered,
    StoleHorse,
    WellKnown,
    CalmedDown,
}

/// What the stand-ins answer, and what the game said.
#[derive(Default)]
struct Answers {
    /// The people, of whom the player is the first.
    people: Vec<Object>,
    /// How well each notices each other.
    detection: Vec<Vec<i32>>,
    fights_guard: bool,
    favor_cost: f32,
    attacks: Vec<Vec<bool>>,
    helps: Vec<Vec<bool>>,
    combatants: Vec<bool>,
    looked_for: Vec<Vec<bool>>,
    fighting: Vec<bool>,
    sneaking: Vec<bool>,
    is_horse: bool,
    owner: Object,
    faction_of_place: Object,
    events: Vec<Event>,
    lost_crimes: usize,
}

static ANSWERS: Mutex<Option<Answers>> = Mutex::new(None);

fn with<R>(action: impl FnOnce(&mut Answers) -> R) -> R {
    let mut answers: MutexGuard<'_, _> = ANSWERS.lock().unwrap_or_else(PoisonError::into_inner);
    action(answers.get_or_insert_default())
}

fn place(answers: &Answers, who: Object) -> Option<usize> {
    answers.people.iter().position(|&other| other == who)
}

fn ask<T: Copy>(table: impl FnOnce(&Answers) -> &Vec<Vec<T>>, who: Object, whom: Object, unknown: T) -> T {
    with(|answers| match (place(answers, who), place(answers, whom)) {
        (Some(who), Some(whom)) => table(answers)[who][whom],
        _ => unknown,
    })
}

extern "win64" fn detection(who: Object, whom: Object, _: i32) -> i32 {
    ask(|answers| &answers.detection, who, whom, 0)
}

extern "win64" fn would_attack(who: Object, whom: Object, _: i8) -> bool {
    ask(|answers| &answers.attacks, who, whom, false)
}

extern "win64" fn would_help(who: Object, whom: Object) -> bool {
    ask(|answers| &answers.helps, who, whom, false)
}

extern "win64" fn is_combatant(who: Object) -> bool {
    with(|answers| place(answers, who).is_some_and(|who| answers.combatants[who]))
}

/// What it costs in favors to use a thing, for all things.
extern "win64" fn favor_cost(_: Object) -> f32 {
    with(|answers| answers.favor_cost)
}

/// Whom the player fights who is a guard, or nobody.
extern "win64" fn guard_in_combat(_: Object) -> Object {
    with(|answers| Object::from(answers.fights_guard))
}

extern "win64" fn is_in_combat(who: Object) -> bool {
    with(|answers| place(answers, who).is_some_and(|who| answers.fighting[who]))
}

/// How well somebody sneaks, with the limits that the value has. Everybody sneaks perfectly or not at all.
extern "win64" fn sneaking(_: Object, _: Object) -> f32 {
    100.0
}

extern "win64" fn is_sneaking(who: Object) -> bool {
    with(|answers| place(answers, who).is_some_and(|who| answers.sneaking[who]))
}

/// Gives something if somebody already looked for somebody else.
extern "win64" fn detection_state(who: Object, whom: Object) -> Object {
    ask(|answers| &answers.looked_for, who, whom, false).into()
}

/// Gives what somebody knows of somebody else, which is how well they notice them, at the place where the original
/// has it in the state of detection.
extern "win64" fn knowledge(_: Object, who: Object, whom: Object) -> Object {
    const LEVELS: usize = 0x4c;
    let level = detection(who, whom, 0) as i16;
    let state = zeroed(0x60);
    write(state, LEVELS, [level; 2]);
    state
}

extern "win64" fn same_object(object: Object, _: i32) -> Object {
    object
}

extern "win64" fn best_detection(_: Object, whom: Object, count: &mut u32) -> i32 {
    *count = 0;
    with(|answers| {
        let whom = place(answers, whom).unwrap();
        answers.detection[1..].iter().map(|levels| levels[whom]).max().unwrap_or(0)
    })
}

extern "win64" fn owner(_: Object) -> Object {
    with(|answers| answers.owner)
}

extern "win64" fn faction_of_place(_: Object) -> Object {
    with(|answers| answers.faction_of_place)
}

/// Finds the only actor with a base.
extern "win64" fn only_one(base: Object) -> Object {
    with(|answers| answers.people.iter().copied().find(|&who| read::<Object>(who, BASE) == base).unwrap_or(0))
}

extern "win64" fn is_horse(_: Object) -> bool {
    with(|answers| answers.is_horse)
}

extern "win64" fn nothing() -> Object {
    0
}

fn tell(event: impl FnOnce(&Answers) -> Event) {
    with(|answers| {
        let event = event(answers);
        answers.events.push(event);
    });
}

/// The place of somebody who has to be on the stage.
fn on_stage(answers: &Answers, who: Object) -> usize {
    place(answers, who).unwrap_or(usize::MAX)
}

extern "win64" fn greet(
    _: Object,
    who: Object,
    about: i32,
    line: i32,
    target: Object,
    _: Object,
    _: bool,
    _: bool,
    _: bool,
    _: bool,
) -> bool {
    const PARTNER: usize = 0x37c;
    const IN_COMBAT: i32 = 3;
    // Only lines about crimes are said to somebody.
    let (line, partner) = if about == IN_COMBAT { (line, read::<u32>(who, PARTNER)) } else { (FRIEND_DIES, 0) };
    tell(|answers| {
        let partner =
            answers.people.iter().position(|&other| partner != 0 && read::<u32>(other, HANDLE_COPY) == partner);
        Event::Said { who: on_stage(answers, who), line, target: on_stage(answers, target), partner }
    });
    true
}

extern "win64" fn notice(who: Object, whom: Object, _: bool, _: f32) {
    tell(|answers| Event::Noticed(on_stage(answers, who), on_stage(answers, whom)));
}

extern "win64" fn enter_combat(_: Object, who: Object, whom: Object, _: Object) -> bool {
    tell(|answers| Event::Fought(on_stage(answers, who), on_stage(answers, whom)));
    true
}

extern "win64" fn start_combat(who: Object, whom: Object, _: i32) {
    tell(|answers| Event::Fought(on_stage(answers, who), on_stage(answers, whom)));
}

extern "win64" fn alarm(who: Object, _: Object, _: i32, _: bool, _: Object) {
    tell(|answers| Event::Alarmed(on_stage(answers, who)));
}

extern "win64" fn call_for_help(_: Object, who: Object, _: Object) {
    tell(|answers| Event::CalledForHelp(on_stage(answers, who)));
}

/// Does what the original does before it makes a package to warn a thief, and after that.
extern "win64" fn warn(who: Object, owner: Object) {
    if is_in_combat(who) {
        return;
    }
    let count_warning = ptr::with_exposed_provenance::<()>(0x1_40eb_1cd0);
    // SAFETY: the signature is that of the original, which counts the warnings that the player got.
    let count_warning: unsafe extern "win64" fn(Object) = unsafe { mem::transmute(count_warning) };
    // SAFETY: the first one on the stage is the player.
    unsafe { count_warning(with(|answers| answers.people[0])) };
    let owner = (owner != 0).then(|| FormId(read(owner, 0x14)));
    tell(|answers| Event::Warned(on_stage(answers, who), owner));
}

extern "win64" fn show_message(message: *const u8, _: Object, _: bool, _: bool) {
    // SAFETY: the game gives text that ends with a zero.
    let message = unsafe { text(message) };
    let number = message.split(' ').find_map(|word| word.parse().ok()).unwrap_or(0);
    let kind = ["added to", "removed from", "now hostile"].into_iter().find(|kind| message.contains(kind));
    tell(|_| Event::Read(kind.unwrap_or("?"), number));
}

extern "win64" fn bounty_changed(_: Object, event: &(Object, [u32; 2])) {
    let (faction, [after, before]) = *event;
    tell(|_| Event::Bounty(FormId(read(faction, 0x14)), before, after));
}

extern "win64" fn assaulted(_: Object, _: Object) {
    tell(|_| Event::Assaulted);
}

extern "win64" fn murdered(_: Object, _: Object) {
    tell(|_| Event::Murdered);
}

extern "win64" fn stole_horse(_: Object, _: Object) {
    tell(|_| Event::StoleHorse);
}

extern "win64" fn attacked(event: Object, victim: Object, attacker: Object, _: Object, is_crime: bool) -> Object {
    tell(|answers| Event::Attacked(on_stage(answers, victim), on_stage(answers, attacker), is_crime));
    event
}

extern "win64" fn killed(
    event: Object,
    victim: Object,
    killer: Object,
    _: Object,
    is_crime: i32,
    level: i32,
) -> Object {
    tell(|answers| Event::Killed(on_stage(answers, victim), place(answers, killer), is_crime == 2, level));
    event
}

extern "win64" fn trespassed(event: Object, _: Object, who: Object, _: Object, _: bool) -> Object {
    tell(|answers| Event::Trespassed(on_stage(answers, who)));
    event
}

/// Called when a crime is about to be forgotten.
///
/// The original leaves it in the list of an owner who is neither its victim nor knows of it, where it would be read
/// after its memory has another use. Here it is taken out, as in ours. [`Stage::lost_crimes`] counts these.
extern "win64" fn calm_down(_: Object, visitor: &Object) {
    let crime = *visitor;
    let game = |address: usize| ptr::with_exposed_provenance::<()>(address);
    // SAFETY: the signatures are those of the originals, which find the list of somebody's crimes and take one out.
    let (list_of, take_out) = unsafe {
        (
            mem::transmute::<*const (), unsafe extern "win64" fn(Object) -> Object>(game(0x1_4008_b7d0)),
            mem::transmute::<*const (), unsafe extern "win64" fn(Object, &Object, usize, usize)>(game(0x1_40e6_d710)),
        )
    };
    let people = with(|answers| answers.people.clone());
    // SAFETY: the crime has an array of handles there.
    let witnesses: Vec<u32> = unsafe { GameForm { address: crime }.array(0x28) };
    for who in people {
        let handle: u32 = read(who, HANDLE_COPY);
        // SAFETY: the game's own people and lists.
        let list = unsafe { list_of(read(who, 0x100)) };
        if items(list).contains(&crime) {
            let is_lost = !witnesses.contains(&handle) && read::<u32>(crime, 8) != handle;
            with(|answers| answers.lost_crimes += usize::from(is_lost));
            // SAFETY: as above.
            unsafe { take_out(list, &crime, 0, 0) };
        }
    }
    tell(|_| Event::CalmedDown);
}

extern "win64" fn well_known() {
    tell(|_| Event::WellKnown);
}

/// Where the tests keep the handle of each person, in a field that none of these functions reads: the time since
/// when they are under water.
const HANDLE_COPY: usize = 0x394;
/// Where an actor has their base.
const BASE: usize = 0xe0;
/// Where an actor has their flags.
const FLAGS: usize = 0x2d0;
const OTHER_FLAGS: usize = 0x43c;
/// How they are, of which bits 17 to 20 say whether they are alive.
const STATE: usize = 0x130;
const PROCESS: usize = 0x300;

fn replace_all(game: &mut Game) {
    let stand_ins: [(usize, *const c_void); 39] = [
        (0x1_40da_a580, detection as *const c_void),
        (0x1_4009_7bf0, favor_cost as *const c_void),
        (0x1_40df_e470, guard_in_combat as *const c_void),
        (0x1_40d9_06e0, would_attack as *const c_void),
        (0x1_40d9_0cc0, would_help as *const c_void),
        (0x1_40df_e140, is_combatant as *const c_void),
        (0x1_40df_f280, is_in_combat as *const c_void),
        (0x1_406a_1f70, sneaking as *const c_void),
        (0x1_4002_43e0, is_sneaking as *const c_void),
        (0x1_40da_a310, detection_state as *const c_void),
        (0x1_40e4_6390, knowledge as *const c_void),
        (0x1_40f5_d620, same_object as *const c_void),
        (0x1_40f0_f190, best_detection as *const c_void),
        (0x1_4047_ed20, owner as *const c_void),
        (0x1_4038_0ee0, faction_of_place as *const c_void),
        (0x1_405b_4000, only_one as *const c_void),
        (0x1_40db_4ed0, is_horse as *const c_void),
        // Keywords, places, the list of events, and what stops somebody from talking.
        (0x1_401e_29d0, nothing as *const c_void),
        (0x1_4040_eff0, nothing as *const c_void),
        (0x1_407e_d840, nothing as *const c_void),
        (0x1_4038_ad70, nothing as *const c_void),
        (0x1_40da_8ed0, nothing as *const c_void),
        (0x1_40e3_a4d0, greet as *const c_void),
        (0x1_40da_a730, notice as *const c_void),
        (0x1_40e3_b430, enter_combat as *const c_void),
        (0x1_40df_ed60, start_combat as *const c_void),
        (0x1_40d9_49c0, alarm as *const c_void),
        (0x1_40e3_b8d0, call_for_help as *const c_void),
        (0x1_40d9_5bd0, warn as *const c_void),
        (0x1_40ae_1e90, show_message as *const c_void),
        (0x1_40ee_4ff0, bounty_changed as *const c_void),
        (0x1_40de_ce80, assaulted as *const c_void),
        (0x1_40de_dd80, murdered as *const c_void),
        (0x1_40de_da80, stole_horse as *const c_void),
        (0x1_407e_6380, attacked as *const c_void),
        (0x1_407e_62e0, killed as *const c_void),
        (0x1_407e_7b80, trespassed as *const c_void),
        (0x1_40f5_1a80, calm_down as *const c_void),
        (0x1_407e_7c20, well_known as *const c_void),
    ];
    for (address, stand_in) in stand_ins {
        // SAFETY: the stand-ins have the signatures of the originals, or ignore the arguments.
        unsafe { game.replace(address, stand_in) };
    }
}

/// People who can see crimes, and what both sides remember.
pub struct Stage {
    pub town: Town,
    pub law: Law,
    pub rules: Rules,
    pub now: Now,
    /// The day on which everything begins.
    pub first_day: u32,
    references: References,
    /// Everybody, by their places. The player is the first.
    pub keys: Vec<ActorKey>,
    conditions: Vec<Condition>,
}

impl Stage {
    /// The player and some others of the owner's people.
    pub fn new(random: &mut Random) -> Self {
        let mut town = town();
        let address = player(&mut town);
        replace_all(&mut town.game);
        /// Where the player has their own function that says whether they fight.
        const IS_IN_COMBAT: usize = 0x7f0;
        let function = read::<usize>(read(address, 0), IS_IN_COMBAT);
        // SAFETY: the signature is that of the original.
        unsafe { town.game.replace(function, is_in_combat as *const c_void) };
        with(|answers| *answers = Answers::default());
        reset_player(&town.game, address);
        let person = owners().people.get(PLAYER_BASE).unwrap();
        town.people.push(super::town::Somebody { person, actor: Default::default(), address });
        // Most of them are of the same factions, so that they care about each other.
        let like = town.anybody(random);
        let model = town.people[like].person;
        for _ in 0..3 + random.below(4) {
            let somebody = town.anybody(random);
            let person = town.people[somebody].person;
            // There is only one of some.
            let is_twice = town.people[..somebody].iter().any(|other| other.person.id == person.id);
            if is_twice && is_unique(person) || random.below(3) > 0 && !is_unique(model) {
                town.people.pop();
                if !is_unique(model) {
                    town.add(model);
                }
            }
        }
        // Mostly one that minds crimes, and others that share them.
        let crime_faction = any_crime_faction(random);
        let group = owners().get(crime_faction).and_then(|faction| owners().get(faction.data.crime.group?));
        let allies = group.into_iter().flat_map(|group| group.data.forms.iter().flatten());
        let allies: Vec<_> = allies.map(|ally| Link::<Faction>::new(ally.id)).collect();
        for who in 1..town.people.len() {
            if random.below(6) == 0 {
                town.set_crime_faction(who, any_faction_that(Kind::IgnoresViolence, random));
            }
            match random.below(6) {
                0 => {}
                1 | 2 if !allies.is_empty() => {
                    town.set_crime_faction(who, allies[random.below(allies.len() as u32) as usize]);
                }
                _ => town.set_crime_faction(who, crime_faction),
            }
        }
        let mut references = References::default();
        let keys = (0..town.people.len()).map(|place| {
            let key = references.add(Reference::actor(FormId(0x1000 + place as u32))).unwrap();
            references.actor(key).unwrap()
        });
        let keys: Vec<_> = keys.collect();
        let count = town.people.len();
        // Factions took the fines when the game read them.
        let rules = Rules {
            fines: town.game.settings(0),
            patience: town.game.settings(0),
            tolerance: town.game.settings(0),
            values: town.game.settings(0),
            favors: town.game.settings(0),
            bribes: town.game.settings(0),
            threats: town.game.settings(0),
        };
        let mut stage = Self {
            town,
            law: Law::default(),
            rules,
            now: Now::default(),
            first_day: 0,
            references,
            keys,
            conditions: vec![Condition::default(); count],
        };
        stage.prepare(random);
        for who in 1..count {
            if random.below(3) == 0 {
                stage.town.relate([0, who], Level::ALL[random.below(5) as usize]);
            }
        }
        stage
    }

    /// Lets the player fight against a guard, or end it.
    pub fn set_fights_guard(&self, fights: bool) {
        with(|answers| answers.fights_guard = fights);
    }

    /// The player hides, so that somebody does not see them any more.
    pub fn hide_player_from(&self, who: usize) {
        with(|answers| answers.detection[who][0] = 0);
    }

    fn address(&self, place: usize) -> Object {
        self.town.people[place].address
    }

    /// Makes up how everybody is and what they think, and tells the game.
    fn prepare(&mut self, random: &mut Random) {
        let count = self.keys.len();
        let mut table = |chance: u32| -> Vec<Vec<bool>> {
            (0..count).map(|_| (0..count).map(|_| random.below(100) < chance).collect()).collect()
        };
        let (attacks, helps, looked_for, sees) = (table(15), table(40), table(70), table(60));
        let levels = sees.iter().map(|row| row.iter().map(|&sees| if sees { 30 } else { -20 }).collect());
        let detection = levels.collect();
        let game_faction = |faction: Option<Link<Faction>>| faction.map_or(0, |link| self.town.game_faction(link));
        let favor_cost = [0.0, 0.0, 1.5][random.below(3) as usize];
        let of_place = (random.below(2) == 0).then(|| super::town::any_faction(random));
        self.conditions = (0..count).map(|place| make_up_condition(place, random)).collect();
        let people: Vec<_> = self.town.people.iter().map(|somebody| somebody.address).collect();
        let all = |is: fn(&Condition) -> bool| self.conditions.iter().map(is).collect::<Vec<_>>();
        let combatants = all(|condition| condition.is_combatant);
        let (fighting, sneaking) =
            (all(|condition| condition.is_in_combat), all(|condition| condition.sneaks_perfectly));
        with(|answers| {
            *answers = Answers {
                people: people.clone(),
                detection,
                fights_guard: false,
                favor_cost,
                attacks,
                helps,
                combatants,
                looked_for,
                fighting,
                sneaking,
                is_horse: false,
                owner: 0,
                faction_of_place: game_faction(of_place),
                events: Vec::new(),
                lost_crimes: 0,
            };
        });
        for (place, &address) in people.iter().enumerate() {
            set_condition(&self.town.game, address, place, &self.conditions[place]);
            let [is_forgiven, is_arrested] = [(); 2].map(|()| random.below(2) == 0);
            self.law.offenses.change(self.keys[place], |offense| {
                (offense.is_forgiven, offense.is_arrested) = (is_forgiven, is_arrested);
            });
            let process = read(address, PROCESS);
            write(process, IS_FORGIVEN, is_forgiven);
            write(read(process, HIGH), IS_ARRESTED, is_arrested);
            write(read(process, MIDDLE), NOTICED_PICKPOCKET, false);
        }
        self.law.theft_warnings.count = random.integer_between(0, 2);
        write(people[0], THEFT_WARNINGS, self.law.theft_warnings.count);
        self.law.is_enforced = random.below(20) > 0;
        call!(self.town.game, 0x1_40e9_9c40, fn(Object, bool), people[0], self.law.is_enforced);
        /// Where the game has the player's handle.
        const PLAYER_HANDLE: usize = 0x1_45aa_4390;
        // SAFETY: a number of the game.
        unsafe { *self.town.game.global::<u32>(PLAYER_HANDLE) = read(people[0], HANDLE_COPY) };
        let handles: Vec<u32> = people[1..].iter().map(|&address| read(address, HANDLE_COPY)).collect();
        let near = handles.len() as u32;
        let handles = handles.leak().as_ptr().expose_provenance();
        let lists = self.lists();
        write(lists, 0x40, (handles, near, 0_u32, near));
        for kind in 0..7 {
            write(lists, 0xc0 + kind * 8, 0_usize);
        }
        write(lists, 0x28, 0_u32);
        let seconds = random.below(10_000) as f32;
        self.set_time(seconds, 1 + random.below(50), Date { year: 287, month: 9, day: 1 + random.below(30) });
        self.first_day = self.now.day;
    }

    fn lists(&self) -> Object {
        // SAFETY: a pointer of the game.
        unsafe { *self.town.game.global::<Object>(PROCESS_LISTS) }
    }

    /// Sets the time of both.
    pub fn set_time(&mut self, seconds: f32, day: u32, date: Date) {
        const CALENDAR: usize = 0x1_458d_0ac0;
        const SECONDS: usize = 0x1_45ac_7a08;
        const VALUE: usize = 0x30;
        let game = &self.town.game;
        let days = day as f32 + 0.5;
        self.now = Now { seconds, days, day, date };
        let calendar = zeroed(0x40);
        let values = [date.year as f32, date.month as f32, date.day as f32, 12.0, days];
        for (place, value) in values.into_iter().enumerate() {
            let global = game.create_form(Global::TAG).unwrap().address;
            write(global, VALUE, value);
            write(calendar, 8 + place * 8, global);
        }
        write(calendar, 0x38, day);
        // SAFETY: numbers and a pointer of the game.
        unsafe {
            *game.global(CALENDAR) = calendar;
            *game.global(SECONDS) = seconds;
            *game.global(0x1_45ac_73ec) = date.year;
            *game.global(0x1_45ac_73e8) = date.month;
            *game.global(0x1_45ac_73e1) = date.day as u8;
        }
    }

    /// What does not change during a crime.
    pub fn scene(&self) -> Scene<'_, Self> {
        Scene {
            people: self,
            forms: owners(),
            relationships: &self.town.relationships,
            rules: &self.rules,
            now: self.now,
        }
    }

    /// Lets something happen here.
    pub fn act<R>(&mut self, action: impl FnOnce(&mut Law, Scene<'_, Self>) -> R) -> R {
        let mut law = std::mem::take(&mut self.law);
        let result = action(&mut law, self.scene());
        self.law = law;
        result
    }

    /// Lets something happen in the game.
    pub fn act_there<R>(&self, action: impl FnOnce(&Game, &[Object]) -> R) -> R {
        let people: Vec<_> = self.town.people.iter().map(|somebody| somebody.address).collect();
        // The game looks for owners among everybody of whom there is only one.
        const FORMS: usize = 0x1_458c_f080;
        const PEOPLE: usize = 0x4a0;
        let bases: Vec<Object> = self.town.unique_bases();
        let forms = zeroed(0x1020);
        write(forms, PEOPLE, (bases.as_ptr(), bases.len() as u32, 0_u32, bases.len() as u32));
        let place = self.town.game.global::<Object>(FORMS);
        // SAFETY: a pointer of the game, which is as before afterwards.
        unsafe {
            let before = place.replace(forms);
            let result = action(&self.town.game, &people);
            place.write(before);
            result
        }
    }

    /// Takes what happened in the game.
    pub fn events_there(&self) -> Vec<Event> {
        with(|answers| std::mem::take(&mut answers.events))
    }

    /// Takes what happened here.
    pub fn events_here(&mut self) -> Vec<Event> {
        let consequences = std::mem::take(&mut self.law.consequences);
        consequences.into_iter().filter_map(|consequence| self.event(consequence)).collect()
    }

    fn place(&self, who: ActorKey) -> usize {
        self.keys.iter().position(|&key| key == who).unwrap()
    }

    fn place_of(&self, what: ReferenceKey) -> usize {
        self.as_actor(what).map_or(usize::MAX, |who| self.place(who))
    }

    fn event(&self, consequence: Consequence) -> Option<Event> {
        Some(match consequence {
            Consequence::Comment(comment) => Event::Said {
                who: self.place(comment.who),
                line: line(comment.about, comment.minds),
                target: self.place_of(comment.target),
                partner: comment.partner.map(|who| self.place(who)),
            },
            Consequence::Notice { who, whom } => Event::Noticed(self.place(who), self.place(whom)),
            Consequence::Fight { who, against } => Event::Fought(self.place(who), self.place(against)),
            Consequence::Search { .. } => return None,
            Consequence::MournFriend { who, victim } => {
                Event::Said { who: self.place(who), line: FRIEND_DIES, target: self.place_of(victim), partner: None }
            }
            Consequence::Alarm { who, .. } => Event::Alarmed(self.place(who)),
            Consequence::CalmDown(_) => Event::CalmedDown,
            Consequence::CallForHelp { who, .. } => Event::CalledForHelp(self.place(who)),
            Consequence::Warn { who, owner, .. } => Event::Warned(
                self.place(who),
                owner.map(|owner| match owner {
                    Who::Base(owner) => owner.id,
                    Who::Actor(actor) => actor,
                }),
            ),
            Consequence::Message(Message::Fined(caps, _)) => Event::Read("added to", caps),
            Consequence::Message(Message::WitnessesKilled(caps, _)) => Event::Read("removed from", caps),
            Consequence::Message(Message::CaughtStealing) => Event::Read("now hostile", 0),
            // The game shows it where it makes the package, for which there is a stand-in.
            Consequence::Message(Message::AskedToGiveBack) => return None,
            Consequence::Bounty(change) => Event::Bounty(change.faction.id, change.before, change.after),
            Consequence::Happened(happening) => match happening {
                Happening::Attacked { victim, attacker, is_crime } => {
                    Event::Attacked(self.place(victim), self.place(attacker), is_crime)
                }
                Happening::Killed { victim, killer, is_crime, level } => {
                    let killer = killer.map(|killer| self.place(killer));
                    Event::Killed(self.place(victim), killer, is_crime, level.rank())
                }
                Happening::Trespassed { who, .. } => Event::Trespassed(self.place(who)),
                Happening::PlayerAssaulted => Event::Assaulted,
                Happening::PlayerMurdered => Event::Murdered,
                Happening::HorseStolen => Event::StoleHorse,
                Happening::WellKnown(_) => Event::WellKnown,
            },
        })
    }

    /// Lets everybody be a horse, or nobody.
    pub fn set_horse(&mut self, is_horse: bool) {
        with(|answers| answers.is_horse = is_horse);
    }

    /// Makes somebody the owner of everything that is asked about, or nobody.
    pub fn set_owner(&mut self, owner: Option<FormId>, address: Object) {
        with(|answers| answers.owner = address);
        self.town.owner = owner.map(|owner| Who::Base(Link::new(owner)));
    }

    /// How many crimes the game would have left in a list after they were gone.
    pub fn lost_crimes(&self) -> usize {
        with(|answers| answers.lost_crimes)
    }

    /// Kills somebody, without that anybody is to blame.
    pub fn kill(&mut self, place: usize) {
        let condition = &mut self.conditions[place];
        (condition.is_dead, condition.is_down, condition.is_unconscious) = (true, true, false);
        let who = self.address(place);
        write(who, STATE, read::<u32>(who, STATE) & !ALIVE | DEAD << 17);
    }

    /// Lets the player pretend to be somebody, or nobody.
    pub fn pretend(&mut self, place: Option<usize>) {
        self.law.pretend(place.map(|place| self.keys[place]));
        let handle = place.map_or(0, |place| read::<u32>(self.address(place), HANDLE_COPY));
        write(self.address(0), 0xcec, handle);
    }

    /// The crime of the game with this number, if it is in one of its lists.
    pub fn crime_there(&self, number: u32) -> Object {
        let crimes = (0..7).flat_map(|kind| items(read(self.lists(), 0xc0 + kind * 8)));
        crimes.into_iter().find(|&crime| read::<u32>(crime, 0x48) == number).unwrap_or(0)
    }

    /// Lets the game's lists do something.
    pub fn lists_there(&self) -> Object {
        self.lists()
    }

    /// What both remember about the crimes, for a comparison.
    pub fn memories(&self) -> [Vec<Memory>; 2] {
        let ours = self.law.crimes.listed().map(|(key, _)| self.memory(key));
        let lists = self.lists();
        let theirs = (0..CrimeKind::ALL.len()).map(|kind| {
            let first = read::<Object>(lists, 0xc0 + kind * 8);
            items(first).into_iter().map(|crime| self.memory_there(crime)).collect::<Vec<_>>()
        });
        [ours.collect(), theirs.flatten().collect()]
    }

    fn memory(&self, key: CrimeKey) -> Memory {
        let crime = self.law.crimes.get(key).unwrap();
        Memory {
            kind: crime.kind as i32,
            number: crime.number,
            criminal: crime.criminal.map(|who| self.place(who)),
            target: crime.target.map(|target| self.place_of(target)),
            value: crime.value,
            weight: crime.weight.to_bits(),
            witnesses: crime.witnesses.iter().map(|&who| self.place(who)).collect(),
            faction: crime.faction.map(|faction| faction.id),
            fine: crime.fine,
            is_settled: crime.is_settled,
            comments: crime.comments,
            is_known_for_good: crime.is_known_for_good,
        }
    }

    fn place_there(&self, handle: u32) -> Option<usize> {
        (0..self.keys.len()).find(|&place| handle != 0 && read::<u32>(self.address(place), HANDLE_COPY) == handle)
    }

    fn memory_there(&self, crime: Object) -> Memory {
        let faction: Object = read(crime, 0x60);
        // SAFETY: the crime has an array of handles there.
        let witnesses: Vec<u32> = unsafe { GameForm { address: crime }.array(0x28) };
        Memory {
            kind: read(crime, 4),
            number: read(crime, 0x48),
            criminal: self.place_there(read(crime, 0xc)),
            target: self.place_there(read(crime, 8)),
            value: read(crime, 0x6c),
            weight: read(crime, 0x70),
            witnesses: witnesses.into_iter().map(|who| self.place_there(who).unwrap()).collect(),
            faction: (faction != 0).then(|| FormId(read(faction, 0x14))),
            fine: read(crime, 0x58),
            is_settled: read::<u8>(crime, 0x74) != 0,
            comments: read(crime, 0x6a),
            is_known_for_good: read::<u8>(crime, 0x68) != 0,
        }
    }

    /// What both remember about single people.
    pub fn feelings(&self) -> [Vec<Feeling>; 2] {
        let number = |key| self.law.crimes.get(key).map(|crime| crime.number);
        let ours = self.keys.iter().enumerate().map(|(place, &who)| {
            let offense = self.law.offenses.get(who).cloned().unwrap_or_default();
            Feeling {
                place,
                is_angry: offense.is_angry_at_player,
                is_searching: offense.is_searching,
                reacts_to: offense.reacts_to.and_then(number),
                suffered: offense.suffered.iter().filter_map(|&key| number(key)).collect(),
                is_thief: offense.is_thief,
                stole_on: offense.stole_on.map(|date| (date.year << 4 | date.month) << 9 | date.day).unwrap_or(0),
                is_forgiven: offense.is_forgiven,
                is_arrested: offense.is_arrested,
                noticed_pickpocket: offense.noticed_pickpocket,
            }
        });
        let theirs = (0..self.keys.len()).map(|place| {
            let who = self.address(place);
            let process = read(who, PROCESS);
            let high: Object = read(process, HIGH);
            let crime: Object = read(high, 0x550);
            let list = call!(self.town.game, 0x1_4008_b7d0, fn(Object) -> Object, read(who, 0x100));
            let flags: u32 = read(who, OTHER_FLAGS);
            Feeling {
                place,
                is_angry: flags & 1 << 11 != 0,
                is_searching: flags & 1 << 24 != 0,
                reacts_to: (crime != 0).then(|| read(crime, 0x48)),
                suffered: items(list).into_iter().map(|crime| read(crime, 0x48)).collect(),
                is_thief: read::<u32>(who, FLAGS) & 1 << 15 != 0,
                stole_on: read(who, 0x398),
                is_forgiven: read(process, IS_FORGIVEN),
                is_arrested: read(high, IS_ARRESTED),
                noticed_pickpocket: read(read(process, MIDDLE), NOTICED_PICKPOCKET),
            }
        });
        [ours.collect(), theirs.collect()]
    }

    /// The factions that all of this can be about, in the order of their numbers.
    pub fn factions(&self) -> Vec<Link<Faction>> {
        let members = (1..self.keys.len()).map(|place| self.town.member(place));
        let factions = members.flat_map(|member| member.factions().into_iter().chain(member.crime_faction()));
        let mut factions: Vec<Link<Faction>> = factions.collect();
        factions.extend(self.faction_of_place());
        factions.sort();
        factions.dedup();
        factions
    }

    /// What both have for a faction: what is owed and stolen, how many crimes there were, and since when the player is
    /// its enemy.
    pub fn accounts(&self) -> [Vec<[u32; 9]>; 2] {
        let factions = self.factions();
        let player = self.address(0);
        let ours = factions.iter().map(|&faction| {
            let (bounty, stolen) = (self.law.bounties.bounty(faction), self.law.bounties.stolen(faction));
            let grudge = self.law.grudges.of(faction);
            [
                bounty.violent,
                bounty.other,
                bounty.ever(),
                stolen.unnoticed,
                stolen.noticed,
                grudge.minor_crimes as u32,
                grudge.major_crimes as u32,
                grudge.enemy_since.map_or(0, f32::to_bits),
                grudge.resisted_at.map_or(0, f32::to_bits),
            ]
        });
        let theirs = factions.iter().map(|&faction| {
            let faction = self.town.game_faction(faction);
            let ask = |address: usize| {
                // SAFETY: all of these take the player and a faction, and give a number.
                let function =
                    unsafe { self.town.game.function::<unsafe extern "win64" fn(Object, Object) -> u32>(address) };
                // SAFETY: as above.
                unsafe { function(player, faction) }
            };
            let is_enemy = read::<u32>(faction, 0x58) & 8 != 0;
            let resisted: f32 = read(faction, 0xf8);
            [
                ask(0x1_40eb_4350),
                ask(0x1_40eb_4410),
                ask(0x1_40eb_44f0),
                ask(0x1_40eb_4780),
                ask(0x1_40eb_4830),
                read(faction, 0xf4),
                read(faction, 0xf0),
                if is_enemy { read(faction, 0xfc) } else { 0 },
                if resisted == -f32::MAX { 0 } else { resisted.to_bits() },
            ]
        });
        [ours.collect(), theirs.collect()]
    }

    /// The number of the last violent crime of the player that somebody saw, and whether they gave up since.
    pub fn last_violence(&self) -> [(Option<u32>, bool); 2] {
        let ours = self.law.last_violence.and_then(|key| self.law.crimes.get(key)).map(|crime| crime.number);
        let player = self.address(0);
        let theirs: Object = read(player, 0xcf8);
        let theirs = (theirs != 0).then(|| read(theirs, 0x48));
        [(ours, self.law.tried_to_yield), (theirs, read::<u8>(player, 0xdff) & 1 << 2 != 0)]
    }

    /// How many crimes of each kind the player committed, as both count them.
    pub fn committed(&self) -> [[u32; 6]; 2] {
        [self.law.committed, read(self.address(0), 0xbe0)]
    }

    /// How often thieves were only warned, and for how long that counts.
    pub fn warnings(&self) -> [(i32, f32); 2] {
        let Warnings { count, seconds_left } = self.law.theft_warnings;
        [(count, seconds_left.unwrap_or(-1.0)), read(self.address(0), THEFT_WARNINGS)]
    }
}

/// What somebody remembers of a crime.
#[derive(Debug, PartialEq)]
pub struct Memory {
    kind: i32,
    number: u32,
    criminal: Option<usize>,
    target: Option<usize>,
    value: u32,
    weight: u32,
    witnesses: Vec<usize>,
    faction: Option<FormId>,
    fine: u32,
    is_settled: bool,
    comments: u16,
    is_known_for_good: bool,
}

/// What the game remembers about somebody.
#[derive(Debug, PartialEq)]
pub struct Feeling {
    place: usize,
    is_angry: bool,
    is_searching: bool,
    reacts_to: Option<u32>,
    suffered: Vec<u32>,
    is_thief: bool,
    stole_on: u32,
    is_forgiven: bool,
    is_arrested: bool,
    noticed_pickpocket: bool,
}

/// Where the player has how often they were warned.
const THEFT_WARNINGS: usize = 0xa08;
/// The parts of the mind of somebody who is near.
const MIDDLE: usize = 8;
const HIGH: usize = 0x10;
/// Where the mind and its parts have what [`Feeling`] says.
const IS_FORGIVEN: usize = 0xe2;
const IS_ARRESTED: usize = 0x581;
const NOTICED_PICKPOCKET: usize = 0x4a0;

/// The items of a list of the game, whose nodes have an item and the next node.
pub fn items(mut node: Object) -> Vec<Object> {
    let mut items = Vec::new();
    while node != 0 {
        items.extend(Some(read::<Object>(node, 0)).filter(|&item| item != 0));
        node = read(node, 8);
    }
    items
}

fn is_unique(person: &Form<Person>) -> bool {
    person.data.stats.flags & 1 << 5 != 0
}

const FRIEND_DIES: i32 = -1;

/// The number that the original has for a line about a crime.
fn line(kind: CrimeKind, minds: bool) -> i32 {
    match (kind, minds) {
        (CrimeKind::Steal, true) => 0x2e,
        (CrimeKind::Steal, false) => 0x37,
        (CrimeKind::Pickpocket, true) => 0x31,
        (CrimeKind::Pickpocket, false) => 0x36,
        (CrimeKind::Trespass, true) => 0x39,
        (CrimeKind::Trespass, false) => 0x38,
        (CrimeKind::Attack, true) => 0x32,
        (CrimeKind::Attack, false) => 0x34,
        (CrimeKind::Murder | CrimeKind::Escape, true) => 0x33,
        (CrimeKind::Murder | CrimeKind::Escape, false) => 0x35,
    }
}

/// The bits of how somebody is that are 0 if they are well.
const ALIVE: u32 = 0x1e_0000;
const DEAD: u32 = 2;

/// Some faction, and more often than by chance one that wants fines or shares its crimes.
fn any_crime_faction(random: &mut Random) -> Link<Faction> {
    let kind = match random.below(5) {
        0 => Kind::WantsFines,
        1 => Kind::SharesCrimes,
        2 => Kind::IgnoresViolence,
        _ => return super::town::any_faction(random),
    };
    any_faction_that(kind, random)
}

/// What is special about a faction.
#[derive(Clone, Copy)]
enum Kind {
    WantsFines,
    SharesCrimes,
    IgnoresViolence,
}

fn any_faction_that(kind: Kind, random: &mut Random) -> Link<Faction> {
    static SPECIAL: LazyLock<[Vec<Link<Faction>>; 3]> = LazyLock::new(|| {
        let those = |is_such: fn(&Faction) -> bool| {
            let factions = owners().factions.iter().filter(|faction| is_such(&faction.data));
            factions.map(|faction| Link::new(faction.id)).collect()
        };
        [
            those(|faction| faction.crime.values.murder > 0),
            those(|faction| faction.crime.values.murder > 0 && faction.crime.group.is_some()),
            those(|faction| faction.flags & (Faction::IGNORES_ASSAULT | Faction::IGNORES_MURDER) != 0),
        ]
    });
    let factions = &SPECIAL[kind as usize];
    factions[random.below(factions.len() as u32) as usize]
}

fn make_up_condition(place: usize, random: &mut Random) -> Condition {
    let mut is = |chance: u32| random.below(100) < chance;
    let is_player = place == 0;
    let is_dead = !is_player && is(8);
    Condition {
        is_dead,
        is_down: is_dead || !is_player && is(5),
        is_unconscious: !is_player && !is_dead && is(4),
        is_gone: !is_player && is(4),
        is_paralyzed: !is_player && is(4),
        is_teammate: !is_player && is(12),
        is_guard: !is_player && is(35),
        is_in_kill_move: is(4),
        is_combatant: is(10),
        can_talk: is(80),
        is_commanded: !is_player && is(6),
        is_in_combat: is(20),
        is_searching: is(50),
        sneaks_perfectly: is(30),
        is_near: is_player || !is(6),
        ..Condition::default()
    }
}

/// Lets somebody in the game be like that.
fn set_condition(game: &Game, who: Object, place: usize, condition: &Condition) {
    const REFERENCE_COUNT: usize = 0x28;
    const UNCONSCIOUS: u32 = 3;
    const DOWN: u32 = 7;
    write(who, 0x14, 0x1000 + place as u32);
    write(who, REFERENCE_COUNT, read::<u32>(who, REFERENCE_COUNT) | 0x100);
    if read::<Object>(who, PROCESS) == 0 {
        let process = zeroed(0xf0);
        call!(game, 0x1_40e2_8120, fn(Object) -> Object, process);
        write(who, PROCESS, process);
    }
    let process: Object = read(who, PROCESS);
    if read::<Object>(process, 0x10) == 0 {
        game.havok();
        call!(game, 0x1_40e3_4d00, fn(Object), process);
    }
    /// How closely the game looks at somebody, from 0 for those near the player.
    const PROCESS_LEVEL: usize = 0xdf;
    write(process, PROCESS_LEVEL, u8::from(!condition.is_near));
    let mut handle = 0_u32;
    call!(game, 0x1_4002_29c0, fn(&mut u32, Object) -> Object, &mut handle, who);
    assert_ne!(handle, 0);
    write(who, HANDLE_COPY, handle);
    write(who, 0x37c, 0_u32);
    let life = match condition {
        Condition { is_dead: true, .. } => DEAD,
        Condition { is_unconscious: true, .. } => UNCONSCIOUS,
        Condition { is_down: true, .. } => DOWN,
        _ => 0,
    };
    write(who, STATE, read::<u32>(who, STATE) & !ALIVE | life << 17);
    let bit = |is: bool, place: u32| u32::from(is) << place;
    // New people do not count until the game has them in the world.
    const IS_NOT_READY: u32 = 1 << 21;
    let form_flags = read::<u32>(who, 0x10) & !(1 << 11 | 1 << 5 | IS_NOT_READY);
    write(who, 0x10, form_flags | bit(condition.is_gone, 11));
    let flags = bit(condition.is_guard, 30)
        | bit(condition.is_searching, 14)
        | bit(condition.is_teammate, 26)
        | bit(condition.is_paralyzed, 31);
    write(who, FLAGS, flags);
    let other_flags =
        bit(condition.is_in_kill_move, 14) | bit(condition.can_talk, 13) | bit(condition.is_commanded, 16);
    write(who, OTHER_FLAGS, other_flags);
    // Anybody can be the one who commands them.
    write(read::<Object>(process, 8), 0x3b8, if condition.is_commanded { handle } else { 0_u32 });
    write(who, 0x398, 0_u32);
}

/// Lets the game forget what the player did in an earlier case.
fn reset_player(game: &Game, player: Object) {
    for table in [0x638, 0x668] {
        clear_table(player + table);
    }
    write(player, 0xbe0, [0_u32; 7]);
    write(player, THEFT_WARNINGS, (0_u32, -1.0_f32, 0_u32, -1.0_f32));
    write(player, 0xcf8, 0_usize);
    write(player, 0xcec, 0_u32);
    /// The bit that says whether the player can commit crimes.
    const IS_ENFORCED: u8 = 1 << 5;
    write(player, 0xdff, IS_ENFORCED);
    let list = call!(game, 0x1_4008_b7d0, fn(Object) -> Object, read(player, 0x100));
    if list != 0 {
        write(list, 0, [0_usize; 2]);
    }
    for faction in &owners().factions {
        let faction = super::town::find_form(faction.id.0);
        write(faction, 0x58, read::<u32>(faction, 0x58) & !8);
        write(faction, 0xf0, [0_u32; 2]);
        write(faction, 0xf8, [-f32::MAX, f32::MAX]);
    }
}

impl People for Stage {
    fn player(&self) -> ActorKey {
        self.keys[0]
    }

    fn factions(&self) -> &Factions {
        &self.town.factions
    }

    fn member(&self, who: ActorKey) -> Member<'_> {
        let place = self.place(who);
        let mut member = self.town.member(place);
        member.is_commanded = self.conditions[place].is_commanded;
        member
    }

    fn condition(&self, who: ActorKey) -> Condition {
        let place = self.place(who);
        let person = self.town.people[place].person;
        Condition {
            is_unique: is_unique(person),
            is_unimportant: person.data.stats.flags & 1 << 20 != 0,
            warns_of: None::<Warning>,
            ..self.conditions[place]
        }
    }

    fn near(&self) -> &[ActorKey] {
        &self.keys[1..]
    }

    fn loaded(&self) -> &[ActorKey] {
        &self.keys[1..]
    }

    fn only_one(&self, person: FormId) -> Option<ActorKey> {
        let mut people = self.town.people.iter();
        people.position(|somebody| somebody.person.id == person).map(|place| self.keys[place])
    }

    fn detection(&self, observer: ActorKey, other: ActorKey) -> i32 {
        with(|answers| answers.detection[self.place(observer)][self.place(other)])
    }

    fn best_detection_of_player(&self) -> i32 {
        self.near().iter().map(|&who| self.detection(who, self.player())).max().unwrap_or(0)
    }

    fn has_looked_for(&self, observer: ActorKey, other: ActorKey) -> bool {
        with(|answers| answers.looked_for[self.place(observer)][self.place(other)])
    }

    fn would_attack(&self, who: ActorKey, whom: ActorKey, _: Cause) -> bool {
        with(|answers| answers.attacks[self.place(who)][self.place(whom)])
    }

    fn would_help(&self, who: ActorKey, whom: ActorKey) -> bool {
        with(|answers| answers.helps[self.place(who)][self.place(whom)])
    }

    fn owner(&self, _: ReferenceKey) -> Option<Who> {
        self.town.owner
    }

    fn numbered(&self, actor: FormId) -> Option<ActorKey> {
        self.references.actor(self.references.key(actor)?)
    }

    fn as_actor(&self, what: ReferenceKey) -> Option<ActorKey> {
        self.references.actor(what)
    }

    fn is_close_to_player(&self, _: ActorKey) -> bool {
        true
    }

    fn favor_cost(&self, _: ReferenceKey) -> f32 {
        with(|answers| answers.favor_cost)
    }

    fn faction_of_place(&self) -> Option<Link<Faction>> {
        let faction = with(|answers| answers.faction_of_place);
        (faction != 0).then(|| Link::<Faction>::new(FormId(read(faction, 0x14))))
    }
}
