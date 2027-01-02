//! The same made-up world here and in the game: some people, a thing, and two doors, in rooms and outdoors.
//!
//! The game makes the references, areas and requests for ways itself, and finds references with its own table. What belongs
//! to other parts of it answers from the [`Model`], and is noted in the same words as ours.

use std::{
    ffi::c_void,
    sync::{Mutex, MutexGuard, Once, OnceLock, PoisonError},
};

use f4_ai::packages::tree::walk::order::WayKey;
use f4_ai::{
    detection::{Awareness, Levels},
    life::{Flight, Interacting, KnockedDown, LifeState},
    packages::{
        places::{Area, Around, Fixed, Kind, Nearness, Presence, Space, Spot, Surroundings},
        tree::{
            Outcome, Turn,
            guard::{
                Asked, Deed, Doer, Others, Route, Stage, Way,
                flee::{Doorway, Fugitive},
                suspicion::{Bearing, Strangers},
                watch::Watcher,
            },
        },
    },
};
use f4_core::random::Random;
use f4_formats::plugin::Tag;
use f4_forms::{
    FormId, FormType, Link,
    activator::Activator,
    cell::Cell,
    faction::Faction,
    keyword::Keyword,
    list::FormList,
    person::Person,
    placed::{PlacedObject, PlacedPerson},
    quest::Quest,
    world::World,
};
use f4_oracle::{
    game::{Game, game},
    records::GameForm,
    shading::Memory,
};
use f4_save::{FormNumbers, Reader, Writer};
use f4_world::{
    Reference, ReferenceKey, References,
    time::{Clock, TimeStamp},
};
use glam::Vec3;
use slotmap::{Key as _, KeyData};

use super::original;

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

/// The places of the references.
pub const ME: usize = 0;
pub const PLAYER: usize = 1;
/// Before it are four more people.
pub const THING: usize = 6;
pub const DOORS: [usize; 2] = [7, 8];
pub const COUNT: usize = 9;

pub const KEYWORD: FormId = FormId(0xa00);
pub const FACTION: FormId = FormId(0xa01);
/// A list with the keyword, and one with this list and the faction.
pub const LIST: FormId = FormId(0xa02);
pub const LIST_OF_LISTS: FormId = FormId(0xa04);
pub const QUEST: FormId = FormId(0xa03);
/// What the references are one of: two kinds of people, and one of objects.
pub const PEOPLE: FormId = FormId(0xa10);
pub const OTHER_PEOPLE: FormId = FormId(0xa12);
pub const OBJECTS: FormId = FormId(0xa11);
const WORLDS: [FormId; 2] = [FormId(0x900), FormId(0x901)];
/// Two rooms, a cell of each world.
pub const CELLS: [FormId; 4] = [FormId(0x910), FormId(0x911), FormId(0x912), FormId(0x913)];

/// What stays the same for all tests of this process.
pub struct Things {
    pub references: References,
    pub keys: Vec<ReferenceKey>,
    pub objects: Vec<Object>,
    pub handles: Vec<u32>,
    forms: Vec<(FormId, Object)>,
    pub process: Object,
    race: Object,
    /// The list in which the path of the person is.
    pub arbiter: Object,
}

static THINGS: OnceLock<Things> = OnceLock::new();

pub fn things() -> &'static Things {
    THINGS.get().unwrap()
}

impl Things {
    pub fn form(&self, id: FormId) -> Object {
        self.forms.iter().find(|(known, _)| *known == id).map_or(0, |&(_, form)| form)
    }

    fn id_of(&self, form: Object) -> Option<FormId> {
        (form != 0).then(|| FormId(read(form, 0x14)))
    }

    pub fn place(&self, key: ReferenceKey) -> Option<usize> {
        self.keys.iter().position(|&known| known == key)
    }

    pub fn place_of(&self, object: Object) -> Option<usize> {
        self.objects.iter().position(|&known| known == object)
    }

    /// The key for a reference of the game.
    pub fn key_of(&self, object: Object) -> ReferenceKey {
        self.keys[self.place_of(object).unwrap()]
    }

    /// The key for a handle of the game. One that nobody has stands for somebody who is gone.
    pub fn key_of_handle(&self, handle: u32) -> ReferenceKey {
        self.handles.iter().position(|&known| known == handle).map_or(ReferenceKey::default(), |place| self.keys[place])
    }

