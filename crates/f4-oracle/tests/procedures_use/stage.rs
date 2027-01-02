//! A made-up world for one person, and the functions of the game that ask it.

use std::{
    cell::RefCell,
    collections::BTreeMap,
    ffi::c_void,
    sync::{MutexGuard, Once},
};

use f4_ai::packages::tree::live::Posture;
use f4_ai::{
    detection::BodyPart,
    packages::{
        choose::Closeness,
        inputs::{Inputs, Value},
        places::{Area, Fixed, Kind, Presence, Space, Spot, Surroundings},
        rules::{flags::Manner, objects::ObjectKind},
        targets::found::{Access, FoundObjects},
        tree::{
            Outcome,
            behavior::{Person, Request},
            use_object::{
                Given, Target, User,
                activation::{Deed, Handler, Walk},
                aiming::Step,
            },
        },
    },
};
use f4_core::random::Random;
use f4_formats::Result;
use f4_forms::{
    Any, FormId, Link,
    cell::Cell,
    keyword::Keyword,
    package::{Package, PackageTarget},
    quest::Quest,
    world::World,
};
use f4_oracle::{
    game::{Game, game},
    records::GameForm,
};
use f4_save::{FormNumbers, Reader, Writer};
use f4_world::ReferenceKey;
use glam::{Mat3, Vec3};
use slotmap::KeyData;

/// The number of the person, and how many others there can be.
pub const ME: u32 = 1;
pub const LAST: u32 = 9;

/// Where the game's clock of the AI is.
const AI_CLOCK: usize = 0x1_45ac_7a08;
/// The pointers to the player, which several functions compare with.
const PLAYERS: [usize; 2] = [0x1_45aa_4388, 0x1_459d_6fd0];

/// Parts of a `TESObjectREFR`.
pub mod part {
    pub const NUMBER: usize = 0x14;
    pub const TYPE: usize = 0x1a;
    pub const HOLDERS: usize = 0x28;
    pub const CELL: usize = 0xb8;
    pub const POSITION: usize = 0xd0;
    /// From here on, only an `Actor` has them.
    pub const STATE_PART: usize = 0x128;
    pub const STATE: usize = 0x130;
    pub const WEAPON: usize = 0x134;
    pub const SWITCHES: usize = 0x2d0;
    pub const PROCESS: usize = 0x300;
}

/// Something that one side did.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Did {
    FollowHead,
    LookAway,
    TurnTo(Vec3, f32),
    Act(u32),
    StopIdle,
    TurnLocks {
        area: u32,
        locks: bool,
    },
    WarnToLeave {
        who: u32,
        area: u32,
    },
    NextTarget,
    SetTarget(u32),
    /// Something without an answer, while they use an object.
    Deed(Deed),
    PlayUse(u32),
    Activate {
        target: u32,
        object: u32,
        count: i32,
    },
    ChoosePlace {
        standing: bool,
    },
    TakeFreePlace(u32),
    TakeLateWay,
    Attack(u32),
    StandUp,
    Prepare(Step),
    AimAt {
        target: u32,
        part: Option<BodyPart>,
        tolerance: f32,
    },
    /// On to an area, with the number of the way there.
    Travel(u32),
    Spell(super::magic::Spell),
    ActAt {
        action: u32,
        target: u32,
        slot: u32,
        blow: Option<usize>,
    },
    Weapon(super::weapon::Use),
    GoFar(u32),
    /// With the number of the way that changes, or 0 for a new one.
    Go(Walk, u32),
}

/// What is known of somebody or something.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Thing {
    pub position: Vec3,
    pub is_dead: bool,
    pub is_out_cold: bool,
    pub is_paralyzed: bool,
    pub life: u32,
    pub is_in_room: bool,
    pub owns_room: bool,
    /// How well the person notices them: what was seen and heard, whether they could be seen, and when.
    pub notice: Option<([i16; 2], bool, f32)>,
    /// Whether the person would attack them, and whether they would if they were attacked.
    pub is_enemy: bool,
    pub fights_back: bool,
}

/// The facts on one side, and what was done there.
#[derive(Clone, Debug, Default)]
pub struct Stage {
    pub did: Vec<Did>,
    /// Others by their numbers, and the person. Who is not here is gone.
    pub things: BTreeMap<u32, Thing>,
    /// What the first input stands for, one after the other.
    pub targets: Vec<TestTarget>,
    /// Whether the first input is a list, and not only one reference.
    pub is_list: bool,
    /// The area that the first input stands for.
    pub area: Option<TestArea>,
    pub level: u8,
    pub heading: f32,
    pub now: f32,
    pub is_walking: bool,
    pub player_sleeps: bool,
    /// What the head turns to, and why.
    pub watched: Option<(u32, u32)>,
    pub follows_head: bool,
    /// Where the head is and how it is turned, and the heading that the game makes out of that.
    pub head: Option<(Vec3, Mat3, f32)>,
    pub idle: bool,
    /// Actions that can be done, each with the number of the idle for it.
    pub possible: BTreeMap<u32, u32>,
    /// Flags of the room, as its record has them, and how far it is with loading.
    pub room: (u16, u8),
    /// Only for searches.
    pub search: super::search::Facts,
    /// Only for using objects.
    pub activation: super::activation::Facts,
    /// Only for taking objects.
    pub taking: super::taking::Facts,
    /// For what somebody does with their hands.
    pub hands: super::aiming::Facts,
    /// Only for casting.
    pub magic: super::magic::Facts,
    /// Only for using a weapon.
    pub weapon: super::weapon::Facts,
}

