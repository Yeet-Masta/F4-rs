//! The same people in the game, which has all that is around their effects replaced by a [`Stage`].

use std::{
    cell::RefCell,
    collections::HashMap,
    ffi::{CString, c_char, c_void},
    mem, ptr,
};

use f4_formats::plugin::Tag;
use f4_forms::{
    Form, FormId, Forms, Link,
    magic::{Archetype, MagicEffect, SpellKind},
};
use f4_gameplay::magic::{
    Caster, Nature, Traits,
    active::{Cast, Chosen, Hit},
};
use f4_oracle::{game::Game, records::GameForm};
use f4_save::{FormNumbers, Reader, Writer};
use glam::Vec3;

use crate::{
    body::{Around, Body},
    buffer::{self, Loading, Saving},
    casters,
    casting::scene::LATEST,
    memory,
    stage::{Did, Stage},
    theirs,
    world::World as Plugins,
};

/// What the stand-ins answer from. `people` has the address of each.
#[derive(Default)]
pub struct Theirs {
    pub stage: Stage,
    pub people: Vec<usize>,
    pub lists: Vec<usize>,
    /// The names of effects by their numbers, as the game does not find translated ones here.
    names: HashMap<FormId, CString>,
    /// Effects that leave their lists later, with whom they are from.
    removed: Option<Vec<(u32, usize)>>,
    /// The numbers that a save names.
    numbers: FormNumbers,
    /// What a caster said when it had cast something quickly.
    pub begun: u32,
    /// Forms that the game made.
    made: Vec<usize>,
    /// How many times faster the clock of the game runs.
    time_scale: f32,
    /// Where magic and effects are.
    magic: HashMap<FormId, usize>,
    /// Where actor values are.
    pub values: HashMap<FormId, usize>,
    /// What only some kinds of effects need, and where the last arrival is.
    pub parts: theirs::Parts,
    /// Whose effects are loaded.
    loaded: usize,
    pub arrival_place: Vec3,
}

// The game runs on the thread of the test that holds it.
thread_local!(static THEIRS: RefCell<Theirs> = RefCell::default());

/// Lets a stand-in work with the stage.
pub fn with<R>(action: impl FnOnce(&mut Theirs) -> R) -> R {
    THEIRS.with_borrow_mut(action)
}

impl Theirs {
    /// Which of the people an address is.
    pub fn find(&self, actor: usize) -> Option<usize> {
        self.people.iter().position(|&person| person == actor)
    }

    /// Where some magic is.
    pub fn magic_address(&self, id: FormId) -> usize {
        self.magic[&id]
    }

    /// Tells the game what it reads from people itself, such as who lies on the ground.
    fn set_states(&mut self) {
        const MASK: u32 = 0x1e_0000 | 0x1_c000;
        const DOWN: u32 = 0xe_0000;
        const RISEN: u32 = 0x8_0000;
        const FLYING: u32 = 2 << 14;
        theirs::show(self);
        for (&actor, person) in self.people.iter().zip(&self.stage.people) {
            let state = actor + place::STATE;
            let lies = if person.is_down {
                DOWN
            } else if person.body.has_risen {
                RISEN
            } else {
                0
            };
            let flies = if person.body.is_flying { FLYING } else { 0 };
            // SAFETY: the bits of an actor.
            unsafe { write(state, read::<u32>(state) & !MASK | lies | flies) };
        }
    }

    pub fn index(&self, actor: usize) -> usize {
        self.find(actor).unwrap_or_else(|| panic!("{actor:#x} is nobody"))
    }
}

/// Places in the game's objects.
pub mod place {
    pub const FLAGS: usize = 0x10;
    pub const ID: usize = 0x14;
    /// What counts the references to an actor.
    pub const COUNT: usize = 0x28;
    pub const POSITION: usize = 0xd0;
    pub const CELL: usize = 0xb8;
    pub const BASE: usize = 0xe0;
    pub const VALUES: usize = 0x58;
    pub const TARGET: usize = 0x110;
    pub const STATE: usize = 0x130;
    pub const BITS: usize = 0x2d0;
    pub const PROCESS: usize = 0x300;
    pub const EFFECTS_OF_MAGIC: usize = 0x98;
    /// The conditions of one effect of some magic, and those of its base.
    pub const CONDITIONS: usize = 0x20;
    pub const BASE_CONDITIONS: usize = 0x1a8;
}

/// Functions and variables of the game.
mod at {
    pub const ADJUST: usize = 0x1_40c4_e780;
    pub const SET_LOADED: usize = 0x1_40c4_f380;
    pub const DEFAULT_OBJECTS: usize = 0x1_4006_b2a0;
    pub const ADD: usize = 0x1_40c6_c1a0;
    pub const REMOVE: usize = 0x1_40c6_c230;
    pub const UPDATE: usize = 0x1_40c6_c7d0;
    pub const PLAYER: [usize; 2] = [0x1_459d_6fd0, 0x1_45aa_4388];
    pub const MENUS: usize = 0x1_458d_0898;
    /// What holds the forms, where an effect that ends looks whether the game does.
    pub const FORMS: usize = 0x1_458c_f080;
    /// Says whether the interval for conditions was looked up already.
    pub const INTERVAL_IS_KNOWN: usize = 0x1_45a6_9f04;
}

/// The value at an address.
///
/// # Safety
///
/// There must be a `T`.
pub unsafe fn read<T: Copy>(address: usize) -> T {
    // SAFETY: the caller vouches for it.
    unsafe { (address as *const T).read_unaligned() }
}

/// # Safety
///
/// As for [`read`].
pub unsafe fn write<T>(address: usize, value: T) {
    // SAFETY: the caller vouches for it.
    unsafe { (address as *mut T).write_unaligned(value) };
}

/// Where the game has the effects of some magic.
///
/// # Safety
///
/// There must be a `MagicItem`.
pub unsafe fn effects_of(magic: usize) -> Vec<usize> {
    // SAFETY: all magic has a list of pointers to effects there.
    unsafe { GameForm { address: magic }.array(place::EFFECTS_OF_MAGIC) }
}

/// The number of a form, or 0 for none.
pub fn id_of(form: usize) -> FormId {
    // SAFETY: the game gives forms.
    if form == 0 { FormId(0) } else { FormId(unsafe { read(form + place::ID) }) }
}

/// Memory with zeros that is never freed.
pub fn zeros(size: usize) -> usize {
    vec![0u128; size.div_ceil(16)].leak().as_mut_ptr().expose_provenance()
}

// Stand-ins, which answer as `Stage` does.

extern "win64" fn is_dead(actor: usize, without_those_down: bool) -> bool {
    with(|it| {
        let person = &it.stage.people[it.index(actor)];
        person.is_dead || !without_those_down && person.is_down
    })
}

extern "win64" fn can_attack(actor: usize, _: usize) -> bool {
    with(|it| it.stage.people[it.index(actor)].is_hostile)
}

extern "win64" fn is_fighting(actor: usize) -> bool {
    with(|it| it.stage.people[it.index(actor)].is_fighting)
}

extern "win64" fn is_ghost(actor: usize) -> bool {
    with(|it| it.stage.people[it.index(actor)].is_ghost)
}

