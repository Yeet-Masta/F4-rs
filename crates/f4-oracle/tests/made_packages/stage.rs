//! The same made-up world here and in the game: some people and two things.

use std::{
    ffi::c_void,
    sync::{Arc, Mutex, MutexGuard, Once, OnceLock, PoisonError},
};

use f4_ai::{
    life::{KnockedDown, LifeState},
    packages::{
        choose::MadePackage,
        made::{Archive, Arms, CrimeMark, Fighters, Hunted},
        places::{Kind, Presence, Space, Spot, Surroundings},
        tree::guard::Others,
    },
};
use f4_core::random::Random;
use f4_forms::{
    Any, FormId, FormType, Link,
    cell::Cell,
    keyword::Keyword,
    placed::{PlacedObject, PlacedPerson},
    quest::Quest,
    world::World as Land,
};
use f4_oracle::{
    game::{Game, game},
    records::GameForm,
};
use f4_save::{FormNumbers, Reader, Writer};
use f4_world::{
    Reference, ReferenceKey, References,
    time::{Clock, TimeStamp},
};
use glam::Vec3;

/// Where an object of the game is, or 0.
pub type Object = usize;

pub fn lock<T>(what: &'static Mutex<T>) -> MutexGuard<'static, T> {
    what.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn read<T: Copy>(object: Object, offset: usize) -> T {
    // SAFETY: the tests only read numbers and addresses of objects that the game or the tests made.
    unsafe { GameForm { address: object }.get(offset) }
}

pub fn write<T>(object: Object, offset: usize, value: T) {
    // SAFETY: the tests only write numbers and addresses into fields of this type.
    unsafe { ((object + offset) as *mut T).write_unaligned(value) };
}

/// Room that is never freed, filled with zeros.
pub fn room(words: usize) -> Object {
    Box::leak(vec![0_u128; words.div_ceil(2)].into_boxed_slice()).as_mut_ptr().expose_provenance()
}

/// Calls a function of the game at an address, as one with these types.
macro_rules! call {
    ($game:expr, $address:expr, fn($($type:ty),*) $(-> $result:ty)? $(, $argument:expr)* $(,)?) => {
        // SAFETY: the signature was compared with the machine code, and the objects are those of this test.
        unsafe { $game.function::<unsafe extern "win64" fn($($type),*) $(-> $result)?>($address)($($argument),*) }
    };
}

pub(crate) use call;

/// The places of the references. Before [`PEOPLE`] they are people, and then things.
pub const ME: usize = 0;
pub const PLAYER: usize = 1;
pub const PEOPLE: usize = 6;
pub const COUNT: usize = 8;

/// Two rooms.
const ROOMS: [FormId; 2] = [FormId(0x910), FormId(0x911)];

/// One reference.
#[derive(Clone, Debug)]
pub struct Thing {
    pub is_gone: bool,
    pub is_disabled: bool,
    pub is_deleted: bool,
    pub position: Vec3,
    pub room: usize,
    pub life: LifeState,
    pub knocked_down: KnockedDown,
    pub is_paralyzed: bool,
    /// Whom they fight, by their place.
    pub opponent: Option<usize>,
    pub arms: Option<Arms>,
    /// How well the person notices them.
    pub level: i32,
    /// How many seconds ago they were noticed, if they are known.
    pub noticed: Option<f32>,
}

/// All that both sides ask.
#[derive(Clone, Debug)]
pub struct World {
    pub things: Vec<Thing>,
    pub is_player_in_fight: bool,
    /// Whether the person thinks at all.
    pub has_process: bool,
    /// The time in milliseconds, and in seconds.
    pub milliseconds: u64,
    pub seconds: f32,
    /// The crimes in the list of each kind.
    pub crimes: Vec<Vec<u32>>,
}

pub fn one_of<T: Copy>(random: &mut Random, values: &[T]) -> T {
    values[random.below(values.len() as u32) as usize]
}

pub fn chance(random: &mut Random, one_in: u32) -> bool {
    random.below(one_in) == 0
}

/// Any position. Several things can be at the same one.
pub fn position(random: &mut Random) -> Vec3 {
    if chance(random, 8) {
        return one_of(random, &[Vec3::ZERO, Vec3::X * 64.0, Vec3::NEG_X * 64.0]);
    }
    let reach = one_of(random, &[100.0, 900.0, 900.0, 4000.0]);
    let mut number = |most: f32| random.between(-most, most);
    Vec3::new(number(reach), number(reach), number(reach * 0.25))
}

impl Thing {
    fn new(random: &mut Random) -> Self {
        let mut thing = Self {
            is_gone: false,
            is_disabled: false,
            is_deleted: false,
            position: Vec3::ZERO,
            room: 0,
            life: LifeState::Alive,
            knocked_down: KnockedDown::No,
            is_paralyzed: false,
            opponent: None,
            arms: None,
            level: 0,
            noticed: None,
        };
        thing.change(random);
        thing
    }

    fn change(&mut self, random: &mut Random) {
        self.position = position(random);
        self.room = usize::from(chance(random, 8));
        // Who is gone does not come back.
        self.is_gone |= chance(random, 30);
        self.is_disabled = chance(random, 15);
        self.is_deleted = chance(random, 25);
        self.life = if chance(random, 8) { one_of(random, LifeState::ALL.as_slice()) } else { LifeState::Alive };
        self.knocked_down =
            if chance(random, 12) { KnockedDown::from_number(random.below(9) as u8) } else { KnockedDown::No };
        self.is_paralyzed = chance(random, 20);
        self.opponent = (!chance(random, 4)).then(|| random.below(PEOPLE as u32) as usize);
        let arms = [Arms::Melee, Arms::Ranged, Arms::Ranged, Arms::Explosive, Arms::Mines];
        self.arms = (!chance(random, 5)).then(|| one_of(random, &arms));
        self.level = one_of(random, &[-1000, 0, 1, 40]);
        self.noticed = (!chance(random, 5)).then(|| one_of(random, &[0.0, 12.0, 29.5, 30.0, 30.5, 90.0]));
    }
}

impl Thing {
    /// Whether they follow the person.
    pub fn follows(&self) -> bool {
        self.level > 0
    }
}

/// Where a crime of the game has its kind and its number.
const CRIME_KIND: usize = 4;
pub const CRIME_NUMBER: usize = 0x8;

/// A crime for the game, of which only is known which one it is.
pub fn crime(mark: CrimeMark) -> Object {
    let crime = room(0x20);
    write(crime, CRIME_KIND, i32::from(mark.kind));
    write(crime, CRIME_NUMBER, mark.number);
    crime
}

/// Any time, in seconds.
pub const NOW: f32 = 100.0;

impl World {
    pub fn new(random: &mut Random) -> Self {
        let mut world = Self {
            things: (0..COUNT).map(|_| Thing::new(random)).collect(),
            is_player_in_fight: false,
            has_process: !chance(random, 10),
            milliseconds: one_of(random, &[30_000, 5_000_000, 4_000_000_000]),
            seconds: NOW,
            crimes: (0..6).map(|kind| (0..random.below(5)).map(|number| kind * 10 + number).collect()).collect(),
        };
        world.change(random);
        world
    }

    /// Lets something happen.
    pub fn change(&mut self, random: &mut Random) {
        self.milliseconds += u64::from(one_of(random, &[16_u32, 16, 700, 1999, 2000, 2001, 9000, 20_001]));
        for thing in &mut self.things {
            if chance(random, 4) {
                thing.change(random);
            } else {
                thing.position += Vec3::new(random.between(-9.0, 9.0), random.between(-9.0, 9.0), 0.0);
            }
        }
        // Somebody has to do all this.
        let me = &mut self.things[ME];
        (me.is_gone, me.is_deleted) = (false, false);
        self.things[PLAYER].is_gone = false;
        self.is_player_in_fight = chance(random, 2);
    }

    /// The person, unless they are gone. The game forgets these when it looks for them, and here they are kept.
    pub fn there(&self, person: Option<ReferenceKey>) -> Option<ReferenceKey> {
        person.filter(|&person| self.thing(person).is_some())
    }

    pub fn thing(&self, key: ReferenceKey) -> Option<(usize, &Thing)> {
        let place = things().keys.iter().position(|&known| known == key)?;
        let thing = &self.things[place];
        (!thing.is_gone).then_some((place, thing))
    }
}

/// The person who is asked, and what they asked for.
pub fn key(place: usize) -> ReferenceKey {
    things().keys[place]
}

pub fn id(place: usize) -> FormId {
    if place == PLAYER { FormId(0x14) } else { FormId(0x800 + place as u32) }
}

impl Surroundings for World {
    fn reference(&self, wanted: FormId) -> Option<ReferenceKey> {
        (0..COUNT).find(|&place| id(place) == wanted && !self.things[place].is_gone).map(key)
    }
    fn id(&self, reference: ReferenceKey) -> Option<FormId> {
        self.thing(reference).map(|(place, _)| id(place))
    }
    fn presence(&self, reference: ReferenceKey) -> Option<Presence> {
        let (place, thing) = self.thing(reference)?;
        let cell = Link::new(ROOMS[thing.room]);
        Some(Presence {
            position: thing.position,
            angle: Vec3::ZERO,
            scale: 1.0,
            cell: Some(cell),
            space: Some(Space::Room(cell)),
            is_cell_loaded: true,
            base: None::<Link<Any>>,
            kind: if place < PEOPLE { Kind::Actor } else { Kind::Object },
            shape: None,
            radius: 0.0,
            is_absent: thing.is_disabled || thing.is_deleted,
            can_move: place < PEOPLE,
            floats: false,
        })
    }
    fn linked(&self, _: ReferenceKey, _: Option<Link<Keyword>>) -> Option<ReferenceKey> {
        unreachable!()
    }
    fn origin(&self, _: ReferenceKey) -> Option<Spot> {
        unreachable!()
    }
    fn package_start(&self, _: ReferenceKey) -> Spot {
        unreachable!()
    }
    fn alias(&self, _: Link<Quest>, _: u32) -> Option<ReferenceKey> {
        unreachable!()
    }
    fn alias_member(&self, _: Link<Quest>, _: u32, _: u32) -> Option<ReferenceKey> {
        unreachable!()
    }
    fn alias_marker(&self, _: Link<Quest>, _: u32) -> Option<ReferenceKey> {
        unreachable!()
    }
    fn space(&self, _: Link<Cell>) -> Option<Space> {
        unreachable!()
    }
    fn entrance(&self, _: Link<Cell>) -> Vec3 {
        unreachable!()
    }
    fn land(&self, land: Link<Land>) -> Link<Land> {
        land
    }
    fn ground(&self, _: ReferenceKey, _: Vec3, _: f32, _: f32) -> Option<Vec3> {
        unreachable!()
    }
    fn is_in_trigger(&self, _: ReferenceKey, _: ReferenceKey) -> Option<bool> {
        unreachable!()
    }
}

impl Others for World {
    fn player(&self) -> ReferenceKey {
        key(PLAYER)
    }
    fn is_dead(&self, reference: ReferenceKey) -> bool {
        self.thing(reference).is_some_and(|(place, thing)| place < PEOPLE && thing.life.is_dead())
    }
}

impl Hunted for World {
    fn last_noticed(&mut self, person: ReferenceKey) -> Option<TimeStamp> {
        let noticed = self.thing(person)?.1.noticed?;
        Some(TimeStamp::from_now(-noticed, self.clock()))
    }
    fn is_player_in_fight(&self) -> bool {
        self.is_player_in_fight
    }
    fn clock(&self) -> Clock {
        let mut clock = Clock::default();
        clock.advance(self.seconds);
        clock
    }
}

impl Fighters for World {
    fn position(&self, person: ReferenceKey) -> Option<Vec3> {
        self.thing(person).map(|(_, thing)| thing.position)
    }
    fn opponent(&self, person: ReferenceKey) -> Option<ReferenceKey> {
        self.thing(person)?.1.opponent.map(key)
    }
    fn arms(&self, person: ReferenceKey) -> Option<Arms> {
        self.thing(person)?.1.arms
    }
    fn is_beaten(&self, person: ReferenceKey) -> bool {
        self.thing(person).is_some_and(|(_, thing)| {
            let lies = !matches!(thing.knocked_down as u8, 0 | 7);
            thing.life.is_dead() || thing.is_deleted || thing.is_paralyzed || lies
        })
    }
    fn notices(&mut self, person: ReferenceKey) -> bool {
        !self.has_process || self.thing(person).is_some_and(|(_, thing)| thing.level > 0)
    }
}

impl Archive for World {
    fn crime_place(&self, crime: CrimeMark) -> Option<u16> {
        let place = self.crimes[crime.kind as usize].iter().position(|&number| number == crime.number);
        place.map(|place| place as u16)
    }
    fn crime_at(&self, kind: i8, place: u16) -> Option<CrimeMark> {
        let number = *self.crimes[kind as usize].get(usize::from(place))?;
        Some(CrimeMark { kind, number })
    }
    fn shared_package(&self, _: FormId) -> Option<Arc<MadePackage>> {
        unreachable!()
    }
    fn milliseconds(&self) -> u64 {
        self.milliseconds
    }
}

/// What stays the same for all tests of this process.
pub struct Things {
    pub keys: Vec<ReferenceKey>,
    pub objects: Vec<Object>,
    pub handles: Vec<u32>,
    rooms: [Object; 2],
    process: Object,
    /// What an actor has in the hand, for each kind of arms.
    weapons: Object,
    /// All references and rooms as they were at the beginning, by their words of four bytes.
    beginnings: Vec<(Object, Vec<u32>)>,
}

static THINGS: OnceLock<Things> = OnceLock::new();

pub fn things() -> &'static Things {
    THINGS.get().unwrap()
}

impl Things {
    pub fn place_of(&self, object: Object) -> usize {
        self.objects.iter().position(|&known| known == object).unwrap()
    }

    /// The reference that a handle of the game means. 0 is none.
    pub fn key_of_handle(&self, handle: u32) -> Option<ReferenceKey> {
        let place = self.handles.iter().position(|&known| known == handle)?;
        Some(self.keys[place])
    }
}

fn make_things(game: &Game) -> Things {
    const KEEP: u32 = 200;
    // The game holds on to references by places in a table, which it only prepares when it starts.
    call!(game, 0x1_40d4_d320, fn());
    let make = |tag, id: FormId| {
        let form = game.create_form(tag).unwrap().address;
        write(form, 0x14, id.0);
        form
    };
    let rooms = ROOMS.map(|id| {
        let cell = make(Cell::TAG, id);
        write(cell, 0x40, 1_u16);
        cell
    });
    let (mut references, mut keys) = (References::default(), Vec::new());
    let (mut objects, mut handles) = (Vec::new(), Vec::new());
    for place in 0..COUNT {
        let is_person = place < PEOPLE;
        let mut object = make(if is_person { PlacedPerson::TAG } else { PlacedObject::TAG }, id(place));
        if place == PLAYER {
            // The player is a person with more to remember.
            let player = room(PLAYER_SIZE / 8);
            (0..PERSON_SIZE / 8).for_each(|at| write(player, at * 8, read::<u64>(object, at * 8)));
            // Here the game also has by which handle it knows somebody, and the copy is somebody else.
            write(player, HOLDERS, 0_u32);
            object = player;
        }
        // Nothing here ever lets go of the last one.
        write(object, HOLDERS, read::<u32>(object, HOLDERS) + KEEP);
        let mut handle = 0;
        call!(game, 0x1_4041_1410, fn(Object, &mut u32) -> Object, object, &mut handle);
        assert_ne!(handle, 0);
        objects.push(object);
        handles.push(handle);
        let reference = if is_person { Reference::actor(id(place)) } else { Reference::object(id(place)) };
        keys.push(references.add(reference).unwrap());
    }
    let sizes = (0..COUNT).map(|place| match place {
        PLAYER => PLAYER_SIZE,
        0..PEOPLE => PERSON_SIZE,
        _ => OBJECT_SIZE,
    });
    let all = objects.iter().copied().zip(sizes).chain(rooms.map(|room| (room, ROOM_SIZE)));
    let beginnings = all.map(|(object, size)| (object, (0..size / 4).map(|at| read(object, at * 4)).collect()));
    let beginnings = beginnings.collect();
    Things { keys, objects, handles, rooms, process: room(0x40), weapons: room(0x10), beginnings }
}

/// Where a reference has how many hold on to it.
const HOLDERS: usize = 0x28;

/// The sizes of what the game makes, in bytes.
const PERSON_SIZE: usize = 0x490;
const PLAYER_SIZE: usize = 0xe10;
const OBJECT_SIZE: usize = 0x110;
const ROOM_SIZE: usize = 0xf0;

/// Makes all references and rooms what they were at the beginning, whatever the test before this one did with them.
fn begin_anew() {
    // How many hold on to them goes on.
    for (object, words) in &things().beginnings {
        for (place, word) in words.iter().enumerate().filter(|(place, _)| place * 4 != HOLDERS) {
            write(*object, place * 4, *word);
        }
    }
}

/// What others answer the game.
pub mod instead {
    use super::*;

    pub static WORLD: Mutex<Option<World>> = Mutex::new(None);

    fn ask<T>(question: impl FnOnce(&World) -> T) -> T {
        question(lock(&WORLD).as_ref().unwrap())
    }

    pub extern "win64" fn nothing() -> usize {
        0
    }
    pub extern "win64" fn milliseconds() -> u64 {
        lock(&WORLD).as_ref().map_or(0, |world| world.milliseconds)
    }
    pub extern "win64" fn find_form(number: u32) -> Object {
        let Some(all) = THINGS.get() else { return 0 };
        if let Some(room) = ROOMS.iter().position(|room| room.0 == number) {
            return all.rooms[room];
        }
        let form = (0..COUNT).find(|&place| id(place).0 == number && !ask(|world| world.things[place].is_gone));
        form.map_or(0, |place| all.objects[place])
    }
    pub extern "win64" fn no_number(_: Object, number: u32) -> u32 {
        assert_eq!(number, 0);
        0
    }
    pub extern "win64" fn is_object_dead(_: Object, _: bool) -> bool {
        false
    }
    pub extern "win64" fn level(_: Object, person: Object, priority: u32) -> i32 {
        assert_eq!(priority, 3);
        ask(|world| world.things[things().place_of(person)].level)
    }
    pub extern "win64" fn knowledge(_: Object, person: Object, priority: u32) -> Object {
        assert_eq!(priority, 3);
        let Some(noticed) = ask(|world| world.things[things().place_of(person)].noticed) else { return 0 };
        let state = room(0xb);
        write(state, 0x44, NOW - noticed);
        state
    }
    pub extern "win64" fn is_player_in_fight(person: Object) -> bool {
        assert_eq!(things().place_of(person), PLAYER);
        ask(|world| world.is_player_in_fight)
    }
    pub extern "win64" fn hand(_: Object, hand: Object, _: Object) -> Object {
        write(hand, 0, 0_u32);
        hand
    }
    /// The weapon that somebody has: nothing, or a place that says which one.
    pub extern "win64" fn weapon(person: Object, weapon: Object, _: u32) -> Object {
        const FIRST: usize = 1;
        let arms = ask(|world| world.things[things().place_of(person)].arms);
        let form = arms.map_or(0, |arms| things().weapons + FIRST + arms as usize);
        write(weapon, 0, [form, 0]);
        weapon
    }
    /// Whether somebody follows the person, which is made up of something else.
    pub extern "win64" fn follows(person: Object, leader: Object) -> bool {
        assert_eq!(things().place_of(leader), ME);
        ask(|world| world.things[things().place_of(person)].follows())
    }
    pub extern "win64" fn is_of_type(person: Object, _: Object) -> bool {
        ask(|world| world.things[things().place_of(person)].arms.is_some())
    }
    pub extern "win64" fn crime_place(_: Object, kind: i32, crime: Object) -> u16 {
        let mark = CrimeMark { kind: kind as i8, number: read(crime, CRIME_NUMBER) };
        ask(|world| world.crime_place(mark)).unwrap()
    }
    pub extern "win64" fn crime_at(_: Object, kind: i32, place: u16) -> Object {
        ask(|world| world.crime_at(kind as i8, place)).map_or(0, crime)
    }
    /// What kind of weapon it is. Each kind that shoots comes up, by the time.
    pub extern "win64" fn weapon_kind(weapon: Object, _: Object) -> i32 {
        const SHOOTING: [i32; 4] = [1, 2, 4, 5];
        match weapon - things().weapons - 1 {
            0 => 0,
            1 => SHOOTING[(milliseconds() / 7 % 4) as usize],
            2 => 3,
            _ => 6,
        }
    }
}

/// Gives the game what the world says.
pub fn apply(world: &World) {
    const INITIALIZED: u32 = 1 << 3;
    const DELETED: u32 = 1 << 5;
    const PERSISTS: u32 = 1 << 10;
    const DISABLED: u32 = 1 << 11;
    const IS_USED: u32 = 1 << 26;
    const HANDLES: usize = 0x1_438c_d030;
    const FRAME_TIME: usize = 0x1_45b5_b6d8;
    const CLOCK: usize = 0x1_45ac_7a08;
    let all = things();
    for (place, thing) in world.things.iter().enumerate() {
        let object = all.objects[place];
        let flags = [(thing.is_disabled, DISABLED), (thing.is_deleted, DELETED)];
        let flags =
            flags.into_iter().filter(|(is_on, _)| *is_on).fold(INITIALIZED | PERSISTS, |all, (_, flag)| all | flag);
        write(object, 0x10, flags);
        write(object, 0xb8, all.rooms[thing.room]);
        write(object, 0xd0, [thing.position.x, thing.position.y, thing.position.z, 0.0]);
        let entry = HANDLES + (all.handles[place] & 0x1f_ffff) as usize * 16;
        let used: u32 = read(entry, 0);
        write(entry, 0, if thing.is_gone { used & !IS_USED } else { used | IS_USED });
        if place < PEOPLE {
            write(object, 0x130, u32::from(thing.life.number()) << 17 | (thing.knocked_down as u32) << 21);
            write(object, 0x2d0, u32::from(thing.is_paralyzed) << 31);
            write(object, 0x380, thing.opponent.map_or(0, |opponent| all.handles[opponent]));
        }
    }
    write(all.objects[ME], 0x300, if world.has_process { all.process } else { 0 });
    write(FRAME_TIME, 0, world.milliseconds);
    write(CLOCK, 0, world.seconds);
    *lock(&instead::WORLD) = Some(world.clone());
}

/// The game, with everything that a test needs. Only one test at a time has it.
pub fn stage() -> MutexGuard<'static, Game> {
    use instead as it;
    const REGISTER_CLASSES: usize = 0x1_406b_2eb0;
    const PLAYER_OBJECTS: [usize; 2] = [0x1_45aa_4388, 0x1_459d_6fd0];
    const PLAYER_HANDLE: usize = 0x1_45aa_4390;
    const SAVING: usize = 0x1_45a7_35c8;
    const TICK_COUNT: usize = 0x1_42c1_7510;
    static PREPARED: Once = Once::new();
    let mut game = game();
    PREPARED.call_once(|| {
        let replaced = [
            (0x1_4015_2950, it::nothing as *const c_void),
            (0x1_4015_2c90, it::find_form as *const c_void),
            (0x1_40cd_b160, it::no_number as *const c_void),
            (0x1_40cd_b310, it::no_number as *const c_void),
            (0x1_4040_f520, it::is_object_dead as *const c_void),
            (0x1_40da_a580, it::level as *const c_void),
            (0x1_40da_a340, it::knowledge as *const c_void),
            (0x1_40df_f280, it::is_player_in_fight as *const c_void),
            (0x1_40df_fdd0, it::hand as *const c_void),
            (0x1_40df_fd00, it::weapon as *const c_void),
            (0x1_4034_ce10, it::weapon_kind as *const c_void),
            (0x1_4011_5740, it::nothing as *const c_void),
            (0x1_4040_b440, it::is_of_type as *const c_void),
            (0x1_40f0_b210, it::crime_place as *const c_void),
            (0x1_40f0_b260, it::crime_at as *const c_void),
        ];
        for (address, stand_in) in replaced {
            // SAFETY: the signatures are those of the originals, and all tests of this program want the same. What does
            // nothing leaves its arguments alone.
            unsafe { game.replace(address, stand_in) };
        }
        write(TICK_COUNT, 0, (it::milliseconds as *const c_void).expose_provenance());
        let _ = THINGS.set(make_things(&game));
        call!(game, REGISTER_CLASSES, fn());
        for player in PLAYER_OBJECTS {
            write(player, 0, things().objects[PLAYER]);
        }
        write(PLAYER_HANDLE, 0, things().handles[PLAYER]);
        write(SAVING, 0, room(0x40));
    });
    begin_anew();
    game
}

