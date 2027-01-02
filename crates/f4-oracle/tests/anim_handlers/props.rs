//! What people hold during an animation: `f4_gameplay::triggers::props` against `AnimationObjects`.

use std::cell::{Cell, RefCell};

use f4_core::{name::Name, random::Random};
use f4_forms::{FormId, Link, furnishing::AnimationObject};
use f4_gameplay::triggers::props::{Prop, Props, Stage};
use f4_oracle::game::{Game, game};
use f4_save::{
    LongList,
    people::{AnimationObject as SavedProp, AnimationObjects as SavedProps},
};
use f4_world::ReferenceKey;

use super::{
    call,
    memory::{Patch, at, object, pooled, stand_ins, write, zeros},
    stage::{chance, reference},
};

/// One thing that somebody had to do.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Note {
    Load(u32, u32, bool),
    Attach(u32, u32, bool),
    Show(u32, u32),
    Take(u32, u32),
    Lock(Option<u32>),
    Unlock,
}

/// How many people there are, the first of whom is the player, and how many things. Their numbers begin at 1 and 0x100.
const PEOPLE: u32 = 4;
const THINGS: u32 = 5;
const FIRST_THING: u32 = 0x100;
/// The player.
const PLAYER: u32 = 1;
/// The number of a ban that is new.
const NEW_LOCK: u32 = 55;

/// The events that take things away. Two things have the same one.
const EVENTS: [&str; 4] = ["AnimObjectUnequip", "IdleStop", "CupGone", "PipeGone"];

fn event_of(thing: u32) -> &'static str {
    EVENTS[(thing - FIRST_THING) as usize % EVENTS.len()]
}

/// What is there, for both sides.
#[derive(Clone, Copy, Debug, Default)]
struct World {
    exists: [bool; PEOPLE as usize + 1],
    has_model: [bool; PEOPLE as usize + 1],
    is_loading: bool,
}

/// Addresses in the game.
#[derive(Clone, Debug)]
struct Cast {
    /// The `AnimationObjects`.
    props: usize,
    people: Vec<usize>,
    models: Vec<usize>,
    things: Vec<usize>,
    node: usize,
    layer: usize,
    /// What is read from a save, last first.
    numbers: RefCell<Vec<u32>>,
    /// Who asks for a model now.
    asks: Cell<u32>,
    /// The bytes of a save.
    bytes: usize,
}

thread_local! {
    static CAST: RefCell<Option<Cast>> = const { RefCell::new(None) };
    static WORLD: Cell<World> = Cell::new(World::default());
    static NOTES: RefCell<Vec<Note>> = const { RefCell::new(Vec::new()) };
    static IS_URGENT: Cell<bool> = const { Cell::new(false) };
    static IS_HIDDEN: Cell<bool> = const { Cell::new(false) };
    static IS_ATTACHING: Cell<bool> = const { Cell::new(false) };
}

fn cast<R>(action: impl FnOnce(&Cast) -> R) -> R {
    CAST.with_borrow(|cast| action(cast.as_ref().expect("a cast")))
}

fn did(note: Note) {
    NOTES.with_borrow_mut(|notes| notes.push(note));
}

/// Where a thing that is held has its holder, its form and its model.
mod held {
    pub const HOLDER: usize = 0x1c;
    pub const FORM: usize = 0x20;
    pub const MODEL: usize = 0x28;
    pub const TASK: usize = 0x30;
    pub const WAITS: usize = 0x41;
}

/// Who holds something, and what.
fn read(thing: usize) -> (u32, u32) {
    // SAFETY: an `AnimationObject` of the game.
    unsafe { (at(thing + held::HOLDER), at(at::<usize>(thing + held::FORM) + 0x14)) }
}

/// All things that the game has now.
fn all_held() -> Vec<usize> {
    let props = cast(|cast| cast.props);
    // SAFETY: the game's list, whose length is behind it.
    unsafe {
        let (list, length): (usize, u32) = (at(props + 0x8), at(props + 0x18));
        (0..length as usize).map(|place| at(list + place * 8)).collect()
    }
}

extern "win64" fn model_of(person: usize) -> usize {
    cast(|cast| {
        let number = cast.people.iter().position(|one| *one == person).expect("somebody");
        cast.asks.set(number as u32);
        if WORLD.get().has_model[number] { cast.models[number] } else { 0 }
    })
}

