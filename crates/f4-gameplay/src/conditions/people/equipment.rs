//! Questions about what somebody holds and wears.

use f4_ai::conditions::{
    ParameterKind::{Form, Number},
    Question,
};
use f4_forms::{
    Any, Link,
    actor_value::ActorValue,
    combat::EquipSlot,
    equipment::{Weapon, WeaponKind},
};
use f4_world::{ActorKey, ReferenceKey};

use super::{Function, Player, form, one, subject};

/// What these questions have to know.
pub trait Equipment: Player {
    /// Whether somebody wears or holds something, or anything of a list of forms.
    fn has_equipped(&self, whose: ReferenceKey, item: Link<Any>) -> bool;

    /// The weapons that somebody has equipped, in the order in which the game has them. Nothing for who does nothing
    /// now, as they are too far from the player.
    fn weapons(&self, actor: ActorKey) -> Option<Vec<EquippedWeapon>>;

    /// The weapon that somebody uses now.
    fn current_weapon(&self, actor: ActorKey) -> Option<WeaponNow>;

    /// The weapon in the main place for weapons.
    fn main_weapon(&self, actor: ActorKey) -> Option<WeaponNow>;

    /// The number of the place in which the weapon is that somebody uses now.
    fn weapon_place(&self, actor: ActorKey) -> Option<u32>;

    /// What a weapon in the world is now.
    fn weapon_in_world(&self, reference: ReferenceKey) -> Option<WeaponNow>;

    /// Whether a list of forms has something in it.
    fn is_in_list(&self, form: Link<Any>, list: Link<Any>) -> bool;

    /// What somebody has equipped in the main place, where a spell would be too.
    fn main_item(&self, actor: ActorKey) -> Option<Link<Any>>;

    /// What kind of equipment something is: the number of the [`WeaponKind`] for weapons, 24 for spells, 25 for armor,
    /// 26 for lights, and 0 for anything else.
    fn equipment_kind(&self, item: Link<Any>) -> i16;

    /// Whether something is a weapon that a spell made.
    fn is_bound_weapon(&self, item: Link<Any>) -> bool;

    /// Whether somebody has a spell ready in one of their hands.
    fn has_spell_in_hands(&self, actor: ActorKey) -> bool;

    /// Whether somebody holds a light.
    fn holds_light(&self, actor: ActorKey) -> bool;

    /// Whether somebody holds a shield.
    fn holds_shield(&self, actor: ActorKey) -> bool;

    /// How far somebody is with drawing their weapon.
    fn draw(&self, actor: ActorKey) -> DrawState;

    /// What somebody does with their gun.
    fn gun(&self, actor: ActorKey) -> GunState;

    /// The condition of an item, from 0 to 1.
    fn condition(&self, reference: ReferenceKey) -> f32;

    /// Where something is worn or held, as far as its mods know.
    fn slot(&self, reference: ReferenceKey) -> Option<Link<EquipSlot>>;

    /// The level of the thing for which the game chooses a template now. Nothing if there is none.
    fn level_of_template(&self, question: &Question<'_>) -> Option<u8>;
}

/// A weapon that somebody has equipped.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EquippedWeapon {
    /// Which one.
    pub weapon: Link<Weapon>,
    /// How it is used.
    pub kind: Option<WeaponKind>,
}

/// What a weapon is with its mods.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WeaponNow {
    /// How it is used. Mods do not change that.
    pub kind: Option<WeaponKind>,
    /// The flags, as in [`WeaponStats::flags`](f4_forms::equipment::WeaponStats::flags).
    pub flags: u32,
    /// The actor value that says how well one uses it.
    pub skill: Option<Link<ActorValue>>,
}

/// How far somebody is with drawing their weapon.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[expect(missing_docs, reason = "the names say it")]
pub enum DrawState {
    #[default]
    Sheathed,
    WantsToDraw,
    Drawing,
    Drawn,
    WantsToSheathe,
    Sheathing,
}

/// What somebody does with their gun.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[expect(missing_docs, reason = "the names say it")]
pub enum GunState {
    #[default]
    None,
    Relaxed,
    Down,
    Alert,
    Reloading,
    Ready,
    Sighted,
    Firing,
    FiringSighted,
}

