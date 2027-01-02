//! The people and things of the game for the tests of who is hit, and the functions that answer for everything else.

use std::{
    cell::{Cell, RefCell},
    ffi::c_void,
};

use f4_formats::plugin::Tag;
use f4_forms::perk::place::PerkPlace;
use f4_oracle::game::Game;
use glam::Vec3;

use super::{
    Address, Changes, call,
    people::{AGGRESSOR, SOURCE, TARGET, counted},
    read,
    stage::{BLAMED, stage},
    write, zeros,
};

/// Where forms have their number and type, and references their parts.
pub mod at {
    pub const ID: usize = 0x14;
    pub const TYPE: usize = 0x1a;
    pub const COUNT: usize = 0x28;
    pub const PLACE: usize = 0xd0;
    pub const BASE: usize = 0xe0;
    pub const LOADED: usize = 0xf0;
    pub const POSTURE: usize = 0x134;
    pub const PROCESS: usize = 0x300;
    pub const CONTROLLER: usize = 0x328;
    pub const RACE: usize = 0x418;
    pub const FLAGS: usize = 0x43c;
    pub const SEEN: usize = 0x484;
    /// The level of a process.
    pub const LEVEL: usize = 0xdf;
}

/// Everything of the game that one hit is about.
#[derive(Clone, Copy, Debug)]
pub struct Cast {
    /// The references by their number, and nothing for who is not there.
    pub objects: [Address; 5],
    pub actors: [Address; 5],
    pub hit: Address,
    pub body: Address,
    /// The race that others see, with the fists.
    pub race: Address,
    pub process: Address,
    pub controller: Address,
    pub capsule: Address,
    /// An object of a form of any type.
    pub base: Address,
    /// The form of the leveled list, or nothing.
    pub original: Address,
    /// The limbs that the explosion reached: a list of the game.
    pub limbs: Address,
}

/// What the stand-ins answer without a look at the stage.
#[derive(Clone, Copy, Debug, Default)]
pub struct Facts {
    pub is_explosion: bool,
    pub is_projectile: bool,
    pub is_in_shared_animation: bool,
    pub is_essential: bool,
    pub is_protected: bool,
    pub stays_seated: bool,
    pub is_in_power_armor: bool,
    pub can_lose_limbs_alive: bool,
    pub has_model: bool,
    pub has_skeleton: bool,
    pub is_silent: bool,
    pub is_greeting: bool,
    pub speed_factor: f32,
    pub rides_flying: bool,
    pub since_flinch: f32,
    pub heading: f32,
    pub starts_no_fights: [bool; 5],
    pub difficulty: i32,
}

thread_local! {
    static CAST: Cell<Option<Cast>> = const { Cell::new(None) };
    pub static FACTS: RefCell<Facts> = RefCell::default();
    static ACTION: Cell<Address> = const { Cell::new(0) };
    /// The 24 bones.
    static BONES: [Address; 24] = [(); 24].map(|()| zeros(0x200));
}

pub fn cast() -> Cast {
    CAST.get().expect("a cast")
}

pub fn set_cast(cast: Cast) {
    CAST.set(Some(cast));
}

fn fact<R>(question: impl FnOnce(&Facts) -> R) -> R {
    FACTS.with_borrow(question)
}

fn id(form: Address) -> u32 {
    read(form, at::ID)
}

/// Who an object is, or nothing.
fn who(object: Address) -> Option<u32> {
    (object != 0).then(|| id(object))
}

/// The bone with a number.
fn bone(number: Option<u32>) -> Address {
    number.map_or(0, |number| BONES.with(|bones| bones[number as usize]))
}

/// The word in a `BSFixedString`.
fn word(place: Address) -> String {
    // SAFETY: the game was loaded, as it calls this, and has one of its words there.
    let text = unsafe { std::mem::transmute::<usize, extern "win64" fn(Address) -> *const u8>(0x1_401b_2e10)(place) };
    if text.is_null() {
        return String::new();
    }
    // SAFETY: the words of the game end with a zero.
    unsafe { f4_oracle::game::text(text) }
}

