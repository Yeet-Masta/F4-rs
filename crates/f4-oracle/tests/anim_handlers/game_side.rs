//! Somebody of the game, with everything that their animation triggers elsewhere replaced by stand-ins.
//!
//! Each [`Deed`] is what one call of the game stands for. Where the game makes several calls for one, the others do
//! nothing here, but look at what they get.

use std::{cell::Cell, collections::HashMap, ffi::c_void, sync::OnceLock};

use f4_ai::life::{Flight, Gun, Interacting, KnockedDown, Posture, Recoil};
use f4_ai::movement::body::fall::Jumps;
use f4_core::name::Name;
use f4_forms::{FormId, Link};
use f4_gameplay::triggers::{
    Animation, AwakeSound, Channel, Deed, Furniture, Mover, Others, Rising, Rules, Trigger, View, VoiceStep, Walker,
    Weapon,
};
use f4_oracle::game::Game;
use glam::Vec3;

use super::{
    memory::{Patch, at, name, object, stand_ins, table, text, write, zeros},
    stage::{ATTACKS, MOVER_COUNT, Note, RESTS, Stage, actor, did, number, reference, stage, who},
};

/// Places in an `Actor`.
mod place {
    pub const KIND: usize = 0x1a;
    pub const COUNT: usize = 0x28;
    pub const GRAPH: usize = 0x48;
    pub const LABELS: usize = 0x50;
    pub const VALUES: usize = 0x58;
    pub const CELL: usize = 0xb8;
    pub const HEADING: usize = 0xc8;
    pub const POSITION: usize = 0xd0;
    pub const BASE: usize = 0xe0;
    pub const EXTRA: usize = 0x100;
    pub const STATE: usize = 0x128;
    pub const POSTURE: usize = 0x130;
    pub const MORE_POSTURE: usize = 0x134;
    pub const PROCESS: usize = 0x300;
    pub const FIGHT: usize = 0x328;
    pub const OPPONENT: usize = 0x380;
    pub const RACE: usize = 0x418;
    pub const FLAGS: usize = 0x43c;
}

/// Kinds of forms, as numbers.
const ACTOR: u8 = 0x41;
const WEAPON: u8 = 0x2b;
const TERMINAL: u8 = 0x37;
const ANIMATION_OBJECT: u8 = 0x56;

/// Two flags of an actor: whether the graph goes on, and whether it has to.
const GRAPH_RUNS: u32 = 1 << 8;
const IS_GRAPH_FORCED: u32 = 1 << 29;
/// A flag of a capsule.
const CAN_PITCH: u32 = 1 << 25;

/// The globals of the game that are made up, and how large they have to be.
const PLAYER: usize = 0x1_459d_6fd0;
const PLAYER_CHARACTER: usize = 0x1_45aa_4388;
const CAMERA: usize = 0x1_458c_eb28;
const VATS: usize = 0x1_458e_2a30;
const PIPBOY: usize = 0x1_459d_9dd0;
const STIMPAK: usize = 0x1_459d_cbb0;
const STEALTH_BOY: usize = 0x1_459d_cd38;
const OTHER_VIEW: usize = 0x1_458e_34f0;
const NOT_FETCHED: usize = 0x1_459d_71c8;

/// The labels that things can have, which are addresses that nobody reads.
const ARMOR_LABEL: usize = 0x10;
const VIEW_LABEL: usize = 0x20;
const FETCH_LABEL: usize = 0x30;
const STAYS_LABEL: usize = 0x40;
/// What stands for a place with physics, and for models and nodes that nobody reads.
const PHYSICS: usize = 0x50;
const LAYER: u32 = 77;
/// The group of bodies that touch nobody of the same group.
const GROUP: u16 = 0x123;

/// The people and things of the game.
#[derive(Clone, Copy, Debug)]
pub struct Cast {
    /// Everybody and everything, by number.
    things: [usize; who::COUNT as usize],
    process: usize,
    camera: usize,
    vats: usize,
    pipboy: usize,
    walker: usize,
    model: usize,
    graphs: usize,
    interaction: usize,
    layer: usize,
    mover: usize,
    controls: usize,
    casters: [usize; 3],
    /// Weapons by slot, and the numbers that are their own, if they have any.
    weapons: [[usize; 2]; 5],
    equipped: usize,
    shout: usize,
    request: usize,
    effect: usize,
    potion: usize,
    cell: usize,
    race: usize,
    values: usize,
}

thread_local! {
    static CAST: Cell<Option<Cast>> = const { Cell::new(None) };
    static LANDS_AT: Cell<[f32; 3]> = const { Cell::new([0.0; 3]) };
    static GESTURE: Cell<Option<i32>> = const { Cell::new(None) };
    static ACTION: Cell<(u32, usize)> = const { Cell::new((0, 0)) };
}

fn cast() -> Cast {
    CAST.get().expect("a cast")
}

/// The number of who or what is at an address.
fn who_is(address: usize) -> u32 {
    cast().things.iter().position(|thing| *thing == address).expect("one of ours") as u32
}

fn is_actor(address: usize) {
    assert_eq!(who_is(address), who::ACTOR);
}

fn holds(question: impl FnOnce(&Stage) -> bool) -> bool {
    stage(|stage| question(stage))
}

/// Writes a handle to where the game wants it.
fn hand(to: usize, number: Option<u32>) -> usize {
    // SAFETY: the game has room for a handle there.
    unsafe { write(to, number.unwrap_or(0)) };
    to
}

/// The number of a handle that the game has somewhere.
fn held(handle: usize) -> u32 {
    // SAFETY: the game passes a handle.
    unsafe { at(handle) }
}

/// The furniture at an address.
fn furniture<R>(address: usize, question: impl FnOnce(&Furniture) -> R) -> R {
    let key = reference(who_is(address));
    stage(|stage| {
        let furniture = [&stage.reserved, &stage.occupied].into_iter().flatten().find(|one| one.key == key);
        question(furniture.expect("some furniture"))
    })
}

fn slot(index: u32) -> f4_ai::combat::attacks::EquipIndex {
    f4_ai::combat::attacks::EquipIndex(index)
}

// Virtual functions of an actor.

extern "win64" fn model(thing: usize) -> usize {
    let has_model = who_is(thing) != who::ACTOR || holds(|stage| stage.body.has_model);
    if has_model { cast().model } else { 0 }
}

extern "win64" fn swing(actor: usize, index: u32) {
    is_actor(actor);
    did(Deed::Swing(slot(index)));
}

extern "win64" fn caster(actor: usize, channel: u32) -> usize {
    is_actor(actor);
    if holds(|stage| stage.casting[channel as usize].is_some()) { cast().casters[channel as usize] } else { 0 }
}

extern "win64" fn is_dead(actor: usize, for_good: bool) -> bool {
    is_actor(actor);
    holds(|stage| if for_good { stage.body.is_dead_for_good } else { stage.body.is_dead })
}

extern "win64" fn finish_dying(actor: usize) {
    is_actor(actor);
    did(Deed::FinishDying);
}

extern "win64" fn stop_talking(actor: usize, says_goodbye: bool) {
    is_actor(actor);
    assert!(!says_goodbye);
    did(Deed::StopTalking);
}

extern "win64" fn worn(_: usize) -> usize {
    0x70
}

extern "win64" fn attach_arrow(actor: usize, worn: usize, index: u32) {
    is_actor(actor);
    assert_eq!(worn, 0x70);
    did(Deed::AttachArrow(slot(index)));
}

extern "win64" fn detach_arrow(actor: usize, worn: usize, index: u32) {
    is_actor(actor);
    assert_eq!(worn, 0x70);
    did(Deed::DetachArrow(slot(index)));
}

extern "win64" fn reload(actor: usize, weapon: &[usize; 2], index: u32) {
    is_actor(actor);
    assert_eq!(weapon[0] != 0, holds(|stage| stage.weapon(slot(index)).is_some()));
    did(Deed::Reload(slot(index)));
}

extern "win64" fn sneak(actor: usize, sneaks: bool) {
    is_actor(actor);
    did(Deed::Sneak(sneaks));
}

extern "win64" fn floats(_: usize) -> bool {
    holds(|stage| stage.body.floats)
}

extern "win64" fn player_fights(_: usize) -> bool {
    holds(|stage| stage.body.player.is_in_combat)
}

extern "win64" fn as_reference(thing: usize) -> usize {
    thing
}

// Those of its parts.

extern "win64" fn graphs(_: usize, to: &mut usize) -> bool {
    *to = cast().graphs;
    true
}

extern "win64" fn graph_integer(_: usize, variable: usize, to: &mut i32) -> bool {
    assert_eq!(variable, 0x1_458d_5248);
    *to = stage(|stage| match stage.body.rising {
        Rising::FromDeath => 0,
        Rising::FromGround => 1,
        Rising::FromWater => 2,
        Rising::Unknown => 3,
    });
    true
}

