//! Places and targets of packages: the game's own functions find the same ones, in the same made-up world.
//!
//! The game makes all its objects itself. This test writes where they are, and what they are one of. What belongs to
//! other parts of the game answers by rules that both sides share: aliases of quests, the ground for walking, triggers,
//! and how large things are.

use std::{
    cell::Cell as Shared,
    ffi::c_void,
    sync::{Mutex, MutexGuard, OnceLock, PoisonError},
};

use f4_ai::packages::{
    places::{
        Area, Around, Finder, Fixed, Kind, Nearness, Presence, Space, Spot, Surroundings,
        saves::{SceneFillers, load_place, save_place},
    },
    targets::{
        found::{Access, Found, FoundObjects},
        load_target, save_target,
    },
};
use f4_core::random::Random;
use f4_formats::plugin::Tag;
use f4_forms::{
    FormId, FormType, Link,
    activator::{Activator, Furniture, Terminal},
    cell::Cell,
    furnishing::IdleMarker,
    item::MiscItem,
    keyword::Keyword,
    package::{PackagePlace, PackageTarget, PlaceChoice, TargetChoice},
    person::Person,
    placed::{PlacedObject, PlacedPerson, Shape, ShapeKind},
    quest::Quest,
    world::World,
};
use f4_oracle::{
    game::{Game, game},
    numbers::same,
    records::GameForm,
    shading::Memory,
};
use f4_save::{FormNumbers, Part, PartContents, Reader, Writer};
use f4_world::{Reference, ReferenceKey, References};
use glam::{Vec3, Vec4};
use proptest::prelude::*;

/// Where an object of the game is, or 0.
type Object = usize;

/// The forms that the game finds by number.
static KNOWN: Mutex<Vec<(FormId, Object)>> = Mutex::new(Vec::new());
/// The ground that is found next, if there is any.
static GROUND: Mutex<Option<[f32; 3]>> = Mutex::new(None);
/// Where the game looked for the ground, and how far above and below.
static LOOKED: Mutex<Vec<[f32; 5]>> = Mutex::new(Vec::new());
/// What aliases stand for, as the game holds on to references: by their kind, number and place in the collection.
static ALIASES: Mutex<Vec<([u32; 3], u32)>> = Mutex::new(Vec::new());

fn lock<T>(what: &'static Mutex<T>) -> MutexGuard<'static, T> {
    what.lock().unwrap_or_else(PoisonError::into_inner)
}

fn read<T: Copy>(object: Object, offset: usize) -> T {
    // SAFETY: the tests only read numbers and addresses of objects that the game made.
    unsafe { GameForm { address: object }.get(offset) }
}

fn write<T>(object: Object, offset: usize, value: T) {
    // SAFETY: the tests only write numbers and addresses into fields of this type.
    unsafe { ((object + offset) as *mut T).write_unaligned(value) };
}

fn id_of(form: Object) -> FormId {
    FormId(read(form, 0x14))
}

/// The number of a form, or nothing if there is no form.
fn number_of(form: Object) -> Option<FormId> {
    (form != 0).then(|| id_of(form))
}

extern "win64" fn find_form(id: u32) -> Object {
    lock(&KNOWN).iter().find(|(known, _)| known.0 == id).map_or(0, |&(_, form)| form)
}

extern "win64" fn add_change(_: Object, _: u32) -> bool {
    true
}

/// Where somebody arrives in a cell. Here the number of the cell says so.
fn entrance(cell: FormId) -> [f32; 3] {
    [cell.0 as f32, 7.0, -3.5]
}

extern "win64" fn find_entrance(cell: Object, position: &mut [f32; 3], _: &mut [f32; 3]) {
    *position = entrance(id_of(cell));
}

fn can_move(reference: FormId) -> bool {
    reference.0 % 2 == 0
}

extern "win64" fn can_be_moved(reference: Object) -> bool {
    can_move(id_of(reference))
}

fn size(reference: FormId) -> f32 {
    (reference.0 % 7) as f32 * 11.5
}

extern "win64" fn size_of_reference(reference: Object) -> f32 {
    size(id_of(reference))
}

fn floats(reference: FormId) -> bool {
    reference.0 % 3 == 0
}

extern "win64" fn does_float(reference: Object) -> bool {
    floats(id_of(reference))
}

const ALIAS: u32 = 0;
const PLACE_ALIAS: u32 = 1;
const ALIASES_ALIAS: u32 = 2;

fn by_alias(alias: [u32; 3]) -> u32 {
    lock(&ALIASES).iter().find(|(known, _)| *known == alias).map_or(0, |&(_, handle)| handle)
}

extern "win64" fn alias(_: Object, handle: &mut u32, alias: u32) -> &mut u32 {
    *handle = by_alias([ALIAS, alias, 0]);
    handle
}

extern "win64" fn alias_member(_: Object, handle: &mut u32, alias: u32, index: u32) -> &mut u32 {
    *handle = by_alias([ALIASES_ALIAS, alias, index]);
    handle
}

/// Gives a location that has nothing but its marker.
extern "win64" fn alias_location(_: Object, alias: u32) -> Object {
    const MARKER: usize = 0x70;
    let known = lock(&ALIASES).iter().any(|(known, _)| *known == [PLACE_ALIAS, alias, 0]);
    if !known {
        return 0;
    }
    let mut location = Memory::new();
    location.set(MARKER, by_alias([PLACE_ALIAS, alias, 0]));
    Box::leak(location).address()
}

/// Stands for what makes the beginning of a search for the ground: only its position is used here.
extern "win64" fn begin_search(_: Object, search: &mut [f32; 3], position: &[f32; 3], _: Object, _: Object) -> Object {
    *search = *position;
    (&raw const *search).addr()
}

/// Stands for the search for the ground.
extern "win64" fn find_ground(search: &mut [f32; 3], filter: &[f32; 4]) -> bool {
    let [_, _, above, below] = *filter;
    let [x, y, z] = *search;
    lock(&LOOKED).push([x, y, z, above, below]);
    let ground = *lock(&GROUND);
    *search = ground.unwrap_or([f32::NAN; 3]);
    ground.is_some()
}

extern "win64" fn end_search(_: Object) {}

/// Whether what can be a trigger is one, by its number.
fn has_trigger(reference: FormId) -> bool {
    reference.0 % 4 < 2
}

/// Gives the trigger, of which only is asked whether there is one.
extern "win64" fn find_trigger(reference: Object) -> Object {
    if has_trigger(id_of(reference)) { reference } else { 0 }
}

fn are_touching(reference: u32, trigger: u32) -> bool {
    (reference ^ trigger) & 1 == 0
}

extern "win64" fn is_in_trigger(reference: &u32, trigger: &u32) -> bool {
    are_touching(*reference, *trigger)
}

/// Stands for the list of numbers in a save, which only has the 0 here.
extern "win64" fn no_number(_: Object, number: u32) -> u32 {
    assert_eq!(number, 0);
    0
}

/// Calls a function of the game at an address, as one with these types.
macro_rules! call {
    ($game:expr, $address:expr, fn($($type:ty),*) $(-> $result:ty)? $(, $argument:expr)* $(,)?) => {
        // SAFETY: the signature was compared with what the original's callers pass, and the objects are the game's own.
        unsafe { $game.function::<unsafe extern "win64" fn($($type),*) $(-> $result)?>($address)($($argument),*) }
    };
}

/// The marker without a direction, which the game knows by where it is.
const MARKER: usize = 0x1_459d_6f18;
/// The object that is there while the game saves and loads.
const SAVE: usize = 0x1_45a7_35c8;

/// The game, in which others answer as above.
fn alone() -> MutexGuard<'static, Game> {
    let mut game = game();
    lock(&KNOWN).clear();
    lock(&ALIASES).clear();
    lock(&LOOKED).clear();
    for (address, stand_in) in [
        (0x1_4015_2950, add_change as *const c_void),
        (0x1_4015_2c90, find_form as *const c_void),
        (0x1_403b_b0b0, find_entrance as *const c_void),
        (0x1_403f_8980, can_be_moved as *const c_void),
        (0x1_4047_e610, size_of_reference as *const c_void),
        (0x1_403f_7400, does_float as *const c_void),
        (0x1_40d7_1a20, does_float as *const c_void),
        (0x1_405d_cf60, alias as *const c_void),
        (0x1_405d_ce70, alias_member as *const c_void),
        (0x1_405d_d0a0, alias_location as *const c_void),
        (0x1_4076_8860, begin_search as *const c_void),
        (0x1_4248_a810, find_ground as *const c_void),
        (0x1_4248_91c0, end_search as *const c_void),
        (0x1_4064_1000, find_trigger as *const c_void),
        (0x1_4064_0c60, is_in_trigger as *const c_void),
        (0x1_40cd_b160, no_number as *const c_void),
        (0x1_40cd_b310, no_number as *const c_void),
    ] {
        // SAFETY: the signatures are those of the originals, and all tests of this program want the same.
        unsafe { game.replace(address, stand_in) };
    }
    // The game holds on to references by places in a table, which it only prepares when it starts.
    static IS_PREPARED: OnceLock<()> = OnceLock::new();
    IS_PREPARED.get_or_init(|| {
        call!(game, 0x1_40d4_d320, fn());
        // The same goes for what makes areas.
        call!(game, 0x1_406b_2eb0, fn());
        write(SAVE, 0, Box::leak(Memory::new()).address());
    });
    game
}