/// One thing that an input stands for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TestTarget {
    pub number: u32,
    pub object: u32,
    pub count: i32,
    pub access: Access,
}

/// An area, by its number.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TestArea {
    pub number: u32,
    pub is_valid: bool,
}

impl Stage {
    pub fn target(&self) -> Option<TestTarget> {
        self.targets.first().copied()
    }

    pub fn next_target(&mut self) {
        if self.is_list && !self.targets.is_empty() {
            self.targets.remove(0);
        }
        self.did.push(Did::NextTarget);
    }

    pub fn has_next_target(&self) -> bool {
        self.is_list && !self.targets.is_empty()
    }

    pub fn play(&mut self, action: u32) -> Option<u32> {
        self.did.push(Did::Act(action));
        let idle = self.possible.get(&action).copied();
        self.idle |= idle.is_some();
        idle
    }

    pub fn stop_idle(&mut self) {
        self.did.push(Did::StopIdle);
        self.idle = false;
    }
}

pub fn key(number: u32) -> ReferenceKey {
    KeyData::from_ffi(1 << 32 | u64::from(number)).into()
}

pub fn number(key: ReferenceKey) -> u32 {
    use slotmap::Key;
    key.data().as_ffi() as u32
}

pub fn link<T>(number: u32) -> Option<Link<T>> {
    (number != 0).then(|| Link::new(FormId(number)))
}

/// An area of ours that has this number. It is valid if it is in some space.
pub fn our_area(area: TestArea) -> Area {
    Area::Fixed(Fixed {
        position: Vec3::X * area.number as f32,
        space: area.is_valid.then(|| Space::Room(Link::new(FormId(0x800)))),
        radius: 64.0,
        heading: None,
        prefers_soft_path: false,
    })
}

/// The number of an area of ours.
pub fn area_number(area: &Area) -> u32 {
    let Area::Fixed(fixed) = area else { panic!("{area:?}") };
    fixed.position.x as u32
}

/// The person here.
pub struct Ours {
    pub stage: Stage,
    pub random: Random,
    /// What they found.
    pub found: Option<FoundObjects>,
    pub manner: Manner,
}

impl Ours {
    pub fn new(random: Random) -> Self {
        Self { stage: Stage::default(), random, found: None, manner: Manner::from(&Package::default()) }
    }

    pub fn did(&mut self, what: Did) {
        self.stage.did.push(what);
    }
}

impl Person for Ours {
    fn manner(&mut self) -> &mut Manner {
        &mut self.manner
    }
    fn reconsider_combat(&mut self) {}
    fn is_fighting(&mut self) -> bool {
        false
    }
    fn has_weapon_drawn(&self) -> bool {
        false
    }
    fn follows_player(&mut self) -> bool {
        false
    }
    fn request(&mut self, request: Request) {
        panic!("{request:?}")
    }
}

impl Surroundings for Ours {
    fn reference(&self, id: FormId) -> Option<ReferenceKey> {
        self.stage.things.contains_key(&id.0).then(|| key(id.0))
    }
    fn id(&self, reference: ReferenceKey) -> Option<FormId> {
        self.stage.things.contains_key(&number(reference)).then(|| FormId(number(reference)))
    }
    fn presence(&self, reference: ReferenceKey) -> Option<Presence> {
        let thing = self.stage.things.get(&number(reference))?;
        if let Some(presence) = self.stage.activation.presence(number(reference), thing.position) {
            return Some(presence);
        }
        Some(Presence {
            position: thing.position,
            angle: Vec3::ZERO,
            scale: 1.0,
            cell: None,
            space: None,
            is_cell_loaded: true,
            base: None,
            kind: Kind::Object,
            shape: None,
            radius: 0.0,
            is_absent: false,
            can_move: true,
            floats: false,
        })
    }
    fn linked(&self, _: ReferenceKey, _: Option<Link<Keyword>>) -> Option<ReferenceKey> {
        None
    }
    fn origin(&self, _: ReferenceKey) -> Option<Spot> {
        None
    }
    fn package_start(&self, _: ReferenceKey) -> Spot {
        Spot { position: Vec3::ZERO, heading: 0.0, space: None }
    }
    fn alias(&self, _: Link<Quest>, _: u32) -> Option<ReferenceKey> {
        None
    }
    fn alias_member(&self, _: Link<Quest>, _: u32, _: u32) -> Option<ReferenceKey> {
        None
    }
    fn alias_marker(&self, _: Link<Quest>, _: u32) -> Option<ReferenceKey> {
        None
    }
    fn space(&self, cell: Link<Cell>) -> Option<Space> {
        Some(Space::Room(cell))
    }
    fn entrance(&self, _: Link<Cell>) -> Vec3 {
        Vec3::ZERO
    }
    fn land(&self, world: Link<World>) -> Link<World> {
        world
    }
    fn ground(&self, _: ReferenceKey, _: Vec3, _: f32, _: f32) -> Option<Vec3> {
        None
    }
    fn is_in_trigger(&self, _: ReferenceKey, _: ReferenceKey) -> Option<bool> {
        None
    }
}

