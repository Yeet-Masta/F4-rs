//! What somebody wears and holds: putting things on and off, and what has to come off for them.
//!
//! [`crate::inventory`] keeps what somebody has, and marks what of it is worn. This decides what may be worn together,
//! and tells others of it.
//!
//! - [`Gear`] is what somebody near the player uses in which slot, and what waits until its model is read.
//! - [`Dressing`] changes it: [`put_on`](Dressing::put_on), [`take_off`](Dressing::take_off),
//!   [`toggle`](Dressing::toggle), and the queue.
//! - [`choosing`] is about what people put on by themselves: the best weapon, and their outfit.
//! - [`rules`] says what somebody may put on at all.
//! - [`figures`] has what all that is worn does: how well it protects, and what it weighs.
//! - [`footsteps`] knows which events of animations are steps.
//!
//! What others have to do because of a change is a list of [`Deed`]s, in the order of the original. Nothing here knows
//! of models, sounds or menus.

pub mod choosing;
pub mod figures;
pub mod footsteps;
pub mod letting_go;
mod putting_on;
mod queue;
pub mod rules;
mod taking_off;
#[cfg(test)]
mod tests;

pub use putting_on::PutOn;
pub use putting_on::Worn;
pub use queue::Waiting;
pub use taking_off::{TakeOff, Toggle};

use f4_core::name::Name;
use f4_forms::{
    Any, Form, FormId, Forms, Link,
    actor_value::ActorValue,
    body::slots::{base_slots, conflict},
    combat::EquipSlot,
    equipment::{Ammo, Armor, Weapon, WeaponKind},
    instance::{Assembly, MadeArmor, MadeWeapon},
    keyword::Keyword,
    magic::{Enchantment, Ingestible},
    race::Race,
    sound::Sound,
};

use crate::inventory::{
    Held, Inventory, Marks, Particulars, Stack,
    moving::{Exchange, Holder, HolderKind, PLAYER},
};

/// Which of the slots that somebody's race has, by its place in the list of the race. The first one is for the main
/// hand.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Place(pub u32);

impl Place {
    /// The main hand.
    pub const MAIN: Self = Self(0);
    /// A slot that the race does not have. It is behind all others.
    pub const NONE: Self = Self(u32::MAX);

    /// Where something in a slot is: in the first base slot that the slot covers. Without a slot, it is the main hand.
    pub fn of(slot: Option<Link<EquipSlot>>, race: &Race, forms: &Forms) -> Self {
        let Some(slot) = slot else { return Self::MAIN };
        let first = base_slots(slot, forms).first().copied();
        let place = race.equip_slots(forms).iter().position(|(slot, _)| Some(*slot) == first);
        place.and_then(|place| u32::try_from(place).ok()).map_or(Self::NONE, Self)
    }

    /// The slot that the race has there.
    pub fn slot(self, race: &Race, forms: &Forms) -> Option<Link<EquipSlot>> {
        let place = usize::try_from(self.0).ok()?;
        race.equip_slots(forms).get(place).map(|(slot, _)| *slot)
    }
}

/// Something that somebody uses in one of their slots.
#[derive(Clone, Debug, PartialEq)]
pub struct InUse {
    /// What it is.
    pub object: FormId,
    /// Its parts.
    pub assembly: Option<Assembly>,
    /// The slot, which can cover several base slots.
    pub slot: Link<EquipSlot>,
    /// Where that is.
    pub place: Place,
    /// The ammunition that is in it, if it is a weapon.
    pub ammo: Option<FormId>,
}

/// What somebody uses, beside the marks in their inventory.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Gear {
    /// What is in which slot, in the order of the places. Clothes are not here, as they take no slot. Nothing for
    /// somebody who is too far from the player.
    pub in_use: Option<Vec<InUse>>,
    /// What waits to be put on or taken off.
    pub waiting: Vec<Waiting>,
    /// What the player held in single hands before something for both hands, and gets back after it.
    pub one_handed: Vec<InUse>,
}

impl Gear {
    fn in_use(&self) -> &[InUse] {
        self.in_use.as_deref().unwrap_or_default()
    }

    /// What is in a slot, or in any that cannot be used together with it.
    pub fn in_slot(&self, slot: Link<EquipSlot>, forms: &Forms) -> impl Iterator<Item = &InUse> {
        self.in_use().iter().filter(move |item| conflict(item.slot, slot, forms))
    }