// What actions are for, as the game has them among its default objects or by themselves.
const STAGGER: usize = 0x218;
const CRIPPLED: usize = 0x4d8;
const STUMBLE: usize = 0xa2_0000;
const LEGS: usize = 0xa1_0000;
const FLINCH: usize = 0xa3_0000;

mod answers {
    use super::*;

    pub extern "win64" fn nothing() -> usize {
        0
    }

    pub extern "win64" fn object_of(handle: &u32, place: &mut Address) {
        *place = cast().objects[*handle as usize];
        if *place != 0 {
            write(*place, at::COUNT, read::<u32>(*place, at::COUNT) + 1);
        }
    }

    pub extern "win64" fn handle_of(object: Address, place: &mut u32) -> &mut u32 {
        *place = id(object);
        place
    }

    pub extern "win64" fn remember(_: Address, hit: Address) {
        assert_eq!(hit, cast().hit);
        stage(|stage| stage.did("remember", &[]));
    }

    pub extern "win64" fn announce(hit: Address) {
        assert_eq!(hit, cast().hit);
        stage(|stage| stage.did("announce", &[]));
    }

    pub extern "win64" fn shares_animation(_: Address, handle: &u32) -> bool {
        assert_eq!(*handle, TARGET);
        fact(|facts| facts.is_in_shared_animation)
    }

    pub extern "win64" fn dead(_: Address, _: bool) -> bool {
        stage(|stage| stage.dead())
    }

    pub extern "win64" fn as_explosion(object: Address) -> Address {
        if fact(|facts| facts.is_explosion) { object } else { 0 }
    }

    pub extern "win64" fn as_projectile(object: Address) -> Address {
        if fact(|facts| facts.is_projectile) { object } else { 0 }
    }

    /// Who is to blame: a handle.
    pub extern "win64" fn cause(_: Address) -> Address {
        thread_local!(static CAUSE: Address = zeros(0x10));
        let cause = CAUSE.with(|&cause| cause);
        write(cause, 0, BLAMED);
        if cast().objects[BLAMED as usize] == 0 { 0 } else { cause }
    }

    pub extern "win64" fn yes() -> bool {
        true
    }

    pub extern "win64" fn heading(_: Address) -> f32 {
        fact(|facts| facts.heading)
    }

    pub extern "win64" fn show_part(actor: Address, _: Address) {
        assert_eq!(who(actor), Some(TARGET));
        stage(|stage| stage.did("show part", &[]));
    }

    pub extern "win64" fn lose_health(_: Address, amount: f32, by: Address) -> bool {
        stage(|stage| stage.lose(amount, who(by)))
    }

    pub extern "win64" fn dies_soon(_: Address) -> bool {
        stage(|stage| stage.dies_soon())
    }

    pub extern "win64" fn count_nuke(_: Address) {
        stage(|stage| stage.did("count nuke", &[]));
    }

    pub extern "win64" fn protected(_: Address, also_protected: bool) -> bool {
        fact(|facts| facts.is_essential || also_protected && facts.is_protected)
    }

    pub extern "win64" fn cast_critical(caster: Address, spell: Address, target: Address, _: Address) {
        assert_eq!(who(target), Some(TARGET));
        stage(|stage| stage.did(format!("critical {} by {}", id(spell), id(caster)), &[]));
    }

    pub extern "win64" fn current_item(actor: Address, place: Address, _: u32) -> Address {
        assert_eq!(who(actor), Some(AGGRESSOR));
        write(place, 0, [0_usize; 2]);
        place
    }

    pub extern "win64" fn enchantment(actor: Address, place: i32) -> Address {
        assert_eq!(who(actor), Some(TARGET), "the original asks the wrong one of the two");
        stage(|stage| stage.enchantment(place)).map_or(0, |link| super::super::loaded::form_of_number(link.id.0))
    }

    pub extern "win64" fn casting_source(_: Address, place: i32) -> i32 {
        place
    }

    pub extern "win64" fn recharge(actor: Address, _: Address, _: Address, magic: Address, source: i32) {
        assert_eq!(who(actor), Some(AGGRESSOR));
        stage(|stage| stage.did(format!("recharge {source} by {}", id(magic)), &[]));
    }