/// What somebody wears, as a counted pointer.
extern "win64" fn worn(_: usize, _: bool) -> usize {
    thread_local!(static WORN: usize = {
        let (holder, worn) = (zeros(8), zeros(0x20));
        // SAFETY: the memory has just been made.
        unsafe { write(holder, worn); write(worn, 1_000_000u32) };
        holder
    });
    WORN.with(|worn| *worn)
}

/// The game goes on with the animation once the thing is attached.
extern "win64" fn update_animation(person: usize) {
    let number = cast(|cast| cast.people.iter().position(|one| *one == person).expect("somebody")) as u32;
    let (_, thing) = ATTACHING.get();
    did(Note::Attach(number, thing, !IS_HIDDEN.get()));
    IS_ATTACHING.set(false);
}

thread_local!(static ATTACHING: Cell<(u32, u32)> = const { Cell::new((0, 0)) });

extern "win64" fn hide(node: usize, hides: bool) {
    // SAFETY: the flags of a node, whose first says whether it is hidden. Saves look there.
    unsafe { write(node + 0x108, usize::from(hides)) };
    if IS_ATTACHING.get() {
        IS_HIDDEN.set(hides);
    } else {
        assert!(!hides);
        // Each thing gets a model of its own.
        // SAFETY: the things of the game.
        let thing = all_held().into_iter().find(|thing| unsafe { at::<usize>(thing + held::MODEL) } == node);
        let (holder, form) = read(thing.expect("a thing with this model"));
        did(Note::Show(holder, form));
    }
}

extern "win64" fn as_node(node: usize) -> usize {
    node
}

extern "win64" fn model_name(form: usize) -> usize {
    // SAFETY: the form of the test, of which this is a part.
    ATTACHING.set((0, unsafe { at(form - 0x20 + 0x14) }));
    (IS_ATTACHING.set(true), IS_HIDDEN.set(false));
    c"Cup.nif".as_ptr().addr()
}

extern "win64" fn no_graphs(_: usize, _: usize) -> bool {
    false
}

extern "win64" fn version(_: usize) -> u8 {
    0x40
}

fn new_node() -> usize {
    object(0x200, &[(0x20, as_node as *const _), (0x168, hide as *const _), (0x8, as_node as *const _)])
}