extern "win64" fn graph_flag(_: usize, variable: usize, to: &mut bool) -> bool {
    assert_eq!(variable, 0x1_458d_5228);
    let should_aim = stage(|stage| stage.body.should_aim);
    *to = should_aim.unwrap_or(true);
    should_aim.is_some()
}

extern "win64" fn has_label(part: usize, label: usize, _: usize) -> bool {
    let thing = part - place::LABELS;
    match label {
        ARMOR_LABEL => furniture(thing, |furniture| furniture.is_power_armor),
        VIEW_LABEL => furniture(thing, |furniture| furniture.allows_other_view),
        STAYS_LABEL => holds(|stage| stage.body.stays_in_furniture),
        _ => unexpected("a label", label),
    }
}

extern "win64" fn base_has_label(_: usize, label: usize, _: usize) -> bool {
    assert_eq!(label, FETCH_LABEL);
    holds(|stage| stage.body.fetched.expect("something").resists)
}

extern "win64" fn actor_value(_: usize, value: usize) -> f32 {
    stage(|stage| match value {
        0x7068 => stage.body.player.bow_time_factor,
        0x7220 => stage.body.shout.expect("a shout").recovery_factor,
        _ => unexpected("an actor value", value),
    })
}

extern "win64" fn rests(_: usize) -> u32 {
    stage(|stage| stage.body.rest as u32)
}

extern "win64" fn rest_far(part: usize, rest: u32) -> bool {
    is_actor(part - place::STATE);
    did(Deed::Rest { rest: RESTS[rest as usize], is_near: false });
    true
}

extern "win64" fn set_sighted(_: usize, sights: bool) {
    did(Deed::SetSighted(sights));
}

extern "win64" fn set_reloading(_: usize, reloads: bool) {
    did(Deed::ShowReloading(reloads));
}

// What moves somebody.

extern "win64" fn ask_for_controls(_: usize, _: usize) -> usize {
    cast().controls
}

extern "win64" fn move_by_animation(_: usize) {
    did(Deed::MoveBy(Mover::Animation));
}

extern "win64" fn move_by_steps(_: usize) {
    did(Deed::MoveBy(Mover::Steps));
}

extern "win64" fn move_with_turning(_: usize) {
    did(Deed::MoveBy(Mover::AnimationWithTurning));
}

fn is_moved_by(mover: Mover) -> bool {
    holds(|stage| stage.body.mover == Some(mover))
}

extern "win64" fn moves_by_steps(_: usize) -> bool {
    is_moved_by(Mover::Steps)
}

extern "win64" fn moves_by_animation(_: usize) -> bool {
    is_moved_by(Mover::Animation)
}

extern "win64" fn moves_with_turning(_: usize) -> bool {
    is_moved_by(Mover::AnimationWithTurning)
}

fn mover(number: u32) -> Mover {
    let movers: [Mover; MOVER_COUNT] = [Mover::Steps, Mover::Animation, Mover::AnimationWithTurning];
    movers[number as usize]
}

// Other objects.

extern "win64" fn walker_physics(_: usize) -> usize {
    if holds(|stage| stage.body.is_walker_in_physics) { PHYSICS } else { 0 }
}

/// Where somebody flies: to the ground, or to somebody.
const TO_GROUND: u32 = 1;
const TO_PREY: u32 = 2;

extern "win64" fn request_kind(_: usize) -> u32 {
    // Each handler looks for one of the two only.
    if stage(|stage| stage.body.landing).is_some() && !GRABS.get() { TO_GROUND } else { TO_PREY }
}

thread_local!(static GRABS: Cell<bool> = const { Cell::new(false) });

/// A node of a model.
fn node() -> usize {
    thread_local!(static NODE: usize = object(0x40, &[]));
    NODE.with(|node| *node)
}

extern "win64" fn node_named(_: usize, _: usize) -> usize {
    node()
}

extern "win64" fn set_up_effect(_: usize, _file: usize, _handle: usize, group: u32) -> bool {
    assert_eq!(group, u32::from(GROUP));
    true
}

extern "win64" fn is_bound(_: usize) -> bool {
    true
}

fn unexpected(what: &str, number: usize) -> ! {
    use std::io::Write;
    let _ = writeln!(std::io::stderr(), "{what} that nobody expected: {number:#x}");
    std::process::abort();
}

/// Resolves a handle.
fn resolve_to(handle: usize, to: &mut usize) -> bool {
    *to = match held(handle) {
        0 => 0,
        number => cast().things[number as usize],
    };
    *to != 0
}

/// Somebody of an optional key, as an address.
fn address_of(key: Option<f4_world::ActorKey>) -> usize {
    key.map_or(0, |key| cast().things[number(key) as usize])
}

/// Who it is, if it is anybody.
fn key_of(address: usize) -> Option<f4_world::ActorKey> {
    (address != 0).then(|| actor(who_is(address)))
}