    pub extern "win64" fn limbs(_: Address, target: Address) -> Address {
        assert_eq!(who(target), Some(TARGET));
        cast().limbs
    }

    pub extern "win64" fn body(_: Address) -> Address {
        cast().body
    }

    pub extern "win64" fn has_keyword(_: Address, keyword: Address) -> bool {
        // The one for live dismemberment is set for the test.
        if keyword == NO_LIVE_DISMEMBER {
            !fact(|facts| facts.can_lose_limbs_alive)
        } else {
            fact(|facts| facts.stays_seated)
        }
    }

    pub extern "win64" fn set_limp(_: Address, falls: bool) {
        stage(|stage| stage.did(format!("limp {falls}"), &[]));
    }

    pub extern "win64" fn power_armor(_: Address) -> Address {
        if fact(|facts| facts.is_in_power_armor) { cast().race } else { 0 }
    }

    pub extern "win64" fn race(_: Address) -> Address {
        cast().race
    }

    pub extern "win64" fn difficulty() -> i32 {
        fact(|facts| facts.difficulty)
    }

    /// Stands in for `BGSEntryPoint::HandleEntryPoint`, whose last argument is the number.
    pub extern "win64" fn perks(place: u32, owner: Address, a: Address, b: Address, c: Address) -> bool {
        let Some(whose) = who(owner) else { return false };
        let others = PerkPlace::new(place as u8).unwrap().subjects.len() - 1;
        let arguments = [a, b, c];
        let forms = arguments[..others].iter().map(|&thing| read::<Address>(thing, 0)).filter(|&form| form != 0);
        let about: Vec<u32> = forms.map(id).collect();
        let number = stage(|stage| stage.perks(place as u8, whose, about, read(arguments[others], 0)));
        write(arguments[others], 0, number);
        true
    }

    pub extern "win64" fn lies(_: Address) -> bool {
        stage(|stage| stage.lies())
    }

    pub extern "win64" fn walks(_: Address) -> bool {
        stage(|stage| stage.walks())
    }

    /// How values are kept: this is the layer for losses.
    const LOSS: u32 = 2;

    pub extern "win64" fn change_value(actor: Address, layer: u32, value: Address, amount: f32, by: Address) {
        assert_eq!((who(actor), layer), (Some(TARGET), LOSS));
        stage(|stage| stage.change(id(value), amount, who(by)));
    }

    pub extern "win64" fn change_own_value(_: Address, layer: u32, value: Address, amount: f32) {
        assert_eq!(layer, LOSS);
        stage(|stage| stage.change(id(value), amount, None));
    }

    pub extern "win64" fn value(_: Address, value: Address) -> f32 {
        stage(|stage| stage.value_of(id(value)))
    }

    pub extern "win64" fn full_value(_: Address, _: Address) -> f32 {
        stage(|stage| stage.full_health_of())
    }

    pub extern "win64" fn restore(_: Address, value: Address, amount: f32) {
        assert_eq!(value, COST);
        stage(|stage| stage.did("restore", &[amount]));
    }

    /// Something that only has to be passed on.
    pub const COST: usize = 0xa4_0000;

    pub extern "win64" fn cost_of_attacks(_: Address) -> usize {
        COST
    }

    pub extern "win64" fn cripple(_: Address, part: Address) {
        const KIND: usize = 0x115;
        stage(|stage| stage.did(format!("cripple {}", read::<u8>(part, KIND)), &[]));
    }

    pub extern "win64" fn begin_action(to: Address, _: u32, actor: Address, action: Address) -> Address {
        assert_eq!(who(actor), Some(TARGET));
        ACTION.set(action);
        to
    }

    pub extern "win64" fn do_action(_: Address) -> bool {
        assert_eq!(ACTION.get(), LEGS);
        stage(|stage| stage.did("legs", &[]));
        true
    }

    pub extern "win64" fn default_objects() -> *const usize {
        static ACTIONS: [usize; 0x100] = {
            let mut all = [0; 0x100];
            let mut index = 0;
            while index < all.len() {
                all[index] = index * 8;
                index += 1;
            }
            all
        };
        ACTIONS.as_ptr()
    }