/// Something in the world of a test.
struct Thing {
    key: ReferenceKey,
    theirs: Object,
    presence: Presence,
    /// Where the editor put it.
    origin: Option<Spot>,
    package_start: Option<Spot>,
    /// What it is linked to with a keyword.
    linked: Vec<(FormId, usize)>,
}

/// The same world here and in the game. The first thing in it is the person.
struct Both<'g> {
    game: &'g Game,
    nearness: Nearness,
    references: References,
    things: Vec<Thing>,
    /// Each cell with the world that it is in.
    cells: Vec<(FormId, Object, Option<FormId>, bool)>,
    /// Each world with the one whose land it has.
    worlds: Vec<(FormId, Object, FormId)>,
    bases: Vec<(FormId, Object, Kind)>,
    /// What aliases stand for, by kind, number and place.
    aliases: Vec<([u32; 3], usize)>,
    /// Where the ground was looked for here.
    looked: Shared<Option<[f32; 5]>>,
}

const KEYWORDS: [FormId; 2] = [FormId(0xa00), FormId(0xa01)];
const QUEST: FormId = FormId(0xa02);

/// Makes a form with this number, which the game finds.
fn make(game: &Game, tag: Tag, id: FormId) -> Object {
    let form = game.create_form(tag).unwrap().address;
    write(form, 0x14, id.0);
    lock(&KNOWN).push((id, form));
    form
}

fn position(random: &mut Random) -> Vec3 {
    let mut number = |most: f32| random.between(-most, most);
    Vec3::new(number(300.0), number(300.0), number(150.0))
}

impl<'g> Both<'g> {
    fn new(game: &'g Game, seed: u32, random: &mut Random) -> Self {
        let mut both = Self {
            game,
            nearness: game.settings(seed),
            references: References::default(),
            things: Vec::new(),
            cells: Vec::new(),
            worlds: Vec::new(),
            bases: Vec::new(),
            aliases: Vec::new(),
            looked: Shared::new(None),
        };
        both.add_spaces(random);
        both.add_bases();
        for keyword in KEYWORDS {
            make(game, Keyword::TAG, keyword);
        }
        for place in 0..6 {
            both.add_thing(place, random);
        }
        both.add_links(random);
        both.add_aliases(random);
        *lock(&GROUND) = (random.below(2) == 0).then(|| position(random).to_array());
        both
    }

    /// Three worlds, of which the second has the land of the first, two rooms and three other cells.
    fn add_spaces(&mut self, random: &mut Random) {
        const PARENT: usize = 0x188;
        const PARENT_USES: usize = 0x8a;
        const LAND: u16 = 1;
        let first = FormId(0x900);
        for (number, uses, land) in [(0x900, 0, 0x900), (0x901, LAND, 0x900), (0x902, !LAND, 0x902)] {
            let id = FormId(number);
            let theirs = make(self.game, World::TAG, id);
            let parent = if id == first { 0 } else { self.worlds[0].1 };
            write(theirs, PARENT, parent);
            write(theirs, PARENT_USES, uses);
            self.worlds.push((id, theirs, FormId(land)));
        }
        for (place, world) in [None, None, Some(0), Some(1), Some(2)].into_iter().enumerate() {
            /// Those with which cells are loaded are 4, 7 and 8.
            const STATES: [u8; 6] = [0, 3, 4, 5, 7, 8];
            let id = FormId(0x910 + place as u32);
            let theirs = make(self.game, Cell::TAG, id);
            let state = STATES[random.below(6) as usize];
            write(theirs, 0x40, u16::from(world.is_none()));
            write(theirs, 0x44, state);
            write(theirs, 0xc8, world.map_or(0, |world: usize| self.worlds[world].1));
            let world = world.map(|world| self.worlds[world].0);
            self.cells.push((id, theirs, world, [4, 7, 8].contains(&state)));
        }
    }

    fn add_bases(&mut self) {
        const IS_HEADING_MARKER: u32 = 1 << 2;
        let kinds = [
            (Person::TAG, Kind::Actor),
            (Activator::TAG, Kind::Object),
            (MiscItem::TAG, Kind::Object),
            (Furniture::TAG, Kind::Furniture),
            (Terminal::TAG, Kind::Furniture),
            (IdleMarker::TAG, Kind::IdleMarker),
            (Tag(*b"STAT"), Kind::Marker),
            (Tag(*b"STAT"), Kind::HeadingMarker),
        ];
        for (place, (tag, kind)) in kinds.into_iter().enumerate() {
            let id = FormId(0x920 + place as u32);
            let theirs = make(self.game, tag, id);
            match kind {
                Kind::Marker => write(MARKER, 0, theirs),
                Kind::HeadingMarker => write(theirs, 0x10, read::<u32>(theirs, 0x10) | IS_HEADING_MARKER),
                _ => {}
            }
            self.bases.push((id, theirs, kind));
        }
    }

    fn space(&self, cell: usize) -> Space {
        let (id, _, world, _) = self.cells[cell];
        world.map_or(Space::Room(Link::new(id)), |world| Space::World(Link::new(world)))
    }

    /// The form that the game has for a space.
    fn form(&self, space: Option<Space>) -> Object {
        match space {
            Some(Space::Room(cell)) => find_form(cell.id.0),
            Some(Space::World(world)) => find_form(world.id.0),
            None => 0,
        }
    }

    fn any_spot(&self, random: &mut Random) -> Spot {
        let space = self.space(random.below(self.cells.len() as u32) as usize);
        Spot { position: position(random), heading: random.between(-3.0, 3.0), space: Some(space) }
    }