    /// What is at a place.
    pub fn at(&self, place: Place) -> Option<&InUse> {
        self.in_use().iter().find(|item| item.place == place)
    }

    /// The weapon at a place.
    pub fn weapon_at(&self, place: Place, forms: &Forms) -> Option<&InUse> {
        self.at(place).filter(|item| forms.weapons.get(item.object).is_some())
    }

    /// Puts something into its slot, where the order is kept.
    ///
    /// This looks for its place as the original does, since of several at the same place the first one counts.
    fn insert(&mut self, new: InUse) {
        let Some(in_use) = &mut self.in_use else { return };
        let (mut start, mut end) = (0, in_use.len());
        while start < end {
            let middle = start + (end - 1 - start) / 2;
            match new.place.cmp(&in_use[middle].place) {
                std::cmp::Ordering::Less => end = middle,
                std::cmp::Ordering::Equal => (start, end) = (middle, middle),
                std::cmp::Ordering::Greater => start = middle + 1,
            }
        }
        in_use.insert(start, new);
    }
}

/// What one sees somebody wear now.
///
/// Models are read later than things are put on. Until then, this is what was worn before.
#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    /// The armor on each of the 32 parts of the body.
    pub armor: [Option<FormId>; 32],
    /// How many weapons one sees on the back and the belt.
    pub weapons: u8,
}

/// Whose things change, and what is true for them now.
#[derive(Clone, Copy, Debug)]
pub struct Wearer<'a> {
    /// Who it is.
    pub holder: &'a Holder,
    /// Their race.
    pub race: &'a Race,
    /// The armor that stands for their bare skin.
    pub skin: Option<FormId>,
    /// How many weapons one may see on them at once.
    pub shown_weapons: u8,
    /// Whether things can wait until their models are read. That is so for who is near the player while no menu stops
    /// the game and no save is read, if they do not get into power armor or out of it.
    pub can_wait: bool,
    /// Whether they are in power armor.
    pub is_in_power_armor: bool,
    /// Whether they use furniture from which one can fight.
    pub fights_from_furniture: bool,
    /// Whether they have their weapon out.
    pub has_weapon_out: bool,
    /// Whether they fight.
    pub is_fighting: bool,
    /// Whether they shine the light of the Pip-Boy.
    pub shines: bool,
    /// Whether one sees weapons on them that they do not hold. It is off in the game: `bDisableGearedUp`.
    pub wears_weapons: bool,
    /// Whether stimpaks help them, if they are not the player.
    pub takes_stimpaks: bool,
    /// Whether they are a robot, which repair kits are for.
    pub is_robot: bool,
}

impl Wearer<'_> {
    fn is_player(&self) -> bool {
        self.holder.id == PLAYER
    }

    fn is_dead(&self) -> bool {
        match self.holder.kind {
            HolderKind::Dead => true,
            HolderKind::Living | HolderKind::Container => false,
        }
    }
}

/// What has to be known of somebody that depends on what it is about.
pub trait Body {
    /// Whether what this value stands for is crippled, such as an arm.
    fn is_crippled(&self, value: Link<ActorValue>) -> bool;

    /// Whether they attack with what they have at a place.
    fn is_attacking(&self, place: Place) -> bool;

    /// Whether they begin to attack with what they have at a place, such as somebody who is about to throw it.
    fn is_starting_attack(&self, place: Place) -> bool;

    /// How many shots are left in the weapon at a place before it has to be loaded.
    fn rounds(&self, place: Place) -> u32;

    /// Whether magic that works as long as one wears something works for them.
    fn can_wear_magic(&self, enchantment: Link<Enchantment>) -> bool;

    /// Uses something with an animation of its own, in place of using it at once. The thing is used up when the
    /// animation says so. Gives whether there is such an animation.
    fn uses_with_animation(&mut self, object: FormId) -> bool;

    /// Eats or drinks something from a stack. Gives whether that worked.
    fn consumes(&mut self, object: FormId, stack: usize) -> bool;
}