    pub extern "win64" fn model(actor: Address) -> Address {
        if who(actor) == Some(TARGET) && !fact(|facts| facts.has_model) { 0 } else { actor }
    }

    pub extern "win64" fn model_of_others(_: Address, _: bool) -> Address {
        if fact(|facts| facts.has_skeleton) { bone(Some(0)) } else { 0 }
    }

    pub extern "win64" fn original_base(_: Address) -> Address {
        cast().original
    }

    pub extern "win64" fn killable(_: Address, by: Address) -> bool {
        stage(|stage| stage.killable(who(by)))
    }

    pub extern "win64" fn speed(_: Address) -> f32 {
        fact(|facts| facts.speed_factor)
    }

    pub extern "win64" fn push_later(_: Address, _: Address) {
        stage(|stage| stage.did("push body true", &[]));
    }

    pub extern "win64" fn push_now(actor: Address, _: Address, is_ranged: bool) {
        assert_eq!((who(actor), is_ranged), (Some(AGGRESSOR), false));
        stage(|stage| stage.did("push body false", &[]));
    }

    pub extern "win64" fn is_silent(_: Address) -> bool {
        fact(|facts| facts.is_silent)
    }

    pub extern "win64" fn talks(_: Address) -> bool {
        stage(|stage| stage.talks())
    }

    pub extern "win64" fn greets(_: Address) -> bool {
        fact(|facts| facts.is_greeting)
    }

    pub extern "win64" fn is_out(_: Address) -> bool {
        stage(|stage| stage.out())
    }

    pub extern "win64" fn recoil(actor: Address, is_large: bool) {
        stage(|stage| stage.did(format!("recoil {} {is_large}", id(actor)), &[]));
    }

    pub extern "win64" fn stagger(_: Address, strength: u32, action: Address, hit: Address) {
        assert_eq!(hit, cast().hit);
        let what = match action {
            STAGGER => "stagger",
            STUMBLE => "stumble",
            CRIPPLED => "stagger crippled",
            _ => unreachable!("an unknown action"),
        };
        stage(|stage| stage.did(what, &[strength as f32]));
    }

    pub extern "win64" fn break_limbs(_: Address, hit: Address, with: Address, cause: i32) {
        const MARKS: usize = 0xc4;
        const LIMB: usize = 0xd0;
        let what = if hit == cast().hit {
            format!("break {cause}")
        } else {
            format!("break {cause} limb {} {}", read::<i32>(hit, LIMB), read::<u32>(hit, MARKS))
        };
        // Shots name the weapon in place of their source, also if they explode.
        const SHOT: i32 = 1;
        const EXPLOSION: i32 = 0;
        const WEAPON: usize = 0x58;
        let (form, weapon): (Address, Address) = (read(with, 0), read(cast().hit, WEAPON));
        let source = cast().objects[SOURCE as usize];
        if source == 0 || cause == SHOT {
            assert_eq!(form, weapon);
        } else {
            let of_source = form == read::<Address>(source, at::BASE) || form == cast().original;
            assert!(of_source || cause == EXPLOSION && form == weapon);
        }
        stage(|stage| stage.did(what, &[]));
    }

    pub extern "win64" fn has_lost(_: Address, condition: Address) -> bool {
        stage(|stage| stage.lost(id(condition)))
    }

    pub extern "win64" fn block(_: Address) {
        stage(|stage| stage.did("block", &[]));
    }

    pub extern "win64" fn say(_: Address, _: Address, to: Address, _: u32, topic: u32) -> bool {
        let what = match topic {
            0x21 => "blocked",
            0x1c => "hit",
            _ => unreachable!("an unknown topic"),
        };
        stage(|stage| stage.did(format!("say {what} to {:?}", who(to)), &[]));
        true
    }

    /// The model of an actor is the actor here.
    pub extern "win64" fn show_pain(_: Address, strength: f32, from: Address) -> Address {
        stage(|stage| stage.did(format!("pain from {:?}", who(from)), &[strength]));
        0
    }

    pub extern "win64" fn shake(kind: u32, strength: f32, seconds: f32) {
        stage(|stage| stage.did(format!("shake {kind}"), &[strength, seconds]));
    }