stand_ins! { functions:
    // Handles, objects and labels.
    0x1_4000_ab60 resolve(handle: usize, to: &mut usize) -> bool { resolve_to(handle, to) }
    0x1_4000_ac90 resolve_too(handle: usize, to: &mut usize) -> bool { resolve_to(handle, to) }
    0x1_4002_3870 resolve_actor(handle: usize, to: &mut usize) -> bool { resolve_to(handle, to) }
    0x1_40d8_9690 handle_of_actor(actor: usize, to: usize) -> usize { hand(to, Some(who_is(actor))) }
    0x1_4041_1410 handle_of(thing: usize, to: usize) -> usize { hand(to, Some(who_is(thing))) }
    0x1_402f_7b50 instance(to: &mut [usize; 2], form: usize, numbers: usize) -> usize {
        *to = [form, numbers];
        to.as_ptr().addr()
    }
    0x1_401e_29d0 armor_label() -> usize { ARMOR_LABEL }
    0x1_4019_bf60 stays_label() -> usize { STAYS_LABEL }
    0x1_4008_a430 instance_numbers(_: usize) -> usize { 0 }
    0x1_4006_b1f0 actor_values() -> usize { cast().values }
    0x1_4040_5e50 model_of(thing: usize) -> usize { if thing == 0 { 0 } else { cast().model } }
    0x1_40d6_fd00 root_of(actor: usize) -> usize { model(actor) }
    0x1_41c9_3980 node_by_name(_model: usize, _name: usize, _: bool, _: bool) -> usize {
        // The effect of a crash has its bone.
        if stage(|stage| stage.reserved.is_none() || stage.has_node) { node() } else { 0 }
    }

    // Attacks.
    0x1_40e0_07c0 attack_state(actor: usize, index: u32) -> u32 {
        is_actor(actor);
        stage(|stage| stage.attack_state(slot(index)) as u32)
    }
    0x1_40e0_0870 set_attack_state(actor: usize, index: u32, state: u32) {
        is_actor(actor);
        let state = ATTACKS.into_iter().find(|one| *one as u32 == state).expect("a state");
        // The equipment has the state too, as the game looks there.
        if let Some(place) = stage(|stage| stage.weapons.iter().position(|(other, _)| *other == index)) {
            set_equipped_state(place, state as u32);
        }
        did(Deed::SetAttack(slot(index), state));
    }
    0x1_40df_fd00 weapon_in(_: usize, to: &mut [usize; 2], index: u32) -> usize {
        // The game asks for the player's weapon as it tells quests whom they aim at.
        let has = stage(|stage| stage.weapon(slot(index)).is_some());
        *to = if has { cast().weapons[index as usize] } else { [0; 2] };
        to.as_ptr().addr()
    }
    0x1_40df_fdd0 slot_of_weapon(actor: usize, to: usize, _: usize) -> usize {
        is_actor(actor);
        hand(to, Some(stage(|stage| stage.body.weapon_slot)))
    }
    0x1_40e0_0030 striking_slot(actor: usize, to: usize) -> usize {
        is_actor(actor);
        hand(to, Some(stage(|stage| stage.body.striking_slot.unwrap_or(u32::MAX))))
    }
    0x1_4082_f530 play(sound: u32, _flags: u32, place: usize, _node: usize) {
        is_actor(place - place::POSITION);
        did(Deed::PlaySound(Link::new(FormId(sound))));
    }
    0x1_40e4_73f0 forget_attack(_: usize) { did(Deed::ForgetAttack) }
    0x1_40e7_ace0 lock_of_equipment(_: usize) -> usize { 0 }
    0x1_40e7_ad00 equipment(_: usize) -> usize { cast().equipped }
    0x1_40e0_1410 strike(actor: usize, index: u32, _: bool) { is_actor(actor); did(Deed::Strike(slot(index))) }
    0x1_40e0_1370 announce(actor: usize, index: u32) { is_actor(actor); did(Deed::AnnounceStrike(slot(index))) }
    0x1_4034_d490 fire(_weapon: usize, actor: usize, index: u32) { is_actor(actor); did(Deed::Fire(slot(index))) }
    0x1_4026_8680 debris(_weapon: usize, actor: usize, index: u32) { is_actor(actor); did(Deed::ShowDebris(slot(index))) }
    0x1_4034_a9d0 eject(actor: usize, _weapon: usize, index: u32) { is_actor(actor); did(Deed::EjectShell(slot(index))) }
    0x1_40d5_af30 attach_weapon(_: usize, actor: usize, _weapon: usize, index: u32) {
        is_actor(actor);
        did(Deed::AttachWeapon(slot(index)));
    }
    0x1_40d5_b030 detach_weapon(_: usize, actor: usize, _weapon: usize, index: u32) {
        is_actor(actor);
        did(Deed::DetachWeapon(slot(index)));
    }
    0x1_40d6_dc70 finish_draw(actor: usize) { is_actor(actor); did(Deed::FinishWeapon { is_out: true }) }
    0x1_40d6_ddb0 finish_sheathe(actor: usize) { is_actor(actor); did(Deed::FinishWeapon { is_out: false }) }
    0x1_40e4_9400 note_gun(_: usize) { did(Deed::NoteGun) }
    0x1_40e0_4f60 perform(actor: usize, action: u32, _: usize) {
        is_actor(actor);
        did(Deed::Aim(match action { 0x6e => true, 0x6f => false, _ => unexpected("an action", action as usize) }));
    }
    0x1_4056_0d00 perks(point: u32, actor: usize, _weapon: usize, to: &mut f32) {
        assert_eq!((point, *to), (0x14, 0.0));
        is_actor(actor);
        *to = stage(|stage| stage.zoom);
    }
    0x1_41b1_39a0 time_factor(_: usize, factor: f32, _: bool) { did(Deed::SetTimeFactor(factor)) }
    0x1_40d9_4090 breathe(actor: usize, line: u32, _: usize) {
        is_actor(actor);
        // The camera is told at the same moment, without a call.
        if line == 0x6a { did(Deed::ZoomBow(true)) }
        did(Deed::Breathe { holds: line == 0x6a });
    }
    0x1_40eb_3400 note_sights(_: usize, action: u32, _: usize) { assert_eq!(action, 8); did(Deed::NoteSights(true)) }
    0x1_40eb_3540 end_sights(_: usize, action: u32, _: usize) {
        assert_eq!(action, 8);
        did(Deed::ZoomBow(false));
        did(Deed::NoteSights(false));
    }
    0x1_40eb_3790 aimed_at(_: usize, to: usize) -> usize { hand(to, stage(|stage| stage.body.player.aimed_at.map(number))) }
    0x1_407e_7f20 story_of_aim(to: usize, target: usize, _weapon: usize) -> usize { did(Deed::TellAimedAt(actor(who_is(target)))); to }
    0x1_4038_ad70 story_teller() -> usize { 0 }
    0x1_407e_d840 tell_story(_: usize, _: u32, _: usize) {}

    // Magic.
    0x1_40c6_3700 release(caster: usize, _: usize, _: bool) -> bool { stage(|stage| stage.note(Note::Released(channel(caster)))) }
    0x1_40c6_6b90 charge(caster: usize) {
        did(Deed::Charge(channel(caster)));
        set_casters();
    }
    0x1_40e4_6e60 voice_step(_: usize) -> u32 { stage(|stage| stage.body.voice as u32) }
    0x1_40e4_6e80 set_voice(_: usize, step: u32) {
        did(Deed::SetVoice(match step { 2 => VoiceStep::Charging, 5 => VoiceStep::Releasing, _ => unexpected("a step", step as usize) }));
    }
    0x1_40e4_6ec0 variation(_: usize) -> i32 {
        stage(|stage| stage.body.shout.expect("a shout").variation.map_or(-1, |variation| variation as i32))
    }
    0x1_40e4_6ea0 shout(_: usize) -> usize { cast().shout }
    0x1_40e4_6f60 rest_voice(_: usize, seconds: f32) { did(Deed::RestVoice(seconds)) }
    0x1_40e4_6d90 end_shout(_: usize, _: bool, _: usize) { did(Deed::EndShout) }
    0x1_4055_8c80 rumble(variation: i32) { if variation >= 0 { did(Deed::RumbleShout(variation as u32)) } }
    0x1_40e1_3670 interrupt_cast(actor: usize, refunds: bool) { is_actor(actor); did(Deed::InterruptCast { refunds }) }
    0x1_40e1_4e30 obey(actor: usize) { is_actor(actor); did(Deed::ObeySummoner) }

    // Furniture.
    0x1_40db_8920 attention(actor: usize) -> i32 {
        stage(|stage| match who_is(actor) {
            who::ACTOR => stage.body.attention,
            who::OPPONENT => stage.body.opponent.expect("an opponent").attention,
            _ => None,
        }.map_or(-1, |attention| attention as i32))
    }
    0x1_40e7_49c0 rest_near(_: usize, actor: usize, rest: u32) {
        is_actor(actor);
        did(Deed::Rest { rest: RESTS[rest as usize], is_near: true });
    }
    0x1_40e7_53a0 occupied(_: usize, to: usize) -> usize { hand(to, place_of(stage(|stage| stage.occupied.clone()))) }
    0x1_40e7_5370 reserved(_: usize, to: usize) -> usize { hand(to, place_of(stage(|stage| stage.reserved.clone()))) }
    0x1_403f_74a0 interaction(_: usize, to: &mut usize) -> bool {
        let Some(key) = stage(|stage| stage.interacts_with) else { return false };
        let number = (0..who::COUNT).find(|number| reference(*number) == key).expect("something of ours");
        let Cast { interaction, .. } = cast();
        // SAFETY: the object is large enough.
        unsafe { write(interaction + 0x14, number) };
        *to = interaction;
        true
    }
    0x1_40f1_d0d0 finish_entering(actor: usize) { is_actor(actor); did(Deed::FinishEntering) }
    0x1_40f1_d170 finish_leaving(actor: usize) { is_actor(actor); did(Deed::FinishLeaving) }
    0x1_40f1_d2d0 leave_interaction(actor: usize, _: bool) { is_actor(actor); did(Deed::LeaveInteraction) }
    0x1_409c_b3b0 own_armor(to: usize, actor: usize) -> usize {
        is_actor(actor);
        hand(to, holds(|stage| stage.body.has_own_power_armor).then_some(who::OCCUPIED))
    }
    0x1_409c_cfd0 enter_armor(actor: usize, armor: usize, _: bool) { is_actor(actor); did(Deed::EnterPowerArmor(reference(who_is(armor)))) }
    0x1_409c_dec0 leave_armor(actor: usize) { is_actor(actor); did(Deed::LeavePowerArmor) }
    0x1_409c_c980 wears_armor(_: usize) -> bool { holds(|stage| stage.body.wears_power_armor) }
    0x1_40eb_1dc0 lead_player(_: usize, leads: bool) { assert!(!leads); did(Deed::FreePlayer) }
    0x1_412b_0130 offer_wait(handle: usize) { did(Deed::OfferWait(reference(held(handle)))) }
    0x1_4009_aca0 controls_of(extra: usize, to: &mut usize) {
        *to = if furniture(extra - place::EXTRA, |furniture| furniture.limits_controls) { cast().layer } else { 0 };
    }
    0x1_4031_52e0 is_first_person(thing: usize) -> bool { furniture(thing, |furniture| furniture.view == View::FirstPerson) }
    0x1_4031_5310 is_third_person(thing: usize) -> bool { furniture(thing, |furniture| furniture.view == View::ThirdPerson) }
    0x1_4031_5370 allows_combat(thing: usize) -> bool { furniture(thing, |furniture| furniture.allows_combat) }
    0x1_41b2_1ea0 enable(_: usize, layer: u32, controls: u32, enables: bool) {
        assert!(layer == LAYER && enables && controls & !0x20 == 0x945);
        let furniture = stage(|stage| stage.reserved.as_ref().expect("some furniture").key);
        did(Deed::EaseControls { furniture, allows_other_view: controls & 0x20 != 0 });
    }
    0x1_41b2_2460 release_layer(_: usize) -> u32 { 1 }
    0x1_403f_7520 disable(thing: usize, _: usize, controls: u32) { assert_eq!(controls, 0x40); did(Deed::ForbidFighting(reference(who_is(thing)))) }
    0x1_403f_7650 restore(thing: usize) { did(Deed::RestoreControls(reference(who_is(thing)))) }
    0x1_4030_8050 show_terminal(_: usize, thing: usize) { did(Deed::ShowTerminal(reference(who_is(thing)))) }
    0x1_412c_0e20 show_workbench(which: usize) { assert_eq!(which, 0); did(Deed::CloseWorkbench) }
    0x1_4204_bd90 pipboy_menu() -> usize { 0 }
    0x1_4204_2160 is_open(_: usize, _: usize) -> bool { holds(|stage| stage.body.player.is_pipboy_starting) }
    0x1_4048_7410 attach(actor: usize, thing: usize, _node: usize, _: usize, _: bool) {
        is_actor(actor);
        did(Deed::AttachTo(reference(who_is(thing)), PAYLOAD.get().expect("a payload")));
    }
    0x1_4048_7570 detach(actor: usize) { is_actor(actor); did(Deed::Detach) }
    0x1_4047_c3f0 has_free_place(thing: usize, _: bool) -> bool { furniture(thing, |furniture| furniture.has_free_place) }
    0x1_4047_bd90 user(thing: usize, to: usize, index: u32, _: bool) -> usize {
        hand(to, furniture(thing, |furniture| furniture.users[index as usize].map(number)))
    }
    0x1_40d5_fcf0 leave_furniture(_: usize, _handle: usize, _: bool, _: bool) { did(Deed::LeaveFurniture) }
    0x1_40e0_f2c0 mount(_: usize, to: &mut usize) -> bool { *to = address_of(stage(|stage| stage.body.mount)); *to != 0 }
    0x1_40d8_7810 set_mounting(actor: usize, is_so: bool) {
        assert!(!is_so);
        // First who rides, then who is ridden.
        if who_is(actor) == who::MOUNT { did(Deed::EndMounting(super::stage::actor(who::MOUNT))) }
    }

    // The camera.
    0x1_4002_4370 is_on_mount(_: usize) -> bool { holds(|stage| stage.body.is_on_mount) }
    0x1_4124_d4f0 show_weapon(_: usize, _: bool) { did(Deed::ShowWeaponDrawn) }
    0x1_4124_d550 override_camera(_: usize, overrides: bool) { did(Deed::OverrideCamera(overrides)) }
    0x1_4124_b320 end_furniture_camera(_: usize, has_entered: bool) { did(Deed::EndFurnitureCamera { has_entered }) }
    0x1_4124_e930 former_camera(_: usize) -> usize { 0x80 }
    0x1_4082_e930 return_camera(_: usize, state: usize) { assert_eq!(state, 0x80); did(Deed::ReturnCamera) }
    0x1_4082_dbe0 shake(strength: f32, place: usize, seconds: f32, frequency: f32) {
        is_actor(place - place::POSITION);
        did(Deed::ShakeCamera { strength, seconds, frequency });
    }
    0x1_40d5_fbc0 animate_camera(_: usize, payload: usize, from_here: bool) { did(Deed::AnimateCamera { name: name(payload), from_here }) }
    0x1_4124_beb0 end_camera_animation(_: usize, _: usize) { did(Deed::EndCameraAnimation) }
    0x1_4124_e7f0 is_camera(_: usize, state: u32) -> bool { assert_eq!(state, 0); holds(|stage| stage.body.player.is_first_person) }
    0x1_4124_d5a0 override_pitch(_: usize, overrides: bool) { did(Deed::OverridePitch(overrides)) }
    0x1_4124_d5c0 level_camera(_: usize, _: bool) { did(Deed::LevelCamera) }

    // Flying.
    0x1_40d5_ce60 fly(_: usize, actor: usize, state: u32) { is_actor(actor); did(Deed::Fly(Flight::from_number(state as u8))) }
    0x1_40d5_a8c0 touch_as_grabber(_: usize, actor: usize, grabs: bool) { is_actor(actor); did(Deed::TouchAsGrabber(grabs)) }
    0x1_40da_cb70 begin_flight_action(actor: usize) { is_actor(actor); did(Deed::BeginFlightAction) }
    0x1_40da_e8e0 request(_: usize, to: &mut usize) -> bool {
        let is_there = holds(|stage| if GRABS.get() { stage.prey.is_some() } else { stage.body.landing.is_some() });
        *to = if is_there { cast().request } else { 0 };
        is_there
    }
    0x1_4079_32a0 to_prey() -> u32 { TO_PREY }
    0x1_4079_5140 to_ground() -> u32 { TO_GROUND }
    0x1_4040_c060 set_place(_: usize, place: &[f32; 3]) { LANDS_AT.set(*place) }
    0x1_4250_3660 heading_of(_: usize, _: usize, _: f32) -> f32 { stage(|stage| stage.body.landing.expect("a landing").heading) }
    0x1_4040_bd70 set_angles(_: usize, angles: &[f32; 3]) {
        assert_eq!(angles[..2], [0.0; 2]);
        did(Deed::Land { place: Vec3::from_array(LANDS_AT.get()), heading: angles[2] });
    }
    0x1_403f_73d0 is_crash_marker(_: usize) -> bool { true }
    0x1_4015_47a0 set_flags(thing: usize, flags: u32, _: bool) { assert_eq!(flags, 0x10); did(Deed::UseCrashMarker(reference(who_is(thing)))) }
    0x1_4073_acb0 new_effect(_: usize) -> usize { cast().effect }
    0x1_40d9_61b0 filter_of(_: usize, to: &mut u32) -> usize { *to = u32::from(GROUP) << 16; std::ptr::from_mut(to).addr() }
    0x1_4073_b180 follow(_: usize, bone: usize) { assert_eq!(bone, node()) }
    0x1_40f0_d920 add_effect(_: usize, _: usize) { did(Deed::PloughGround) }
    0x1_41d7_f370 body_of(bone: usize) -> usize { if bone == node() { BODY.with(|body| *body) } else { 0 } }
    0x1_40d6_fe20 limb(_: usize, limb: u32) -> usize { assert_eq!(limb, 4); node() }
    0x1_41d8_ce70 first_body(_: usize) -> usize { BODY.with(|body| *body) }
    0x1_4081_d3c0 graph_place(_: usize, variable: usize, _: &mut [f32; 3]) -> bool { assert_eq!(variable, 0x1_458d_52a8); false }
    0x1_40d5_a9a0 tie(_: usize, kind: u32, actor: usize, _prey: usize, _: usize, _: usize, _: usize, _: usize, group: u32, mass_factor: f32, holds: bool) {
        is_actor(actor);
        assert_eq!((kind, group), (0, 4321));
        did(Deed::Tie { bone: PAYLOAD.get().expect("a payload"), holds, mass_factor });
    }

    // The body.
    0x1_40da_dbf0 mover_of(_: usize) -> usize { MOVER.with(|mover| {
        mover.set(if stage(|stage| stage.body.mover).is_some() { cast().mover } else { 0 });
        mover.as_ptr().addr()
    }) }
    0x1_40f7_2280 tell_fight(_: usize, event: usize) {
        // SAFETY: an event with who it is about, and two states.
        let (about, [before, after]): (usize, [u32; 2]) = unsafe { (at(event), at(event + 8)) };
        is_actor(about);
        did(Deed::AnnounceMover { before: mover(before), after: mover(after) });
    }
    0x1_40da_df50 forget_look(actor: usize) { is_actor(actor); did(Deed::ForgetLookTarget) }
    0x1_403b_49a0 physics_of(_: usize) -> usize { PHYSICS_THERE.get() }
    0x1_40d7_3a00 walker_of(_: usize) -> usize { if holds(|stage| stage.body.has_walker) { cast().walker } else { 0 } }
    0x1_41d8_0640 filter_of_walker(_: usize, to: &mut u32) -> usize { *to = u32::from(GROUP) << 16; std::ptr::from_mut(to).addr() }
    0x1_40f7_1b00 ragdoll_physics(_: usize, to: &mut [usize; 3]) {
        let (is_there, knows) = stage(|stage| (stage.body.is_ragdoll_in_physics, stage.body.knows_physics));
        *to = [if is_there { PHYSICS } else { 0 }, if knows { PHYSICS } else { 0 }, 1];
    }
    0x1_40e4_6010 allow_push(_: usize, allows: bool) { did(Deed::AllowDeathPush(allows)) }
    0x1_40e8_9ee0 reset_ragdoll(_: usize, _: usize) { did(Deed::ResetRagdoll) }
    0x1_40d5_d330 add_ragdoll(_: usize, actor: usize) { is_actor(actor); did(Deed::AddRagdoll) }
    0x1_40d5_a090 add_bodies(_: usize, model: usize, _: usize, group: u32, _: u32) {
        let expected = if holds(|stage| stage.body.has_walker) { GROUP } else { 0 };
        assert_eq!((model, group), (cast().model, u32::from(expected)));
        did(Deed::AddBodies);
    }
    0x1_401e_4420 has_ragdoll(_: usize, to: &mut bool) { *to = holds(|stage| stage.body.has_ragdoll) }
    0x1_4063_bbe0 free_attachments(actor: usize, _: bool) { is_actor(actor); did(Deed::FreeAttachments) }
    0x1_40d5_a190 remove_bodies(_: usize, _model: usize) { did(Deed::RemoveBodies) }
    0x1_40d6_43b0 enter_physics(_: usize, _: usize) { did(Deed::EnterPhysics) }
    0x1_40f7_19d0 ease_joints(_: usize, seconds: &f32) { did(Deed::EaseJoints(*seconds)) }
    0x1_40dd_5440 begin_ragdoll(_: usize, how: &[bool; 2]) { assert_eq!(*how, [false, true]); did(Deed::BeginRagdoll) }
    0x1_41d6_d890 lock_physics(_: usize) {}
    0x1_41d6_d8b0 unlock_physics(_: usize) {}
    0x1_41d6_d8f0 unlock_physics_too(_: usize) {}
    0x1_41d7_f860 physics_of_body(_: usize) -> usize { 0 }
    0x1_41d7_0e90 fall_apart(_: usize, motion: u32, _: bool, _: bool, _: bool) { assert_eq!(motion, 1); did(Deed::FallApart) }
    0x1_40d5_c020 add_walker(_: usize, actor: usize, physics: usize) { is_actor(actor); set_walker(); did(Deed::AddWalker(physics != 0)) }
    0x1_41d9_a9d0 turn_walker(_: usize, turn: &[f32; 4], _: bool) {
        assert!(turn[2].hypot(turn[3]) > 0.999 && turn[..2] == [0.0; 2], "{turn:?}");
        let heading = -2.0 * turn[2].atan2(turn[3]);
        assert!((heading - HEADING).abs() < 1e-3, "{heading}");
        IS_PLACED.set(true);
    }
    0x1_41d9_8640 move_walker(walker: usize, place: usize) {
        is_actor(place - place::POSITION);
        // SAFETY: the capsule of the test is that large.
        let lean: [u32; 2] = unsafe { at(walker + 0x334) };
        if IS_PLACED.take() { assert_eq!(lean, [0; 2]); did(Deed::PlaceWalker) } else { did(Deed::MoveWalker) }
    }
    0x1_41d7_fa50 spin_walker(_: usize, speed: &[f32; 4]) { assert_eq!(speed[..3], [0.0; 3]) }
    0x1_41d9_a890 support(_: usize) -> usize { usize::from(holds(|stage| stage.body.is_supported)) }
    0x1_41d9_8f60 set_true_state(_: usize, state: u32) { assert_eq!(state, 6) }
    0x1_4043_8aa0 tell_swims() {
        did(Deed::UpdateTilt);
        TILTS.set(false);
        did(Deed::TellSwims);
    }
    0x1_40d5_99c0 clear_knocked(_: usize, actor: usize, _: bool) { is_actor(actor); did(Deed::ClearKnocked) }
    0x1_40e1_5620 finish_reanimating(actor: usize) { is_actor(actor); did(Deed::FinishReanimating) }
    0x1_40d5_a350 set_layer(_: usize, _: usize, layer: u32) { assert_eq!(layer, 8) }
    0x1_40d5_a260 follow_animations(_: usize, _: usize, motion: u32, _: usize) { assert_eq!(motion, 2); did(Deed::FollowAnimations) }
    0x1_40d5_ab40 set_bumper(_: usize, actor: usize, is_on: bool) { is_actor(actor); did(Deed::SetBumper(is_on)) }
    0x1_40d7_3a20 enable_collision(actor: usize) { is_actor(actor); did(Deed::SetCollision(true)) }
    0x1_40d7_3ab0 disable_collision(actor: usize) { is_actor(actor); did(Deed::SetCollision(false)) }
    0x1_40d7_3b40 float(actor: usize) { is_actor(actor); did(Deed::Float(true)) }
    0x1_40d7_3b80 fall(actor: usize) { is_actor(actor); did(Deed::Float(false)) }
    0x1_403f_8540 scale(_: usize) -> f32 { stage(|stage| stage.body.scale) }
    0x1_416a_60d0 walker_state(_: usize) -> u32 { if holds(|stage| stage.body.is_swimming) { 5 } else { 0 } }
    0x1_41d9_8de0 jump(_: usize, height: f32) { did(Deed::Jump { height }) }

    // Life and death.
    0x1_40ca_6be0 partner(_: usize) -> usize { address_of(stage(|stage| stage.body.partner)) }
    0x1_40e0_3ea0 is_death_held(actor: usize) -> bool {
        stage(|stage| if who_is(actor) == who::ACTOR { stage.body.is_death_held } else { stage.prey.expect("prey").is_death_held })
    }
    0x1_40e7_9d20 forget_held_death(_: usize) { did(Deed::ForgetHeldDeath) }
    0x1_40d7_8330 kill(victim: usize, killer: usize, _damage: f32, is_told: bool, is_limp: bool) {
        assert!(is_told);
        if who_is(victim) == who::ACTOR {
            assert_eq!(is_limp, killer != 0);
            did(Deed::Die { killer: key_of(killer) });
        } else {
            is_actor(killer);
            assert!(is_limp);
            did(Deed::KillPrey(actor(who_is(victim))));
        }
    }
    0x1_40e0_3e40 hold_death(actor: usize, _: bool) { is_actor(actor); did(Deed::HoldDeath(true)) }
    0x1_40e0_3e80 release_death(actor: usize, _: bool) {
        let who = who_is(actor);
        did(if who == who::ACTOR { Deed::HoldDeath(false) } else { Deed::ReleasePrey(super::stage::actor(who)) });
    }
    0x1_40e0_3d80 end_kill_move(actor: usize) { is_actor(actor); did(Deed::EndKillMove) }
    0x1_40e3_a750 cry_dying(_: usize) { did(Deed::CryDying) }
    0x1_40e3_74c0 kill_sleeper(_: usize, actor: usize) { is_actor(actor); did(Deed::KillSleeper) }
    0x1_40d8_9dd0 can_fall(actor: usize, _: bool) -> bool {
        stage(|stage| if who_is(actor) == who::ACTOR { stage.body.can_fall } else { stage.body.opponent.expect("an opponent").can_fall })
    }
    0x1_40e7_3f40 throw(_: usize, whom: usize, from: usize, force: f32) {
        is_actor(from - place::POSITION);
        did(Deed::Throw { whom: (who_is(whom) != who::ACTOR).then(|| actor(who_is(whom))), force });
    }

    // Animations with others.
    0x1_4081_1bc0 leave_scenes(_: usize, handle: usize) { assert_eq!(held(handle), who::ACTOR); did(Deed::LeaveScenes) }
    0x1_4081_1e50 desynchronize(_: usize, handle: usize) {
        did(Deed::Desynchronize(Some(held(handle)).filter(|who| *who != who::ACTOR).map(actor)));
    }
    0x1_4081_19e0 exit_early(_: usize, actor: usize) { is_actor(actor); did(Deed::AllowEarlyExit) }
    0x1_4081_1690 people_of_scene(_: usize, _: usize, to: usize) -> bool {
        // The list begins with themselves and a thing, which both do not count.
        thread_local!(static PEOPLE: usize = zeros(0x10));
        let people = PEOPLE.with(|people| *people);
        let partner = stage(|stage| stage.body.scene_partner.map(number));
        // SAFETY: the list of the test, and an array of the game.
        unsafe {
            write(people, [who::ACTOR, who::DOOR, partner.unwrap_or(0), who::SITTER]);
            write(to + 0x8, people);
            write(to + 0x18, if partner.is_some() { 4u32 } else { 3 });
        }
        true
    }
    0x1_41b1_0d00 new_list(list: usize) -> usize { list }
    0x1_41b1_14b0 free_list(_: usize) {}
    0x1_41b1_0fc0 end_list(_: usize) {}

    // Actions.
    0x1_4080_2c30 base_action() -> usize { 0x90 }
    0x1_4080_2c90 flavor_action() -> usize { 0x98 }
    0x1_4016_a990 begin_action(to: usize, priority: u32, actor: usize, action: usize, _: usize) -> usize {
        is_actor(actor);
        ACTION.set((priority, action));
        to
    }
    0x1_4016_a880 end_action(_: usize) {}
    0x1_40f1_e880 do_action(_: usize) -> bool {
        assert_eq!(ACTION.get(), (2, 0x90));
        stage(|stage| stage.note(Note::Played(Animation::Base)))
    }
    0x1_40f9_2190 run_action(actor: usize, _: usize, _: bool) -> bool {
        is_actor(actor);
        assert_eq!(ACTION.get(), (2, 0x98));
        HAS_GESTURED.set(true);
        stage(|stage| stage.note(Note::Played(Animation::Flavor(GESTURE.take()))))
    }
    0x1_4081_d3f0 set_graph_integer(_: usize, variable: usize, value: i32) {
        match variable {
            0x1_458d_5430 => { assert_eq!(value & 0xff, 0); did(Deed::EndJump) }
            // The variable goes back to -1 once the gesture has begun.
            _ => if HAS_GESTURED.take() { assert_eq!(value, -1) } else { GESTURE.set(Some(value)) },
        }
    }

    // Talking.
    0x1_40e3_a4d0 greet(_: usize, actor: usize, kind: u32, line: u32, to: usize) {
        is_actor(actor);
        assert_eq!((kind, line), (3, 0x2d));
        did(Deed::SayPairedAttack(key_of(to)));
    }
    0x1_40e3_ab30 greeting(_: usize) -> usize { 0 }
    0x1_40e3_90d0 set_voice_started(_: usize, _: bool) { did(Deed::StartVoice) }
    0x1_40e3_9150 set_voice_failed(_: usize, _: bool) {}
    0x1_40e3_5da0 switch_interruptible(_: usize) { IS_SWITCHED.set(true); did(Deed::SwitchInterruptible) }
    0x1_40e3_5dd0 is_uninterruptible(_: usize) -> bool { holds(|stage| stage.body.is_uninterruptible) != IS_SWITCHED.take() }
    0x1_40e3_5df0 is_interrupted(_: usize) -> bool { holds(|stage| stage.body.is_to_be_interrupted) }
    0x1_40ca_2e30 interrupt_line(_: usize, _: u32) { did(Deed::InterruptLine) }
    0x1_40e7_8cc0 show_feeling(_: usize) { did(Deed::ShowFeeling) }
    0x1_40d6_e4c0 fade(actor: usize, volume: f32, milliseconds: u16) {
        is_actor(actor);
        did(Deed::AwakeSound(AwakeSound::Fade { volume, milliseconds }));
    }
    0x1_40d6_e610 stop_sound(actor: usize) { is_actor(actor); did(Deed::AwakeSound(AwakeSound::Stop)) }
    0x1_40d6_e580 pause_sound(actor: usize) { is_actor(actor); did(Deed::AwakeSound(AwakeSound::Pause)) }
    0x1_40d6_e6a0 resume_sound(actor: usize) { is_actor(actor); did(Deed::AwakeSound(AwakeSound::Resume)) }

    // Things.
    0x1_4015_2d40 form_by_name(payload: usize) -> usize {
        let id = stage(|stage| stage.objects.get(&name(payload)).copied());
        // Other things have names too.
        id.map_or_else(|| if text(payload) == "Door" { cast().things[who::DOOR as usize] } else { 0 }, prop)
    }
    0x1_40f8_cce0 load_object(_: usize, handle: usize, form: usize) { assert_eq!(held(handle), who::ACTOR); did(Deed::LoadObject(prop_link(form))) }
    0x1_40f8_cfb0 draw_object(_: usize, handle: usize, form: usize) { assert_eq!(held(handle), who::ACTOR); did(Deed::DrawObject(prop_link(form))) }
    0x1_4041_1730 hide_bone(thing: usize, bone: usize, hides: bool) -> bool {
        stage(|stage| stage.note(Note::Hid(reference(who_is(thing)), name(bone), hides)))
    }
    0x1_40e7_a7d0 hide_weapons(_: usize, actor: usize, hides: bool, why: u32) -> bool {
        is_actor(actor);
        assert_eq!(why, 1);
        stage(|stage| stage.note(Note::HidWeapons(hides)))
    }
    0x1_40e3_cc90 door(_: usize, to: usize) -> usize {
        hand(to, stage(|stage| stage.body.door).map(|_| who::DOOR))
    }
    0x1_40e3_ccc0 set_door(_: usize, _: usize, _: bool) { did(Deed::ForgetDoor) }
    0x1_4040_c750 activate(thing: usize, actor: usize, _: usize, count: u32) {
        is_actor(actor);
        did(match who_is(thing) {
            who::DOOR => { assert_eq!(count, 1); Deed::Activate(reference(who::DOOR)) }
            who::FETCHED => { assert_eq!(count, 12); Deed::Fetch(reference(who::FETCHED)) }
            other => unexpected("something to use", other as usize),
        });
    }
    0x1_40e3_5270 allow_activation(_: usize, allows: bool) { assert!(allows); did(Deed::AllowActivation) }
    0x1_40ea_d060 go_on_activating(_: usize) { did(Deed::GoOnActivating) }
    0x1_40e3_b150 fetched(_: usize) -> usize { if stage(|stage| stage.body.fetched).is_some() { cast().things[who::FETCHED as usize] } else { 0 } }
    0x1_40e3_b170 set_fetched(_: usize, what: usize, _: usize) { assert_eq!(what, 0); did(Deed::ForgetFetched) }
    0x1_4014_14d0 labels_of(base: usize) -> usize { base }
    0x1_403f_e040 player_has(_: usize, _: usize) -> bool { holds(|stage| stage.body.fetched.expect("something").is_with_player) }
    0x1_4008_b350 count(_: usize) -> i16 { 12 }
    0x1_40d8_a950 hold_in_mouth(actor: usize, _: u32, _: usize, _: usize) { is_actor(actor); MOUTH.set(true) }
    0x1_40d6_df50 tell_holds(event: usize) { is_actor(held_address(event)); did(Deed::TellHolds) }
    0x1_40b3_3b20 pipboy_boot(_: usize) { did(Deed::ShowPipboyBoot) }
    0x1_40eb_9a30 holotape(_: usize, _: usize) { did(Deed::PlayHolotape) }
    0x1_40e3_b0b0 order(_: usize) -> u32 { if holds(|stage| stage.body.player.orders_healing) { 9 } else { 2 } }
    0x1_40eb_5ce0 helper(_: usize) -> usize { address_of(stage(|stage| stage.body.player.helper)) }
    0x1_40eb_a170 heal(_: usize) -> bool { stage(|stage| stage.note(Note::Healed)) }
    0x1_40ca_54b0 has_stimpak(_: usize) -> bool { holds(|stage| stage.body.has_stimpak) }
    0x1_403f_b1a0 has_stealth_boy(actor: usize, id: u32, _: usize) -> bool {
        assert_eq!(id, 0x1234);
        stage(|stage| if who_is(actor) == who::HELPER { stage.body.player.helper_has_stealth_boy } else { stage.body.has_stealth_boy })
    }
    0x1_40e1_bcd0 equip(_: usize, actor: usize, item: &[usize; 2]) {
        let who = who_is(actor);
        // SAFETY: a global of the game that the test has set.
        let is_stimpak = item[0] == unsafe { at::<usize>(STIMPAK) };
        did(if is_stimpak { Deed::UseStimpak } else { Deed::UseStealthBoy { by: (who == who::HELPER).then(|| super::stage::actor(who)) } });
    }
    0x1_40eb_5da0 set_helper(_: usize, who: usize) { assert_eq!(who, 0); did(Deed::ForgetHelper) }

    // What to do next.
    0x1_40e3_5d50 pick_idle(_: usize, picks: bool) { assert!(picks); did(Deed::PickNewIdle) }
    0x1_4043_83a0 tell_picks_idle(actor: usize) { is_actor(held_address(actor)); did(Deed::TellPicksIdle) }
    0x1_40e4_6030 idle(_: usize) -> usize { if holds(|stage| stage.body.has_idle) { 0xa0 } else { 0 } }
    0x1_40e4_6070 target_of_idle(_: usize, to: usize) -> usize { hand(to, Some(who::PARTNER)) }
    0x1_40e3_5510 begin_idle(_: usize, actor: usize, _: u32, idle: usize, _: bool, target: usize) {
        is_actor(actor);
        assert_eq!((idle, who_is(target)), (0xa0, who::PARTNER));
        did(Deed::RepeatIdle);
    }
}