    /// Adds a thing. The first one is a person, and the second a trigger, as so few others would be.
    fn add_thing(&mut self, place: usize, random: &mut Random) {
        const INITIALIZED: u32 = 1 << 3;
        const DELETED: u32 = 1 << 5;
        const DISABLED: u32 = 1 << 11;
        /// With this, the game does not think about whether something has to stay loaded.
        const IS_PERSISTENT: u16 = 1 << 6;
        let id = FormId(0x800 + place as u32);
        let base = if place < 2 { place } else { random.below(self.bases.len() as u32) as usize };
        let (base_id, base_form, kind) = self.bases[base];
        let is_actor = kind == Kind::Actor;
        let theirs = make(self.game, if is_actor { PlacedPerson::TAG } else { PlacedObject::TAG }, id);
        // Most things are in the same cell, as they would rarely be near each other.
        let cell = match random.below(8) {
            0 => None,
            1..4 => Some(random.below(self.cells.len() as u32) as usize),
            _ => Some(place % 2),
        };
        let flags = [0, 0, 0, DELETED, DISABLED][random.below(5) as usize];
        let turn = |random: &mut Random| random.between(-3.0, 3.0);
        let angle = Vec3::new(turn(random), turn(random), turn(random));
        let hundredths = [100_u16, 100, 50, 230][random.below(4) as usize];
        let has_shape = !is_actor && (place == 1 || random.below(3) == 0);
        let presence = Presence {
            position: position(random),
            angle,
            scale: f32::from(hundredths) * 0.01,
            cell: cell.map(|cell| Link::new(self.cells[cell].0)),
            space: cell.map(|cell| self.space(cell)),
            is_cell_loaded: cell.is_some_and(|cell| self.cells[cell].3),
            base: Some(Link::new(base_id)),
            kind,
            shape: has_shape.then(|| any_shape(random)),
            radius: size(id),
            is_absent: flags != 0,
            can_move: can_move(id),
            floats: floats(id),
        };
        write(theirs, 0x10, INITIALIZED | flags);
        write(theirs, 0x18, read::<u16>(theirs, 0x18) | IS_PERSISTENT);
        write(theirs, 0xb8, cell.map_or(0, |cell| self.cells[cell].1));
        write(theirs, 0xc0, angle.to_array());
        write(theirs, 0xd0, [presence.position.x, presence.position.y, presence.position.z, 0.0]);
        write(theirs, 0xe0, base_form);
        write(theirs, 0x108, hundredths);
        if let Some(shape) = &presence.shape {
            let made = call!(
                self.game,
                0x1_401b_bc00,
                fn(i32, &[f32; 3], &[f32; 4]) -> Object,
                match shape.kind {
                    ShapeKind::Box => 1,
                    ShapeKind::Sphere => 2,
                    ShapeKind::Plane => 3,
                    ShapeKind::Line => 4,
                    ShapeKind::Ellipsoid => 5,
                },
                &shape.size.to_array(),
                &[0.0; 4]
            );
            call!(self.game, 0x1_4009_38f0, fn(Object, Object), read(theirs, 0x100), made);
        }
        let origin = (random.below(5) > 0).then(|| self.any_spot(random));
        let package_start = (random.below(5) > 0).then(|| self.any_spot(random));
        if is_actor {
            let spot = origin.unwrap_or(Spot { position: Vec3::ZERO, heading: 0.0, space: None });
            write(theirs, 0x2d8, spot.position.to_array());
            write(theirs, 0x2e4, [0.25, 0.5, spot.heading]);
            write(theirs, 0x2f0, self.form(spot.space));
        }
        if let Some(Spot { position, heading, space }) = package_start {
            let (cell, world) = match space {
                Some(Space::Room(_)) => (self.form(space), 0),
                _ => (0, self.form(space)),
            };
            call!(
                self.game,
                0x1_4008_7ab0,
                fn(Object, Object, Object, &[f32; 3], f32),
                read(theirs, 0x100),
                world,
                cell,
                &position.to_array(),
                heading
            );
        }
        let reference = if is_actor { Reference::actor(id) } else { Reference::object(id) };
        let key = self.references.add(reference).unwrap();
        self.things.push(Thing { key, theirs, presence, origin, package_start, linked: Vec::new() });
    }

    fn add_links(&mut self, random: &mut Random) {
        for keyword in [FormId(0), KEYWORDS[0]] {
            if random.below(4) > 0 {
                let to = self.any_thing(random);
                let [person, object] = [0, to].map(|place| self.things[place].theirs);
                call!(self.game, 0x1_4048_1020, fn(Object, Object, Object), person, object, find_form(keyword.0));
                self.things[0].linked.push((keyword, to));
            }
        }
    }

    /// Aliases with the numbers 0 and 1, of which some stand for nothing.
    fn add_aliases(&mut self, random: &mut Random) {
        for alias in [[ALIAS, 0, 0], [PLACE_ALIAS, 0, 0], [ALIASES_ALIAS, 0, 0], [ALIASES_ALIAS, 0, 1]] {
            if random.below(4) > 0 {
                let place = self.any_thing(random);
                lock(&ALIASES).push((alias, self.handle(place)));
                self.aliases.push((alias, place));
            }
        }
    }

    fn any_thing(&self, random: &mut Random) -> usize {
        random.below(self.things.len() as u32) as usize
    }

    /// How the game holds on to a thing.
    fn handle(&self, place: usize) -> u32 {
        let mut handle = 0;
        call!(self.game, 0x1_4041_1410, fn(Object, &mut u32) -> Object, self.things[place].theirs, &mut handle);
        assert_ne!(handle, 0);
        handle
    }

    fn thing(&self, key: ReferenceKey) -> Option<&Thing> {
        self.references.get(key)?;
        self.things.iter().find(|thing| thing.key == key)
    }

    /// The thing with a handle of the game.
    fn by_handle(&self, handle: u32) -> Option<ReferenceKey> {
        (0..self.things.len()).find(|&place| self.handle(place) == handle).map(|place| self.things[place].key)
    }

    fn finder<'a>(
        &'a self,
        quest: Option<Link<Quest>>,
        inputs: &'a dyn Fn(u8) -> Option<ReferenceKey>,
    ) -> Finder<'a, Self> {
        Finder { person: self.things[0].key, quest, inputs, world: self, nearness: &self.nearness }
    }

    fn aliased(&self, alias: [u32; 3]) -> Option<ReferenceKey> {
        let &(_, place) = self.aliases.iter().find(|(known, _)| *known == alias)?;
        Some(self.things[place].key)
    }
}

fn any_shape(random: &mut Random) -> Shape {
    const KINDS: [ShapeKind; 5] =
        [ShapeKind::Box, ShapeKind::Sphere, ShapeKind::Plane, ShapeKind::Line, ShapeKind::Ellipsoid];
    let mut side = || random.between(-20.0, 400.0);
    let size = Vec3::new(side(), side(), side());
    Shape { kind: KINDS[random.below(5) as usize], size, color: Vec4::ZERO }
}