extern "win64" fn is_invulnerable(target: usize) -> bool {
    with(|it| it.stage.people[it.index(target - place::TARGET)].is_invulnerable)
}

extern "win64" fn is_near(target: usize) -> bool {
    with(|it| it.stage.people[it.index(target - place::TARGET)].is_near)
}

extern "win64" fn list(target: usize) -> usize {
    with(|it| it.lists[it.index(target - place::TARGET)])
}

fn notice(target: usize, what: &'static str) {
    with(|it| {
        let who = it.index(target - place::TARGET);
        it.stage.did.push(Did::Noticed { who, what });
    });
}

extern "win64" fn added(target: usize, _: usize) {
    notice(target, "added");
}

extern "win64" fn removed(target: usize, _: usize) {
    notice(target, "removed");
}

/// This is told to whom the effect works on, and not to those who have it in their list.
extern "win64" fn turned(target: usize, _: usize) {
    notice(target, "turned");
}

/// The list that an effect is in belongs to its target, apart from those that work on their caster.
fn target_of(effect: usize) -> usize {
    // SAFETY: the game gives an effect.
    unsafe { read(effect + 0x58) }
}

extern "win64" fn sounds(effect: usize) {
    notice(target_of(effect), "sounds");
}

extern "win64" fn shows(effect: usize) {
    notice(target_of(effect), "shows");
}

/// The text of a name, which belongs to an effect.
extern "win64" fn name(text: usize) -> *const c_char {
    const PLACE: usize = 0x28;
    with(|it| it.names.get(&id_of(text - PLACE)).map_or(c"".as_ptr(), |name| name.as_ptr()))
}

pub extern "win64" fn nothing() -> usize {
    0
}

pub extern "win64" fn yes() -> usize {
    1
}

extern "win64" fn empty_model(_: usize) -> usize {
    static MODEL: [u64; 0x40] = [0; 0x40];
    MODEL.as_ptr().expose_provenance()
}

extern "win64" fn model(actor: usize) -> usize {
    // The game also asks while it makes an actor.
    with(|it| it.find(actor).map_or(0, |who| usize::from(it.stage.people[who].has_model)))
}

extern "win64" fn wears(actor: usize, object: usize, _: usize) -> bool {
    with(|it| it.stage.people[it.index(actor)].wears.contains(&id_of(object)))
}

extern "win64" fn is_casting(actor: usize, magic: usize) -> bool {
    with(|it| it.stage.people[it.index(actor)].casts.contains(&id_of(magic)))
}

extern "win64" fn uses_both_hands(actor: usize) -> bool {
    with(|it| it.stage.people[it.index(actor)].uses_both_hands)
}

extern "win64" fn level(actor: usize) -> u16 {
    with(|it| it.stage.people[it.index(actor)].level)
}

extern "win64" fn percent() -> u32 {
    with(|it| it.stage.percent.into())
}

extern "win64" fn is_god() -> bool {
    with(|it| it.stage.is_god)
}

extern "win64" fn holds(conditions: usize, target: usize, caster: usize) -> bool {
    with(|it| {
        let (target, caster) = (it.index(target), it.find(caster));
        // A list without conditions is always true.
        // SAFETY: the game gives a list.
        let is_empty = unsafe { read::<usize>(conditions) } == 0;
        is_empty || it.stage.is_true(conditions, target, caster)
    })
}

/// Asks the perks of the player about a number, which they change.
pub fn ask_perks(place: u32, number: usize) {
    let player = with(|it| it.stage.player.map(|player| it.people[player])).expect("the player");
    // SAFETY: this place takes only the number.
    unsafe { perks(place, player, number, 0, 0, 0) };
}

/// The entry points of perks take different things: [`Did::Perks`] has them all.
unsafe extern "win64" fn perks(place: u32, actor: usize, a: usize, b: usize, c: usize, d: usize) {
    if actor == 0 {
        return;
    }
    // SAFETY: each place has these arguments. Forms are in a `BGSObjectInstance`, which begins with one.
    unsafe {
        let form = |instance: usize| read::<usize>(instance);
        let (magic, other, damage, number) = match place {
            29..=31 => (form(a), form(b), 0, c),
            41 | 42 => (form(a), 0, 0, b),
            112 | 113 => (form(b), form(a), form(c), d),
            // How long drugs and addictions last. The game throws the answer away.
            12 | 13 => return,
            // Whether a drug makes addicted.
            11 => (form(a), 0, 0, b),
            // How slow time is for the player, and how much things hurt that are thrown.
            70 => (form(a), 0, 0, b),
            24 => (0, 0, 0, a),
            // What magic costs.
            38 => {
                let factor = with(|it| it.stage.people[it.index(actor)].cost_factor);
                return write(b, factor * read::<f32>(b));
            }
            _ => panic!("perks for {place}"),
        };
        let some = |form| (form != 0).then(|| id_of(form));
        let changed = with(|it| {
            it.stage.change_by_perks(Did::Perks {
                who: it.index(actor),
                place: place as u8,
                number: read(number),
                magic: some(magic),
                other: it.find(other),
                damage: some(damage),
            })
        });
        write(number, changed);
    }
}

extern "win64" fn lend_perk(actor: usize, perk: usize) {
    with(|it| {
        let who = it.index(actor);
        it.stage.did.push(Did::Lent { who, perk: id_of(perk) });
    });
}

extern "win64" fn take_perk(actor: usize, perk: usize) {
    with(|it| {
        let who = it.index(actor);
        it.stage.did.push(Did::Taken { who, perk: id_of(perk) });
    });
}

/// A smart pointer to somebody.
type Pointer<'a> = &'a usize;

/// The stand-in for an event gives back what it got, as the original does.
fn send(did: impl FnOnce(&Theirs) -> Did) {
    with(|it| {
        let did = did(it);
        it.stage.did.push(did);
    });
}

/// The number of somebody in a smart pointer.
fn who(it: &Theirs, pointer: usize) -> u32 {
    it.stage.number(it.find(pointer))
}

/// Lets go of somebody whom the game gave away.
fn release(actor: usize) {
    if actor != 0 {
        // SAFETY: it is one of the people.
        unsafe { write(actor + place::COUNT, read::<u32>(actor + place::COUNT) - 1) };
    }
}

extern "win64" fn effect_received(target: Pointer<'_>, caster: Pointer<'_>, effect: u32) {
    send(|it| Did::Received([who(it, *target), who(it, *caster), effect]));
}

extern "win64" fn effect_changed(caster: Pointer<'_>, target: Pointer<'_>, number: u16, is_active: bool) {
    send(|it| Did::Number([who(it, *target), who(it, *caster), number.into()], is_active));
}

extern "win64" fn irradiated(target: Pointer<'_>, is_ingested: bool) {
    send(|it| Did::Irradiated(who(it, *target), is_ingested));
}

extern "win64" fn was_hit(target: Pointer<'_>, cause: Pointer<'_>, source: u32, projectile: u32, _: usize) {
    send(|it| Did::Hit([who(it, *target), who(it, *cause), source, projectile]));
}