thread_local! {
    /// A body of physics, which knows its node.
    // SAFETY: the memory has just been made.
    static BODY: usize = { let body = zeros(0x20); unsafe { write(body + 0x10, node()) }; body };
    static MOVER: Cell<usize> = const { Cell::new(0) };
    static PHYSICS_THERE: Cell<usize> = const { Cell::new(0) };
    static PAYLOAD: Cell<Option<Name>> = const { Cell::new(None) };
    static IS_PLACED: Cell<bool> = const { Cell::new(false) };
    static IS_SWITCHED: Cell<bool> = const { Cell::new(false) };
    static HAS_GESTURED: Cell<bool> = const { Cell::new(false) };
    static MOUTH: Cell<bool> = const { Cell::new(false) };
    static TILTS: Cell<bool> = const { Cell::new(true) };
}

/// Where the actor looks.
const HEADING: f32 = 1.25;

fn held_address(holder: usize) -> usize {
    // SAFETY: the game passes the address of an address.
    unsafe { at(holder) }
}

fn place_of(furniture: Option<Furniture>) -> Option<u32> {
    furniture.map(|furniture| if furniture.key == reference(who::RESERVED) { who::RESERVED } else { who::OCCUPIED })
}

fn channel(caster: usize) -> Channel {
    let place = cast().casters.iter().position(|one| *one == caster).expect("a caster");
    [Channel::Left, Channel::Right, Channel::Voice][place]
}