/// Forms that the rules are about, which the game finds by the names of its default objects.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SpecialForms {
    /// The label of what is used with an animation.
    pub used_with_animation: Option<Link<Keyword>>,
    /// The label of batteries for power armor, which nobody can eat.
    pub battery: Option<Link<Keyword>>,
    /// The label of pieces of power armor.
    pub power_armor: Option<Link<Keyword>>,
    /// The label of armor that has a lamp of its own.
    pub own_light: Option<Link<Keyword>>,
    /// The label of what the player cannot put on.
    pub not_for_player: Option<Link<Keyword>>,
    /// Ammunition that only stands for what weapons are really loaded with.
    pub stand_ins: [Option<Link<Ammo>>; 2],
    /// The label of armor for the chest, which gains twice as much by its condition.
    pub chest: Option<Link<Keyword>>,
    /// What heals people.
    pub stimpak: Option<Link<Ingestible>>,
    /// What repairs robots.
    pub repair_kit: Option<Link<Ingestible>>,
}

impl SpecialForms {
    /// Finds them among all forms.
    pub fn find(forms: &Forms) -> Self {
        fn find<T>(forms: &Forms, name: &str) -> Option<Link<T>> {
            let object = forms.default_objects.get(forms.named(Name::new(name))?)?;
            object.data.form.map(|form| Link::new(form.id))
        }
        let listed = |letters: [u8; 4]| -> Option<Link<Any>> {
            *forms.default_object_lists.iter().next()?.data.forms.get(&letters)?
        };
        Self {
            chest: listed(*b"KWCU").map(|label| Link::new(label.id)),
            used_with_animation: find(forms, "PlayAnimOnActivateKeyword_DO"),
            battery: find(forms, "PowerArmorBatteryKeyword_DO"),
            power_armor: find(forms, "PowerArmorArmorKeyword_DO"),
            own_light: find(forms, "PipboyLightOverrideKeyword_DO"),
            not_for_player: find(forms, "PlayerCannotEquipKeyword_DO"),
            stand_ins: [find(forms, "AmmoJunkJet_DO"), find(forms, "AmmoSyringer_DO")],
            stimpak: find(forms, "StimpackObject_DO"),
            repair_kit: find(forms, "RepairKitObject_DO"),
        }
    }

    fn is_stand_in(&self, ammo: Option<FormId>) -> bool {
        ammo.is_some() && self.stand_ins.iter().any(|stand_in| stand_in.map(|stand_in| stand_in.id) == ammo)
    }
}

/// What the records of slots say beside [`EquipSlot`].
#[derive(Clone, Copy, Debug, Default)]
pub struct SlotKinds<'a> {
    /// Slots for things that are held, such as weapons.
    pub for_items: &'a [Link<EquipSlot>],
    /// Slots that can do without what they are made of, as for things that one can use with a broken arm.
    pub optional: &'a [Link<EquipSlot>],
}

/// What the player is told.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Message {
    /// The arm for it is crippled.
    ArmIsCrippled,
    /// Something that is worn cannot be taken off.
    CannotTakeOff,
    /// It cannot be put on.
    CannotPutOn,
    /// Its magic does not work for the player.
    CannotUseMagic,
    /// A quest needs it, so it cannot be eaten.
    QuestNeedsFood,
    /// It is nothing to eat.
    IsNoFood,
    /// It is a loose part.
    CannotPutOnPart,
    /// It is a piece of power armor, and the player is not in power armor.
    NeedsPowerArmor,
    /// The player is in power armor.
    IsInPowerArmor,
    /// It is broken.
    IsBroken,
    /// Somebody struck the weapon out of the player's hands.
    LostWeapon,
}

/// Which sound of something is heard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Noise {
    /// That of taking it.
    PickUp,
    /// That of putting it down.
    PutDown,
    /// That of eating or drinking it, or else that of taking it.
    Use,
    /// That of a lamp in the hand, for which the game has one sound.
    Lamp,
}

impl Noise {
    /// The sound that it is for something. That of a lamp is not among the forms: the game finds it by its name.
    pub fn sound(self, object: FormId, forms: &Forms) -> Option<Link<Sound>> {
        match self {
            Self::PickUp => forms.pick_up_sound(object),
            Self::PutDown => forms.put_down_sound(object),
            Self::Use => match forms.ingestibles.get(object) {
                Some(food) => food.data.use_sound,
                None => forms.pick_up_sound(object),
            },
            Self::Lamp => None,
        }
    }
}