impl Surroundings for Both<'_> {
    fn reference(&self, id: FormId) -> Option<ReferenceKey> {
        self.references.key(id)
    }

    fn id(&self, reference: ReferenceKey) -> Option<FormId> {
        self.references.get(reference).map(Reference::id)
    }

    fn presence(&self, reference: ReferenceKey) -> Option<Presence> {
        Some(self.thing(reference)?.presence)
    }

    fn linked(&self, reference: ReferenceKey, keyword: Option<Link<Keyword>>) -> Option<ReferenceKey> {
        let keyword = keyword.map_or(FormId(0), |keyword| keyword.id);
        let &(_, place) = self.thing(reference)?.linked.iter().find(|(known, _)| *known == keyword)?;
        Some(self.things[place].key)
    }

    fn origin(&self, reference: ReferenceKey) -> Option<Spot> {
        self.thing(reference)?.origin
    }

    fn package_start(&self, reference: ReferenceKey) -> Spot {
        let thing = self.thing(reference).unwrap();
        let Presence { position, angle, .. } = thing.presence;
        thing.package_start.unwrap_or(Spot { position, heading: angle.z, space: None })
    }

    fn alias(&self, quest: Link<Quest>, alias: u32) -> Option<ReferenceKey> {
        assert_eq!(quest.id, QUEST);
        self.aliased([ALIAS, alias, 0])
    }

    fn alias_member(&self, quest: Link<Quest>, alias: u32, index: u32) -> Option<ReferenceKey> {
        assert_eq!(quest.id, QUEST);
        self.aliased([ALIASES_ALIAS, alias, index])
    }

    fn alias_marker(&self, quest: Link<Quest>, alias: u32) -> Option<ReferenceKey> {
        assert_eq!(quest.id, QUEST);
        self.aliased([PLACE_ALIAS, alias, 0])
    }

    fn space(&self, cell: Link<Cell>) -> Option<Space> {
        let place = self.cells.iter().position(|&(id, ..)| id == cell.id)?;
        Some(Both::space(self, place))
    }

    fn entrance(&self, cell: Link<Cell>) -> Vec3 {
        entrance(cell.id).into()
    }

    fn land(&self, world: Link<World>) -> Link<World> {
        Link::new(self.worlds.iter().find(|&&(id, ..)| id == world.id).unwrap().2)
    }

    fn ground(&self, _: ReferenceKey, position: Vec3, above: f32, below: f32) -> Option<Vec3> {
        self.looked.set(Some([position.x, position.y, position.z, above, below]));
        lock(&GROUND).map(Vec3::from)
    }

    fn is_in_trigger(&self, trigger: ReferenceKey, reference: ReferenceKey) -> Option<bool> {
        let place = |key| self.things.iter().position(|thing| thing.key == key).unwrap();
        let (id, trigger, reference) = (self.id(trigger)?, place(trigger), place(reference));
        let can_be_one = self.things[trigger].presence.base == Some(Link::new(self.bases[1].0));
        can_be_one.then(|| has_trigger(id) && are_touching(self.handle(reference), self.handle(trigger)))
    }
}

/// Numbers that the game worked out in another order than we do differ a little.
fn assert_close(ours: [f32; 3], theirs: [f32; 3]) {
    let is_close = Vec3::from(ours).abs_diff_eq(theirs.into(), 1e-2);
    assert!(is_close, "{ours:?} here, {theirs:?} in the game");
}

fn assert_same_number(what: &str, ours: f32, theirs: f32) {
    assert!(same(ours, theirs), "{what}: {ours} here, {theirs} in the game");
}

/// Calls a virtual function of an area of the game, by its place in bytes.
macro_rules! ask {
    ($both:expr, $area:expr, $place:literal $(, $type:ty: $argument:expr)* => $result:ty) => {
        call!($both.game, read(read($area, 0), $place), fn(Object $(, $type)*) -> $result, $area $(, $argument)*)
    };
}

impl Both<'_> {
    /// Checks that an area answers all questions as that of the game does.
    fn same_area(&self, ours: Option<&mut Area>, theirs: Object) {
        assert_eq!(ours.is_some(), theirs != 0, "{ours:?}");
        let Some(ours) = ours else { return };
        for thing in &self.things {
            let is_in = ask!(self, theirs, 0x28, Object: thing.theirs => bool);
            assert_eq!(ours.contains(thing.key, self), is_in, "{ours:?} {:?}", thing.presence);
            let distance = ask!(self, theirs, 0x20, Object: thing.theirs => f32);
            let our_distance = ours.distance_squared(thing.key, self).unwrap_or(f32::MAX);
            if let Area::Trigger(_) = ours {
                // The middle differs a little.
                assert!((our_distance.sqrt() - distance.sqrt()).abs() < 1e-2 || our_distance == distance);
            } else {
                assert_same_number("distance", our_distance, distance);
            }
        }
        assert_same_number("heading", ours.heading(self), ask!(self, theirs, 0x30 => f32));
        let cell = number_of(ask!(self, theirs, 0x40 => Object));
        assert_eq!(ours.cell(self).map(|cell| cell.id), cell);
        let world = number_of(ask!(self, theirs, 0x48 => Object));
        assert_eq!(ours.world(self).map(|world| world.id), world);
        assert_same_number("outer radius", ours.outer_radius(self), ask!(self, theirs, 0x50 => f32));
        assert_same_number("radius", ours.radius(self), ask!(self, theirs, 0x58 => f32));
        assert_eq!(ours.can_move(self), ask!(self, theirs, 0x60 => bool));
        assert_eq!(ours.turns_at_end(self), ask!(self, theirs, 0x68 => bool));
        assert_eq!(ours.prefers_soft_path(), ask!(self, theirs, 0x70 => bool));
        assert_same_number("tolerance", ours.angle_tolerance(&self.nearness), ask!(self, theirs, 0x78 => f32));
        let mut spot = [0_u64; 3];
        let has_spot = ask!(self, theirs, 0x80, &mut [u64; 3]: &mut spot => bool);
        let our_spot = ours.spot(self);
        assert_eq!(our_spot.is_some(), has_spot || matches!(ours, Area::Fixed(_)), "{ours:?}");
        if let Some(our_spot) = our_spot {
            let spot = (&raw const spot).expose_provenance();
            assert_eq!(our_spot.position.to_array(), read::<[f32; 3]>(spot, 0));
            assert_eq!(self.form(our_spot.space), read::<Object>(spot, 0x10));
        }
        assert_eq!(ours.is_round(), ask!(self, theirs, 0x88 => bool));
        let mut handle = 0;
        ask!(self, theirs, 0x90, &mut u32: &mut handle => Object);
        assert_eq!(ours.reference().filter(|&key| self.id(key).is_some()), self.by_handle(handle));
        assert_eq!(ours.is_valid(self), ask!(self, theirs, 0x98 => bool), "{ours:?}");
        assert_eq!(ours.is_airborne(self), ask!(self, theirs, 0xa0 => bool));
        assert_same_number("height", ours.height(self), ask!(self, theirs, 0xa8 => f32));

        // Last, as this may look for the ground.
        self.same_search(ours, |ours| {
            let position = ours.find_position(self);
            let theirs: [f32; 3] = read(ask!(self, theirs, 0x38 => Object), 0);
            match position {
                Some(position) => assert_close(position.to_array(), theirs),
                None => assert!(theirs.iter().all(|&number| number >= f32::MAX), "{theirs:?}"),
            }
        });
    }

    /// Checks that both look for the ground in the same place, or not at all.
    fn same_search<T, R>(&self, what: T, action: impl FnOnce(T) -> R) -> R {
        lock(&LOOKED).clear();
        self.looked.set(None);
        let result = action(what);
        let theirs = lock(&LOOKED).last().copied();
        let ours = self.looked.get();
        assert_eq!(ours.is_some(), theirs.is_some(), "looked for the ground: {ours:?} here, {theirs:?} in the game");
        if let (Some([x, y, z, above, below]), Some([their_x, their_y, their_z, their_above, their_below])) =
            (ours, theirs)
        {
            assert_close([x, y, z], [their_x, their_y, their_z]);
            assert_close([above, below, 0.0], [their_above, their_below, 0.0]);
        }
        result
    }

    /// Checks that an area is the same in saves, and that both read it again.
    fn same_in_saves(&self, ours: Option<&Area>, theirs: Object) {
        let mut numbers = FormNumbers::default();
        let mut writer = Writer::new(&mut numbers);
        Area::save(ours, self, &mut writer);
        let ours = writer.finish();
        assert_eq!(ours, self.written(|buffer| call!(self.game, 0x1_4000_11b0, fn(Object, Object), theirs, buffer)));
        assert_eq!(ours, self.written(|buffer| call!(self.game, 0x1_4002_ab20, fn(Object, Object), buffer, theirs)));

        let mut reader = Reader::new(&ours, &numbers, 0);
        self.same_search((), |()| {
            let mut again = Area::load(self, &mut reader).unwrap();
            let buffer = reading(&ours);
            let theirs = call!(self.game, 0x1_4000_1250, fn(Object) -> Object, buffer.address());
            if theirs != 0 {
                // The game does this when all forms are there.
                ask!(self, theirs, 0xd0 => Object);
            }
            assert_eq!(buffer.get::<u32>(POSITION_IN_LOADED) as usize, ours.len());
            self.same_area(again.as_mut(), theirs);

            let (buffer, mut theirs) = (reading(&ours), 0);
            call!(self.game, 0x1_4002_abc0, fn(Object, &mut Object), buffer.address(), &mut theirs);
            if theirs != 0 {
                ask!(self, theirs, 0xd0 => Object);
            }
            self.same_area(Area::load(self, &mut Reader::new(&ours, &numbers, 0)).unwrap().as_mut(), theirs);
        });
        reader.finish().unwrap();
    }

    /// What the game writes into a save.
    fn written(&self, action: impl FnOnce(Object)) -> Vec<u8> {
        const SIZE: usize = 0x10_0000;
        let mut data = vec![0_u8; SIZE];
        let mut buffer = Memory::new();
        buffer.set(8, data.as_mut_ptr().expose_provenance());
        buffer.set(0x10, SIZE as u32);
        action(buffer.address());
        let length = buffer.get::<u32>(0x14) as usize;
        data[..length].to_vec()
    }
}