stand_ins! { functions:
    0x1_4000_ab60 resolve(handle: usize, to: &mut usize) -> bool {
        // SAFETY: the game passes a handle.
        let number: u32 = unsafe { at(handle) };
        let is_there = number != 0 && WORLD.get().exists[number as usize];
        *to = if is_there { cast(|cast| cast.people[number as usize]) } else { 0 };
        if is_there {
            // SAFETY: as many know somebody as the game expects.
            unsafe { write(*to + 0x28, 1_001u32) };
        }
        is_there
    }
    0x1_4000_a8a0 handle_of(to: usize, person: usize) -> usize {
        let number = cast(|cast| cast.people.iter().position(|one| *one == person)).unwrap_or(0);
        // SAFETY: the game has room for a handle.
        unsafe { write(to, number as u32) };
        to
    }
    0x1_400e_3270 new_task(task: usize, _form: usize, priority: u32) -> usize {
        IS_URGENT.set(priority == 0);
        // SAFETY: the game has just made room for it. So many know it that nobody frees it.
        unsafe { write(task + 0x30, 1_000u32) };
        task
    }
    0x1_41ca_7d50 begin_task(task: usize) {
        // SAFETY: the things of the game.
        let thing = all_held().into_iter().find(|thing| unsafe { at::<usize>(thing + held::TASK) } == task);
        let (holder, form) = read(thing.expect("a thing with this task"));
        did(Note::Load(holder, form, IS_URGENT.get()));
    }
    0x1_4082_1720 end_thing(thing: usize) {
        let (holder, form) = read(thing);
        did(Note::Take(holder, form));
    }
    0x1_40f8_f000 end_lamps(_: usize, _: usize) {}
    0x1_40d5_8ae0 remove_node(_: usize, _: usize) {}
    0x1_41c8_e0c0 model_by_name(_: usize, to: &mut usize, _: usize) -> u32 { *to = cast(|cast| cast.node); 0 }
    // Some things say themselves where they belong.
    0x1_401c_26a0 place_of_model(_: usize) -> usize { usize::from(ATTACHING.get().1 % 2 == 0) }
    0x1_41b9_7a10 graph_of_model(_: usize, _: usize) -> usize { usize::from(ATTACHING.get().1 % 3 == 0) }
    0x1_41b9_4b00 copy(_: usize) -> usize { new_node() }
    0x1_401c_2e60 dress(_: usize, model: usize, _: u32, _: bool) -> usize { if ATTACHING.get().1 == FIRST_THING + 1 { model } else { 0 } }
    0x1_401c_26e0 hang(_: usize, _: usize) {}
    0x1_401c_1e60 load_part(_: usize, _: u32, _: usize, _: usize) -> usize { new_node() }
    0x1_4082_18e0 new_graph(_: usize, _: usize, _: u32) {}
    0x1_41b9_7820 set_name(_: usize, _: usize) {}
    0x1_40f8_f0c0 darken_lamps(_: usize, _: usize) -> u32 { 0 }
    0x1_401b_dc10 end_worn(_: usize) {}
    0x1_41b2_0c40 known_layer(_: usize, number: u32, to: &mut usize) {
        did(Note::Lock(Some(number)));
        *to = layer(number);
    }
    0x1_41b2_0a70 new_layer(_: usize, to: &mut usize, _: usize) {
        did(Note::Lock(None));
        *to = layer(NEW_LOCK);
    }
    0x1_41b2_1ea0 enable(_: usize, _: u32, controls: u32, enables: bool) { assert!(controls == 0x20 && !enables) }
    0x1_41b2_2460 release_layer(_: usize) -> u32 { did(Note::Unlock); 1 }
    0x1_40d0_9aa0 save_form(buffer: usize, form: usize) {
        let number = cast(|cast| cast.people.iter().position(|one| *one == form && form != 0)).unwrap_or(0);
        put(buffer, number as u32);
    }
    0x1_40d0_9a20 save_number(buffer: usize, number: u32) { put(buffer, number) }
    0x1_40d0_6e20 load(_: usize, to: usize, size: u32, _: u32) {
        let number = next_number();
        // SAFETY: the game has room for this many bytes.
        unsafe { if size == 1 { write(to, number as u8) } else { write(to, number) } }
    }
    0x1_40d0_6bc0 load_form(_: usize, to: &mut u32) { *to = next_number() }
    0x1_4015_2c90 form_by_number(number: u32) -> usize {
        cast(|cast| match number.checked_sub(FIRST_THING) {
            Some(thing) => cast.things.get(thing as usize).copied().unwrap_or(0),
            None if WORLD.get().exists.get(number as usize) == Some(&true) => cast.people[number as usize],
            None => 0,
        })
    }
    0x1_4293_6c62 cast_form(form: usize, _: i32, _: usize, _: usize, _: i32) -> usize { form }
}

fn layer(number: u32) -> usize {
    let layer = cast(|cast| cast.layer);
    // SAFETY: the layer of the test.
    unsafe { write(layer, number) };
    layer
}

fn next_number() -> u32 {
    cast(|cast| cast.numbers.borrow_mut().pop().expect("a number in the save"))
}

/// Writes a number into a buffer for saves.
fn put(buffer: usize, number: u32) {
    // SAFETY: a buffer of the test, which is large enough.
    unsafe {
        let place: u32 = at(buffer + 0x14);
        write(at::<usize>(buffer + 0x8) + place as usize, number);
        write(buffer + 0x14, place + 4);
    }
}

/// Our side.
struct Ours(Vec<Note>);

fn numbers(prop: Prop) -> (u32, u32) {
    (number(prop.holder), prop.object.id.0)
}

fn number(holder: ReferenceKey) -> u32 {
    (1..=PEOPLE).find(|number| reference(*number) == holder).expect("somebody")
}

impl Stage for Ours {
    fn is_player(&self, holder: ReferenceKey) -> bool {
        number(holder) == PLAYER
    }

    fn exists(&self, holder: ReferenceKey) -> bool {
        WORLD.get().exists[number(holder) as usize]
    }

    fn has_model(&self, holder: ReferenceKey) -> bool {
        self.exists(holder) && WORLD.get().has_model[number(holder) as usize]
    }

    fn unload_event(&self, object: Link<AnimationObject>) -> Option<Name> {
        Some(Name::new(event_of(object.id.0)))
    }