/// The form of a thing for the hand.
fn prop(id: u32) -> usize {
    static FORMS: OnceLock<HashMap<u32, usize>> = OnceLock::new();
    FORMS.get_or_init(|| [0xc0, 0xc1].map(|id| (id, form(ANIMATION_OBJECT, id))).into())[&id]
}

fn prop_link(form: usize) -> Link<f4_forms::furnishing::AnimationObject> {
    // SAFETY: one of our forms.
    Link::new(FormId(unsafe { at(form + 0x14) }))
}

/// A form of a kind, which has nothing else.
fn form(kind: u8, id: u32) -> usize {
    let form = object(0x400, &[(0x170, is_bound as *const c_void)]);
    // SAFETY: the form is large enough.
    unsafe {
        write(form + place::KIND, kind);
        write(form + 0x14, id);
    }
    form
}

/// Where the game has how far an attack with a weapon has come.
fn set_equipped_state(place: usize, state: u32) {
    // SAFETY: the list of the test.
    unsafe {
        let list: usize = at(cast().equipped);
        let data: usize = at(list + place * EQUIPPED + 0x20);
        write(data + 0x38, state);
    }
}

/// How much room something has in the list of what is equipped.
const EQUIPPED: usize = 0x28;

/// What the actor casts, as it is on the stage.
fn set_casters() {
    for (place, caster) in cast().casters.into_iter().enumerate() {
        if let Some(casting) = stage(|stage| stage.casting[place]) {
            // SAFETY: a caster is that large.
            unsafe {
                write(caster + 0x28, usize::from(casting.has_spell));
                write(caster + 0x30, if casting.is_requested { 1u32 } else { 3 });
            }
        }
    }
}