impl User for Ours {
    fn me(&self) -> ReferenceKey {
        key(ME)
    }
    fn closeness(&self) -> Option<Closeness> {
        [Closeness::High, Closeness::MiddleHigh, Closeness::MiddleLow, Closeness::Low]
            .get(usize::from(self.stage.level))
            .copied()
    }
    fn random(&mut self) -> &mut Random {
        &mut self.random
    }
    fn heading(&self) -> f32 {
        self.stage.heading
    }
    fn is_walking(&self) -> bool {
        self.stage.is_walking
    }
    fn is_of_kind(&self, object: Link<Any>, kind: ObjectKind) -> bool {
        let (object, kind) = (object.id.0, kind.number());
        self.stage.weapon.is_of_kind(object, kind).unwrap_or_else(|| super::search::is_kind(object, kind))
    }
    fn kind_of(&self, object: Link<Any>) -> Option<ObjectKind> {
        let object = object.id.0;
        let others = super::activation::kind_of(object).or_else(|| super::magic::kind_of(object));
        self.stage.weapon.kind_of(object).or(others)
    }
    fn stands_for(&self, _: &PackageTarget) -> Option<ReferenceKey> {
        let number = self.stage.target()?.number;
        self.stage.things.contains_key(&number).then(|| key(number))
    }
    fn rest(&self) -> Posture {
        self.rest_of(key(ME))
    }
    fn is_resting(&self) -> bool {
        !self.stage.taking.rides && !matches!(self.stage.taking.step, 1 | 3) && self.rest() != Posture::Up
    }
    fn stand_up(&mut self) {
        self.did(Did::StandUp);
    }
    fn is_sneaking(&self) -> bool {
        let super::taking::Facts { stance, swims, rides, .. } = self.stage.taking;
        stance == super::taking::SNEAKS && (!swims || self.wears_power_armor()) && !rides
    }
    fn sneak(&mut self, sneaks: bool) {
        self.stage.taking.sneaks = sneaks;
    }
    fn would_attack(&self, who: ReferenceKey) -> bool {
        self.stage.things[&number(who)].is_enemy
    }
    fn area(&self, input: usize) -> Option<Area> {
        assert_eq!(input, 0);
        self.stage.hands.area.or_else(|| self.stage.area.map(our_area))
    }
    fn target(&self, _: usize) -> Option<Target> {
        let target = self.stage.target().filter(|target| self.stage.things.contains_key(&target.number))?;
        let TestTarget { number, object, count, access } = target;
        Some(Target { reference: key(number), object: link::<Any>(object), count, access })
    }
    fn count(&self, _: usize) -> i32 {
        self.stage.target().map_or(0, |target| target.count)
    }
    fn is_target(&self, _: usize, reference: ReferenceKey) -> bool {
        self.stage.targets.iter().any(|target| key(target.number) == reference)
    }
    fn has_next_target(&self, _: usize) -> bool {
        self.stage.has_next_target()
    }
    fn next_target(&mut self, _: usize) {
        self.stage.next_target();
    }
    fn set_target(&mut self, target: Option<ReferenceKey>) {
        self.did(Did::SetTarget(target.map_or(0, number)));
    }
}

thread_local! {
    /// The stage of the game.
    static THEIRS: RefCell<Stage> = RefCell::default();
    static OBJECTS: Objects = Objects::new();
}

pub fn theirs<R>(action: impl FnOnce(&mut Stage) -> R) -> R {
    THEIRS.with_borrow_mut(action)
}

/// What the game did since the last time.
pub fn take_theirs() -> Vec<Did> {
    theirs(|stage| std::mem::take(&mut stage.did))
}

/// Writes into an object of the game.
///
/// # Safety
///
/// There must be a `T` at this place, which nothing else uses now.
pub unsafe fn write<T>(address: usize, offset: usize, value: T) {
    // SAFETY: the caller vouches for it.
    unsafe { ((address + offset) as *mut T).write_unaligned(value) };
}

/// Reads from an object of the game.
///
/// # Safety
///
/// There must be a `T` at this place.
pub unsafe fn read<T: Copy>(address: usize, offset: usize) -> T {
    // SAFETY: the caller vouches for it.
    unsafe { GameForm { address }.get(offset) }
}

/// Room that is never freed, filled with zeros and aligned as the game wants it for vectors.
pub fn room(bytes: usize) -> usize {
    Box::leak(vec![0_u128; bytes.div_ceil(16)].into_boxed_slice()).as_mut_ptr().expose_provenance()
}