    pub fn cell_of(&self, form: Object) -> Option<Link<Cell>> {
        self.id_of(form).map(Link::new)
    }

    pub fn world_of(&self, form: Object) -> Option<Link<World>> {
        self.id_of(form).map(Link::new)
    }
}

fn make_things(game: &Game) -> Things {
    // The game holds on to references by places in a table, which it only prepares when it starts.
    call!(game, 0x1_40d4_d320, fn());
    const KEEP: u32 = 200;
    let mut things = Things {
        references: References::default(),
        keys: Vec::new(),
        objects: Vec::new(),
        handles: Vec::new(),
        forms: Vec::new(),
        process: room(0x40),
        race: room(0x80),
        arbiter: room(0x20),
    };
    let mut make = |tag: Tag, id: FormId| {
        let form = game.create_form(tag).unwrap().address;
        write(form, 0x14, id.0);
        things.forms.push((id, form));
        form
    };
    let [keyword, faction, list, lists, _] = [
        (Keyword::TAG, KEYWORD),
        (Faction::TAG, FACTION),
        (FormList::TAG, LIST),
        (FormList::TAG, LIST_OF_LISTS),
        (Quest::TAG, QUEST),
    ]
    .map(|(tag, id)| make(tag, id));
    set_list(list, &[keyword]);
    set_list(lists, &[list, faction]);
    let bases = [(Person::TAG, PEOPLE), (Person::TAG, OTHER_PEOPLE), (Activator::TAG, OBJECTS)];
    let bases = bases.map(|(tag, id)| make(tag, id));
    let worlds = WORLDS.map(|id| make(World::TAG, id));
    // The second world has the land of the first one.
    write(worlds[1], 0x188, worlds[0]);
    write(worlds[1], 0x8a, 1_u16);
    for (id, world) in CELLS.into_iter().zip([0, 0, worlds[0], worlds[1]]) {
        let cell = make(Cell::TAG, id);
        write(cell, 0x40, u16::from(world == 0));
        write(cell, 0x44, 7_u8);
        write(cell, 0xc8, world);
    }
    for place in 0..COUNT {
        let is_actor = place < THING;
        let id = if place == PLAYER { FormId(0x14) } else { FormId(0x800 + place as u32) };
        let object = make(if is_actor { PlacedPerson::TAG } else { PlacedObject::TAG }, id);
        write(object, 0xe0, bases[kind_of(place)]);
        write(object, 0x108, 100_u16);
        // Nothing here ever lets go of the last one.
        write(object, 0x28, read::<u32>(object, 0x28) + KEEP);
        let mut handle = 0;
        call!(game, 0x1_4041_1410, fn(Object, &mut u32) -> Object, object, &mut handle);
        assert_ne!(handle, 0);
        things.objects.push(object);
        things.handles.push(handle);
    }
    for (place, &object) in things.objects.iter().enumerate() {
        let id = FormId(read(object, 0x14));
        let reference = if place < THING { Reference::actor(id) } else { Reference::object(id) };
        things.keys.push(things.references.add(reference).unwrap());
    }
    let me = things.objects[ME];
    write(me, 0x300, things.process);
    write(me, 0x418, things.race);
    original::prepare_movement(me, things.arbiter);
    things
}

/// What a reference is one of, by its place in `[PEOPLE, OTHER_PEOPLE, OBJECTS]`.
fn kind_of(place: usize) -> usize {
    if place < THING { place % 2 } else { 2 }
}

/// Puts forms into a list of the game.
pub fn set_list(list: Object, forms: &[Object]) {
    let items = room(forms.len());
    for (place, &form) in forms.iter().enumerate() {
        write(items, place * 8, form);
    }
    write(list, 0x20, items);
    write(list, 0x28, forms.len() as u32);
    write(list, 0x30, forms.len() as u32);
}

/// One reference.
#[derive(Clone, Debug)]
pub struct Thing {
    pub is_gone: bool,
    pub is_absent: bool,
    pub position: Vec3,
    pub heading: f32,
    /// Its place in [`CELLS`].
    pub cell: Option<usize>,
    pub bearing: Bearing,
    /// Whether somebody fights, or cannot move.
    pub is_no_refuge: bool,
    pub awareness: Option<Awareness>,
    pub is_enemy: bool,
    pub is_owner: bool,
    pub has_keyword: bool,
    pub rank: i32,
}