/// Notes in which state the capsule is now, for which the game makes no call.
fn set_walker() {
    // SAFETY: the capsule of the test.
    let (timer, state): (f32, u32) = unsafe { (at(cast().walker + 0x314), at(cast().walker + 0x304)) };
    // Nobody gets up who turns limp.
    if state == u32::MAX {
        return;
    }
    assert_eq!(timer, 5.0);
    if TILTS.replace(true) {
        did(Deed::UpdateTilt);
    }
    did(Deed::SetWalker(match state {
        2 => Walker::InAir,
        5 => Walker::Swims,
        6 => Walker::OnlySwims,
        _ => unexpected("a state", state as usize),
    }));
}

/// Makes everybody and everything, by number.
fn make_things() -> [usize; who::COUNT as usize] {
    let actor_functions: [(usize, *const c_void); 18] = [
        (0x198, as_reference as *const c_void),
        (0x2d0, floats as *const c_void),
        (0x308, stop_talking as *const c_void),
        (0x3e0, caster as *const c_void),
        (0x460, model as *const c_void),
        (0x470, player_fights as *const c_void),
        (0x510, worn as *const c_void),
        (0x600, is_dead as *const c_void),
        (0x658, finish_dying as *const c_void),
        (0x768, attach_arrow as *const c_void),
        (0x770, detach_arrow as *const c_void),
        (0x778, reload as *const c_void),
        (0x818, swing as *const c_void),
        (0x900, sneak as *const c_void),
        (0x8, as_reference as *const c_void),
        (0x10, as_reference as *const c_void),
        (0x18, as_reference as *const c_void),
        (0x170, is_bound as *const c_void),
    ];
    let parts: [(usize, &[(usize, *const c_void)]); 4] = [
        (
            place::GRAPH,
            &[
                (0x20, graphs as *const c_void),
                (0xa0, graph_integer as *const c_void),
                (0xa8, graph_flag as *const c_void),
            ],
        ),
        (place::LABELS, &[(0x8, has_label as *const c_void)]),
        (place::VALUES, &[(0x8, actor_value as *const c_void)]),
        (
            place::STATE,
            &[
                (0x118, rest_far as *const c_void),
                (0x120, rests as *const c_void),
                (0x128, set_sighted as *const c_void),
                (0x130, set_reloading as *const c_void),
            ],
        ),
    ];
    let tables = parts.map(|(place, functions)| (place, table(functions)));
    std::array::from_fn(|number| {
        let thing = object(0x1200, &actor_functions);
        let is_thing = number as u32 >= who::RESERVED;
        // SAFETY: an actor of the game is smaller.
        unsafe {
            for (place, table) in tables {
                write(thing + place, table);
            }
            write(thing + place::KIND, if is_thing { 0x40 } else { ACTOR });
            write(thing + place::EXTRA, thing + place::EXTRA);
            write(thing + place::BASE, form(0x2a, 0));
        }
        thing
    })
}