    pub extern "win64" fn capsule(_: Address) -> Address {
        cast().capsule
    }

    pub extern "win64" fn push_back(_: Address, velocity: &[f32; 3], seconds: f32) {
        let [x, y, z] = *velocity;
        stage(|stage| stage.did("push back", &[x, y, z, seconds]));
    }

    pub extern "win64" fn since_flinch(_: Address) -> f32 {
        fact(|facts| facts.since_flinch)
    }

    pub extern "win64" fn nearest_bone(_: Address, sphere: &[f32; 4]) -> Address {
        // Only the place that the test gives is known, in units of physics.
        let place = Vec3::from_array(read(cast().hit, 0));
        let expected = place * SCALE;
        assert!(Vec3::from_slice(sphere).distance(expected) < 1e-3, "{sphere:?} {expected:?}");
        bone(stage(|stage| stage.nearest_bone(place)))
    }

    pub extern "win64" fn bone_of_name(_: Address, name: Address) -> Address {
        bone(stage(|stage| stage.bone_of(&word(name))))
    }

    pub extern "win64" fn action_of_flinching() -> usize {
        FLINCH
    }

    pub extern "win64" fn perform(_: Address, action: Address) -> bool {
        assert_eq!(action, FLINCH);
        stage(|stage| stage.did("flinch", &[]));
        true
    }

    /// The names of `staggerDirection` and `hitReactionDir`, and where the first was written.
    const DIRECTION: usize = 0x1_458d_5188;
    const QUARTER: usize = 0x1_458d_5308;
    thread_local!(static TURN: Cell<f32> = const { Cell::new(0.0) });

    pub extern "win64" fn set_number(_: Address, name: Address, value: f32) -> bool {
        if name == DIRECTION {
            TURN.set(value);
            return true;
        }
        // Without a name, no graph has such a variable.
        let name = word(name).to_lowercase();
        if !name.is_empty() {
            stage(|stage| stage.did(format!("bend {name}"), &[value]));
        }
        true
    }

    pub extern "win64" fn set_integer(_: Address, name: Address, value: i32) -> bool {
        assert_eq!(name, QUARTER);
        stage(|stage| stage.did(format!("direction {value}"), &[TURN.get()]));
        true
    }

    pub extern "win64" fn hold_flinches(_: Address, seconds: f32) {
        stage(|stage| stage.did("hold", &[seconds]));
    }

    pub extern "win64" fn bleed(_: Address, damage: f32, hit: Address) {
        const HEALTH: usize = 0x90;
        assert_eq!((hit, damage.to_bits()), (cast().hit, read(hit, HEALTH)));
        stage(|stage| stage.did("bleed", &[]));
    }

    pub extern "win64" fn stain(actor: Address, _: f32, _: Address, target: Address) {
        assert_eq!((who(actor), who(target)), (Some(AGGRESSOR), Some(TARGET)));
        stage(|stage| stage.did("stain", &[]));
    }

    pub extern "win64" fn apply_effect(actor: Address, spell: Address, target: Address) {
        assert_eq!((who(actor), who(target)), (Some(AGGRESSOR), Some(TARGET)));
        stage(|stage| stage.did(format!("effect {}", id(spell)), &[]));
    }

    pub extern "win64" fn rides_flying(_: Address) -> bool {
        fact(|facts| facts.rides_flying)
    }

    pub extern "win64" fn throw(_: Address, _: Address, from: &[f32; 3], force: f32) {
        let [x, y, z] = *from;
        stage(|stage| stage.did("throw", &[x, y, z, force]));
    }

    /// Each actor has a process of its own, which knows whose it is.
    pub extern "win64" fn starts_no_fights(process: Address) -> bool {
        fact(|facts| facts.starts_no_fights[read::<u32>(process, 0) as usize])
    }

    pub extern "win64" fn attacked(actor: Address, by: Address, weapon: Address) {
        const WEAPON: usize = 0x58;
        assert_eq!(weapon, cast().hit + WEAPON);
        if stage(|stage| stage.attacked(who(by))) {
            write(actor, at::CONTROLLER, cast().controller);
        }
    }