/// Where the game keeps how far it has read.
const POSITION_IN_LOADED: usize = 0x24;

/// What the game reads a part of a save from.
fn reading(data: &[u8]) -> Box<Memory> {
    let mut buffer = Memory::new();
    buffer.set(8, data.as_ptr().expose_provenance());
    buffer.set(0x20, data.len() as u32);
    buffer
}

/// A place or a target of a package in the game.
struct Theirs(Box<Memory>);

impl Theirs {
    fn place(both: &Both<'_>, place: &PackagePlace) -> Self {
        let mut object = Memory::new();
        let handle =
            |link: Option<Link<_>>| link.and_then(|link| both.place_of(link.id)).map_or(0, |it| both.handle(it));
        let form = |link: Option<Link<f4_forms::Any>>| link.map_or(0, |link| find_form(link.id.0)) as u64;
        let (kind, value): (i8, u64) = match place.at {
            PlaceChoice::Reference(link) => (0, handle(link).into()),
            PlaceChoice::Cell(link) => (1, form(link)),
            PlaceChoice::Here => (2, 0),
            PlaceChoice::Start => (3, 0),
            PlaceChoice::Object(link) => (4, form(link)),
            PlaceChoice::Kind(number) => (5, number.into()),
            PlaceChoice::Linked(link) => (6, form(link)),
            PlaceChoice::First => (7, 0),
            PlaceChoice::Alias(number) => (8, number.into()),
            PlaceChoice::PlaceAlias(number) => (9, number.into()),
            PlaceChoice::Interrupt(number) => (10, number.into()),
            PlaceChoice::Input(input) => (11, input.into()),
            PlaceChoice::Myself => (12, 0),
            PlaceChoice::StartCell => (13, 0),
            PlaceChoice::Aliases(number) => (14, number.into()),
            PlaceChoice::Nowhere => (-1, 0),
        };
        object.set(8, kind);
        object.set(0xc, place.radius);
        object.set(0x10, place.place_in_collection);
        object.set(0x18, value);
        Self(object)
    }

    fn target(both: &Both<'_>, target: &PackageTarget) -> Self {
        let mut object = Memory::new();
        let form = |link: Option<Link<f4_forms::Any>>| link.map_or(0, |link| find_form(link.id.0)) as u64;
        let (kind, value): (u8, u64) = match target.who {
            TargetChoice::Reference(link) => {
                let place = link.and_then(|link| both.place_of(link.id));
                (0, place.map_or(0, |place| both.handle(place)).into())
            }
            TargetChoice::Object(link) => (1, form(link)),
            TargetChoice::Kind(number) => (2, number.into()),
            TargetChoice::Linked(link) => (3, form(link)),
            TargetChoice::Alias(number) => (4, number.into()),
            TargetChoice::Interrupt(number) => (5, number.into()),
            TargetChoice::Myself => (6, 0),
            TargetChoice::Keyword(link) => (7, form(link)),
            TargetChoice::Aliases(number) => (8, number.into()),
            TargetChoice::Nobody => (u8::MAX, 0),
        };
        object.set(0, kind);
        object.set(8, value);
        object.set(0x10, target.value);
        Self(object)
    }

    fn address(&self) -> Object {
        self.0.address()
    }
}

impl Both<'_> {
    fn place_of(&self, id: FormId) -> Option<usize> {
        self.things.iter().position(|thing| self.references.key(id) == Some(thing.key))
    }

    /// A number of one of the things, or of something that is missing.
    fn any_link(&self, random: &mut Random) -> Option<Link<f4_forms::Any>> {
        match random.below(8) {
            0 => None,
            _ => id_of(self.things[self.any_thing(random)].theirs).link(),
        }
    }

    /// One place of each kind.
    fn places(&self, random: &mut Random) -> Vec<PackagePlace> {
        let keyword = [FormId(0), KEYWORDS[0], KEYWORDS[1]][random.below(3) as usize].link();
        let cell = (random.below(8) > 0).then(|| Link::new(self.cells[random.below(5) as usize].0));
        let number = random.below(2);
        let choices = [
            PlaceChoice::Reference(self.any_link(random)),
            PlaceChoice::Cell(cell),
            PlaceChoice::Here,
            PlaceChoice::Start,
            PlaceChoice::Object(self.bases[2].0.link()),
            PlaceChoice::Kind(number),
            PlaceChoice::Linked(keyword),
            PlaceChoice::First,
            PlaceChoice::Alias(number),
            PlaceChoice::PlaceAlias(number),
            PlaceChoice::Interrupt(number),
            PlaceChoice::Input(3),
            PlaceChoice::Myself,
            PlaceChoice::StartCell,
            PlaceChoice::Aliases(number),
            PlaceChoice::Nowhere,
        ];
        let with_radius = |at| {
            let radius = [0, 24, 25, 26, 99, 100, 101, random.below(600)][random.below(8) as usize];
            let radius = if let PlaceChoice::Cell(_) = at { 0 } else { radius };
            let place_in_collection = if let PlaceChoice::Aliases(_) = at { random.below(3) } else { 0 };
            PackagePlace { at, radius, place_in_collection }
        };
        choices.map(with_radius).into()
    }

    fn targets(&self, random: &mut Random) -> Vec<PackageTarget> {
        let keyword = [FormId(0), KEYWORDS[0], KEYWORDS[1]][random.below(3) as usize].link();
        let number = random.below(2);
        let choices = [
            TargetChoice::Reference(self.any_link(random)),
            TargetChoice::Object(self.bases[2].0.link()),
            TargetChoice::Kind(number),
            TargetChoice::Linked(keyword),
            TargetChoice::Alias(number),
            TargetChoice::Interrupt(number),
            TargetChoice::Myself,
            TargetChoice::Keyword(keyword),
            TargetChoice::Aliases(number),
            TargetChoice::Nobody,
        ];
        choices.map(|who| PackageTarget { who, value: random.integer_between(-1, 3) }).into()
    }
}

/// Radii around those where something changes.
fn any_radius() -> impl Strategy<Value = f32> {
    prop_oneof![
        0.0_f32..600.0,
        prop::sample::select(vec![0.0, 24.999_998, 25.0, 25.000_002, 99.999_99, 100.0, 100.000_01]),
    ]
}

/// Settings of a test that tries 2,000 worlds, or as many as `PROPTEST_CASES` says. The game never frees their forms.
fn many_worlds() -> ProptestConfig {
    let config = ProptestConfig::default();
    if std::env::var_os("PROPTEST_CASES").is_some() { config } else { ProptestConfig { cases: 2_000, ..config } }
}