    fn load(&mut self, prop: Prop, is_urgent: bool) {
        let (holder, object) = numbers(prop);
        self.0.push(Note::Load(holder, object, is_urgent));
    }

    fn attach(&mut self, prop: Prop) {
        let (holder, object) = numbers(prop);
        self.0.push(Note::Attach(holder, object, prop.is_visible));
    }

    fn show(&mut self, prop: Prop) {
        let (holder, object) = numbers(prop);
        self.0.push(Note::Show(holder, object));
    }

    fn take(&mut self, prop: Prop) {
        let (holder, object) = numbers(prop);
        self.0.push(Note::Take(holder, object));
    }

    fn lock_view(&mut self, known: Option<u32>) -> u32 {
        self.0.push(Note::Lock(known));
        known.unwrap_or(NEW_LOCK)
    }

    fn unlock_view(&mut self) {
        self.0.push(Note::Unlock);
    }
}

/// Where the game has the player's handle, and the flags of what it does with saves.
const PLAYER_HANDLE: usize = 0x1_45aa_4390;
const SAVING: usize = 0x1_45a7_3360;

fn prepare(game: &mut Game) -> Patch {
    let patch = Patch::new(game, &functions());
    let person = || {
        let person = object(0x1200, &[
            (0x460, model_of as *const _),
            (0x508, worn as *const _),
            (0x510, worn as *const _),
            (0x7d8, update_animation as *const _),
        ]);
        // SAFETY: an actor is smaller.
        unsafe {
            write(person + 0x1a, 0x41u8);
            write(person + 0x28, 1_001u32);
            write(person + 0x48, super::memory::table(&[(0x20, no_graphs as *const _)]));
        }
        person
    };
    let thing = |number: u32| {
        let thing = object(0x100, &[]);
        // SAFETY: the form is large enough. Its event is behind its model.
        unsafe {
            write(thing + 0x14, FIRST_THING + number);
            write(thing + 0x1a, 0x56u8);
            write(thing + 0x20, super::memory::table(&[(0x38, model_name as *const _)]));
            write(thing + EVENT, at::<usize>(pooled(game, event_of(FIRST_THING + number))));
        }
        thing
    };
    let people: Vec<usize> = (0..=PEOPLE).map(|_| person()).collect();
    let cast = Cast {
        props: zeros(0x30),
        models: (0..=PEOPLE).map(|_| new_node()).collect(),
        things: (0..THINGS).map(thing).collect(),
        node: new_node(),
        layer: zeros(0x20),
        numbers: RefCell::default(),
        asks: Cell::new(0),
        bytes: zeros(0x10000),
        people,
    };
    // SAFETY: globals of the game.
    unsafe {
        *game.global::<usize>(0x1_459d_6fd0) = cast.people[PLAYER as usize];
        *game.global::<usize>(0x1_45aa_4388) = cast.people[PLAYER as usize];
        *game.global::<u32>(PLAYER_HANDLE) = PLAYER;
        *game.global::<usize>(SAVING) = zeros(0x400);
        *game.global::<usize>(0x1_458c_f080) = zeros(0x1100);
    }
    call!(game, 0x1_40f8_cc10, fn(usize) -> usize, cast.props);
    CAST.set(Some(cast));
    patch
}

/// Where a form of this kind has the event that takes it away.
const EVENT: usize = 0x68;

/// What the game saves of them: the number of the ban, and each thing with its holder and whether it is seen.
fn save(game: &Game) -> SavedProps {
    let (props, bytes) = cast(|cast| (cast.props, cast.bytes));
    let buffer = zeros(0x20);
    // SAFETY: the buffer of the test.
    unsafe {
        write(buffer + 0x8, bytes);
        write(buffer + 0x10, 0x10000u32);
    }
    call!(game, 0x1_40f8_df20, fn(usize, usize), props, buffer);
    // SAFETY: the game has written there.
    unsafe {
        let mut saved = SavedProps { input_layer: at(bytes), objects: LongList::default() };
        let length: u32 = at(bytes + 4);
        for place in 0..length as usize {
            let entry = bytes + 8 + place * 9;
            let (holder, object): (u32, u32) = (at(entry), at(entry + 4));
            let is_visible = at::<u8>(entry + 8) != 0;
            saved.objects.0.push(SavedProp { holder: FormId(holder), object: FormId(object), is_visible });
        }
        assert_eq!(at::<u32>(buffer + 0x14), 8 + length * 9);
        saved
    }
}