    pub extern "win64" fn note_damage(_: Address, by: Address, damage: f32) {
        stage(|stage| stage.did(format!("note damage by {:?}", who(by)), &[damage]));
    }
}

/// How many units of physics a game unit has.
const SCALE: f32 = 0.014_287_5;
/// A keyword that nobody looks into.
const NO_LIVE_DISMEMBER: usize = 0xa5_0000;

/// What the game asks here instead of itself.
const ANSWERED: [(usize, *const c_void); 76] = [
    (0x1_4002_3870, answers::object_of as *const c_void),
    (0x1_4000_ac90, answers::object_of as *const c_void),
    (0x1_4041_1410, answers::handle_of as *const c_void),
    (0x1_40e7_8970, answers::nothing as *const c_void), // forgets the last hit
    (0x1_40e7_88b0, answers::remember as *const c_void),
    (0x1_4043_61a0, answers::announce as *const c_void),
    (0x1_4081_1870, answers::shares_animation as *const c_void),
    (0x1_4069_9c30, answers::yes as *const c_void), // whether a cause is known
    (0x1_40da_6c90, answers::show_part as *const c_void),
    (0x1_40d7_9eb0, answers::lose_health as *const c_void),
    (0x1_40d7_8770, answers::dies_soon as *const c_void),
    (0x1_40e9_5ef0, answers::count_nuke as *const c_void),
    (0x1_40d7_1fa0, answers::protected as *const c_void),
    (0x1_4040_2290, answers::cast_critical as *const c_void),
    (0x1_40e0_c880, answers::current_item as *const c_void),
    (0x1_40e1_0f10, answers::enchantment as *const c_void),
    (0x1_40e1_1740, answers::casting_source as *const c_void),
    (0x1_40e1_5990, answers::recharge as *const c_void),
    (0x1_40fa_fed0, answers::limbs as *const c_void),
    (0x1_40d6_fdc0, answers::body as *const c_void),
    (0x1_4019_bf60, answers::nothing as *const c_void), // a keyword
    (0x1_40d7_87f0, answers::set_limp as *const c_void),
    (0x1_4009_9c60, answers::power_armor as *const c_void),
    (0x1_40eb_06b0, answers::difficulty as *const c_void),
    (0x1_4056_0d00, answers::perks as *const c_void),
    (0x1_40d8_9db0, answers::lies as *const c_void),
    (0x1_40d8_9c60, answers::walks as *const c_void),
    (0x1_40df_7140, answers::change_value as *const c_void),
    (0x1_40db_9ce0, answers::cripple as *const c_void),
    (0x1_4016_a990, answers::begin_action as *const c_void),
    (0x1_4016_a880, answers::nothing as *const c_void), // the end of an action
    (0x1_40f1_e880, answers::do_action as *const c_void),
    (0x1_4006_b2a0, answers::default_objects as *const c_void),
    (0x1_4008_f820, answers::original_base as *const c_void),
    (0x1_40d7_1fd0, answers::killable as *const c_void),
    (0x1_40d7_a5d0, answers::speed as *const c_void),
    (0x1_40d5_ddc0, answers::push_later as *const c_void),
    (0x1_40e0_73d0, answers::push_now as *const c_void),
    (0x1_40da_8e80, answers::talks as *const c_void),
    (0x1_40e3_b300, answers::greets as *const c_void),
    (0x1_40d8_9d90, answers::is_out as *const c_void),
    (0x1_40da_69c0, answers::recoil as *const c_void),
    (0x1_40da_6a40, answers::stagger as *const c_void),
    (0x1_40d9_da90, answers::break_limbs as *const c_void),
    (0x1_4008_a430, answers::nothing as *const c_void), // the parts of an actor, who has none
    (0x1_40ca_64b0, answers::has_lost as *const c_void),
    (0x1_40da_68e0, answers::block as *const c_void),
    (0x1_4102_2e80, answers::say as *const c_void),
    (0x1_4051_6cc0, answers::nothing as *const c_void), // the effect of being hit
    (0x1_4039_6840, answers::show_pain as *const c_void),
    (0x1_41b2_6070, answers::shake as *const c_void),
    (0x1_40d7_3a00, answers::capsule as *const c_void),
    (0x1_40e7_2d50, answers::capsule as *const c_void),
    (0x1_41d9_a6c0, answers::push_back as *const c_void),
    (0x1_40e4_8620, answers::since_flinch as *const c_void),
    (0x1_4063_be50, answers::nearest_bone as *const c_void),
    (0x1_41c9_3980, answers::bone_of_name as *const c_void),
    (0x1_4080_2db0, answers::action_of_flinching as *const c_void),
    (0x1_40e0_4fb0, answers::perform as *const c_void),
    (0x1_4081_d410, answers::set_number as *const c_void),
    (0x1_4081_d3f0, answers::set_integer as *const c_void),
    (0x1_40e3_ba60, answers::nothing as *const c_void), // keeps the direction as well
    (0x1_40e4_8600, answers::hold_flinches as *const c_void),
    (0x1_40da_4a00, answers::bleed as *const c_void),
    (0x1_40da_5e20, answers::stain as *const c_void),
    (0x1_40e0_3ec0, answers::apply_effect as *const c_void),
    (0x1_40db_4f80, answers::rides_flying as *const c_void),
    (0x1_40e7_3f40, answers::throw as *const c_void),
    (0x1_40e7_93e0, answers::starts_no_fights as *const c_void),
    (0x1_40e0_5300, answers::attacked as *const c_void),
    (0x1_4089_dd90, answers::note_damage as *const c_void),
    (0x1_40df_7770, answers::cost_of_attacks as *const c_void),
    // What an actor does when nobody holds on to them any more, which never happens here.
    (0x1_4002_3740, answers::object_of as *const c_void),
    (0x1_4000_ab60, answers::object_of as *const c_void),
    (0x1_402b_fcd0, answers::nothing as *const c_void),
    (0x1_40d8_9690, answers::handle_of as *const c_void),
];