/// An empty list of objects in the game. It is the last of the inputs of a package, with the number 3.
fn empty_list(game: &Game, radius: f32) -> Object {
    const RADIUS: usize = 0x38;
    let list = call!(game, 0x1_406b_0b90, fn() -> Object) - INPUT;
    write(list, RADIUS, radius);
    list
}

/// Where a list has the part that is an input.
const INPUT: usize = 8;
/// Where a list has its objects, and how large each is.
const OBJECTS: usize = 0x20;
const SIZE_OF_OBJECT: usize = 0x30;

/// Makes an object for a list of the game.
fn object_of(both: &Both<'_>, found: &Found) -> Box<Memory> {
    let mut object = Memory::new();
    call!(both.game, 0x1_406a_e930, fn(Object) -> Object, object.address());
    let place = both.things.iter().position(|thing| thing.key == found.reference);
    object.set(0x10, place.filter(|_| both.id(found.reference).is_some()).map_or(0, |place| both.handle(place)));
    object.set(0x18, found.item.map_or(0, |item| find_form(item.id.0)));
    object.set(0x20, found.count);
    object.set(0x24, found.access as u32);
    object.set(0x28, found.distance);
    object.set(0x2c, found.radius);
    object
}

/// An object in a list: its reference, what it is, how many, the access, and the bits of its distance and radius.
type PlainObject = (Option<ReferenceKey>, Option<FormId>, i32, u32, u32, u32);

/// The objects in a list of the game.
fn objects_in(both: &Both<'_>, list: Object) -> Vec<PlainObject> {
    let (objects, count): (Object, u32) = (read(list, OBJECTS), read(list, OBJECTS + 0x10));
    let objects = (0..count as usize).map(|place| objects + place * SIZE_OF_OBJECT);
    let read_one = |object| {
        let reference = both.by_handle(read(object, 0x10));
        let item = number_of(read(object, 0x18));
        (reference, item, read(object, 0x20), read(object, 0x24), read(object, 0x28), read(object, 0x2c))
    };
    objects.map(read_one).collect()
}

/// The same of a list here.
fn our_objects(both: &Both<'_>, list: &FoundObjects) -> Vec<PlainObject> {
    let read_one = |object: &Found| {
        let reference = Some(object.reference).filter(|&key| both.id(key).is_some());
        let item = object.item.map(|item| item.id);
        let [distance, radius] = [object.distance, object.radius].map(f32::to_bits);
        (reference, item, object.count, object.access as u32, distance, radius)
    };
    list.objects().iter().map(read_one).collect()
}