/// What others have to do, or have to hear of.
#[derive(Clone, Debug, PartialEq)]
pub enum Deed {
    /// The player reads this.
    Said(Message),
    /// The player reads that this was put on.
    SaidPutOn(FormId),
    /// Somebody stops an attack, as they attack with something that changes.
    AttackStopped,
    /// Scripts hear that something was put on or taken off.
    ScriptsTold {
        /// What it is.
        object: FormId,
        /// The number by which scripts know a single thing.
        unique: Option<u16>,
        /// The reference that a single thing was in the world.
        reference: Option<FormId>,
        /// Whether it is put on or used, and not taken off.
        is_on: bool,
    },
    /// Everybody who waits for it hears that something was put on or used.
    PutOn(FormId),
    /// Who follows all changes, such as menus, hears that something was to be put on or taken off.
    Asked {
        /// What it is.
        object: FormId,
        /// Whether it was to be put on.
        is_on: bool,
    },
    /// What is in a place is another weapon now.
    WeaponChanged(Place),
    /// A weapon has other ammunition in it now, or none.
    AmmoChanged(Place, Option<FormId>),
    /// The shots in a weapon have to be counted anew.
    AmmoCounted(Place),
    /// There are so many shots in a weapon now.
    RoundsSet(Place, u32),
    /// A weapon is ready: its magic is charged by what is left in it, and the next shot is no tracer.
    WeaponReady(FormId, Place),
    /// A weapon is put away, and with it the magic that its charge paid for.
    WeaponDone(FormId, Place),
    /// A model of something held has to appear.
    Shown(FormId, Place),
    /// A model of something held has to go.
    Hidden(FormId, Place),
    /// The armor on the body goes at once, as other armor comes to its place.
    ArmorHidden(FormId),
    /// The body has to be put together anew, since armor changed.
    BodyChanged,
    /// A sound of something is heard.
    Heard(FormId, Noise),
    /// An actor value changes by this much.
    ValueChanged(Link<ActorValue>, f32),
    /// The magic of something that is worn begins. The particulars are those of the thing.
    MagicBegins(FormId, Box<Particulars>),
    /// The magic of something that was worn ends.
    MagicEnds(FormId),
    /// How much of each kind of damage is stopped changed: see [`figures::resistances`].
    ResistancesChanged,
    /// What is worn weighs something else now, so that one is faster or slower: see [`figures::weight_worn`].
    WeightChanged,
    /// How much damage one does has to be worked out anew.
    DamageChanged,
    /// The animations for what is held have to be read and chosen.
    AnimationsChanged,
    /// The player changes guns with an animation, as the next one waits for its model.
    GunChanging,
    /// Somebody lost their weapon to a blow, which who fights them and everybody who waits for it hears.
    Disarmed,
    /// Menus show what somebody has of this anew.
    Listed(FormId),
    /// A piece of power armor was put on or taken off, so that the condition of a limb is another one.
    PowerArmorChanged {
        /// The piece.
        object: FormId,
        /// How whole it is, from 0 to 1, if it was put on.
        condition: Option<f32>,
    },
    /// What the frame of power armor wears has to be put on again, as all was taken off.
    PowerArmorAgain,
    /// The light of the Pip-Boy has to go off.
    LightOff,
    /// The player wants to put poison on their weapon.
    PoisonChosen(FormId),
}

/// Changes what somebody wears and holds.
pub struct Dressing<'a, 'b, B> {
    /// What they use.
    pub gear: &'a mut Gear,
    /// What they have.
    pub inventory: &'a mut Inventory,
    /// Who they are.
    pub wearer: Wearer<'a>,
    /// What else has to be known of them.
    pub body: &'a mut B,
    /// What one sees them wear. Nothing as long as they have no model.
    pub shown: Option<&'a mut Shown>,
    /// The forms, and where inventories tell what came and went.
    pub exchange: &'a mut Exchange<'b>,
    /// See [`SpecialForms`].
    pub special: &'a SpecialForms,
    /// See [`SlotKinds`].
    pub slots: SlotKinds<'a>,
    /// The slot for which others are emptied at this moment. Nothing to begin with.
    pub replacing: Option<Link<EquipSlot>>,
    /// What others have to do, in order.
    pub deeds: &'a mut Vec<Deed>,
}