/// Variables of the game that hits look at.
pub mod variable {
    pub const PLAYERS: [usize; 2] = [0x1_459d_6fd0, 0x1_45aa_4388];
    pub const PLAYER_HANDLE: usize = 0x1_45aa_4390;
    pub const USUAL_FISTS: usize = 0x1_459d_6f70;
    pub const NUKES: usize = 0x1_459d_c140;
    pub const LEGS: usize = 0x1_459d_bed8;
    pub const STUMBLE: usize = 0x1_459d_bf48;
    pub const NO_LIVE_DISMEMBER: usize = 0x1_459d_7270;
    pub const VATS: usize = 0x1_458e_2a30;
    pub const MENUS: usize = 0x1_458d_0898;
    pub const TIME_FACTOR: usize = 0x1_4384_57d0;
    pub const FRAME: usize = 0x1_45b5_b6d0;
    /// The factors from game units to those of physics: four of them, and one.
    pub const TO_PHYSICS: [usize; 2] = [0x1_45ac_7040, 0x1_45ac_701c];
    /// Objects that are only passed on: who leads animations together, tasks and conversations.
    pub const PASSED_ON: [usize; 3] = [0x1_459d_7608, 0x1_45ac_64f0, 0x1_45a5_c978];
}

/// Lets the game ask here, and sets its variables.
pub fn prepare(game: &mut Game) -> Changes {
    let mut changes = Changes::default();
    // SAFETY: each has as many arguments as it looks at, in the places of the original's.
    unsafe { changes.replace(game, &ANSWERED) };
    for place in variable::PASSED_ON {
        changes.set(place, zeros(0x40));
    }
    for (place, value) in [
        (variable::LEGS, LEGS),
        (variable::STUMBLE, STUMBLE),
        (variable::NO_LIVE_DISMEMBER, NO_LIVE_DISMEMBER),
        (variable::VATS, zeros(0x200)),
        (variable::MENUS, zeros(0x200)),
        (variable::NUKES, zeros(0x40)),
        (variable::USUAL_FISTS, 0),
    ] {
        changes.set(place, value);
    }
    let twice = u64::from(SCALE.to_bits()) << 32 | u64::from(SCALE.to_bits());
    let [vector, number] = variable::TO_PHYSICS;
    for place in [vector, vector + 8] {
        changes.set(place, twice as usize);
    }
    changes.set(number, twice as usize);
    changes
}