/// Makes the people and things. The stand-ins stay for as long as the second one lives.
pub fn prepare(game: &mut Game) -> (Cast, Patch) {
    let patch = Patch::new(game, &functions());
    let things = make_things();
    let values = zeros(0x800);
    for place in (0..0x800).step_by(8) {
        // SAFETY: the list is that large. Nobody looks at the values.
        unsafe { write(values + place, 0x7000 + place) };
    }
    let weapons = std::array::from_fn(|slot| {
        let numbers = object(0x400, &[]);
        // Every other weapon has numbers of its own.
        [form(WEAPON, slot as u32), if slot % 2 == 0 { numbers } else { 0 }]
    });
    let cast = Cast {
        things,
        process: 0xb0,
        camera: zeros(0x200),
        vats: zeros(0x200),
        pipboy: zeros(0x200),
        walker: object(0x400, &[(0x200, walker_physics as *const c_void)]),
        model: object(0x200, &[(0x170, node_named as *const c_void)]),
        graphs: object(0x20, &[]),
        interaction: object(0x40, &[]),
        layer: zeros(0x20),
        mover: object(0x40, &[(0x18, ask_for_controls as *const c_void)]),
        controls: object(
            0x20,
            &[
                (0x8, move_by_animation as *const c_void),
                (0x10, move_by_steps as *const c_void),
                (0x18, move_with_turning as *const c_void),
                (0x20, moves_by_steps as *const c_void),
                (0x28, moves_by_animation as *const c_void),
                (0x30, moves_with_turning as *const c_void),
            ],
        ),
        casters: std::array::from_fn(|_| zeros(0x40)),
        weapons,
        equipped: zeros(0x20),
        shout: zeros(0x200),
        request: object(0x200, &[(0x8, request_kind as *const c_void)]),
        effect: object(0x100, &[(0x1d0, set_up_effect as *const c_void)]),
        potion: form(0x2e, 0x1234),
        cell: zeros(0x10),
        race: zeros(0x400),
        values,
    };
    let list = zeros(EQUIPPED * 8);
    // SAFETY: the memory is large enough.
    unsafe {
        write(cast.equipped, list);
        for place in 0..8 {
            write(list + place * EQUIPPED + 0x20, zeros(0x40));
        }
        write(cast.layer, LAYER);
        write(cast.request + 0x194, 4321u32);
        write(cast.effect + 0x88, cast.model);
        let fetched = things[who::FETCHED as usize];
        write(at::<usize>(fetched + place::BASE) + 0x8, table(&[(0x8, base_has_label as *const c_void)]));
    }
    CAST.set(Some(cast));
    (cast, patch)
}