extern "win64" fn attacked(_: usize, target: usize, by: usize) {
    send(|it| Did::Attacked { who: it.index(target), by: it.index(by) });
}

extern "win64" fn learn(actor: usize, skill: usize, amount: f32, magic: usize) {
    send(|it| Did::Learnt {
        who: it.index(actor),
        skill: id_of(skill),
        amount,
        magic: (magic != 0).then(|| id_of(magic)),
    });
}

// Values.

extern "win64" fn skill(owner: usize, info: usize) -> f32 {
    with(|it| it.stage.people[it.index(owner - place::VALUES)].skill(Link::new(id_of(info))))
}

extern "win64" fn is_player(owner: usize) -> bool {
    with(|it| it.stage.people[it.index(owner - place::VALUES)].is_player)
}

extern "win64" fn value(owner: usize, info: usize) -> f32 {
    with(|it| it.stage.people[it.index(owner - place::VALUES)].value(id_of(info), true))
}

extern "win64" fn permanent_value(owner: usize, info: usize) -> f32 {
    with(|it| it.stage.people[it.index(owner - place::VALUES)].value(id_of(info), false))
}

extern "win64" fn change(owner: usize, layer: u32, info: usize, amount: f32) {
    with(|it| it.stage.change(it.index(owner - place::VALUES), layer, id_of(info), amount, None));
}

extern "win64" fn change_by(actor: usize, layer: u32, info: usize, amount: f32, by: usize) {
    with(|it| it.stage.change(it.index(actor), layer, id_of(info), amount, it.find(by)));
}

extern "win64" fn restore(owner: usize, info: usize, amount: f32) {
    with(|it| it.stage.restore(it.index(owner - place::VALUES), id_of(info), amount));
}

extern "win64" fn hurt(actor: usize, damage: f32, by: usize) -> bool {
    with(|it| {
        theirs::look(it);
        it.stage.take_health(it.index(actor), damage, it.find(by));
        it.set_states();
    });
    false
}

// The list of effects. The game puts them into it on its main thread, and here at once.

extern "win64" fn add_at_once(_: usize, target: &u32, effect: usize) {
    change_list(at::ADD, *target, effect);
}

extern "win64" fn remove_soon(_: usize, target: &u32, effect: usize) {
    let waits = with(|it| {
        if let Some(removed) = &mut it.removed {
            // The original tells a second time that the effect is gone if something else ends it while it ends.
            if !removed.contains(&(*target, effect)) {
                removed.push((*target, effect));
            }
        }
        it.removed.is_some()
    });
    if !waits {
        change_list(at::REMOVE, *target, effect);
    }
}

/// Lets something happen that goes through a list and takes effects out of it, which the main thread does afterwards.
fn remove_later<R>(action: impl FnOnce() -> R) -> R {
    if with(|it| it.removed.is_some()) {
        return action();
    }
    with(|it| it.removed = Some(Vec::new()));
    let result = action();
    for (target, effect) in with(|it| it.removed.take()).unwrap_or_default() {
        // What one of them does as it ends can have taken another one out already.
        let list = with(|it| it.lists[target as usize - 1]);
        // SAFETY: a list of effects.
        if unsafe { GameForm { address: list }.array::<usize>(0) }.contains(&effect) {
            change_list(at::REMOVE, target, effect);
        }
    }
    result
}

/// Ends the effects of an archetype, as the function of the original does that only looks for the list. The original
/// would leave effects out here, as it is not on the thread where it can take them out of the list later.
unsafe extern "win64" fn end_archetype(target: usize, archetype: u32, caster: usize) {
    const LIST: usize = 0x38;
    const FOR_EACH: usize = 0x1_40c7_0b70;
    // SAFETY: the signatures of the original, and what it looks for in the order that it reads it.
    unsafe {
        let list: usize = read(read::<usize>(target) + LIST);
        let list = mem::transmute::<usize, unsafe extern "win64" fn(usize) -> usize>(list)(target);
        if list != 0 {
            let wanted = (&raw const caster, &raw const archetype, target);
            let wanted = [wanted.0.expose_provenance(), wanted.1.expose_provenance(), wanted.2];
            let for_each = mem::transmute::<usize, unsafe extern "win64" fn(usize, &[usize; 3]) -> u32>(FOR_EACH);
            remove_later(|| for_each(list, &wanted));
        }
    }
}

fn change_list(function: usize, target: u32, effect: usize) {
    let actor = actor_of(target);
    // SAFETY: both take the target and a smart pointer to the effect.
    unsafe {
        let change = mem::transmute::<usize, unsafe extern "win64" fn(usize, &usize)>(function);
        change(actor + place::TARGET, &effect);
    }
    release(actor);
}

/// Whom a handle is for, who then has to be [released](release). Here it is their place in the list, counted from 1.
fn actor_of(handle: u32) -> usize {
    let mut actor = 0;
    find_by_handle(&handle, &mut actor);
    actor
}

pub extern "win64" fn find_by_handle(handle: &u32, to: &mut usize) -> bool {
    let actor = with(|it| (*handle as usize).checked_sub(1).map_or(0, |who| it.people[who]));
    if actor != 0 {
        // SAFETY: the actor is one of the people.
        unsafe { write(actor + place::COUNT, read::<u32>(actor + place::COUNT) + 1) };
    }
    release(mem::replace(to, actor));
    actor != 0
}

extern "win64" fn make_handle(to: &mut u32, actor: usize) -> *const u32 {
    *to = with(|it| it.find(actor).map_or(0, |who| who as u32 + 1));
    to
}

extern "win64" fn handle_of(actor: usize, to: &mut u32) -> *const u32 {
    make_handle(to, actor)
}

/// Gives an object a table of functions of its own, which has some others. What describes the class is in front of the
/// first function, and counts among the `N`.
///
/// # Safety
///
/// The object must have a table of at least this length, and the functions the right signatures.
pub unsafe fn change_table<const N: usize>(object: usize, functions: &[(usize, *const c_void)]) {
    // SAFETY: the caller vouches for it.
    unsafe {
        let mut table: [*const c_void; N] = read(read::<usize>(object) - 8);
        for &(place, function) in functions {
            table[place / 8 + 1] = function;
        }
        write(object, Box::leak(Box::new(table)).as_ptr().add(1));
    }
}

/// Stands in for `CastSpellImmediate` of the casters, which the game calls to cast something else beside an effect.
pub extern "win64" fn cast(caster: usize, magic: usize, _: bool, target: usize) {
    const ACTOR: usize = 0xb8;
    send(|it| {
        // SAFETY: a caster, which has its actor there.
        let caster = it.index(unsafe { read(caster + ACTOR) });
        Did::Cast { caster, spell: id_of(magic), target: it.index(target) }
    });
}

/// Whether the game takes for granted that an effect with this archetype has a value.
pub fn needs_value(archetype: Archetype) -> bool {
    Nature::of(archetype).traits.contains(Traits::CHANGES_VALUE)
        || matches!(archetype, Archetype::Damage | Archetype::Immunity | Archetype::Darkness)
}