/// A door, by its place among the references.
#[derive(Clone, Copy, Debug)]
pub struct Door {
    pub place: usize,
    pub is_locked: bool,
    pub is_own: bool,
    pub has_key: bool,
    pub can_pass: bool,
}

/// All that both sides ask.
#[derive(Clone, Debug)]
pub struct Model {
    pub things: Vec<Thing>,
    /// What the person is linked to, and what the alias 0 and the first of the aliases 1 stand for.
    pub linked: Option<usize>,
    pub alias: Option<usize>,
    pub level: u32,
    pub seconds: f32,
    pub interacting: Interacting,
    pub is_mounted: bool,
    pub is_overburdened: bool,
    pub flees_for_game: bool,
    pub is_persistent: bool,
    pub cannot_open_doors: bool,
    pub body_radius: f32,
    pub flight: Flight,
    pub has_wings: bool,
    pub can_fly: bool,
    pub has_model: bool,
    pub is_busy: bool,
    pub has_speed: bool,
    pub stage: Stage,
    pub distance_left: f32,
    /// Whether somebody else has asked for the way that they go now.
    pub has_other_way: bool,
    pub accepts_ways: bool,
    pub changes_mount: bool,
    pub may_search: bool,
    pub is_player_talking: bool,
    pub goes_straight: bool,
    pub doors: Vec<Door>,
    pub travel_outcome: Outcome,
    pub holder: Option<usize>,
    pub is_owned: bool,
    pub suspects_player: bool,
    pub known: Vec<usize>,
    pub is_scene_busy: bool,
    pub seed: u32,
}

/// The seeds of a test: so many, or fifty times as many with `F4_ALL_PROCEDURES`.
pub fn seeds(usual: u32) -> std::ops::Range<u32> {
    1..if std::env::var_os("F4_ALL_PROCEDURES").is_some() { usual * 50 } else { usual }
}

pub fn one_of<T: Copy>(random: &mut Random, values: &[T]) -> T {
    values[random.below(values.len() as u32) as usize]
}

pub fn chance(random: &mut Random, one_in: u32) -> bool {
    random.below(one_in) == 0
}

const LIVES: [LifeState; 9] = LifeState::ALL;

impl Thing {
    fn new(random: &mut Random) -> Self {
        let mut thing = Self {
            is_gone: false,
            is_absent: false,
            position: Vec3::ZERO,
            heading: 0.0,
            cell: None,
            bearing: Bearing::default(),
            is_no_refuge: false,
            awareness: None,
            is_enemy: true,
            is_owner: false,
            has_keyword: false,
            rank: -2,
        };
        thing.change(random);
        thing
    }

    /// Another thing in its place. Most are close to each other.
    fn change(&mut self, random: &mut Random) {
        let reach = one_of(random, &[60.0, 300.0, 300.0, 3000.0]);
        let mut number = |most: f32| random.between(-most, most);
        self.position = Vec3::new(number(reach), number(reach), number(reach * 0.25));
        self.heading = number(3.0);
        // Several can be at the same place, or as far away as each other.
        if chance(random, 8) {
            self.position = one_of(random, &[Vec3::ZERO, Vec3::X * 64.0, Vec3::X * 64.0, Vec3::X * 128.0]);
        }
        self.cell = one_of(random, &[Some(0), Some(0), Some(0), Some(0), Some(1), Some(2), Some(3), None]);
        // Who is gone does not come back.
        self.is_gone |= chance(random, 20);
        self.is_absent = chance(random, 12);
        self.bearing = Bearing {
            life: if chance(random, 4) { one_of(random, &LIVES) } else { LifeState::Alive },
            knocked_down: if chance(random, 6) {
                KnockedDown::from_number(random.below(9) as u8)
            } else {
                KnockedDown::No
            },
            is_paralyzed: chance(random, 12),
        };
        self.is_no_refuge = chance(random, 5);
        self.is_enemy = !chance(random, 4);
        self.is_owner = chance(random, 3);
        self.has_keyword = chance(random, 2);
        self.rank = one_of(random, &[-2, -1, 0, 3]);
        self.awareness = (!chance(random, 6)).then(|| {
            let mut level = || one_of(random, &[-1000, -1, 0, 1, 40]);
            let levels = Levels { sight: level(), sound: level() };
            let noticed = one_of(random, &[1.0, 4.9, 5.0, 5.5, 8.0, 90.0, 120.0]);
            Awareness {
                levels,
                unobstructed: chance(random, 2),
                noticed_at: if chance(random, 8) {
                    TimeStamp::NEVER
                } else {
                    // Long ago can be before the clock began.
                    TimeStamp::from_now(-noticed, now())
                },
                ..Awareness::default()
            }
        });
    }
}

