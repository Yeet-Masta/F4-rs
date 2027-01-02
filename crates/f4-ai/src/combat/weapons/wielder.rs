//! What the choice of weapons asks about somebody who fights.

use f4_forms::{
    Any, Forms, Link,
    actor_value::ActorValue,
    combat::{CombatChoices, EquipSlot},
    equipment::Ammo,
    instance::MadeWeapon,
    keyword::Keyword,
};

use super::{
    Item, Object,
    magic::{Caster, Magic},
    rating::SpellReach,
    slots::Slots,
};
use crate::combat::{controller::KeptKey, formulas::Range, magic::Arms};

/// How the body of somebody is, as far as weapons mind it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Body {
    /// Nothing keeps them from anything.
    #[default]
    Able,
    /// They lie on the ground.
    KnockedDown,
    /// Nobody sees them.
    Invisible,
    /// They are dead.
    Dead,
}

/// How it stands between somebody and their target at the moment in which they choose their weapons.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Situation {
    /// How their body is.
    pub body: Body,
    /// Whether they can walk.
    pub can_move: bool,
    /// The places that are crippled or cut off.
    pub lost: Slots,
    /// How far both bodies reach.
    pub extent: f32,
    /// How near both can get before they touch.
    pub collision_extent: f32,
    /// The distances that the target will have soon. See
    /// [`TargetDistance`](crate::combat::formulas::ranges::TargetDistance).
    pub distance: Range,
    /// How far weapons have to reach. See [`NeededRange`](crate::combat::formulas::ranges::NeededRange).
    pub needed_range: f32,
    /// The factor for the distances at which weapons work best. See
    /// [`RangeFactor`](crate::combat::formulas::ranges::RangeFactor).
    pub range_factor: f32,
    /// How far they see. See [`DetectionRange`](crate::combat::formulas::ranges::DetectionRange).
    pub sight: f32,
    /// How far the target can hurt them.
    pub target_range: f32,
    /// How much better a weapon has to be for which they would have to change the distance. See
    /// [`RangePreference`](crate::combat::formulas::ranges::RangePreference).
    pub range_preference: f32,
}

/// Some things that somebody has, and that are alike.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stack {
    /// What they are.
    pub object: Object,
    /// How many there are.
    pub count: u32,
    /// Whether they are worn and nobody may take them off.
    pub is_fixed: bool,
    /// How much of its magic a staff has left.
    pub charge: f32,
    /// Whether a quest needs them.
    pub is_needed: bool,
}

/// What magic would do for somebody at this moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Appraisal {
    /// How it is used.
    pub caster: Caster,
    /// Which of its effects counts, by its place.
    pub effect: u32,
    /// How long it works, in seconds.
    pub duration: f32,
    /// How strong it is.
    pub magnitude: f32,
    /// What it costs.
    pub cost: f32,
    /// Whether they could ever pay that.
    pub is_affordable: bool,
    /// How good it is.
    pub worth: f32,
    /// How it reaches its target.
    pub reach: SpellReach,
}

/// What something takes from whoever uses it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Price {
    /// From what it is taken.
    pub from: Purse,
    /// How much.
    pub amount: f32,
}

/// From what somebody pays for magic.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Purse {
    /// An actor value, such as action points.
    Value(Link<ActorValue>),
    /// The charge of what they hold in one hand. The value is that of this hand.
    Charge(Link<ActorValue>),
}

/// Somebody who chooses weapons.
///
/// The methods stand in the order of the topics. Whatever needs more than records comes from elsewhere.
pub trait Wielder {
    /// Gives a key that nobody else has, for a new item.
    fn new_key(&mut self) -> KeptKey;
    /// Takes back the key of an item that is gone.
    fn drop_key(&mut self, key: KeptKey);

    /// All forms.
    fn forms(&self) -> &Forms;
    /// The slots of their race that exist. Their order gives the numbers of places.
    fn slots(&self) -> &[Link<EquipSlot>];
    /// The slots that can do without what they are made of.
    fn optional_slots(&self) -> &[Link<EquipSlot>];
    /// The slot for the main weapon.
    fn main_slot(&self) -> Option<Link<EquipSlot>>;
    /// The slot for blocking with a weapon that is held in one hand.
    fn block_slot(&self) -> Option<Link<EquipSlot>>;
    /// The slot that potions take in a fight, whatever their own is.
    fn potion_slot(&self) -> Option<Link<EquipSlot>>;
    /// The slot in which something is held, as its record says. For a weapon, its parts can change it.
    fn slot_of(&self, object: Object) -> Option<Link<EquipSlot>>;