/// Room for one frame, like [`room`]. It is freed once the next frame is [shown](show).
pub fn frame_room(bytes: usize) -> usize {
    let mut room = vec![0_u128; bytes.div_ceil(16)].into_boxed_slice();
    let address = room.as_mut_ptr().expose_provenance();
    FRAME_ROOMS.with_borrow_mut(|rooms| rooms.push(room));
    address
}
thread_local!(static FRAME_ROOMS: RefCell<Vec<Box<[u128]>>> = RefCell::default());

/// A table of functions, each at its distance from the start. All others do nothing and say 0.
pub fn class(functions: &[(usize, *const c_void)]) -> usize {
    const SIZE: usize = 0x900;
    unsafe extern "win64" fn nothing() -> usize {
        0
    }
    let class = room(SIZE);
    // SAFETY: there is so much room.
    unsafe {
        for offset in (0..SIZE).step_by(8) {
            write(class, offset, nothing as *const c_void);
        }
        for &(offset, function) in functions {
            write(class, offset, function);
        }
    }
    class
}

/// The objects of the game for everybody and everything, which stay the same.
struct Objects {
    /// References, by their numbers. All can be taken for actors.
    references: Vec<usize>,
    /// Areas, by their numbers.
    areas: Vec<usize>,
    /// What the first input is.
    input: usize,
    /// The room that everybody is in, and another one.
    rooms: [usize; 2],
    world: usize,
    process: usize,
}

const HIGHEST_AREA: usize = 64;

impl Objects {
    fn new() -> Self {
        let person_class = class(&[
            (0x3f0, super::search::is_child as _),
            (0x460, super::activation::model as _),
            (0x488, super::activation::race as _),
            (0x3e0, super::magic::caster as _),
            (0x600, is_dead as _),
            (0x648, super::aiming::draw_weapon as _),
            (0x638, heading as _),
            (0x668, super::activation::use_at_once as _),
            (0x7c8, super::activation::stand_up as _),
            (0x7f0, super::activation::is_in_combat as _),
            (0x850, super::search::is_in_faction as _),
        ]);
        let keywords = class(&[(0x8, has_keyword as _)]);
        let state_class = class(&[(0x118, super::activation::set_rest as _), (0x120, super::activation::rest as _)]);
        let holder_class = class(&[]);
        let references = (0..=LAST)
            .map(|number| {
                let reference = room(0x1000);
                // SAFETY: there is so much room, and these are the places of an actor.
                unsafe {
                    write(reference, 0, person_class);
                    write(reference, 0x20, holder_class);
                    write(reference, 0x50, keywords);
                    write(reference, 0x100, reference);
                    write(reference, part::STATE_PART, state_class);
                    write(reference, part::NUMBER, number);
                    write(reference, part::TYPE, 0x41_u8);
                    write(reference, part::HOLDERS, 0x100_u32);
                }
                reference
            })
            .collect();
        let area_class = class(&[
            (0xb8, no_name as _),
            (0x28, yes as _),
            (0x48, world_of_area as _),
            (0x50, radius_of_area as _),
            (0x88, yes as _),
            (0x40, cell_of_area as _),
            (0x38, same as _),
            (0x98, is_area_valid as _),
        ]);
        let areas = (0..HIGHEST_AREA)
            .map(|number| {
                let area = room(0x40);
                // SAFETY: as above. The stand-ins read the number there.
                unsafe {
                    write(area, 0, area_class);
                    write(area, 8, number);
                }
                area
            })
            .collect();
        let input = room(0x40);
        // SAFETY: as above.
        unsafe {
            let functions = class(&[
                (0x8, area_of_input as _),
                (0x20, target_of_input as _),
                (0x28, object_of_input as _),
                (0x30, access_of_input as _),
                (0x38, is_target_of_input as _),
                (0x40, has_next_target as _),
                (0x48, next_target as _),
                (0x50, count_of_input as _),
            ]);
            write(input, 0, functions);
        }
        Self { references, areas, input, rooms: [room(0x200), room(0x200)], world: room(0x200), process: room(0x100) }
    }
}

pub fn object(number: u32) -> usize {
    OBJECTS.with(|objects| objects.references[number as usize])
}

pub fn process() -> usize {
    OBJECTS.with(|objects| objects.process)
}

pub fn number_of(object: usize) -> u32 {
    // SAFETY: the callers have an object from `Objects`, or none.
    if object == 0 { 0 } else { unsafe { read(object, part::NUMBER) } }
}

pub fn area_of(number: usize) -> usize {
    // SAFETY: the callers have an area from `Objects`, or none.
    if number == 0 { 0 } else { unsafe { read(number, 8) } }
}

pub fn position_at(address: usize) -> Vec3 {
    // SAFETY: the callers have a position there.
    Vec3::from_array(unsafe { read(address, 0) })
}

unsafe extern "win64" fn same(this: usize) -> usize {
    this
}