impl<'b, B: Body> Dressing<'_, 'b, B> {
    fn forms(&self) -> &'b Forms {
        self.exchange.forms
    }

    fn tell(&mut self, deed: Deed) {
        self.deeds.push(deed);
    }

    /// Tells something if it is the player.
    fn say(&mut self, message: Message) {
        if self.wearer.is_player() {
            self.tell(Deed::Said(message));
        }
    }

    /// Plays a sound of something if it is the player.
    fn let_hear(&mut self, object: FormId, noise: Noise) {
        if self.wearer.is_player() {
            self.tell(Deed::Heard(object, noise));
        }
    }

    fn place_of(&self, slot: Option<Link<EquipSlot>>) -> Place {
        Place::of(slot, self.wearer.race, self.forms())
    }

    /// The mark for something at a place. Where the place is not one of those that such things have, it is the first
    /// one.
    fn mark_of(&self, object: FormId, assembly: Option<&Assembly>, place: Place) -> Marks {
        let slot = place.slot(self.wearer.race, self.forms());
        mark_in(object, assembly, slot, self.forms()).unwrap_or(Marks::FIRST_SLOT)
    }

    /// Whether what somebody has in use can be taken off: it is not marked in their inventory as what they cannot take
    /// off.
    fn can_take_off(&self, item: &InUse) -> bool {
        can_take_off(self.inventory, item.object, item.assembly.as_ref(), Some(item.slot), self.forms())
    }
}

/// The slot that something takes, with what its parts make of it.
pub fn slot_of(object: FormId, assembly: Option<&Assembly>, forms: &Forms) -> Option<Link<EquipSlot>> {
    let of_parts = || MadeWeapon::new(forms.weapons.get(object)?, assembly?, forms).slot;
    let slot = of_parts().or_else(|| forms.parts(object)?.slot);
    slot.filter(|slot| forms.get(*slot).is_some())
}

/// The mark for something in a slot. Nothing if it does not fit there.
fn mark_in(object: FormId, assembly: Option<&Assembly>, slot: Option<Link<EquipSlot>>, forms: &Forms) -> Option<Marks> {
    let own = slot_of(object, assembly, forms);
    let place = match slot {
        Some(slot) => forms.place_of_slot(object, own, slot)?,
        // Only what takes no slot fits to none.
        None if own.is_none() => 0,
        None => return None,
    };
    Some(Marks::of_slot(place))
}

/// Whether somebody can take something off by themselves. The first stack with the same parts that is worn there
/// decides, and what is not worn is no obstacle.
pub fn can_take_off(
    inventory: &Inventory,
    object: FormId,
    assembly: Option<&Assembly>,
    slot: Option<Link<EquipSlot>>,
    forms: &Forms,
) -> bool {
    let Some(mark) = mark_in(object, assembly, slot, forms) else { return true };
    let worn = inventory.get(object).filter(|held| held.stacks().first().is_some_and(Stack::is_worn));
    let mut stacks = worn.map_or(&[][..], Held::stacks).iter();
    let stack = stacks.find(|stack| has_parts(stack, assembly) && stack.marks.contains(mark));
    stack.is_none_or(|stack| !stack.marks.contains(Marks::IS_FIXED))
}

/// Whether a stack has just these parts.
fn has_parts(stack: &Stack, assembly: Option<&Assembly>) -> bool {
    is_changed(stack.particulars.assembly.as_ref()) == is_changed(assembly)
}

/// Parts that change something. An empty list is as good as none.
fn is_changed(assembly: Option<&Assembly>) -> Option<&Assembly> {
    assembly.filter(|assembly| assembly.template.is_some() || !assembly.parts.is_empty())
}

/// Whether somebody wears any of a kind. As what is worn stands first, only the first stack counts.
pub fn is_worn(inventory: &Inventory, object: FormId) -> bool {
    inventory.get(object).is_some_and(|held| held.stacks().first().is_some_and(Stack::is_worn))
}

/// What kind of weapon something is, if it is one.
fn weapon_kind(object: FormId, forms: &Forms) -> Option<WeaponKind> {
    let weapon: &Form<Weapon> = forms.weapons.get(object)?;
    weapon.data.stats.kind
}

/// A weapon with its parts.
fn made_weapon<'a>(object: FormId, assembly: Option<&Assembly>, forms: &'a Forms) -> Option<MadeWeapon<'a>> {
    Some(MadeWeapon::new(forms.weapons.get(object)?, assembly.unwrap_or(&Assembly::default()), forms))
}

/// Armor with its parts.
fn made_armor<'a>(armor: &'a Form<Armor>, assembly: Option<&Assembly>, forms: &Forms) -> MadeArmor<'a> {
    MadeArmor::new(armor, assembly.unwrap_or(&Assembly::default()), forms)
}