/// The time on the clock, in seconds.
pub const NOW: f32 = 100.0;

pub fn now() -> Clock {
    let mut clock = Clock::default();
    clock.advance(NOW);
    clock
}

impl Model {
    pub fn new(random: &mut Random) -> Self {
        let mut model = Self {
            things: (0..COUNT).map(|_| Thing::new(random)).collect(),
            linked: None,
            alias: None,
            level: 0,
            seconds: 0.1,
            interacting: Interacting::No,
            is_mounted: false,
            is_overburdened: false,
            flees_for_game: false,
            is_persistent: true,
            cannot_open_doors: false,
            body_radius: 20.0,
            flight: Flight::None,
            has_wings: true,
            can_fly: true,
            has_model: true,
            is_busy: false,
            has_speed: false,
            stage: Stage::Queued,
            distance_left: 0.0,
            has_other_way: false,
            accepts_ways: true,
            changes_mount: false,
            may_search: true,
            is_player_talking: false,
            goes_straight: true,
            doors: Vec::new(),
            travel_outcome: Outcome::Continues,
            holder: None,
            is_owned: false,
            suspects_player: false,
            known: Vec::new(),
            is_scene_busy: false,
            seed: 1,
        };
        model.change(random);
        model
    }

    /// What happens until the next frame.
    pub fn change(&mut self, random: &mut Random) {
        for thing in &mut self.things {
            if chance(random, 6) {
                thing.change(random);
            }
        }
        // The person is there, and can be absent only for who asks.
        self.things[ME].is_gone = false;
        self.things[PLAYER].is_gone = false;
        let any = |random: &mut Random| (!chance(random, 4)).then(|| random.below(COUNT as u32) as usize);
        self.linked = any(random);
        self.alias = any(random);
        self.seconds = random.between(0.0, 2.0);
        self.interacting = one_of(random, &[Interacting::No, Interacting::No, Interacting::No, Interacting::No]);
        if chance(random, 6) {
            self.interacting = Interacting::from_number(random.below(4) as u8);
        }
        self.is_mounted = chance(random, 4);
        self.is_overburdened = chance(random, 15);
        self.is_persistent = !chance(random, 5);
        self.cannot_open_doors = chance(random, 4);
        self.body_radius = random.between(0.0, 60.0);
        if chance(random, 3) {
            self.flight = one_of(
                random,
                &[
                    Flight::None,
                    Flight::TakingOff,
                    Flight::Cruising,
                    Flight::Cruising,
                    Flight::Cruising,
                    Flight::Hovering,
                    Flight::Hovering,
                    Flight::Landing,
                    Flight::Perching,
                    Flight::Acting,
                    Flight::Acting,
                ],
            );
        }
        self.has_wings = !chance(random, 15);
        self.can_fly = !chance(random, 10);
        self.has_model = !chance(random, 3);
        self.is_busy = chance(random, 6);
        self.has_speed = chance(random, 2);
        self.stage = one_of(
            random,
            &[Stage::Failed, Stage::Queued, Stage::Going, Stage::Going, Stage::Going, Stage::Arrived, Stage::Arrived],
        );
        self.distance_left = if chance(random, 3) { 0.0 } else { random.between(0.0, 800.0) };
        self.has_other_way = chance(random, 8);
        self.accepts_ways = !chance(random, 5);
        self.changes_mount = chance(random, 10);
        self.may_search = !chance(random, 8);
        self.is_player_talking = chance(random, 4);
        self.goes_straight = chance(random, 2);
        let door = |place, random: &mut Random| Door {
            place,
            is_locked: chance(random, 2),
            is_own: chance(random, 3),
            has_key: chance(random, 3),
            can_pass: !chance(random, 4),
        };
        self.doors = DOORS.map(|place| door(place, random)).into();
        self.travel_outcome =
            one_of(random, &[Outcome::Continues, Outcome::Continues, Outcome::Succeeded, Outcome::Failed]);
        self.holder = chance(random, 3).then(|| one_of(random, &[2, 3]));
        self.is_owned = chance(random, 2);
        self.suspects_player = chance(random, 2);
        self.known = (0..THING).filter(|&place| place != ME && !chance(random, 3)).collect();
        self.is_scene_busy = chance(random, 15);
        self.seed = random.below(1 << 30) + 1;
    }