unsafe extern "win64" fn is_dead(who: usize, _: bool) -> bool {
    theirs(|stage| stage.things.get(&number_of(who)).is_some_and(|thing| thing.is_dead))
}

/// Whether a reference has a keyword, which is asked of a part of it.
unsafe extern "win64" fn has_keyword(part_of: usize, keyword: usize, _: usize) -> bool {
    let what = number_of(part_of - 0x50);
    match number_of(keyword) {
        WANTED_KEYWORD => super::search::has_wanted_keyword(what),
        keyword => super::activation::has_keyword(what, keyword),
    }
}

/// The keyword that searches are for.
pub const WANTED_KEYWORD: u32 = 0x400;

unsafe extern "win64" fn heading(_: usize) -> f32 {
    theirs(|stage| stage.heading)
}

unsafe extern "win64" fn is_area_valid(area: usize) -> bool {
    theirs(|stage| stage.area.is_some_and(|known| known.is_valid && known.number as usize == area_of(area)))
}

/// Areas whose number can be divided by 4 are outdoors.
unsafe extern "win64" fn cell_of_area(area: usize) -> usize {
    OBJECTS.with(|objects| if is_outdoors(area_of(area) as u32) { 0 } else { objects.rooms[0] })
}

/// Something that is no room stands for a world.
unsafe extern "win64" fn world_of_area(_: usize) -> usize {
    OBJECTS.with(|objects| objects.world)
}

unsafe extern "win64" fn radius_of_area(_: usize) -> f32 {
    64.0
}

unsafe extern "win64" fn yes() -> bool {
    true
}

pub fn is_outdoors(area: u32) -> bool {
    area.is_multiple_of(4)
}

unsafe extern "win64" fn area_of_input(_: usize) -> usize {
    if let Some(area) = theirs(|stage| stage.hands.area) {
        return super::activation::their_area(area);
    }
    let area = theirs(|stage| stage.area);
    OBJECTS.with(|objects| area.map_or(0, |area| objects.areas[area.number as usize]))
}

unsafe extern "win64" fn target_of_input(_: usize, found: *mut u32, _: usize) -> *mut u32 {
    let target = theirs(|stage| {
        stage.target().filter(|target| !stage.hands.forgets_gone || stage.things.contains_key(&target.number))
    });
    // SAFETY: the game passes room for a handle.
    unsafe { *found = target.map_or(0, |target| target.number) };
    found
}

unsafe extern "win64" fn object_of_input(_: usize) -> usize {
    // What is gone is nothing, also if it was something.
    let object = theirs(|stage| stage.target().filter(|target| stage.things.contains_key(&target.number)));
    object.map_or(0, |target| form(target.object))
}

unsafe extern "win64" fn access_of_input(_: usize) -> u32 {
    theirs(|stage| stage.target()).map_or(u32::MAX, |target| target.access as u32)
}

unsafe extern "win64" fn is_target_of_input(_: usize, _: usize, who: usize) -> bool {
    theirs(|stage| stage.targets.iter().any(|target| target.number == number_of(who)))
}

unsafe extern "win64" fn has_next_target(_: usize) -> bool {
    theirs(|stage| stage.has_next_target())
}

unsafe extern "win64" fn next_target(_: usize) {
    theirs(Stage::next_target);
}

unsafe extern "win64" fn count_of_input(_: usize) -> i32 {
    theirs(|stage| stage.target()).map_or(0, |target| target.count)
}

/// Stands for `GetSmartPointer`, which finds what a handle means. Handles are the numbers here.
unsafe extern "win64" fn find(handle: *mut u32, found: *mut usize) -> bool {
    // SAFETY: the game passes a handle and room for a pointer.
    unsafe {
        let is_there = theirs(|stage| stage.things.contains_key(&*handle));
        *found = if is_there { object(*handle) } else { 0 };
        if is_there {
            write(*found, part::HOLDERS, 0x100_u32);
        }
        is_there
    }
}

unsafe extern "win64" fn is_there(handle: *const u32) -> bool {
    // SAFETY: the game passes a handle.
    theirs(|stage| stage.things.contains_key(unsafe { &*handle }))
}

unsafe extern "win64" fn handle_of(who: usize, handle: *mut u32) -> *mut u32 {
    // SAFETY: the game passes one of the objects, and room for a handle.
    unsafe { *handle = number_of(who) };
    handle
}

/// The same with the arguments in the other order, as the result comes first if the function belongs to no class.
unsafe extern "win64" fn new_handle(handle: *mut u32, who: usize) -> *mut u32 {
    // SAFETY: as above.
    unsafe { handle_of(who, handle) }
}

/// So the game does not know how to free an area.
unsafe extern "win64" fn no_name(_: usize) -> *const usize {
    &0
}

unsafe extern "win64" fn would_attack(_: usize, who: usize, was_attacked: i8) -> bool {
    let thing = theirs(|stage| stage.things[&number_of(who)]);
    match was_attacked {
        -1 => thing.is_enemy,
        1 => thing.fights_back,
        _ => panic!("{was_attacked}"),
    }
}