/// Gives an object its own copy of a table of functions, with some of them answering here.
pub fn own_functions(object: Address, place: usize, size: usize, others: &[(usize, *const c_void)]) {
    let functions = zeros(size);
    for offset in (0..size).step_by(8) {
        write(functions, offset, read::<usize>(read(object, place), offset));
    }
    others.iter().for_each(|&(offset, function)| write(functions, offset, function));
    write(object, place, functions);
}

/// The functions of references and of actors that answer here.
const OF_REFERENCES: [(usize, *const c_void); 9] = [
    (0x270, answers::is_silent as *const c_void),
    (0x330, answers::cause as *const c_void),
    (0x458, answers::model_of_others as *const c_void),
    (0x460, answers::model as *const c_void),
    (0x488, answers::race as *const c_void),
    (0x5a0, answers::as_explosion as *const c_void),
    (0x5b0, answers::as_projectile as *const c_void),
    (0x600, answers::dead as *const c_void),
    (0x638, answers::heading as *const c_void),
];

/// An actor of the game with functions that answer here.
fn make_person(game: &Game, number: u32) -> Address {
    let actor = game.create_form(Tag(*b"ACHR")).unwrap().address;
    own_functions(actor, 0, 0xa00, &OF_REFERENCES);
    own_functions(actor, 0x50, 0x40, &[(0x8, answers::has_keyword as *const c_void)]);
    own_functions(
        actor,
        0x58,
        0x80,
        &[
            (0x8, answers::value as *const c_void),
            (0x10, answers::full_value as *const c_void),
            (0x30, answers::change_own_value as *const c_void),
            (0x40, answers::restore as *const c_void),
        ],
    );
    let process = zeros(0x200);
    write(process, 0, number);
    write(actor, at::PROCESS, process);
    write(actor, at::ID, number);
    write(actor, at::COUNT, 0x200_u32);
    actor
}

/// Makes everybody.
pub fn make_cast(game: &Game) -> Cast {
    let people = [AGGRESSOR, TARGET, BLAMED].map(|number| make_person(game, number));
    let [aggressor, target, blamed] = people;
    // What comes from the aggressor is no whole reference, only what hits look at.
    let (source, functions) = (zeros(0x1000), zeros(0xa00));
    OF_REFERENCES.iter().for_each(|&(offset, function)| write(functions, offset, function));
    write(source, 0, functions);
    write(source, at::ID, SOURCE);
    write(source, at::COUNT, 0x200_u32);
    write(target, at::RACE, zeros(0x800));
    write(target, at::LOADED, zeros(0x40));
    for number in 1..24 {
        const PARENT: usize = 0x28;
        write(bone(Some(number)), PARENT, bone(Some(number / 2)));
    }
    // A plain form is asked whether it is a reference.
    let (base, of_forms) = (zeros(0x400), zeros(0x400));
    (0..0x400).step_by(8).for_each(|offset| write(of_forms, offset, answers::nothing as *const c_void));
    write(base, 0, of_forms);
    let actors = [0, aggressor, target, source, blamed];
    Cast {
        objects: actors,
        actors,
        hit: zeros(0xe0),
        body: 0,
        race: zeros(0x800),
        process: read(target, at::PROCESS),
        controller: counted(),
        capsule: zeros(0x400),
        base,
        original: 0,
        limbs: zeros(0x20),
    }
}

/// Puts the bones where this stage has them.
pub fn place_bones() {
    const ROTATION: usize = 0x70;
    const PLACE: usize = 0xa0;
    for number in 1..24 {
        let (place, rotation) = stage(|stage| stage.place_of(number));
        let node = bone(Some(number));
        for (row, axis) in [rotation.x_axis, rotation.y_axis, rotation.z_axis].into_iter().enumerate() {
            write(node, ROTATION + row * 0x10, axis.extend(0.0).to_array());
        }
        write(node, PLACE, place.to_array());
    }
}

/// Lets the hit of the game land.
pub fn land(game: &Game) {
    let cast = cast();
    call!(game, 0x1_40e0_1630, fn(Address, Address), cast.actors[TARGET as usize], cast.hit);
}