impl Cast {
    /// Lets everybody be as in `stage`, which is also set for the stand-ins.
    pub fn set(&self, game: &Game, rules: &Rules, staged: &Stage, payload: &str) {
        super::stage::set_stage(staged.clone());
        let Stage { body, posture, .. } = staged;
        PAYLOAD.set(Some(Name::new(payload)));
        PHYSICS_THERE.set(if body.has_physics { PHYSICS_MEMORY.with(|memory| *memory) } else { 0 });
        TILTS.set(true);
        IS_SWITCHED.set(false);
        IS_PLACED.set(false);
        GESTURE.set(None);
        let thinks = body.attention.is_some();
        let person = self.things[who::ACTOR as usize];
        let player = self.things[who::PLAYER as usize];
        let bit = |is_set: bool, place: u32| u32::from(is_set) << place;
        // SAFETY: the places are those of the original's fields, and the game does not run meanwhile.
        unsafe {
            for thing in self.things {
                write(thing + place::COUNT, 500u32);
                write(thing + place::PROCESS, self.process);
            }
            write(person + place::HEADING, HEADING);
            write(
                person + place::POSTURE,
                (posture.flight as u32) << 14 | (posture.knocked as u32) << 21 | bit(posture.tracks_with_head, 31),
            );
            write(
                person + place::MORE_POSTURE,
                bit(posture.is_reanimating, 0)
                    | (posture.weapon as u32) << 1
                    | (posture.recoil as u32) << 6
                    | bit(posture.is_staggered, 9)
                    | (posture.gun as u32) << 14
                    | (posture.interacting as u32) << 18
                    | bit(posture.turns_to_look, 20),
            );
            write(person + place::CELL, self.cell);
            write(person + place::PROCESS, if thinks { self.process } else { 0 });
            write(person + place::FIGHT, if body.is_in_combat { self.process } else { 0 });
            write(person + place::OPPONENT, body.opponent.map_or(0, |opponent| number(opponent.key)));
            write(person + place::RACE, self.race);
            write(self.race + 0x1d8, bit(body.only_swims, 2));
            write(person + place::FLAGS, bit(body.is_mount, 1) | bit(body.graph_runs, 8) | IS_GRAPH_FORCED);
            let opponent = self.things[who::OPPONENT as usize];
            let thinks = body.opponent.is_some_and(|opponent| opponent.attention.is_some());
            write(opponent + place::PROCESS, if thinks { self.process } else { 0 });

            write(player + 0xe02, u8::from(body.player.is_switching_view) << 1);
            write(self.camera + 0x64, if body.is_watched { who::ACTOR } else { who::PLAYER });
            write(self.camera + 0x1a5, body.player.is_bow_zoomed);
            write(self.camera + 0x1ab, false);
            // Either of the two is enough.
            let by_magic = body.player.is_time_taken && staged.answers & 1 != 0;
            write(self.vats + 0x40, u32::from(body.player.is_time_taken && !by_magic));
            write(self.vats + 0x84, if by_magic { 0.5f32 } else { 0.0 });
            write(self.pipboy + 0x1b0, if body.player.has_chosen_stimpak { self.potion + 1 } else { 1 });
            write(self.walker + 0x300, CAN_PITCH * (staged.answers >> 1 & 1));
            write(self.walker + 0x304, u32::MAX);
            write(self.walker + 0x334, [1.0f32; 2]);

            for (number, furniture) in [(who::RESERVED, &staged.reserved), (who::OCCUPIED, &staged.occupied)] {
                let Some(furniture) = furniture else {
                    continue;
                };
                let base: usize = at(self.things[number as usize] + place::BASE);
                write(base + place::KIND, if furniture.is_terminal { TERMINAL } else { 0x2a });
                write(base + 0x17c, bit(furniture.waits_until_full, 24));
                write(base + 0x198, furniture.users.len() as u32);
            }
            if let Some(landing) = body.landing {
                write(self.request + 0x160, if landing.marker.is_some() { who::MARKER } else { 0 });
                write(self.request + 0x164, landing.place.to_array());
            }
            if GRABS.get() {
                let prey = staged.prey.map(|prey| if prey.actor.is_some() { who::PREY } else { who::DOOR });
                write(self.request + 0x164, prey.unwrap_or(0));
            }
            if let Some(shout) = body.shout {
                for (place, seconds) in shout.recovery.into_iter().enumerate() {
                    write(self.shout + (place + 5) * 0x18, seconds);
                }
            }
        }
        self.set_weapons(&staged.weapons);
        set_casters();
        game_rules(game, rules);
        let player = self.things[who::PLAYER as usize];
        // SAFETY: globals of the game.
        unsafe {
            *game.global::<usize>(PLAYER) = if staged.body.is_player { self.person() } else { player };
            *game.global::<usize>(PLAYER_CHARACTER) = player;
            *game.global::<usize>(CAMERA) = self.camera;
            *game.global::<usize>(VATS) = self.vats;
            *game.global::<usize>(PIPBOY) = self.pipboy;
            *game.global::<usize>(STIMPAK) = self.potion + 1;
            *game.global::<usize>(STEALTH_BOY) = self.potion;
            *game.global::<usize>(OTHER_VIEW) = VIEW_LABEL;
            *game.global::<usize>(NOT_FETCHED) = FETCH_LABEL;
            // The flags with which the game says what a thread does.
            *game.thread_local::<u32>(0x8bc) = u32::from(staged.body.is_loading) << 3;
        }
    }

    /// Lets the actor have these weapons, by their slots.
    fn set_weapons(&self, weapons: &[(u32, Weapon)]) {
        // SAFETY: the weapons of the test, and its list of them.
        unsafe {
            write(self.equipped + 0x10, weapons.len() as u32);
            for (place, (slot, weapon)) in weapons.iter().enumerate() {
                let [form, numbers] = self.weapons[*slot as usize];
                let list: usize = at(self.equipped);
                write(list + place * EQUIPPED, [form, numbers]);
                // Numbers of its own count, and not those of the form.
                let sounds = [weapon.attack_sound, weapon.equip_sound, weapon.unequip_sound, weapon.fast_equip_sound];
                let places = [(0x10, 0x1a8), (0x38, 0x1d0), (0x40, 0x1d8), (0x48, 0x1e0)];
                for (sound, (own, shared)) in sounds.into_iter().zip(places) {
                    let sound = sound.map_or(0, |sound| sound.id.0 as usize);
                    write(form + shared, if numbers == 0 { sound } else { 0xbad });
                    if numbers != 0 {
                        write(numbers + own, sound);
                    }
                }
                let automatic = u32::from(weapon.is_automatic) << 15;
                write(form + 0x1a8 + AUTOMATIC - 0x10, if numbers == 0 { automatic } else { !automatic });
                if numbers != 0 {
                    write(numbers + AUTOMATIC, automatic);
                }
            }
        }
        for (place, (_, weapon)) in weapons.iter().enumerate() {
            set_equipped_state(place, weapon.attack as u32);
        }
    }

    /// Who is animated.
    pub fn person(&self) -> usize {
        self.things[who::ACTOR as usize]
    }

    /// Lets the next handlers look for somebody to grab, and not for the ground.
    pub fn grabs(trigger: Trigger) {
        GRABS.set(matches!(trigger, Trigger::Grab | Trigger::LetGo));
    }

    /// What the game's person does with their body now, as far as handlers change it, beside what was `before`.
    pub fn posture(&self, before: Posture) -> Posture {
        // SAFETY: the places are those of the original's fields.
        let (posture, more): (u32, u32) =
            unsafe { (at(self.person() + place::POSTURE), at(self.person() + place::MORE_POSTURE)) };
        Posture {
            flight: Flight::from_number((posture >> 14 & 7) as u8),
            knocked: KnockedDown::from_number((posture >> 21 & 0xf) as u8),
            tracks_with_head: posture >> 31 != 0,
            is_reanimating: more & 1 != 0,
            recoil: Recoil::from_number((more >> 6 & 3) as u8),
            is_staggered: more >> 9 & 1 != 0,
            gun: Gun::from_number((more >> 14 & 0xf) as u8),
            interacting: Interacting::from_number((more >> 18 & 3) as u8),
            turns_to_look: more >> 20 & 1 != 0,
            ..before
        }
    }

    /// What the game has done without a call, in the order in which `ours` has it. All of it comes last there.
    pub fn silent_deeds(&self, staged: &Stage) -> Vec<Deed> {
        let mut deeds = Vec::new();
        // SAFETY: as in `set`.
        unsafe {
            let flags: u32 = at(self.person() + place::FLAGS);
            if staged.body.graph_runs && flags & GRAPH_RUNS == 0 {
                deeds.push(Deed::StopGraph);
            }
            if flags & IS_GRAPH_FORCED == 0 {
                deeds.push(Deed::EndForcedGraph);
            }
            if at::<bool>(self.camera + 0x1ab) {
                deeds.push(Deed::HoldPipboyCamera);
            }
            if at::<usize>(self.pipboy + 0x1b0) == 0 {
                deeds.push(Deed::ForgetPipboyItem);
            }
        }
        deeds
    }

    /// Whether a gesture has begun after which the graph's variable did not go back.
    pub fn has_open_gesture() -> bool {
        HAS_GESTURED.get()
    }

    /// Whether the camera looks closer along a bow now.
    pub fn is_bow_zoomed(&self) -> bool {
        // SAFETY: as in `set`.
        unsafe { at(self.camera + 0x1a5) }
    }

    /// Whether the capsule can lean now, and how far it does.
    pub fn pitch(&self) -> (bool, f32) {
        // SAFETY: as in `set`.
        unsafe { (at::<u32>(self.walker + 0x300) & CAN_PITCH != 0, at(self.walker + 0x334)) }
    }
}

/// Where the numbers of a weapon have whether it goes on firing.
const AUTOMATIC: usize = 0x110;

thread_local!(static PHYSICS_MEMORY: usize = zeros(0x100));

/// Gives the game our settings.
fn game_rules(game: &Game, rules: &Rules) {
    let Jumps { height, from_water, .. } = rules.jumps;
    // SAFETY: settings of the game.
    unsafe {
        *game.global::<f32>(0x1_4379_b888) = rules.knockdown.force;
        *game.global::<f32>(0x1_4372_aae8) = height;
        *game.global::<f32>(0x1_4372_ab00) = from_water;
    }
}