unsafe extern "win64" fn is_walking(_: usize) -> bool {
    theirs(|stage| stage.is_walking)
}

unsafe extern "win64" fn position(who: usize) -> usize {
    who + part::POSITION
}

unsafe extern "win64" fn set_target(_: usize, _: usize, target: *const u32) {
    // SAFETY: the game passes a handle.
    let target = unsafe { *target };
    // A handle of what is gone means nobody to all who look it up.
    theirs(|stage| {
        let target = if stage.things.contains_key(&target) { target } else { 0 };
        stage.did.push(Did::SetTarget(target));
    });
}

thread_local!(static FIRST_AREA: std::cell::Cell<usize> = const { std::cell::Cell::new(0) });

/// Takes the area where somebody begins.
unsafe extern "win64" fn begin_at(_: usize, area: usize) {
    FIRST_AREA.set(area);
}

/// Loads the game and makes it ask the stage.
pub fn game_with_stage() -> MutexGuard<'static, Game> {
    let replaced: [(usize, *const c_void); 11] = [
        (0x1_4000_ab60, find as _),
        (0x1_4000_ac90, find as _),
        (0x1_4002_3870, find as _),
        (0x1_4000_aef0, is_there as _),
        (0x1_4041_1410, handle_of as _),
        (0x1_4000_a8a0, new_handle as _),
        (0x1_40da_f800, is_walking as _),
        (0x1_40d9_06e0, would_attack as _),
        (0x1_4071_6ee0, begin_at as _),
        (0x1_40d7_04e0, position as _),
        (0x1_40e2_a2a0, set_target as _),
    ];
    let mut game = game();
    for (address, function) in replaced {
        // SAFETY: the functions here have the signatures of those that they replace.
        unsafe { game.replace(address, function) };
    }
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        /// Tells the game's classes of what packages consist of. The game does it when it starts.
        const REGISTER_CLASSES: usize = 0x1_406b_2eb0;
        /// Where the object is that is there while the game saves and loads.
        const SAVING: usize = 0x1_45a7_35c8;
        // SAFETY: the signature is that of the original, and the game has a pointer to that object there.
        unsafe {
            *game.global::<usize>(SAVING) = room(0x100);
            game.function::<unsafe extern "win64" fn()>(REGISTER_CLASSES)();
        }
    });
    for address in PLAYERS {
        // SAFETY: the game has a pointer to the player there.
        unsafe { *game.global::<usize>(address) = object(2) };
    }
    for function in [
        super::attention::replaced(),
        super::doors::replaced(),
        super::idles::replaced(),
        super::search::replaced(),
        super::activation::replaced(),
        super::taking::replaced(),
        super::aiming::replaced(),
        super::magic::replaced(),
        super::weapon::replaced(),
    ] {
        for (address, function) in function {
            // SAFETY: as above.
            unsafe { game.replace(address, function) };
        }
    }
    game
}

/// A procedure of the game, with everything that it gets.
pub struct Theirs {
    pub procedure: usize,
    pub context: usize,
    pub shared: usize,
}

impl Theirs {
    /// `input_places` are the places of the inputs that the stage answers for.
    pub fn new(state: usize, input_places: &[usize]) -> Self {
        let (procedure, context, shared) = (room(0x40), room(0x20), room(0x40));
        // SAFETY: there is so much room, and these are the places of the original's classes.
        unsafe {
            write(object(ME), part::PROCESS, process());
            write(shared, 0, object(ME));
            write(shared, 0x10, room(0x40));
            write(shared, 0x18, room(0x40));
            write(context, 0, [shared, state]);
            write(procedure, 8, room(32 * 8));
            // The inputs are there and not their numbers.
            write(procedure, 0x20, true);
        }
        let theirs = Self { procedure, context, shared };
        for &place in input_places {
            theirs.set(place, OBJECTS.with(|objects| objects.input) + 8);
        }
        theirs
    }

    pub fn set(&self, place: usize, input: usize) {
        // SAFETY: the list has room for 32.
        unsafe { write(read(self.procedure, 8), place * 8, input) };
    }

    /// Gives the procedure the same plain inputs as here. The number of each is its place.
    pub fn set_inputs(&self, inputs: &Inputs) {
        for (place, value) in inputs.iter() {
            let input = room(0x20);
            // SAFETY: there is so much room, and inputs have their values there.
            unsafe {
                match *value {
                    Value::Bool(value) => write(input, 8, u8::from(value) << 1),
                    Value::Int(value) => write(input, 0x10, value),
                    Value::Float(value) => write(input, 0x10, value),
                    _ => unimplemented!(),
                }
            }
            self.set(place.into(), input);
        }
    }

    /// Gives the procedure a target that is not one of the stage's.
    pub fn set_package_target(&self, place: usize, target: usize) {
        let input = room(0x20);
        // SAFETY: there is so much room, and the input has its target there.
        unsafe { write(input, 0x10, target) };
        self.set(place, input);
    }