    pub fn thing(&self, key: ReferenceKey) -> Option<(usize, &Thing)> {
        let place = things().place(key)?;
        let thing = &self.things[place];
        (!thing.is_gone).then_some((place, thing))
    }

    fn key(&self, place: Option<usize>) -> Option<ReferenceKey> {
        let key = things().keys[place?];
        self.thing(key).map(|_| key)
    }

    fn space_of(cell: usize) -> Space {
        match cell {
            0 | 1 => Space::Room(Link::new(CELLS[cell])),
            _ => Space::World(Link::new(WORLDS[cell - 2])),
        }
    }

    /// An area of any kind.
    pub fn any_area(&self, random: &mut Random, nearness: &Nearness) -> Area {
        let radius = one_of(random, &[0.0, 50.0, 200.0, 400.0, 2000.0]);
        match random.below(6) {
            0 => Area::Cell { cell: Link::new(CELLS[random.below(2) as usize]), entrance: Vec3::new(5.0, 7.0, -3.0) },
            1..4 => {
                let place = one_of(random, &[2, 3, 4, THING, THING, THING, DOORS[0]]);
                let kind = if place < THING { Kind::Actor } else { Kind::Object };
                // Who is gone has no number, and so is in no save.
                let gone = self.things[place].is_gone;
                let key = if gone { ReferenceKey::default() } else { things().keys[place] };
                Area::Around(Around::new(key, kind, radius, nearness))
            }
            _ => {
                let cell = one_of(random, &[Some(0), Some(0), Some(0), Some(1), Some(2), None]);
                let position = Vec3::new(random.between(-200.0, 200.0), random.between(-200.0, 200.0), 10.0);
                let heading = chance(random, 2).then(|| random.between(-3.0, 3.0));
                Area::Fixed(Fixed::new(position, cell.map(Self::space_of), heading, radius, nearness))
            }
        }
    }
}

impl Surroundings for Model {
    fn reference(&self, id: FormId) -> Option<ReferenceKey> {
        things().references.key(id).filter(|&key| self.thing(key).is_some())
    }

    fn id(&self, reference: ReferenceKey) -> Option<FormId> {
        self.thing(reference)?;
        things().references.get(reference).map(Reference::id)
    }

    fn presence(&self, reference: ReferenceKey) -> Option<Presence> {
        let (place, thing) = self.thing(reference)?;
        let is_actor = place < THING;
        Some(Presence {
            position: thing.position,
            angle: Vec3::Z * thing.heading,
            scale: 1.0,
            cell: thing.cell.map(|cell| Link::new(CELLS[cell])),
            space: thing.cell.map(Self::space_of),
            is_cell_loaded: thing.cell.is_some(),
            base: Some(Link::new([PEOPLE, OTHER_PEOPLE, OBJECTS][kind_of(place)])),
            kind: if is_actor { Kind::Actor } else { Kind::Object },
            shape: None,
            radius: 0.0,
            is_absent: thing.is_absent,
            can_move: is_actor,
            floats: false,
        })
    }

    fn linked(&self, reference: ReferenceKey, _: Option<Link<Keyword>>) -> Option<ReferenceKey> {
        assert_eq!(things().place(reference), Some(ME));
        self.key(self.linked)
    }

    fn origin(&self, _: ReferenceKey) -> Option<Spot> {
        None
    }

    fn package_start(&self, _: ReferenceKey) -> Spot {
        Spot { position: Vec3::ZERO, heading: 0.0, space: None }
    }

    fn alias(&self, _: Link<Quest>, _: u32) -> Option<ReferenceKey> {
        self.key(self.alias)
    }