/// Cuts effects off from everything around them.
pub fn prepare(game: &mut Game) {
    const FUNCTIONS: [(usize, *const c_void); 51] = [
        (0x1_401b_2e10, name as *const c_void),
        (0x1_4002_3740, find_by_handle as *const c_void),
        (0x1_4002_3870, find_by_handle as *const c_void),
        (0x1_4000_ac90, find_by_handle as *const c_void),
        (0x1_4002_29c0, make_handle as *const c_void),
        (0x1_4000_a8a0, make_handle as *const c_void),
        (0x1_40d8_9690, handle_of as *const c_void),
        (0x1_40d7_3f50, is_ghost as *const c_void),
        (0x1_40c5_0830, sounds as *const c_void),
        (0x1_40c5_0990, shows as *const c_void),
        (0x1_40c4_e610, nothing as *const c_void),
        (0x1_4040_5e50, model as *const c_void),
        // Whether the models of magic are still being loaded.
        // Keeps an effect that is gone for a while.
        (0x1_40d5_c100, nothing as *const c_void),
        (0x1_40d0_9a20, save_number as *const c_void),
        (0x1_40d0_9aa0, save_form as *const c_void),
        (0x1_40d0_6bc0, load_number as *const c_void),
        (0x1_40d0_64c0, loaded as *const c_void),
        // What a save knows of forms that change.
        (0x1_40cd_df70, nothing as *const c_void),
        (0x1_40cd_d160, nothing as *const c_void),
        (0x1_4010_e850, keep_form as *const c_void),
        (0x1_40d1_dc90, time_scale as *const c_void),
        (0x1_4015_2c90, form_by_number as *const c_void),
        (0x1_40d5_c370, displace_at_once as *const c_void),
        // The model of a cell, which has no parts here.
        (0x1_403b_30f0, empty_model as *const c_void),
        (0x1_406a_1f70, skill as *const c_void),
        (0x1_4007_8320, nothing as *const c_void),
        (0x1_403f_b100, wears as *const c_void),
        (0x1_40e1_3750, is_casting as *const c_void),
        (0x1_40e1_3a10, uses_both_hands as *const c_void),
        (0x1_40d7_9e90, level as *const c_void),
        (0x1_41b1_2c80, percent as *const c_void),
        (0x1_40ea_3ba0, is_god as *const c_void),
        (0x1_4072_af80, holds as *const c_void),
        (0x1_4056_0d00, perks as *const c_void),
        (0x1_40da_6400, lend_perk as *const c_void),
        (0x1_40da_6510, take_perk as *const c_void),
        (0x1_4043_6890, effect_received as *const c_void),
        (0x1_4043_4b60, effect_changed as *const c_void),
        (0x1_4043_8520, irradiated as *const c_void),
        (0x1_4043_6070, was_hit as *const c_void),
        (0x1_40d5_f700, attacked as *const c_void),
        (0x1_40df_7140, change_by as *const c_void),
        (0x1_40d7_9eb0, hurt as *const c_void),
        (0x1_40d5_ecb0, add_at_once as *const c_void),
        (0x1_40d5_ed80, remove_soon as *const c_void),
        (0x1_40c6_b820, end_archetype as *const c_void),
        // Messages for the player, and the end of some magic on their screen.
        (0x1_40c6_df40, nothing as *const c_void),
        (0x1_40eb_ae90, nothing as *const c_void),
        // What tells the player that they are addicted.
        (0x1_40e9_67f0, nothing as *const c_void),
        (0x1_4039_6840, nothing as *const c_void),
        (0x1_412b_e320, nothing as *const c_void),
    ];
    casters::prepare(game);
    theirs::prepare(game);
    for (address, function) in FUNCTIONS {
        // SAFETY: the stand-ins take the arguments of the originals that they look at. Tests of this program do not
        // need the originals.
        unsafe { game.replace(address, function) };
    }
    // SAFETY: a pointer to the menus, which count at 0x1e0 how many of them stop the time. The function has no
    // arguments and makes the list of default objects, which is a form, so that it cannot be made later.
    unsafe {
        *game.global::<usize>(at::MENUS) = zeros(0x400);
        game.function::<unsafe extern "win64" fn() -> usize>(at::DEFAULT_OBJECTS)();
    }
}

/// Lets the game make new forms again, which it cannot while [`begin`] has given it something that holds the forms.
pub fn let_forms_be_made(game: &Game) {
    // SAFETY: a pointer of the game.
    unsafe { *game.global::<usize>(at::FORMS) = 0 };
}

/// Tells the game which values are conditions of limbs, as it is told when it loads its records.
pub fn set_conditions(plugins: &Plugins, game: &Game) {
    const ADD: usize = 0x1_4069_f010;
    const ACTOR_VALUES: usize = 0x1_4006_b1f0;
    const COUNT: usize = 0x448;
    let built_in = game.actor_values().into_iter().map(|value| value.address);
    let all = built_in.chain(plugins.forms.actor_values.iter().map(|value| plugins.theirs(value)));
    // SAFETY: the signatures of the originals. The second gives the object with the list, which has no others yet, or
    // those of other plugins.
    unsafe {
        let values = game.function::<unsafe extern "win64" fn() -> usize>(ACTOR_VALUES)();
        write(values + COUNT, 0_u32);
        for value in all {
            game.function::<unsafe extern "win64" fn(usize)>(ADD)(value);
        }
    }
}

/// Tells the game how effects are called.
pub fn set_names(plugins: &Plugins) {
    let forms = &plugins.forms;
    let effects = forms.magic_effects.iter().map(|base| (base.id, plugins.theirs(base)));
    let magic =
        crate::magic(plugins).into_iter().map(|(id, _)| (id, crate::address(plugins, id))).chain(effects).collect();
    let name = |base: &Form<MagicEffect>| CString::new(base.data.title.clone().unwrap_or_default()).unwrap();
    let names = forms.magic_effects.iter().map(|base| (base.id, name(base))).collect();
    let values = forms.actor_values.iter().map(|value| (value.id, plugins.theirs(value))).collect();
    with(|it| (it.names, it.magic, it.values) = (names, magic, values));
}

/// Gives conditions the same numbers in the game and here: those of the effects of all magic, and those of the effects
/// themselves.
pub fn number_conditions(plugins: &Plugins) -> [HashMap<usize, usize>; 2] {
    let forms: &Forms = &plugins.forms;
    let [mut ours, mut theirs] = [const { Vec::new() }; 2];
    for base in forms.magic_effects.iter() {
        ours.push((&raw const base.data.conditions).expose_provenance());
        theirs.push(plugins.theirs(base) + place::BASE_CONDITIONS);
    }
    for (id, item) in crate::magic(plugins) {
        // SAFETY: all magic has a list of pointers to effects there.
        let effects: Vec<usize> =
            unsafe { GameForm { address: crate::address(plugins, id) }.array(place::EFFECTS_OF_MAGIC) };
        for (effect, original) in item.effects.iter().zip(effects) {
            ours.push((&raw const effect.applied.conditions).expose_provenance());
            theirs.push(original + place::CONDITIONS);
        }
    }
    [ours, theirs].map(|list| list.into_iter().zip(0..).collect())
}