    /// The same for a target that was read from a package.
    pub fn set_found_input(&self, place: usize, target: &PackageTarget) {
        self.set_package_target(place, package_target(target));
    }

    /// Calls the function of the procedure that says where somebody begins. Gives that area, or 0 if there is none.
    pub fn first_area(&self, game: &Game, function: usize, stage: &Stage) -> usize {
        show(game, stage);
        FIRST_AREA.set(0);
        // SAFETY: the signature is that of the original, which passes on what it gets to the function here, and writes
        // one switch.
        unsafe {
            write(self.context, 0x10, [false, false]);
            let visitor = room(0x40);
            game.function::<unsafe extern "win64" fn(usize, usize, usize)>(function)(
                self.procedure,
                self.context,
                visitor,
            );
        }
        FIRST_AREA.get()
    }

    /// Calls a function of the procedure for a frame, and gives how it went.
    pub fn go_on(&self, game: &Game, function: usize, stage: &Stage, seconds: f32) -> Outcome {
        const IS_FINISHED: usize = 0x10;
        show(game, stage);
        // SAFETY: the signature is that of the original, and the flags are there.
        unsafe {
            write(self.context, IS_FINISHED, [false, false]);
            write(self.shared, 0x28, seconds);
            write(self.shared, 0x2c, u32::from(stage.level));
            game.function::<unsafe extern "win64" fn(usize, usize)>(function)(self.procedure, self.context);
            match read::<[bool; 2]>(self.context, IS_FINISHED) {
                [false, _] => Outcome::Continues,
                [true, true] => Outcome::Succeeded,
                [true, false] => Outcome::Failed,
            }
        }
    }
}

/// Puts the facts into the objects of the game, for what it reads without asking anybody.
pub fn show(game: &Game, stage: &Stage) {
    FRAME_ROOMS.take();
    let rooms = OBJECTS.with(|objects| objects.rooms);
    // SAFETY: the objects have these places, and the clock is there.
    unsafe {
        write(process(), 0xdf, stage.level);
        write(rooms[0], 0x40, stage.room.0 | 1);
        write(rooms[0], 0x44, stage.room.1);
        *game.global::<f32>(AI_CLOCK) = stage.now;
        for (&number, thing) in &stage.things {
            let object = object(number);
            write(object, 0x10, 0_u32);
            write(object, part::TYPE, 0x41_u8);
            write(object, part::PROCESS, process());
            write(object, part::POSITION, thing.position.extend(0.0).to_array());
            write(object, part::CELL, rooms[usize::from(!thing.is_in_room)]);
            write(object, part::STATE, thing.life << 17);
            write(object, part::SWITCHES, u32::from(thing.is_paralyzed) << 31);
        }
        let switches: u32 = read(object(ME), part::SWITCHES);
        write(object(ME), part::SWITCHES, switches | u32::from(stage.follows_head) << 22);
    }
    super::search::show(&stage.search);
    super::activation::show(stage);
    super::taking::show(&stage.taking);
    super::aiming::show(&stage.hands);
    super::magic::show(&stage.magic);
    super::weapon::show(&stage.weapon);
    theirs(|theirs| *theirs = Stage { did: Vec::new(), ..stage.clone() });
}

/// Plain inputs, each with its place. Those that are nothing are not there.
pub fn inputs(values: impl IntoIterator<Item = (u8, Option<Value>)>) -> Inputs {
    let mut inputs = Inputs::from(&Package::default());
    for (place, value) in values {
        if let Some(value) = value {
            inputs.set(place, value);
        }
    }
    inputs
}

/// The same inputs as a step gives them, if the number of each is its place.
pub fn given(inputs: &Inputs) -> Given<'_> {
    const PLACES: [Option<u8>; 20] = {
        let mut places = [None; 20];
        let mut place = 0;
        while place < places.len() {
            places[place] = Some(place as u8);
            place += 1;
        }
        places
    };
    Given { places: &PLACES, inputs }
}

/// Chooses facts.
pub trait Choose {
    /// True once in so many times.
    fn one_in(&mut self, count: u32) -> bool;
    /// One of several.
    fn one_of<T: Copy>(&mut self, choices: &[T]) -> T;
    /// A position near the middle of the world.
    fn position(&mut self, reach: f32) -> Vec3;
    /// A value that is not always there.
    fn maybe<T>(&mut self, value: impl FnOnce(&mut Self) -> T) -> Option<T>;
}

impl Choose for Random {
    fn one_in(&mut self, count: u32) -> bool {
        self.below(count) == 0
    }
    fn one_of<T: Copy>(&mut self, choices: &[T]) -> T {
        choices[self.below(choices.len() as u32) as usize]
    }
    fn position(&mut self, reach: f32) -> Vec3 {
        Vec3::from_array([(); 3].map(|()| self.between(-reach, reach)))
    }
    fn maybe<T>(&mut self, value: impl FnOnce(&mut Self) -> T) -> Option<T> {
        (!self.one_in(4)).then(|| value(self))
    }
}