    fn alias_member(&self, _: Link<Quest>, _: u32, _: u32) -> Option<ReferenceKey> {
        self.key(self.alias)
    }

    fn alias_marker(&self, _: Link<Quest>, _: u32) -> Option<ReferenceKey> {
        None
    }

    fn space(&self, cell: Link<Cell>) -> Option<Space> {
        CELLS.iter().position(|&id| id == cell.id).map(Self::space_of)
    }

    fn entrance(&self, _: Link<Cell>) -> Vec3 {
        Vec3::new(5.0, 7.0, -3.0)
    }

    fn land(&self, _: Link<World>) -> Link<World> {
        Link::new(WORLDS[0])
    }

    fn ground(&self, _: ReferenceKey, _: Vec3, _: f32, _: f32) -> Option<Vec3> {
        None
    }

    fn is_in_trigger(&self, _: ReferenceKey, _: ReferenceKey) -> Option<bool> {
        None
    }
}

impl Others for Model {
    fn player(&self) -> ReferenceKey {
        things().keys[PLAYER]
    }

    fn is_dead(&self, reference: ReferenceKey) -> bool {
        self.thing(reference).is_some_and(|(place, thing)| place < THING && thing.bearing.life.is_dead())
    }
}

impl Strangers for Model {
    fn bearing(&self, person: ReferenceKey) -> Bearing {
        self.thing(person).unwrap().1.bearing
    }

    fn has_keyword(&self, person: ReferenceKey, keyword: Link<Keyword>) -> bool {
        assert_eq!(keyword.id, KEYWORD);
        self.thing(person).unwrap().1.has_keyword
    }

    fn faction_rank(&self, person: ReferenceKey, faction: Link<Faction>) -> Option<i32> {
        assert_eq!(faction.id, FACTION);
        // To the original, who is no member has the rank -2.
        Some(self.thing(person).unwrap().1.rank).filter(|&rank| rank != -2)
    }

    fn holder(&self, thing: ReferenceKey) -> Option<ReferenceKey> {
        assert!(self.thing(thing).is_some());
        self.key(self.holder)
    }

    fn is_owned(&self, _: ReferenceKey) -> bool {
        self.is_owned
    }

    fn is_owner(&self, _: ReferenceKey, person: ReferenceKey) -> bool {
        self.thing(person).unwrap().1.is_owner
    }
}

/// What one side did or asked, as far as it can be seen.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Did(Deed),
    SetOut(Route),
    ChangedMount(bool),
    AskedToSearch,
    BeganToTravel(Vec<u8>),
    Travelled(bool),
    Noticed(ReferenceKey),
    AskedWhetherEnemy(ReferenceKey),
    /// Whom, because of what, whom they suspect, and the bytes of the areas in a save.
    Warned(ReferenceKey, Option<ReferenceKey>, bool, [Vec<u8>; 4]),
    /// Whom, and which of the inputs 1 and 2 there are.
    Watched(ReferenceKey, [bool; 2]),
}

/// Our person, who notes the same as the game's.
pub struct Ours<'a> {
    pub model: &'a Model,
    pub events: Vec<Event>,
    /// The way that they go now: its number, how far they are, and whether it is one to grab somebody.
    pub current: Option<(u32, Stage, bool)>,
    /// How many ways they asked for so far.
    pub ways: u32,
    pub door_timer: f32,
    pub random: Random,
}

/// The key of a way with a number.
pub fn way_key(number: u32) -> WayKey {
    KeyData::from_ffi(1 << 32 | u64::from(number)).into()
}

/// The number of a way.
pub fn way_number(key: WayKey) -> u32 {
    key.data().as_ffi() as u32
}

impl<'a> Ours<'a> {
    pub fn new(model: &'a Model, current: Option<(u32, Stage, bool)>, ways: u32, door_timer: f32) -> Self {
        Self { model, events: Vec::new(), current, ways, door_timer, random: Random::new(model.seed) }
    }
}