proptest! {
    #![proptest_config(many_worlds())]

    #[test]
    #[ignore = "needs the game's executable"]
    fn places_mean_the_same_areas(seed: u32) {
        let game = alone();
        let random = &mut Random::new(seed);
        let both = Both::new(&game, seed % 4, random);
        let list = empty_list(&game, 0.0);
        let input = (random.below(4) > 0).then(|| both.any_thing(random));
        if let Some(input) = input {
            let found = Found {
                reference: both.things[input].key,
                item: None,
                count: 1,
                access: Access::Free,
                distance: 0.0,
                radius: 0.0,
            };
            call!(game, 0x1_406a_f4c0, fn(Object, Object), list, object_of(&both, &found).address());
        }
        let inputs = |number| input.filter(|_| number == 3).map(|input| both.things[input].key);
        let quest = (random.below(4) > 0).then(|| Link::new(QUEST));
        let finder = both.finder(quest, &inputs);

        // The package's inputs: where each is, and the number of each.
        let (input_list, number) = ([list + INPUT], [3_u8; 8]);
        let package = [input_list.as_ptr().expose_provenance(), number.as_ptr().expose_provenance(), 1];
        let person = both.things[0].theirs;
        let context = [person, package.as_ptr().expose_provenance(), usize::from(quest.is_some())];
        let context = context.as_ptr().expose_provenance();
        for place in both.places(random) {
            let theirs = Theirs::place(&both, &place);
            both.same_search((), |()| {
                let mut ours = finder.area(&place);
                let area = call!(game, 0x1_4072_7110, fn(Object, Object) -> Object, theirs.address(), context);
                both.same_area(ours.as_mut(), area);
                both.same_in_saves(ours.as_ref(), area);
                if let Some(ours) = &mut ours {
                    let radius = random.between(0.0, 300.0);
                    ours.set_radius(radius);
                    ask!(both, area, 0xb0, f32: radius => Object);
                    both.same_area(Some(ours), area);
                }
            });
            for thing in &both.things {
                let is_at = call!(game, 0x1_4072_7910, fn(Object, Object, Object) -> bool, theirs.address(), context, thing.theirs);
                assert_eq!(finder.is_at(&place, thing.key), is_at, "{place:?} {:?}", thing.presence);
            }
            let radius = [0, 50, 100, 200, 300, 500, 0x1_0000, 0x1_0064][random.below(8) as usize];
            let is_there = call!(game, 0x1_4072_83a0, fn(Object, Object, u32) -> bool, theirs.address(), person, radius);
            assert_eq!(finder.is_person_at(&place, radius), is_there, "{place:?} {radius}");
            let room = call!(game, 0x1_4072_70d0, fn(Object, Object) -> Object, theirs.address(), person);
            assert_eq!(finder.room(&place).map(|room| room.id), number_of(room));
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn areas_of_any_size_are_the_same(seed: u32, radius in any_radius(), height in any_radius()) {
        let game = alone();
        let random = &mut Random::new(seed);
        let both = Both::new(&game, seed % 4, random);
        let nearness = &both.nearness;
        for thing in &both.things {
            let ours = Around::new(thing.key, thing.presence.kind, radius, nearness);
            let theirs = call!(game, 0x1_4000_be80, fn(&Object, f32) -> Object, &thing.theirs, radius);
            both.same_area(Some(&mut Area::Around(ours)), theirs);
            let ours = ours.with_height(height, nearness);
            let theirs = call!(game, 0x1_4000_bfd0, fn(&Object, f32, f32) -> Object, &thing.theirs, radius, height);
            both.same_area(Some(&mut Area::Around(ours)), theirs);
            assert_same_number("height", ours.height, read(theirs, 0x10));
            let made = Memory::new();
            let theirs = made.address();
            call!(game, 0x1_4000_b400, fn(Object, &Object, f32, f32) -> Object, theirs, &thing.theirs, radius, height);
            both.same_area(Some(&mut Area::Around(ours)), theirs);
            assert_same_number("height", ours.height, read(theirs, 0x10));
        }
        for (place, &(_, cell, ..)) in both.cells.iter().enumerate() {
            let (position, heading) = (position(random), random.between(-3.0, 3.0));
            let space = Some(both.space(place));
            let at = position.to_array();
            let theirs = call!(
                game,
                0x1_4000_7ff0,
                fn(&[f32; 3], Object, Object, f32, f32) -> Object,
                &at,
                cell,
                0,
                radius,
                heading
            );
            let ours = Fixed::new(position, space, Some(heading), radius, nearness);
            both.same_area(Some(&mut Area::Fixed(ours)), theirs);
            let theirs = call!(game, 0x1_4000_80c0, fn(&[f32; 3], Object, Object, f32) -> Object, &at, cell, 0, radius);
            let ours = Fixed::new(position, space, None, radius, nearness);
            both.same_area(Some(&mut Area::Fixed(ours)), theirs);
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn older_packages_mean_the_same_references(seed: u32) {
        /// Where an actor has their mind, and that the object that was chosen for them.
        const MIND: usize = 0x300;
        const CHOSEN: usize = 0xc0;
        let game = alone();
        let random = &mut Random::new(seed);
        let both = Both::new(&game, 0, random);
        let chosen = (random.below(3) > 0).then(|| both.any_thing(random));
        let mut mind = Memory::new();
        mind.set(CHOSEN, chosen.map_or(0, |chosen| both.handle(chosen)));
        let person = both.things[0].theirs;
        write(person, MIND, mind.address());
        let chosen = chosen.map(|chosen| both.things[chosen].key);
        let nothing = |_| None;
        let finder = both.finder(None, &nothing);
        for place in both.places(random) {
            let place_in_game = Theirs::place(&both, &place);
            let theirs = call!(game, 0x1_4072_8190, fn(Object, Object) -> Object, place_in_game.address(), person);
            let ours = finder.reference_at(&place, chosen);
            assert_eq!(ours.and_then(|ours| both.id(ours)), number_of(theirs), "{place:?}");
            for thing in &both.things {
                let mut is_in = false;
                let has_answer = call!(
                    game,
                    0x1_4072_8300,
                    fn(Object, Object, Object, &mut bool) -> bool,
                    place_in_game.address(),
                    person,
                    thing.theirs,
                    &mut is_in
                );
                assert_eq!(finder.is_in_trigger(&place, chosen, thing.key), has_answer.then_some(is_in), "{place:?}");
            }
        }
        write(person, MIND, 0_usize);
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn targets_mean_the_same_references(seed: u32) {
        let game = alone();
        let random = &mut Random::new(seed);
        let both = Both::new(&game, 0, random);
        let quest = (random.below(4) > 0).then(|| Link::new(QUEST));
        let nothing = |_| None;
        let finder = both.finder(quest, &nothing);
        let context = [both.things[0].theirs, usize::from(quest.is_some())];
        for target in both.targets(random) {
            let mut handle = 0;
            call!(
                game,
                0x1_4072_93f0,
                fn(Object, &mut u32, Object) -> Object,
                Theirs::target(&both, &target).address(),
                &mut handle,
                context.as_ptr().expose_provenance()
            );
            assert_eq!(finder.target(&target), both.by_handle(handle), "{target:?}");
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn places_and_targets_are_the_same_in_saves(seed: u32) {
        let game = alone();
        let random = &mut Random::new(seed);
        let both = Both::new(&game, 0, random);
        let (places, targets) = (both.places(random), both.targets(random));
        for place in &places {
            let theirs = Theirs::place(&both, place);
            let mut numbers = FormNumbers::default();
            let mut writer = Writer::new(&mut numbers);
            save_place(place, &mut writer);
            let ours = writer.finish();
            let written = both.written(|buffer| call!(game, 0x1_4072_86c0, fn(Object, Object), theirs.address(), buffer));
            assert_eq!(ours, written, "{place:?}");
            let mut reader = Reader::new(&ours, &numbers, 0);
            assert_eq!(load_place(place, &mut reader).unwrap(), *place);
            reader.finish().unwrap();
            // The game begins with the same place without what is saved of it.
            let again = Theirs::place(&both, &PackagePlace { radius: 77, place_in_collection: 0, ..*place });
            let buffer = reading(&ours);
            call!(game, 0x1_4072_8860, fn(Object, Object), again.address(), buffer.address());
            assert_eq!(buffer.get::<u32>(POSITION_IN_LOADED) as usize, ours.len());
            assert!(!call!(game, 0x1_4072_6b70, fn(Object, Object) -> bool, again.address(), theirs.address()));

            for other in &places {
                let differ = call!(game, 0x1_4072_6b70, fn(Object, Object) -> bool, theirs.address(), Theirs::place(&both, other).address());
                // A cell has no radius.
                let plain = |place: &PackagePlace| match place.at {
                    PlaceChoice::StartCell | PlaceChoice::Nowhere => PackagePlace { radius: 0, ..*place },
                    _ => *place,
                };
                assert_eq!(plain(place) != plain(other), differ, "{place:?} {other:?}");
            }
        }
        for target in &targets {
            let theirs = Theirs::target(&both, target);
            let mut numbers = FormNumbers::default();
            let mut writer = Writer::new(&mut numbers);
            save_target(target, &mut writer);
            let ours = writer.finish();
            let written = both.written(|buffer| call!(game, 0x1_4072_9fe0, fn(Object, Object), theirs.address(), buffer));
            assert_eq!(ours, written, "{target:?}");
            let mut reader = Reader::new(&ours, &numbers, 0);
            assert_eq!(load_target(&mut reader).unwrap(), *target);
            reader.finish().unwrap();
            let again = Memory::new();
            let buffer = reading(&ours);
            call!(game, 0x1_4072_a110, fn(Object, Object), again.address(), buffer.address());
            assert_eq!(buffer.get::<u32>(POSITION_IN_LOADED) as usize, ours.len());
            assert!(!call!(game, 0x1_4072_98c0, fn(Object, Object) -> bool, again.address(), theirs.address()));
            for other in &targets {
                let differ = call!(game, 0x1_4072_98c0, fn(Object, Object) -> bool, theirs.address(), Theirs::target(&both, other).address());
                assert_eq!(target != other, differ, "{target:?} {other:?}");
            }
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn found_objects_are_taken_in_the_same_order(seed: u32, count in 0_usize..9) {
        let game = alone();
        let random = &mut Random::new(seed);
        let mut both = Both::new(&game, seed % 4, random);
        let radius = [0.0, 0.0, 40.0, -5.0, 160.0][random.below(5) as usize];
        let (mut ours, theirs) = (FoundObjects::new(radius), empty_list(&game, radius));
        for _ in 0..count {
            const ACCESS: [Access; 7] = [
                Access::Own,
                Access::Free,
                Access::FreeInside,
                Access::Theft,
                Access::TheftInside,
                Access::TheftWorn,
                Access::Unknown,
            ];
            let found = Found {
                reference: both.things[both.any_thing(random)].key,
                item: (random.below(3) == 0).then(|| Link::new(both.bases[2].0)),
                count: random.integer_between(0, 5),
                access: ACCESS[random.below(7) as usize],
                distance: random.below(4) as f32 * 50.0,
                radius: 1.0,
            };
            ours.add(found, &both.nearness);
            call!(game, 0x1_406a_f4c0, fn(Object, Object), theirs, object_of(&both, &found).address());
            assert_eq!(our_objects(&both, &ours), objects_in(&both, theirs));
        }
        let dice = random.below(1000) + 1;
        ours.shuffle(&mut Random::new(dice));
        call!(game, 0x1_41b1_2b10, fn(u32), dice);
        call!(game, 0x1_406a_f550, fn(Object), theirs);
        assert_eq!(our_objects(&both, &ours), objects_in(&both, theirs));

        // Something that was found can be gone when somebody gets there.
        if random.below(3) == 0
            && let Some(first) = ours.objects().first().map(|first| first.reference)
            && first != both.things[0].key
        {
            both.references.remove(first);
            let handle = both.things.iter().position(|thing| thing.key == first).map(|place| both.handle(place));
            let objects: Object = read(theirs, OBJECTS);
            for place in 0..ours.objects().len() {
                if Some(read(objects, place * SIZE_OF_OBJECT + 0x10)) == handle {
                    write(objects, place * SIZE_OF_OBJECT + 0x10, 0_u32);
                }
            }
        }
        same_list(&both, &mut ours, theirs);
    }
}

/// Checks that both lists answer the same until they are empty.
fn same_list(both: &Both<'_>, ours: &mut FoundObjects, theirs: Object) {
    let game = both.game;
    let nothing = |_| None;
    let finder = both.finder(None, &nothing);
    let context = [both.things[0].theirs, 0, 0];
    let context = context.as_ptr().expose_provenance();

    let mut numbers = FormNumbers::default();
    let mut writer = Writer::new(&mut numbers);
    ours.save(both, &mut writer);
    let data = writer.finish();
    let input = theirs + INPUT;
    assert_eq!(data, both.written(|buffer| call!(game, 0x1_406a_f6c0, fn(Object, Object), input, buffer)));
    let (mut again, again_in_game) = (FoundObjects::new(0.0), empty_list(game, 0.0));
    again.load(both, &mut Reader::new(&data, &numbers, 0)).unwrap();
    let buffer = reading(&data);
    call!(game, 0x1_406a_f740, fn(Object, Object), again_in_game + INPUT, buffer.address());
    assert_eq!(our_objects(both, &again), objects_in(both, again_in_game));
    let [one, other] = [again_in_game, theirs].map(|list| list + OBJECTS);
    assert!(call!(game, 0x1_406a_fbf0, fn(Object, Object) -> bool, one, other));
    // The one that was read has no radius. Ours still has the key of something that is gone.
    if ours.objects().iter().all(|object| both.id(object.reference).is_some()) {
        let differ = call!(game, 0x1_406a_ee30, fn(Object, Object) -> bool, input, again_in_game + INPUT);
        assert_eq!(*ours != again, differ);
    }

    loop {
        let first = ours.objects().first().copied();
        assert_eq!(ours.is_valid(both), call!(game, 0x1_406a_f110, fn(Object, Object) -> bool, input, context));
        assert_eq!(first.is_none(), call!(game, 0x1_406a_f4b0, fn(Object) -> bool, theirs));
        assert_eq!(first.is_some(), call!(game, 0x1_406a_f460, fn(Object) -> bool, theirs));
        let access = first.map_or(Access::Unknown, |first| first.access) as u32;
        assert_eq!(access, call!(game, 0x1_406a_f410, fn(Object) -> u32, theirs));
        let count = first.map_or(0, |first| first.count);
        assert_eq!(count, call!(game, 0x1_406a_f490, fn(Object) -> i32, theirs));
        let object = call!(game, 0x1_406a_f390, fn(Object, Object) -> Object, theirs, context);
        assert_eq!(first.and_then(|first| first.object(both)).map(|object| object.id), number_of(object));
        for thing in both.things.iter().filter(|thing| both.id(thing.key).is_some()) {
            let is_target =
                call!(game, 0x1_406a_f430, fn(Object, Object, Object) -> bool, theirs, context, thing.theirs);
            assert_eq!(ours.contains(thing.key), is_target);
            if let Some(first) = &first {
                let first_in_game: Object = read(theirs, OBJECTS);
                let is_like = call!(
                    game,
                    0x1_406a_e870,
                    fn(Object, Object, Object) -> bool,
                    first_in_game,
                    context,
                    thing.theirs
                );
                assert_eq!(first.is_like(thing.key, both), is_like);
            }
            let is_at = call!(game, 0x1_406a_f300, fn(Object, Object, Object) -> bool, theirs, context, thing.theirs);
            assert_eq!(finder.is_at_found(ours, thing.key), is_at, "{first:?} {:?}", thing.presence);
        }
        both.same_search((), |()| {
            let mut area = finder.area_of_found(ours);
            let in_game = call!(game, 0x1_406a_f1a0, fn(Object, Object) -> Object, theirs, context);
            if both.things.iter().all(|thing| both.id(thing.key).is_some()) {
                both.same_area(area.as_mut(), in_game);
            } else {
                assert_eq!(area.is_some(), in_game != 0);
                assert_eq!(
                    area.map(|area| area.radius(both)),
                    (in_game != 0).then(|| ask!(both, in_game, 0x58 => f32))
                );
            }
        });
        let Some(first) = first else { break };
        let object = read(theirs, OBJECTS);
        let mut area = finder.area_of_object(&first);
        let in_game = call!(game, 0x1_406a_e590, fn(Object, Object) -> Object, object, context);
        assert_eq!(area.as_ref().map(|area| area.radius(both)), Some(ask!(both, in_game, 0x58 => f32)));
        if both.id(first.reference).is_some() {
            assert!(area.as_mut().is_some_and(|area| area.reference() == Some(first.reference)));
        }
        ours.drop_first();
        call!(game, 0x1_406a_f470, fn(Object), theirs);
        assert_eq!(our_objects(both, ours), objects_in(both, theirs));
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn long_lists_are_the_same_in_saves() {
    let game = alone();
    let both = Both::new(&game, 0, &mut Random::new(1));
    // Around these, the number of objects takes one, two and four bytes.
    for count in [63, 64, 0x3fff, 0x4000] {
        let (mut ours, theirs) = (FoundObjects::default(), empty_list(&game, 0.0));
        for place in 0..count {
            let found = Found {
                reference: both.things[place % both.things.len()].key,
                item: None,
                count: 1,
                access: Access::Free,
                distance: place as f32,
                radius: 0.0,
            };
            ours.add(found, &both.nearness);
            call!(game, 0x1_406a_f4c0, fn(Object, Object), theirs, object_of(&both, &found).address());
        }
        let mut numbers = FormNumbers::default();
        let mut writer = Writer::new(&mut numbers);
        ours.save(&both, &mut writer);
        let data = writer.finish();
        let written = both.written(|buffer| call!(game, 0x1_406a_f6c0, fn(Object, Object), theirs + INPUT, buffer));
        assert!(data == written, "{count} objects have other bytes in the game");
        let mut again = FoundObjects::default();
        let mut reader = Reader::new(&data, &numbers, 0);
        again.load(&both, &mut reader).unwrap();
        reader.finish().unwrap();
        assert!(again == ours);
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn areas_whose_reference_is_gone_answer_the_same() {
    for seed in 1..2_000 {
        let game = alone();
        let random = &mut Random::new(seed);
        let mut both = Both::new(&game, 0, random);
        let gone = 1 + random.below(5) as usize;
        let id = id_of(both.things[gone].theirs);
        let place = PackagePlace { at: PlaceChoice::Reference(id.link()), radius: 300, place_in_collection: 0 };
        let context = [both.things[0].theirs, 0, 0];
        let nothing = |_| None;
        let mut ours = both.finder(None, &nothing).area(&place).unwrap();
        let place = Theirs::place(&both, &place);
        let context = context.as_ptr().expose_provenance();
        let theirs = call!(game, 0x1_4072_7110, fn(Object, Object) -> Object, place.address(), context);
        both.references.remove(both.things[gone].key);
        write(theirs, 8, 0_u32);
        // Nobody asks whether something that is gone is there.
        both.things.remove(gone);
        both.same_area(Some(&mut ours), theirs);
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn nobody_fills_scenes() {
    let game = alone();
    // The list of the game, which is empty from the beginning, and then has whoever is in a save.
    let fillers = Memory::new();
    let both = Both::new(&game, 0, &mut Random::new(1));
    let mut numbers = FormNumbers::default();
    let mut writer = Writer::new(&mut numbers);
    PartContents::SceneFillers(SceneFillers.saved()).write(&mut writer);
    let ours = writer.finish();
    let written = both.written(|buffer| call!(game, 0x1_4002_a210, fn(Object, Object), fillers.address(), buffer));
    assert_eq!(ours, written);

    for count in [0, 1, 63, 64, 300] {
        // The count in the one or two bytes that the original takes, then each with a number, a time and a flag.
        let mut data = if count < 64 { vec![(count as u8) << 2] } else { (count << 2 | 1_u16).to_le_bytes().into() };
        for _ in 0..count {
            data.extend([0x40, 0x08, 0x00]);
            data.extend(12.5_f32.to_le_bytes());
            data.push(1);
        }
        let buffer = reading(&data);
        call!(game, 0x1_4002_a290, fn(Object, Object), fillers.address(), buffer.address());
        assert_eq!(buffer.get::<u32>(POSITION_IN_LOADED) as usize, data.len());
        assert_eq!(fillers.get::<u32>(0x18), 0);
        let read = PartContents::read(Part::SceneFillers, Reader::new(&data, &numbers, 68)).unwrap();
        let PartContents::SceneFillers(read) = read else { panic!("another part") };
        assert_eq!(read.people.len(), usize::from(count));
    }
}