/// The package target that is this object.
pub fn package_target(target: &PackageTarget) -> usize {
    use f4_forms::package::TargetChoice;
    let (kind, value): (u8, u64) = match target.who {
        TargetChoice::Object(link) => (1, link.map_or(0, |link| typed_form(link.id.0) as u64)),
        TargetChoice::Kind(kind) => (2, kind.into()),
        TargetChoice::Alias(alias) => (4, alias.into()),
        TargetChoice::Myself => (6, 0),
        TargetChoice::Keyword(link) => (7, link.map_or(0, |link| form(link.id.0) as u64)),
        _ => unimplemented!(),
    };
    let object = room(0x20);
    // SAFETY: there is so much room.
    unsafe {
        write(object, 0, kind);
        write(object, 8, value);
    }
    object
}

/// The form of a target. Those with high numbers are factions.
fn typed_form(number: u32) -> usize {
    const FACTION: u8 = 0xe;
    let form = form(number);
    if number >= 0x300 {
        // SAFETY: a form has its type there.
        unsafe { write(form, part::TYPE, FACTION) };
    }
    form
}

/// A form with a number, which has nothing else.
pub fn form(number: u32) -> usize {
    thread_local!(static CLASS: usize = class(&[]));
    thread_local!(static FORMS: RefCell<BTreeMap<u32, usize>> = RefCell::default());
    if number == 0 {
        return 0;
    }
    FORMS.with_borrow_mut(|forms| {
        *forms.entry(number).or_insert_with(|| {
            let form = room(0x400);
            // SAFETY: there is so much room, and a form has its table and its number there.
            unsafe {
                write(form, 0, CLASS.with(|&class| class));
                write(form, part::NUMBER, number);
            }
            form
        })
    })
}

/// Lets the game read what we write, and write it again, which has to give the same bytes. We read them too, and
/// `check` what we got. Gives what the game remembers after reading.
pub fn same_bytes<T>(
    game: &mut Game,
    now: f32,
    (load, save): (usize, usize),
    write_ours: impl FnOnce(&mut Writer<'_>, &Ours),
    read_ours: impl FnOnce(&mut Reader<'_>, &Ours) -> Result<T>,
    check: impl FnOnce(&T),
) -> usize {
    type Function = unsafe extern "win64" fn(usize, usize, usize);

    /// Stands for the list of numbers in a save. All forms here are of the first plugin, so it is only asked for 0.
    unsafe extern "win64" fn no_number(_: usize, number: u32) -> u32 {
        assert_eq!(number, 0);
        0
    }
    /// Stands for what loads the handle of a reference, and for what finds a form.
    unsafe extern "win64" fn load_handle(buffer: usize, handle: *mut u32) {
        // SAFETY: the signature is that of the original, and the game passes room for a handle.
        unsafe { std::mem::transmute::<usize, unsafe extern "win64" fn(usize, *mut u32)>(LOAD_NUMBER)(buffer, handle) };
    }
    unsafe extern "win64" fn form_by_number(number: u32) -> usize {
        form(number)
    }
    /// Stands for `__RTDynamicCast`: a form here is of every type.
    unsafe extern "win64" fn same_form(form: usize) -> usize {
        form
    }
    const LOAD_NUMBER: usize = 0x1_40d0_6bc0;

    for (address, function) in [
        (0x1_40cd_b160, no_number as *const c_void),
        (0x1_40cd_b310, no_number as _),
        (0x1_4000_9f10, load_handle as _),
        (0x1_4015_2c90, form_by_number as _),
        (0x1_4293_6c62, same_form as _),
    ] {
        // SAFETY: the functions here have the signatures of those that they replace.
        unsafe { game.replace(address, function) };
    }
    let things = (1..=LAST).map(|number| (number, Thing::default())).collect();
    let mut world = Ours::new(Random::new(1));
    world.stage = Stage { things, now, ..Stage::default() };
    show(game, &world.stage);
    let mut numbers = FormNumbers::default();
    let mut writer = Writer::new(&mut numbers);
    write_ours(&mut writer, &world);
    let data = writer.finish();
    let mut reader = Reader::new(&data, &numbers, 68);
    check(&read_ours(&mut reader, &world).unwrap());
    reader.finish().unwrap();

    let (state, loaded, saved, bytes) = (room(0x80), room(0x100), room(0x100), vec![0_u8; 0x400]);
    // SAFETY: the signatures are those of the original. The buffers have their data, how much there is or may be, and
    // the position at these places.
    unsafe {
        write(loaded, 8, data.as_ptr().expose_provenance());
        write(loaded, 0x20, data.len() as u32);
        game.function::<Function>(load)(state, loaded, 0);
        assert_eq!(read::<u32>(loaded, 0x24) as usize, data.len());
        write(saved, 8, bytes.as_ptr().expose_provenance());
        write(saved, 0x10, bytes.len() as u32);
        game.function::<Function>(save)(state, saved, 0);
        let again = std::slice::from_raw_parts(read::<*const u8>(saved, 8), read::<u32>(saved, 0x14) as usize);
        assert_eq!(again, data);
    }
    state
}