/// The function with this number, if it is about these.
pub(super) fn function<W: Equipment>(id: u16) -> Option<Function<W>> {
    /// The flag of a weapon that shoots when its button is let go, after it was charged.
    const CHARGES: u32 = 1 << 9;

    Some(match id {
        101 => Function::<W>::whether("IsWeaponMagicOut", |world, actor| world.draw(actor) >= DrawState::Drawing),
        102 => Function::<W>::whether("IsTorchOut", W::holds_light),
        103 => Function::<W>::whether("IsShieldOut", W::holds_shield),
        108 => Function::<W>::how_much("GetWeaponAnimType", kind_of_weapon),
        109 => {
            Function::<W>::special("IsWeaponSkillType", |world, question| has_skill(world, question)).with(one(Form))
        }
        182 => Function::<W>::whether_asked("GetEquipped", has_equipped).with(one(Form)),
        263 => Function::<W>::how_much("IsWeaponOut", what_is_out),
        // The original has no answer but this one. See `IsTorchOut`.
        306 => Function::<W>::whether("IsActorUsingATorch", |_, _| false),
        398 => Function::<W>::whether_asked("IsWeaponInList", has_weapon_of_list).with(one(Form)),
        479 => Function::<W>::whether_asked("GetIsUsedItemEquipType", fits_slot).with(one(Form)),
        597 => Function::<W>::asked("GetEquippedItemType", |world, question| {
            main_item(world, question).map_or(0.0, |item| world.equipment_kind(item).into())
        })
        .with(one(Number)),
        636 => Function::<W>::whether("HasTwoHandedWeaponEquipped", has_two_handed_weapon),
        703 => Function::<W>::whether("HasScopeWeaponEquipped", |world, actor| {
            has_main_weapon_with(world, actor, Weapon::HAS_SCOPE)
        }),
        706 => Function::<W>::whether_asked("HasBoundWeaponEquipped", |world, question| {
            main_item(world, question).is_some_and(|item| world.is_bound_weapon(item))
        })
        .with(one(Number)),
        723 => Function::<W>::asked("GetItemHealthPercent", |world, question| {
            question.subject.map_or(0.0, |item| world.condition(item))
        }),
        738 => Function::<W>::how_much("GetActorGunState", |world, actor| f32::from(world.gun(actor) as u8)),
        743 => Function::<W>::asked("ObjectTemplateItem_GetLevel", |world, question| {
            world.level_of_template(question).map_or(0.0, f32::from)
        })
        .without_subject(),
        767 => Function::<W>::asked("GetWeaponEquipIndex", place_of_weapon),
        791 => {
            Function::<W>::whether("IsWeaponChargeAttack", |world, actor| has_main_weapon_with(world, actor, CHARGES))
        }
        793 => Function::<W>::whether("IsWeaponChargingHoldAttack", |world, actor| {
            has_main_weapon_with(world, actor, Weapon::HOLD_FOR_POWER)
        }),
        _ => return None,
    })
}

fn has_equipped(world: &impl Equipment, question: &Question<'_>) -> bool {
    question.subject.zip(form(question, 0)).is_some_and(|(whose, item)| world.has_equipped(whose, item))
}

/// The number that conditions have for a kind of weapon. Without a kind it is -1.
fn number_of_kind(kind: Option<WeaponKind>) -> f32 {
    kind.map_or(-1.0, |kind| f32::from(kind as u8))
}

/// The number of the kind of the weapon that somebody uses. Without one it is 0, as for hands.
fn kind_of_weapon(world: &impl Equipment, actor: ActorKey) -> f32 {
    world.current_weapon(actor).map_or(0.0, |weapon| number_of_kind(weapon.kind))
}

/// Without an answer for what is no weapon.
fn has_skill(world: &impl Equipment, question: &Question<'_>) -> Option<f32> {
    let weapon = world.weapon_in_world(question.subject?)?;
    let is_same = weapon.skill.is_some_and(|skill| form(question, 0) == Some(skill));
    Some(super::truth(is_same))
}

/// What somebody has drawn: 2 is a weapon, 1 their fists, and 0 nothing or a spell.
fn what_is_out(world: &impl Equipment, actor: ActorKey) -> f32 {
    match world.weapons(actor) {
        Some(weapons) if world.draw(actor) >= DrawState::Drawn => {
            if !weapons.is_empty() {
                2.0
            } else if world.has_spell_in_hands(actor) {
                0.0
            } else {
                1.0
            }
        }
        _ => 0.0,
    }
}

fn has_weapon_of_list(world: &impl Equipment, question: &Question<'_>) -> bool {
    let Some((actor, list)) = subject(world, question).zip(form(question, 0)) else { return false };
    world
        .weapons(actor)
        .is_some_and(|weapons| weapons.iter().any(|equipped| world.is_in_list(Link::new(equipped.weapon.id), list)))
}

fn has_two_handed_weapon(world: &impl Equipment, actor: ActorKey) -> bool {
    world.weapons(actor).is_some_and(|weapons| {
        weapons.iter().any(|equipped| {
            matches!(equipped.kind, Some(WeaponKind::TwoHandSword | WeaponKind::TwoHandAxe | WeaponKind::Bow))
        })
    })
}

fn has_main_weapon_with(world: &impl Equipment, actor: ActorKey, flag: u32) -> bool {
    world.main_weapon(actor).is_some_and(|weapon| weapon.flags & flag != 0)
}

/// What is equipped. The parameter says for which hand one wants to know it, but as in the original, it is ignored.
fn main_item(world: &impl Equipment, question: &Question<'_>) -> Option<Link<Any>> {
    world.main_item(subject(world, question)?)
}

/// Also true if something can be worn nowhere, and the condition names no place.
fn fits_slot(world: &impl Equipment, question: &Question<'_>) -> bool {
    question.subject.is_some_and(|item| world.slot(item) == form(question, 0))
}

/// The number of the place of the weapon that somebody uses, which is the highest one there is if it is in none. For
/// what is no actor it is -1.
fn place_of_weapon(world: &impl Equipment, question: &Question<'_>) -> f32 {
    subject(world, question).map_or(-1.0, |actor| world.weapon_place(actor).unwrap_or(u32::MAX) as f32)
}