/// Gives effects what the game does not find yet when the test lets it read them: their perks, and the mark that they
/// have scripts, which the test leaves out.
pub fn finish_effects(plugins: &Plugins, game: &Game) {
    /// The effect that counts the uses of drugs, which each set of plugins has anew.
    const COUNTS_USES: (FormId, usize) = (FormId(0x14b), 0x1_458d_04b0);
    const HAS_SCRIPTS: u32 = 1 << 22;
    const PERK: usize = 0x158;
    let counts_uses = plugins.forms.magic_effects.get(COUNTS_USES.0).expect("an effect of the game");
    // SAFETY: a pointer to an effect.
    unsafe { *game.global::<usize>(COUNTS_USES.1) = plugins.theirs(counts_uses) };
    for base in plugins.forms.magic_effects.iter() {
        let original = plugins.theirs(base);
        let perk = base.data.perk.and_then(|perk| plugins.forms.get(perk));
        // SAFETY: the flags of a form, and a pointer to a perk.
        unsafe {
            if let Some(perk) = perk {
                write(original + PERK, plugins.theirs(perk));
            }
            if !base.scripts.attached.is_empty() {
                write(original + place::FLAGS, read::<u32>(original + place::FLAGS) | HAS_SCRIPTS);
            }
        }
    }
}

/// The same actor in more memory, as the player has more parts than others.
fn with_room_for_player(actor: usize) -> usize {
    const ACTOR: usize = 0x490;
    const PLAYER: usize = 0xe10;
    let player = zeros(PLAYER);
    // SAFETY: an actor has this size. None of its parts points to another one of them.
    unsafe { ptr::copy_nonoverlapping(actor as *const u8, player as *mut u8, ACTOR) };
    player
}

/// An actor of the game whose values and effects are the test's.
pub fn actor(game: &Game, id: FormId) -> usize {
    let GameForm { address: actor } = game.create_form(Tag(*b"ACHR")).expect("an actor");
    let actor = with_room_for_player(actor);
    // SAFETY: the places of an actor's parts, and the tables have at least these sizes.
    unsafe {
        change_table::<0x151>(
            actor,
            &[
                (0x600, is_dead as *const c_void),
                (0x7a0, can_attack as *const c_void),
                (0x7f0, is_fighting as *const c_void),
                (0x840, learn as *const c_void),
            ],
        );
        change_table::<0x151>(actor, &casters::OF_ACTOR);
        change_table::<0x151>(actor, &theirs::OF_ACTOR);
        casters::make(game, actor);
        change_table::<14>(
            actor + place::TARGET,
            &[
                (0x20, is_invulnerable as *const c_void),
                (0x30, is_near as *const c_void),
                (0x38, list as *const c_void),
                (0x48, added as *const c_void),
                (0x50, removed as *const c_void),
                (0x58, turned as *const c_void),
            ],
        );
        change_table::<14>(actor + place::TARGET, &theirs::OF_TARGET);
        change_table::<12>(
            actor + place::VALUES,
            &[
                (0x8, value as *const c_void),
                (0x10, permanent_value as *const c_void),
                (0x30, change as *const c_void),
                (0x38, theirs::modifier as *const c_void),
                (0x40, restore as *const c_void),
                (0x50, is_player as *const c_void),
            ],
        );
        write(actor + place::ID, id.0);
        // The game must never think that nobody needs them any more.
        write(actor + place::COUNT, read::<u32>(actor + place::COUNT) + 0x100);
        let process = zeros(0x200);
        // Not near enough to show anything when they absorb magic.
        write(process + 0xdf, 2_u8);
        write(actor + place::PROCESS, process);
    }
    actor
}

/// Begins with new people, who all have no effects.
pub fn begin(game: &Game, stage: &Stage, people: &[usize], bases: &[usize]) {
    pause(game, false);
    const IN_WATER: u32 = 1 << 18;
    with(|it| {
        let lists = people.iter().map(|_| zeros(0x40)).collect();
        (it.stage, it.people, it.lists) = (stage.clone(), people.to_vec(), lists);
        it.numbers = FormNumbers::default();
    });
    // SAFETY: the places of an actor's parts, and pointers to the player.
    unsafe {
        for ((&actor, person), &base) in people.iter().zip(&stage.people).zip(bases) {
            for (axis, value) in person.position.iter().enumerate() {
                write(actor + place::POSITION + 4 * axis, *value);
            }
            write(actor + place::BASE, base);
            write(actor + place::CELL, actor);
            write(actor + place::BITS, if person.is_in_water { IN_WATER } else { 0 });
        }
        theirs::begin(game, people, stage);
        for player in at::PLAYER {
            *game.global::<usize>(player) = stage.player.map_or(0, |player| people[player]);
        }
        // Making people took it away.
        *game.global::<usize>(at::FORMS) = zeros(0x1020);
        *game.global::<u32>(at::INTERVAL_IS_KNOWN) = 0;
    }
    with(Theirs::set_states);
}

/// Changes what the stand-ins answer from, and gives what they wrote down since the last time.
pub fn take_log(change: impl FnOnce(&mut Stage)) -> Vec<Did> {
    with(|it| {
        theirs::look(it);
        change(&mut it.stage);
        it.set_states();
        mem::take(&mut it.stage.did)
    })
}

/// The bodies of people and what is around them now.
pub fn surroundings() -> (Vec<Body>, Around) {
    with(|it| {
        theirs::look(it);
        (it.stage.people.iter().map(|person| person.body.clone()).collect(), it.stage.around.clone())
    })
}

/// What was added to the values of each of the people.
pub fn values() -> Vec<HashMap<FormId, [f32; 3]>> {
    with(|it| it.stage.people.iter().map(|person| person.values.clone()).collect())
}

/// Lets menus stop the time, or not.
pub fn pause(game: &Game, is_paused: bool) {
    // SAFETY: the memory that `prepare` put there.
    unsafe { write(*game.global::<usize>(at::MENUS) + 0x1e0, u32::from(is_paused)) };
}

/// What a collector counts: to how many effects somebody was immune, of how many that count.
#[repr(C)]
#[derive(Default)]
struct Collector {
    about: [usize; 3],
    immune: u16,
    counted: u16,
}

/// `MagicTarget::AddTargetData`.
#[repr(C)]
struct AddTarget<'a> {
    caster: usize,
    magic: usize,
    effect: usize,
    object: usize,
    callback: &'a Callback,
    collector: &'a mut Collector,
    position: [f32; 3],
    magnitude: f32,
    hand: u32,
    is_from_afar: bool,
    with_both_hands: bool,
}

/// What the game calls for an effect that it has just made, before it adjusts it.
#[repr(C)]
struct Callback {
    functions: *const [*const c_void; 2],
    cast: Cast,
    room: Option<Vec3>,
}

const FUNCTIONS_OF_CALLBACK: [*const c_void; 2] = [nothing as *const c_void, take_cast as *const c_void];