impl Doer for Ours<'_> {
    fn way(&self) -> Option<Way> {
        self.current.map(|(id, stage, is_grab)| Way {
            id: way_key(id),
            stage,
            distance_left: self.model.distance_left,
            is_grab,
        })
    }

    fn set_out(&mut self, route: Route) -> Asked {
        use f4_ai::packages::tree::guard::{Fly, Maneuver};
        let is_grab = matches!(route, Route::Fly(Fly { maneuver: Maneuver::Grab { .. }, .. }));
        self.events.push(Event::SetOut(route));
        self.ways += 1;
        let is_accepted = self.model.accepts_ways;
        if is_accepted {
            self.current = Some((self.ways, Stage::Queued, is_grab));
        }
        Asked { id: way_key(self.ways), is_accepted }
    }

    fn act(&mut self, deed: Deed) {
        self.events.push(match deed {
            Deed::Warn(warning) => {
                let guard = &warning.guard;
                let areas = [&guard.guarded_area, &guard.warning_place, &guard.warned_area, &guard.attacked_area];
                // To the game, the place from which they warn is what they guard if there is no other.
                let areas = [areas[0], if areas[1].is_some() { areas[1] } else { areas[0] }, areas[2], areas[3]];
                let areas = areas.map(|area| area_bytes(area.as_ref(), self.model));
                Event::Warned(warning.person, warning.thing, warning.suspects.is_some(), areas)
            }
            Deed::Watch { target, while_in, until_in } => {
                Event::Watched(target, [while_in.is_some(), until_in.is_some()])
            }
            // The original gives the heading that they have.
            Deed::Appear { position, cell, world, heading: None } => {
                Event::Did(Deed::Appear { position, cell, world, heading: Some(self.model.things[ME].heading) })
            }
            deed => Event::Did(deed),
        });
    }

    fn random(&mut self) -> &mut Random {
        &mut self.random
    }
}

impl Fugitive for Ours<'_> {
    type Travel = Vec<u8>;

    fn begin_travel(&mut self, goal: &Area) -> Vec<u8> {
        let goal = area_bytes(Some(goal), self.model);
        self.events.push(Event::BeganToTravel(goal.clone()));
        goal
    }

    fn travel(&mut self, _: &mut Vec<u8>, rides: bool, _: &mut Turn) -> Outcome {
        self.events.push(Event::Travelled(rides));
        self.model.travel_outcome
    }

    fn stop_travel(&mut self, _: Vec<u8>) {}

    fn change_mount(&mut self, rides: bool) -> bool {
        self.events.push(Event::ChangedMount(rides));
        self.model.changes_mount
    }

    fn may_search_way(&mut self) -> bool {
        self.events.push(Event::AskedToSearch);
        self.model.may_search
    }

    fn door_timer(&mut self) -> &mut f32 {
        &mut self.door_timer
    }

    fn is_player_talking(&self) -> bool {
        self.model.is_player_talking
    }

    fn is_no_refuge(&self, person: ReferenceKey) -> bool {
        self.model.thing(person).unwrap().1.is_no_refuge
    }

    fn can_go_straight_to(&self, _: Vec3) -> bool {
        self.model.goes_straight
    }

    fn doors_within(&self, reach: f32) -> Vec<Doorway> {
        assert_eq!(reach, 4000.0);
        if self.model.things[ME].cell.is_none() {
            return Vec::new();
        }
        let doorway = |door: &Door| {
            let Door { place, is_locked, is_own, has_key, .. } = *door;
            Doorway { door: things().keys[place], is_locked, is_own, has_key }
        };
        self.model.doors.iter().map(doorway).collect()
    }

    fn can_get_behind(&self, door: ReferenceKey) -> bool {
        let place = things().place(door);
        self.model.doors.iter().any(|door| Some(door.place) == place && door.can_pass)
    }
}

impl Watcher for Ours<'_> {
    fn known(&self) -> Vec<ReferenceKey> {
        self.model.known.iter().map(|&place| things().keys[place]).collect()
    }

    fn notice(&mut self, person: ReferenceKey) -> Option<Awareness> {
        self.events.push(Event::Noticed(person));
        self.model.thing(person).unwrap().1.awareness
    }

    fn is_enemy(&mut self, person: ReferenceKey) -> bool {
        self.events.push(Event::AskedWhetherEnemy(person));
        self.model.thing(person).unwrap().1.is_enemy
    }

    fn suspects_player(&self) -> bool {
        self.model.suspects_player
    }
}