/// Makes a package of a kind, as the game does before it gives one to somebody.
pub fn package(game: &Game, kind: i8) -> Object {
    const CREATE: usize = 0x1_4071_7660;
    call!(game, CREATE, fn(i32) -> Object, kind.into())
}

/// The version of the game's newest saves.
const VERSION: u8 = 68;

pub fn saved(save: impl FnOnce(&mut Writer<'_>)) -> Vec<u8> {
    let mut numbers = FormNumbers::default();
    let mut writer = Writer::new(&mut numbers);
    save(&mut writer);
    writer.finish()
}

pub fn loaded<T>(data: &[u8], load: impl FnOnce(&mut Reader<'_>) -> T) -> T {
    let numbers = FormNumbers::default();
    let mut reader = Reader::new(data, &numbers, VERSION);
    let value = load(&mut reader);
    reader.finish().unwrap();
    value
}

/// What the game writes into a save.
pub fn written(action: impl FnOnce(Object)) -> Vec<u8> {
    const SIZE: usize = 0x2000;
    let (mut data, buffer) = (vec![0_u8; SIZE], room(10));
    write(buffer, 8, data.as_mut_ptr().expose_provenance());
    write(buffer, 0x10, SIZE as u32);
    action(buffer);
    data.truncate(read::<u32>(buffer, 0x14) as usize);
    data
}

/// Lets the game read something from a save, all of it.
pub fn read_back(data: &[u8], action: impl FnOnce(Object)) {
    extern "win64" fn version(_: Object) -> u8 {
        VERSION
    }
    const POSITION: usize = 0x24;
    let (buffer, class) = (room(10), room(2));
    write(class, 8, (version as *const c_void).expose_provenance());
    write(buffer, 0, class);
    write(buffer, 8, data.as_ptr().expose_provenance());
    write(buffer, 0x20, data.len() as u32);
    action(buffer);
    assert_eq!(read::<u32>(buffer, POSITION) as usize, data.len(), "the game reads another length");
}

/// How many worlds a test goes through: so many, or thirty times as many with `F4_ALL_PACKAGES`.
pub fn seeds(usual: u32) -> std::ops::Range<u32> {
    1..if std::env::var_os("F4_ALL_PACKAGES").is_some() { usual * 30 } else { usual }
}