/// Does what the callback of a caster does, which the tests of casters compare.
unsafe extern "win64" fn take_cast(callback: &Callback, effect: usize) {
    const BOTH_HANDS: u32 = 1 << 12;
    const MAGNITUDE: usize = 0x80;
    const MARKS: usize = 0x84;
    const SET_PLACE: usize = 0x50;
    // SAFETY: the places of an effect, and the signatures of the original.
    unsafe {
        let marks = read::<u32>(effect + MARKS) & !BOTH_HANDS;
        write(effect + MARKS, marks | if callback.cast.with_both_hands { BOTH_HANDS } else { 0 });
        if let Some(magnitude) = callback.cast.magnitude {
            write(effect + MAGNITUDE, magnitude);
        }
        if callback.cast.is_loaded {
            mem::transmute::<usize, unsafe extern "win64" fn(usize, bool)>(at::SET_LOADED)(effect, true);
        }
        let adjust = mem::transmute::<usize, unsafe extern "win64" fn(usize, f32, bool)>(at::ADJUST);
        adjust(effect, callback.cast.strength, callback.cast.only_hostile);
        if let Some(strength) = callback.cast.both_hands_strength {
            adjust(effect, strength, false);
        }
        if let Some(room) = callback.room {
            let set_place: usize = read(read::<usize>(effect) + SET_PLACE);
            mem::transmute::<usize, unsafe extern "win64" fn(usize, &[f32; 3])>(set_place)(effect, &room.to_array());
        }
    }
}

/// Lets the game hit one of its people with an effect. Gives whether that did something, and whether they are immune.
pub fn hit(
    plugins: &Plugins,
    people: &[usize],
    target: usize,
    hit: &Hit,
    caster: Option<usize>,
) -> (bool, Option<bool>) {
    let target = people[target] + place::TARGET;
    let magic = crate::address(plugins, hit.magic);
    // SAFETY: all magic has a list of pointers to effects there.
    let effects: Vec<usize> = unsafe { GameForm { address: magic }.array(place::EFFECTS_OF_MAGIC) };
    let effect = effects[hit.place];
    let mut collector = Collector::default();
    // SAFETY: an effect of some magic, which has its magnitude first.
    let recorded = unsafe { magnitude_of(effect) };
    let data = AddTarget {
        caster: caster.map_or(0, |caster| people[caster]),
        magic,
        effect,
        object: hit.object.map_or(0, |object| crate::address(plugins, object)),
        callback: &Callback { functions: &FUNCTIONS_OF_CALLBACK, cast: hit.cast, room: hit.room },
        collector: &mut collector,
        position: [0.0; 3],
        magnitude: hit.cast.magnitude.unwrap_or(recorded),
        hand: hit.hand.map_or(4, |hand| hand as u32),
        is_from_afar: hit.is_from_afar,
        with_both_hands: hit.cast.with_both_hands,
    };
    // SAFETY: one of the people.
    let is_hit = unsafe { add_target(target, data) };
    let is_immune = (collector.counted != 0).then_some(collector.immune != 0);
    (is_hit, is_immune)
}