/// An area as it is in a save, with a byte before it that says whether there is one.
pub fn area_bytes(area: Option<&Area>, world: &Model) -> Vec<u8> {
    saved(|writer| Area::save(area, world, writer))
}

pub fn saved(save: impl FnOnce(&mut Writer<'_>)) -> Vec<u8> {
    let mut numbers = FormNumbers::default();
    let mut writer = Writer::new(&mut numbers);
    save(&mut writer);
    writer.finish()
}

/// The version of the game's newest saves.
const VERSION: u8 = 68;

pub fn loaded<T>(data: &[u8], load: impl FnOnce(&mut Reader<'_>) -> T) -> T {
    let numbers = FormNumbers::default();
    let mut reader = Reader::new(data, &numbers, VERSION);
    let value = load(&mut reader);
    reader.finish().unwrap();
    value
}

/// Gives the game what the model says.
pub fn apply(model: &Model) {
    const INITIALIZED: u32 = 1 << 3;
    const PERSISTS: u32 = 1 << 10;
    const DISABLED: u32 = 1 << 11;
    const IS_USED: u32 = 1 << 26;
    const HANDLES: usize = 0x1_438c_d030;
    let all = things();
    for (place, thing) in model.things.iter().enumerate() {
        let object = all.objects[place];
        let persists = if place == ME && !model.is_persistent { 0 } else { PERSISTS };
        write(object, 0x10, INITIALIZED | persists | if thing.is_absent { DISABLED } else { 0 });
        write(object, 0xb8, thing.cell.map_or(0, |cell| all.form(CELLS[cell])));
        write(object, 0xc0, [0.0, 0.0, thing.heading, 0.0]);
        write(object, 0xd0, [thing.position.x, thing.position.y, thing.position.z, 0.0]);
        let entry = HANDLES + (all.handles[place] & 0x1f_ffff) as usize * 16;
        let used: u32 = read(entry, 0);
        write(entry, 0, if thing.is_gone { used & !IS_USED } else { used | IS_USED });
        if place < THING {
            let Bearing { life, knocked_down, is_paralyzed } = thing.bearing;
            let flight = if place == ME { model.flight as u32 } else { 0 };
            write(object, 0x130, flight << 14 | u32::from(life.number()) << 17 | (knocked_down as u32) << 21);
            write(object, 0x134, if place == ME { (model.interacting as u32) << 18 } else { 0 });
            write(object, 0x2d0, u32::from(is_paralyzed) << 31);
        }
    }
    write(all.race, 0x1a0, u32::from(model.has_wings) << 7 | u32::from(model.cannot_open_doors) << 20);
    original::apply(model);
}

/// The game, with everything that a test needs. Only one test at a time has it.
pub fn stage() -> MutexGuard<'static, Game> {
    static PREPARED: Once = Once::new();
    let mut game = game();
    PREPARED.call_once(|| {
        original::replace(&mut game);
        let _ = THINGS.set(make_things(&game));
        original::prepare(&game);
    });
    game
}

/// The object of the game for a form, as it asks for it by number.
pub extern "win64" fn find_form(id: u32) -> Object {
    THINGS.get().map_or(0, |things| things.form(FormId(id)))
}

/// Only for what the game passes around.
pub fn function(function: *const c_void) -> usize {
    function.expose_provenance()
}

/// What the game writes into a save.
pub fn written(action: impl FnOnce(Object)) -> Vec<u8> {
    const SIZE: usize = 0x1000;
    let mut data = vec![0_u8; SIZE];
    let mut buffer = Memory::new();
    buffer.set(8, data.as_mut_ptr().expose_provenance());
    buffer.set(0x10, SIZE as u32);
    action(buffer.address());
    let length = buffer.get::<u32>(0x14) as usize;
    data.truncate(length);
    data
}

/// Where the game keeps how far it has read.
pub const POSITION_IN_LOADED: usize = 0x24;

/// What the game reads a part of a save from.
pub fn reading(data: &[u8]) -> Box<Memory> {
    extern "win64" fn version(_: Object) -> u8 {
        VERSION
    }

    let mut buffer = Memory::new();
    let class = room(2);
    write(class, 8, function(version as *const c_void));
    buffer.set(0, class);
    buffer.set(8, data.as_ptr().expose_provenance());
    buffer.set(0x20, data.len() as u32);
    buffer
}