fn link(number: u32) -> Link<AnimationObject> {
    Link::new(FormId(number))
}

/// The number of a holder for saves.
fn saved_number(holder: ReferenceKey) -> FormId {
    let number = number(holder);
    FormId(if WORLD.get().exists[number as usize] { number } else { 0 })
}

#[derive(Clone, Debug)]
enum Act {
    Load(u32, u32),
    Draw(u32, u32),
    Arrive(u32, u32),
    Hear(u32, &'static str),
    Release(u32),
    ReleaseAll,
    FinishLoading,
    Restore(SavedProps),
}

fn theirs(game: &Game, act: &Act) {
    let props = cast(|cast| cast.props);
    let thing = |number: u32| cast(|cast| cast.things[(number - FIRST_THING) as usize]);
    match act {
        Act::Load(holder, object) => call!(game, 0x1_40f8_cce0, fn(usize, &u32, usize), props, holder, thing(*object)),
        Act::Draw(holder, object) => call!(game, 0x1_40f8_cfb0, fn(usize, &u32, usize), props, holder, thing(*object)),
        Act::Arrive(holder, object) => {
            let held = all_held().into_iter().find(|held| read(*held) == (*holder, *object));
            // SAFETY: a thing of the game.
            let task: usize = held.map_or(0, |held| unsafe { at(held + held::TASK) });
            // The task ends with this, and there is none for what has arrived already.
            if task != 0 {
                call!(game, 0x1_40f8_d5d0, fn(usize, usize, bool) -> bool, props, task, false);
            }
        }
        Act::Hear(holder, event) => {
            call!(game, 0x1_40f8_dc70, fn(usize, &u32, usize), props, holder, pooled(game, event));
        }
        Act::Release(holder) => call!(game, 0x1_40f8_d1c0, fn(usize, &u32), props, holder),
        Act::ReleaseAll => call!(game, 0x1_40f8_d410, fn(usize), props),
        Act::FinishLoading => call!(game, 0x1_40f8_e2f0, fn(usize), props),
        Act::Restore(saved) => {
            let things = saved.objects.0.iter();
            let numbers = [saved.input_layer, saved.objects.0.len() as u32].into_iter().chain(
                things.flat_map(|prop| [prop.holder.0, prop.object.0, u32::from(prop.is_visible)]),
            );
            let numbers = numbers.collect::<Vec<_>>().into_iter().rev().collect();
            cast(|cast| cast.numbers.replace(numbers));
            let buffer = object(0x20, &[(0x8, version as *const _)]);
            call!(game, 0x1_40f8_e0f0, fn(usize, usize), props, buffer);
            assert!(cast(|cast| cast.numbers.borrow().is_empty()));
        }
    }
}

fn ours(props: &mut Props, act: &Act, stage: &mut Ours) {
    match act {
        Act::Load(holder, object) => props.load(reference(*holder), link(*object), stage),
        Act::Draw(holder, object) => props.draw(reference(*holder), link(*object), stage),
        Act::Arrive(holder, object) => {
            props.arrive(reference(*holder), link(*object), WORLD.get().is_loading, stage);
        }
        Act::Hear(holder, event) => props.hear(reference(*holder), Name::new(event), stage),
        Act::Release(holder) => props.release(reference(*holder), stage),
        Act::ReleaseAll => props.release_all(stage),
        Act::FinishLoading => props.finish_loading(stage),
        Act::Restore(saved) => {
            let find = |prop: &SavedProp| {
                let is_known = prop.object.0 < FIRST_THING + THINGS;
                let holder = (1..=PEOPLE).find(|holder| *holder == prop.holder.0)?;
                (is_known && WORLD.get().exists[holder as usize]).then(|| (reference(holder), link(prop.object.0)))
            };
            props.restore(saved, find, stage);
        }
    }
}

/// Whether the model of something that is held is on its way still, as the game sees it.
fn is_loading(holder: u32, object: u32) -> bool {
    // SAFETY: things of the game.
    let is_on_way = |held| unsafe { at::<usize>(held + held::TASK) != 0 && !at::<bool>(held + held::WAITS) };
    all_held().into_iter().any(|held| read(held) == (holder, object) && is_on_way(held))
}

fn random_act(random: &mut Random) -> Act {
    let holder = 1 + random.below(PEOPLE);
    let object = FIRST_THING + random.below(THINGS);
    match random.below(40) {
        0..12 => Act::Load(holder, object),
        12..20 => Act::Draw(holder, object),
        20..30 => Act::Arrive(holder, object),
        30..34 => Act::Hear(holder, EVENTS[random.below(4) as usize]),
        34..37 => Act::Release(holder),
        37 => Act::ReleaseAll,
        38 => Act::FinishLoading,
        _ => {
            let mut saved = SavedProps {
                input_layer: if chance(random, 2) { 0x7fff_ffff } else { random.below(50) },
                objects: LongList::default(),
            };
            for _ in 0..random.below(5) {
                saved.objects.0.push(SavedProp {
                    holder: FormId(random.below(PEOPLE + 1)),
                    object: FormId(FIRST_THING + random.below(THINGS + 2)),
                    is_visible: chance(random, 2),
                });
            }
            Act::Restore(saved)
        }
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn people_hold_the_same() {
    let mut game = game();
    let _patch = prepare(&mut game);
    let mut random = Random::new(17);
    let mut seen = std::collections::HashMap::<&str, u32>::new();
    let mut props = Props::default();
    for case in 0..60_000 {
        let act = random_act(&mut random);
        let mut world = World::default();
        for person in 1..=PEOPLE as usize {
            world.exists[person] = !chance(&mut random, 8);
            world.has_model[person] = !chance(&mut random, 5);
        }
        world.is_loading = chance(&mut random, 6);
        if let Act::Release(holder) = act {
            // `others_keep_what_loads` has those without a model.
            (world.exists[holder as usize], world.has_model[holder as usize]) = (true, true);
        }
        WORLD.set(world);
        // SAFETY: the memory of the test for it.
        unsafe { write(*game.global::<usize>(SAVING) + 0x360, u32::from(world.is_loading) << 1) };
        // Models arrive once.
        if let Act::Arrive(holder, object) = act
            && !is_loading(holder, object)
        {
            continue;
        }
        NOTES.take();
        let mut stage = Ours(Vec::new());
        theirs(&game, &act);
        ours(&mut props, &act, &mut stage);
        assert_eq!(NOTES.take(), stage.0, "case {case}: {act:?} in {world:?}");
        assert_eq!(save(&game), props.save(saved_number), "case {case}: {act:?} in {world:?}");
        for note in stage.0 {
            *seen
                .entry(match note {
                    Note::Load(..) => "load",
                    Note::Attach(_, _, true) => "attach",
                    Note::Attach(..) => "attach hidden",
                    Note::Show(..) => "show",
                    Note::Take(..) => "take",
                    Note::Lock(Some(_)) => "lock again",
                    Note::Lock(None) => "lock",
                    Note::Unlock => "unlock",
                })
                .or_default() += 1;
        }
    }
    println!("{seen:?}");
    assert!(seen.len() == 8 && seen.values().all(|count| *count > 50), "{seen:?}");
}

/// Everybody's things that still load vanish in the original if somebody without a model goes, as having no model looks
/// the same as not being attached to one yet. Here only theirs do.
#[test]
#[ignore = "needs the game's executable"]
fn others_keep_what_loads() {
    let mut game = game();
    let _patch = prepare(&mut game);
    let (mut props, mut stage) = (Props::default(), Ours(Vec::new()));
    let (mut world, all) = (World::default(), [true; PEOPLE as usize + 1]);
    (world.exists, world.has_model) = (all, all);
    world.has_model[2] = false;
    WORLD.set(world);
    for act in [Act::Load(2, FIRST_THING), Act::Load(3, FIRST_THING), Act::Release(2)] {
        theirs(&game, &act);
        ours(&mut props, &act, &mut stage);
    }
    let [mine, others] = [2, 3].map(|holder| Note::Take(holder, FIRST_THING));
    let taken = |notes: Vec<Note>| notes.into_iter().filter(|note| matches!(note, Note::Take(..))).collect::<Vec<_>>();
    let mut theirs = taken(NOTES.take());
    theirs.sort_by_key(|note| *note == others);
    assert_eq!(theirs, [mine, others]);
    assert_eq!(taken(stage.0), [mine]);
}