    /// Everything that they have, in its order. Things of one kind follow each other.
    fn stacks(&self) -> Vec<Stack>;
    /// All spells that they know, in the order in which one goes through them.
    fn spells(&self) -> Vec<Link<Any>>;
    /// What they fight with if they hold nothing.
    fn unarmed(&self) -> Object;
    /// A weapon with its parts. Nothing if it is no weapon.
    fn weapon(&self, object: Object) -> Option<MadeWeapon<'_>>;
    /// Whether their race, and what they can do with their hands, lets them use a weapon.
    fn can_use(&self, weapon: Object) -> bool;
    /// Whether the race can hold any weapon to strike with.
    fn can_hold_weapons(&self) -> bool;
    /// The label of fists that can block. All other weapons to strike with can.
    fn blocking_fists(&self) -> Option<Link<Keyword>>;
    /// Whether armor is a shield for their race.
    fn is_shield(&self, armor: Object) -> bool;
    /// How much damage armor stops.
    fn armor_rating(&self, armor: Object) -> u16;
    /// What one use of a staff costs.
    fn charge_cost(&self, staff: Object) -> f32;

    /// How large they are.
    fn scale(&self) -> f32;
    /// How well they block.
    fn blocking_skill(&self) -> f32;
    /// How they like to fight.
    fn style(&self) -> CombatChoices;
    /// How much an attack with a weapon would hurt the target.
    fn predicted_damage(&self, weapon: Object, ammo: Option<Link<Ammo>>) -> f32;
    /// How much something hurts a target in a second. Nothing stands for anybody.
    fn damage_per_second(&self, object: Object, ammo: Option<Link<Ammo>>, target: Option<f4_world::ActorKey>) -> f32;
    /// How it stands between them and their target.
    fn situation(&self) -> Situation;

    /// What magic would do for them, which can be a spell, a potion or a staff. Nothing if it is of no use.
    fn appraise(&self, magic: Object) -> Option<Appraisal>;
    /// Whether they can cast a spell at all.
    fn knows_enough(&self, spell: Link<Any>) -> bool;
    /// Whether magic has no end, as when somebody rises from the dead for good.
    fn lasts_for_good(&self, object: Object, magic: &Magic) -> bool;
    /// Whether it is time for magic now. See [`View::calls_for`](crate::combat::magic::View::calls_for).
    fn should_cast(&self, item: &Item, arms: &Arms) -> bool;
    /// What a use of magic takes, and from what. Nothing if it is free.
    fn price(&self, item: &Item) -> Option<Price>;
    /// How much they have of an actor value.
    fn value(&self, value: Link<ActorValue>) -> f32;
    /// How much of an actor value comes back in a second.
    fn recovery(&self, value: Link<ActorValue>) -> f32;
    /// How much charge is left in the hand that `value` is not for.
    fn charge_in_other_hand(&self, value: Link<ActorValue>) -> f32;

    /// Whether they flee.
    fn is_fleeing(&self) -> bool;
    /// Whether it is so dark that they need a torch.
    fn is_dark(&self) -> bool;
    /// Whether they can take something else into their hands now.
    fn can_change_weapons(&self) -> bool;
    /// Whether they have their weapons or their magic ready.
    fn has_drawn(&self) -> bool;
    /// Whether they are in the middle of an attack with what is in a slot.
    fn is_attacking_with(&self, slot: Link<EquipSlot>) -> bool;
    /// Whether they cast something with what is in a slot.
    fn is_casting_with(&self, slot: Link<EquipSlot>) -> bool;
    /// Whether they block.
    fn is_blocking(&self) -> bool;
    /// Whether they strike with a shield or a gun.
    fn is_bashing(&self) -> bool;
    /// What they hold in a slot.
    fn held_in(&self, slot: Link<EquipSlot>) -> Option<Object>;

    /// Ends whatever goes on with an item, as somebody else takes its place.
    fn lay_down(&mut self, item: &Item);
    /// Lets them take something off again that was fixed.
    fn unlock(&mut self, object: Link<Any>);

    /// Whether a weapon is for the second hand in any case, such as a knife beside a gun.
    fn is_secondary(&self, object: Object) -> bool {
        /// The flag of such a weapon.
        const IS_SECONDARY: u32 = 1 << 23;
        self.weapon(object).is_some_and(|weapon| weapon.stats.flags & IS_SECONDARY != 0)
    }
}