/// Lets magic hit one of the people.
unsafe fn add_target(target: usize, mut data: AddTarget<'_>) -> bool {
    /// The function of the class for everything but people.
    const ADD_TO_THING: usize = 0x1_40c7_83f0;
    let is_thing = with(|it| it.stage.people[it.index(target - place::TARGET)].is_thing);
    // SAFETY: the signature of `MagicTarget::AddTarget`, the first one after the destructor.
    unsafe {
        let add: usize = if is_thing { ADD_TO_THING } else { read(read::<usize>(target) + 8) };
        let add = mem::transmute::<usize, unsafe extern "win64" fn(usize, &mut AddTarget<'_>) -> bool>(add);
        // Time goes by for all effects on a thing as soon as it is hit.
        if is_thing { remove_later(|| add(target, &mut data)) } else { add(target, &mut data) }
    }
}

/// How strong an effect of some magic is, as the game says it.
unsafe fn magnitude_of(effect: usize) -> f32 {
    const MAGNITUDE: usize = 0x1_4006_d1d0;
    // SAFETY: the signature of `EffectItem::GetMagnitude`, and the caller vouches for the effect.
    unsafe { mem::transmute::<usize, unsafe extern "win64" fn(usize) -> f32>(MAGNITUDE)(effect) }
}

/// Lets time go by for one of the game's people.
pub fn update(people: &[usize], who: usize, seconds: f32) {
    // SAFETY: the signature of `MagicTarget::UpdateTarget`.
    remove_later(|| unsafe {
        let update = mem::transmute::<usize, unsafe extern "win64" fn(usize, f32)>(at::UPDATE);
        update(people[who] + place::TARGET, seconds);
    });
}

/// Something that ends effects or asks about them. People and effects are places in their lists.
#[derive(Clone, Copy, Debug)]
pub enum Ask {
    /// All of this object.
    EndObject {
        object: FormId,
        now: bool,
    },
    /// Those of some magic that fit.
    EndChosen(Chosen),
    /// The first one of some magic that is like this effect of theirs.
    EndFirst {
        magic: FormId,
        caster: Option<usize>,
        like: usize,
    },
    EndPlace {
        magic: FormId,
        place: usize,
        caster: Option<usize>,
        only_first: bool,
    },
    EndKind(SpellKind),
    EndEffect {
        effect: FormId,
        caster: Option<usize>,
    },
    EndArchetype {
        archetype: Archetype,
        caster: Option<usize>,
    },
    EndAll {
        is_gone: bool,
    },
    EndSpells {
        now: bool,
    },
    HasMagic(FormId),
    HasKind(SpellKind),
    HasEffect(FormId),
    /// Gives the number of the magic.
    WithKeyword(FormId),
    IsLosingHealth,
    IsGettingRadiation,
    /// How often, as the bits of a float.
    Uses(FormId),
    IsAddicted(FormId),
    /// Gives the place of the effect in the list, counted from 1.
    OfArchetype {
        archetype: Archetype,
        also_inactive: bool,
    },
    Conditions,
    Displace {
        magic: FormId,
        by: FormId,
    },
    Resist {
        value: FormId,
    },
    StartNow(FormId),
    Risk(FormId),
}

/// Lets the game do this to one of the people, and gives its answer.
pub fn ask(plugins: &Plugins, people: &[usize], who: usize, caster: Option<usize>, ask: Ask) -> u32 {
    type One = unsafe extern "win64" fn(usize, usize) -> usize;
    type Two = unsafe extern "win64" fn(usize, usize, usize) -> usize;
    let target = people[who] + place::TARGET;
    let magic = |id: FormId| crate::address(plugins, id);
    let effects = |id: FormId| -> Vec<usize> {
        // SAFETY: all magic has a list of pointers to effects there.
        unsafe { GameForm { address: magic(id) }.array(place::EFFECTS_OF_MAGIC) }
    };
    let person = |who: Option<usize>| who.map_or(0, |who| people[who]);
    let handle = |who: Option<usize>| who.map_or(0, |who| who as u32 + 1);
    let base = |id: FormId| plugins.theirs(plugins.forms.magic_effects.get(id).expect("an effect"));
    // What has only 32 or 8 bits of an answer leaves the others as they were.
    let is_true = |answer: usize| u32::from(answer as u8 != 0);
    // SAFETY: the signatures of the originals, which get people and forms of the game.
    unsafe {
        let one = |function: usize| mem::transmute::<usize, One>(function);
        let two = |function: usize| mem::transmute::<usize, Two>(function);
        let nothing = |_: usize| 0;
        match ask {
            Ask::EndObject { object, now } => nothing(two(0x1_40c6_b2c0)(target, magic(object), now.into())),
            Ask::EndChosen(chosen) => {
                type Dispel = unsafe extern "win64" fn(usize, usize, &u32, usize, usize, u32);
                let place = chosen.place.map_or(0, |place| effects(chosen.magic)[place]);
                let object = chosen.object.map_or(0, magic);
                let hand = chosen.hand.map_or(4, |hand| hand as u32);
                let dispel = mem::transmute::<usize, Dispel>(0x1_40c6_b370);
                dispel(target, magic(chosen.magic), &handle(caster), object, place, hand);
                0
            }
            Ask::EndFirst { magic: id, caster, like } => {
                type Dispel = unsafe extern "win64" fn(usize, usize, &u32, usize) -> bool;
                let list: Vec<usize> = GameForm { address: with(|it| it.lists[who]) }.array(0);
                mem::transmute::<usize, Dispel>(0x1_40c6_b4c0)(target, magic(id), &handle(caster), list[like]).into()
            }
            Ask::EndPlace { magic: id, place, caster, only_first } => {
                type Dispel = unsafe extern "win64" fn(usize, usize, usize, usize, bool);
                let dispel = mem::transmute::<usize, Dispel>(0x1_40c6_b580);
                dispel(target, effects(id)[place], magic(id), person(caster), only_first);
                0
            }
            Ask::EndKind(kind) => nothing(one(0x1_40c6_b5f0)(target, kind as usize)),
            Ask::EndEffect { effect, caster } => {
                nothing(remove_later(|| two(0x1_40c6_b6f0)(target, base(effect), person(caster))))
            }
            Ask::EndArchetype { archetype, caster } => {
                nothing(remove_later(|| two(0x1_40c6_b820)(target, archetype as usize, person(caster))))
            }
            Ask::EndAll { is_gone } => nothing(one(0x1_40c6_b880)(target, is_gone.into())),
            Ask::EndSpells { now } => nothing(one(0x1_40c6_b910)(target, now.into())),
            Ask::HasMagic(id) => is_true(one(0x1_40c6_b9b0)(target, magic(id))),
            Ask::HasKind(kind) => is_true(one(0x1_40c6_ba60)(target, kind as usize)),
            Ask::HasEffect(effect) => is_true(one(0x1_40c6_bd20)(target, base(effect))),
            Ask::WithKeyword(keyword) => {
                let keyword = plugins.theirs(plugins.forms.keywords.get(keyword).expect("a label"));
                let mut found = 0_usize;
                let has = two(0x1_40c6_bdd0)(target, keyword, (&raw mut found).expose_provenance());
                assert_eq!(is_true(has) != 0, found != 0);
                id_of(found).0
            }
            Ask::IsLosingHealth => is_true(one(0x1_40c6_bec0)(target, 0)),
            Ask::IsGettingRadiation => is_true(one(0x1_40c6_bf70)(target, 0)),
            Ask::Uses(id) => {
                mem::transmute::<usize, unsafe extern "win64" fn(usize, usize) -> f32>(0x1_40c6_c0c0)(target, magic(id))
                    .to_bits()
            }
            Ask::IsAddicted(id) => is_true(one(0x1_40c6_d090)(target, magic(id))),
            Ask::OfArchetype { archetype, also_inactive } => {
                let found = two(0x1_40c6_d1f0)(target, archetype as usize, also_inactive.into());
                let list: Vec<usize> = GameForm { address: with(|it| it.lists[who]) }.array(0);
                list.iter().position(|&effect| effect == found).map_or(0, |place| place as u32 + 1)
            }
            Ask::Conditions => nothing(one(0x1_40c6_cc90)(target, 0)),
            Ask::Displace { magic: id, by } => nothing(two(0x1_40c6_cff0)(target, magic(by), magic(id))),
            Ask::Resist { value } => {
                let value = plugins.theirs(plugins.forms.actor_values.get(value).expect("a value"));
                nothing(one(0x1_40c6_d380)(target, value))
            }
            Ask::StartNow(id) => nothing(one(0x1_40c6_c9c0)(target, magic(id))),
            Ask::Risk(id) => is_true(one(0x1_40c6_cd10)(target, magic(id))),
        }
    }
}

/// What the game saves of the effects of one of the people.
pub fn save(game: &Game, who: usize) -> Vec<u8> {
    const SAVE: usize = 0x1_40c6_add0;
    buffer::prepare(game);
    let mut saving = Saving::new();
    let list = with(|it| it.lists[who]);
    // SAFETY: the signature of `ActiveEffectList::Save`.
    unsafe { game.function::<unsafe extern "win64" fn(usize, &mut Saving)>(SAVE)(list, &mut saving) };
    saving.written().to_vec()
}

/// Lets the game load the effects of one of the people.
pub fn load(game: &Game, who: usize, saved: &[u8]) {
    const LOAD: usize = 0x1_40c6_ae50;
    const FINISH: usize = 0x1_40c6_aef0;
    /// Says that all forms are cleared, so that effects do not give anything back.
    const IS_CLEARING: usize = 0x100d;
    extern "win64" fn version(_: usize) -> u32 {
        LATEST.into()
    }
    let functions = [nothing as *const c_void, version as *const c_void];
    let mut loading = Loading::new(saved);
    // SAFETY: a buffer begins with its table of functions.
    unsafe { write((&raw mut loading).expose_provenance(), functions.as_ptr()) };
    let list = with(|it| {
        it.loaded = it.people[who];
        it.lists[who]
    });
    let before = with(|it| (it.stage.people.clone(), it.stage.around.clone()));
    // A disguise ends the one before as soon as the game has read it. When everything is loaded there is none.
    with(|it| it.stage.around.disguise = None);
    // SAFETY: the signatures of the functions of `ActiveEffectList`, a flag of what holds the forms, and a number.
    unsafe {
        let lights = *game.global::<i32>(theirs::LIGHT_COUNT);
        let is_clearing = *game.global::<usize>(at::FORMS) + IS_CLEARING;
        write(is_clearing, true);
        game.function::<unsafe extern "win64" fn(usize, &mut Loading<'_>)>(LOAD)(list, &mut loading);
        write(is_clearing, false);
        // Effects give back what they did as the list becomes empty. Ours has new people then, and everything else
        // comes from the save as well.
        with(|it| {
            theirs::look(it);
            it.stage.did.clear();
            (it.stage.people, it.stage.around) = before;
            it.set_states();
        });
        *game.global::<i32>(theirs::LIGHT_COUNT) = lights;
        assert_eq!(loading.position as usize, saved.len());
        theirs::blame_again(list);
        game.function::<unsafe extern "win64" fn(usize, &mut Loading<'_>)>(FINISH)(list, &mut loading);
    }
}

extern "win64" fn loaded(_: usize) -> usize {
    with(|it| it.loaded)
}

// How numbers of forms are written is compared elsewhere: see the tests of saves.

extern "win64" fn save_number(saving: usize, id: u32, _: u32) {
    const DATA: usize = 8;
    const POSITION: usize = 0x14;
    with(|it| {
        let mut writer = Writer::new(&mut it.numbers);
        writer.form(FormId(id));
        // SAFETY: the parts of a `Saving`, which has room for more than is written.
        unsafe {
            let position: u32 = read(saving + POSITION);
            write(
                read::<usize>(saving + DATA) + position as usize,
                writer.finish().first_chunk::<3>().copied().expect("three bytes"),
            );
            write(saving + POSITION, position + 3);
        }
    });
}

extern "win64" fn save_form(saving: usize, form: usize, _: u32) {
    save_number(saving, id_of(form).0, 0);
}

pub extern "win64" fn load_number(loading: &mut Loading<'_>, to: &mut u32) -> bool {
    const DATA: usize = 8;
    with(|it| {
        // SAFETY: the data of a `Loading`, which has three bytes here.
        let data: [u8; 3] = unsafe {
            read(read::<usize>(ptr::from_ref(loading).expose_provenance() + DATA) + loading.position as usize)
        };
        loading.position += 3;
        *to = Reader::new(&data, &it.numbers, LATEST).form().expect("a form").0;
        true
    })
}

extern "win64" fn keep_form(_: usize, form: usize) -> bool {
    with(|it| it.made.push(form));
    true
}

extern "win64" fn time_scale(_: usize) -> f32 {
    with(|it| it.time_scale)
}

/// Writes or reads something that names forms as saves do.
pub fn with_numbers<R>(action: impl FnOnce(&mut FormNumbers) -> R) -> R {
    with(|it| action(&mut it.numbers))
}

/// The kind, the casting and the delivery of magic that the game made.
pub fn kinds(id: FormId) -> [u32; 3] {
    const FUNCTIONS: [usize; 3] = [0x338, 0x348, 0x358];
    let magic = with(|it| *it.made.iter().rev().find(|&&form| id_of(form) == id).expect("something that was made"));
    // SAFETY: all magic has these functions.
    unsafe {
        let function = |place: usize| read::<usize>(read::<usize>(magic) + place);
        FUNCTIONS.map(|place| mem::transmute::<usize, unsafe extern "win64" fn(usize) -> u32>(function(place))(magic))
    }
}

/// How long a power of this kind has to rest.
pub fn rest_of(game: &Game, kind: SpellKind, time_scale: f32) -> f32 {
    const REST: usize = 0x1_40c7_3be0;
    /// The place of the function that gives the kind.
    const KIND: usize = 0x338 / 8;
    extern "win64" fn kind_of(magic: &(usize, u32)) -> u32 {
        magic.1
    }
    let functions = [kind_of as *const c_void; KIND + 1];
    with(|it| it.time_scale = time_scale);
    let magic = (functions.as_ptr().expose_provenance(), kind as u32);
    // SAFETY: the signature of `MagicUtilities::GetCooldownTimer`, which only asks for the kind.
    unsafe { game.function::<unsafe extern "win64" fn(&(usize, u32)) -> f32>(REST)(&magic) }
}

/// The powers that one of the people used.
pub fn used_powers(actor: usize) -> Vec<(FormId, f32)> {
    const FIRST: usize = 0x408;
    let mut powers = Vec::new();
    // SAFETY: a list of powers, each with its time and a pointer to the next.
    unsafe {
        let mut used: usize = read(actor + FIRST);
        while used != 0 {
            powers.push((id_of(read(used)), read(used + 8)));
            used = read(used + 0x10);
        }
    }
    powers
}

/// Finds people and magic by their numbers.
extern "win64" fn form_by_number(id: u32) -> usize {
    with(|it| {
        let person = it.stage.people.iter().position(|person| person.id.0 == id);
        person.map_or_else(|| it.magic.get(&FormId(id)).copied().unwrap_or(0), |who| it.people[who])
    })
}

/// Stands in for the queue of what the main thread does later.
unsafe extern "win64" fn displace_at_once(_: usize, person: &u32, drug: usize) {
    const ADDICTION: usize = 0x1b0;
    const DISPLACE: usize = 0x1_40c6_cff0;
    let actor = actor_of(*person);
    release(actor);
    // SAFETY: a drug, which has its addiction there, and the signature of the original.
    unsafe {
        let displace = mem::transmute::<usize, unsafe extern "win64" fn(usize, usize, usize)>(DISPLACE);
        displace(actor + place::TARGET, drug, read(drug + ADDICTION));
    }
}

/// An effect in a list of the game.
#[derive(Clone, Debug, PartialEq)]
pub struct Seen {
    pub magic: FormId,
    pub place: usize,
    pub caster: Option<usize>,
    pub target: usize,
    pub object: FormId,
    pub displaced_by: FormId,
    /// How long it has worked, how long it will, and how strong it is.
    pub numbers: [f32; 3],
    pub marks: u32,
    pub condition: i32,
    pub number: u16,
    pub hand: u32,
    /// The value that it changes, and by how much it did.
    pub value: Option<(FormId, f32)>,
    /// The place in the list of the next one in its row.
    pub next: Option<usize>,
    /// What only its kind remembers.
    pub memory: Vec<u32>,
}

/// The effects of one of the game's people.
pub fn effects(people: &[usize], who: usize, archetype_of: impl Fn(FormId, usize) -> Archetype) -> Vec<Seen> {
    let list = with(|it| it.lists[who]);
    // SAFETY: the places of an effect's parts, and the list begins with an array.
    unsafe {
        let effects: Vec<usize> = GameForm { address: list }.array(0);
        let see = |&effect: &usize| {
            let at = |place: usize| read::<usize>(effect + place);
            let magic = at(0x48);
            let all: Vec<usize> = GameForm { address: magic }.array(place::EFFECTS_OF_MAGIC);
            let number = all.iter().position(|&other| other == at(0x50)).expect("an effect of its magic");
            let archetype = archetype_of(id_of(magic), number);
            let caster = actor_of(read(effect + 0x38));
            release(caster);
            let target = at(0x58) - place::TARGET;
            let is_about_a_value = needs_value(archetype);
            let next = if archetype == Archetype::PeakValueModifier { at(0xa8) } else { 0 };
            Seen {
                magic: id_of(magic),
                place: number,
                caster: people.iter().position(|&person| person == caster),
                target: people.iter().position(|&person| person == target).expect("one of the people"),
                object: id_of(at(0x60)),
                displaced_by: id_of(at(0x70)),
                numbers: [0x78, 0x7c, 0x80].map(|place| read(effect + place)),
                marks: read(effect + 0x84),
                condition: read(effect + 0x88),
                number: read(effect + 0x8c),
                hand: read(effect + 0x90),
                value: is_about_a_value.then(|| (id_of(at(0x98)), read(effect + 0xa0))),
                next: effects.iter().position(|&other| other == next),
                memory: memory::theirs(effect, archetype),
            }
        };
        effects.iter().map(see).collect()
    }
}

/// A record of a person.
pub fn base(game: &Game, id: FormId) -> usize {
    let GameForm { address } = game.create_form(Tag(*b"NPC_")).expect("a person");
    // SAFETY: all forms have their number there.
    unsafe { write(address + place::ID, id.0) };
    address
}
