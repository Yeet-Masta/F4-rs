//! What casting costs, and what keeps somebody from it.

use f4_ai::values::{Known, Layer};
use f4_forms::{
    FormId, Link,
    actor_value::ActorValue,
    magic::{Archetype, Casting, Delivery, SpellKind},
};
use f4_world::ActorKey;

use super::{AtWork, Progress, Scene, Who};
use crate::{conditions::people::magic::Hand, magic::MagicItem};

/// Why somebody cannot cast something.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Obstacle {
    /// There is nothing to cast.
    NoMagic,
    /// They used that power a short time ago.
    PowerUsed,
    /// They hide with magic from another hand, and this would hide them as well.
    HidesAlready,
    /// Their weapon has too little charge left.
    TooLittleCharge,
    /// The archetype of an effect says so. What the number means, only it knows.
    Effect(u32),
}

/// When the charge of a weapon pays for its enchantment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Payment {
    /// Bit by bit while it charges.
    WhileCharging,
    /// Bit by bit while it is held.
    WhileHeld,
    /// All of it when it is released.
    OnRelease,
}

impl Payment {
    /// When some magic is paid for. Nothing if it costs nothing, as spells do in this game.
    ///
    /// Only what enchants a weapon or a staff costs something, and only while a hand or the voice casts it.
    pub fn of(item: &MagicItem<'_>, hand: Hand) -> Option<Self> {
        resource(item, hand).filter(|_| hand != Hand::Instant)?;
        match item.casting()? {
            Casting::WhileHeld => Some(Self::WhileHeld),
            Casting::OnceStarted if item.charge_seconds() == 0.0 => Some(Self::OnRelease),
            Casting::OnceStarted => Some(Self::WhileCharging),
            Casting::AsLongAsWorn => None,
        }
    }
}

/// The value that magic takes its cost from: the charge of what somebody holds in that hand.
pub(super) fn resource(item: &MagicItem<'_>, hand: Hand) -> Option<Link<ActorValue>> {
    let costs = matches!(item.kind(), Some(SpellKind::Enchantment | SpellKind::StaffEnchantment))
        && item.casting() != Some(Casting::AsLongAsWorn);
    let charge = if hand == Hand::Left { Known::LeftItemCharge } else { Known::RightItemCharge };
    costs.then(|| charge.link())
}

impl<S: Scene> AtWork<'_, S> {
    /// What some magic costs who casts it.
    pub(super) fn cost_of(&self, item: &MagicItem<'_>, person: Option<ActorKey>, with_both_hands: bool) -> f32 {
        let tuning = &self.rules.tuning;
        let cost = item.cost(&tuning.costs, person.and_then(|person| self.scene.skills(person)));
        if with_both_hands { tuning.dual_casting.cost(cost) } else { cost }
    }

    /// Whether the cheat is on with which the player casts everything for nothing.
    fn casts_as_god(&self, person: ActorKey) -> bool {
        self.scene.player() == Some(person) && self.scene.is_god()
    }

    /// Whether the caster can cast `magic`, or else what they cast at the moment, and how strong it gets.
    ///
    /// # Errors
    ///
    /// If something keeps them from it. Nothing says what if it is a lesser power that was used.
    pub fn check(&mut self, magic: Option<FormId>, with_both_hands: bool) -> Result<f32, Option<Obstacle>> {
        // Nothing keeps objects from it.
        let Who::Person(person, hand) = self.channel.who else { return Ok(1.0) };
        if self.channel.is_free {
            return Ok(1.0);
        }
        let with_both_hands = if magic.is_some() { with_both_hands } else { self.channel.with_both_hands };
        let Some(magic) = magic.or(self.channel.magic) else { return Err(Some(Obstacle::NoMagic)) };
        let rules = self.rules;
        let Some(item) = rules.item(magic) else { return Err(Some(Obstacle::NoMagic)) };

        let is_god = self.casts_as_god(person);
        let can_pay = is_god || self.can_pay(item, (person, hand), with_both_hands);
        let is_worn = item.kind() == Some(SpellKind::Enchantment) && item.casting() == Some(Casting::AsLongAsWorn);
        let hides = if is_worn { false } else { self.hides_already(item, (person, hand), magic)? };

        let used = |is_told: bool| Err(is_told.then_some(Obstacle::PowerUsed));
        match item.kind() {
            _ if is_god && item.kind() != Some(SpellKind::Wortcraft) => Ok(1.0),
            Some(SpellKind::Power) if self.scene.is_power_used(person, magic) => used(true),
            Some(SpellKind::LesserPower) if self.scene.is_power_used(person, magic) => used(false),
            Some(
                SpellKind::Spell
                | SpellKind::Power
                | SpellKind::LesserPower
                | SpellKind::Poison
                | SpellKind::StaffEnchantment,
            ) if !can_pay => Err(Some(Obstacle::TooLittleCharge)),
            Some(
                SpellKind::Spell
                | SpellKind::Power
                | SpellKind::LesserPower
                | SpellKind::Poison
                | SpellKind::StaffEnchantment
                | SpellKind::Scroll,
            ) if hides => Err(Some(Obstacle::HidesAlready)),
            Some(SpellKind::Wortcraft) => {
                /// How well somebody knows what ingredients do.
                const ALCHEMY: FormId = FormId(0x380);
                let skill = self.scene.value(person, Link::new(ALCHEMY));
                Ok(rules.tuning.ingredients.strength(skill))
            }
            _ => Ok(1.0),
        }
    }

    /// Whether there is enough left to pay for some magic, if that is paid for at this point.
    fn can_pay(&mut self, item: &MagicItem<'_>, (person, hand): (ActorKey, Hand), with_both_hands: bool) -> bool {
        let Some(resource) = resource(item, hand) else { return true };
        let payment = Payment::of(item, hand);
        let counts = match self.channel.progress {
            Progress::Idle | Progress::Requested => true,
            Progress::Starting => payment == Some(Payment::WhileHeld),
            Progress::Releasing => payment == Some(Payment::OnRelease),
            _ => false,
        };
        let cost = self.cost_of(item, Some(person), with_both_hands);
        if !counts || cost == 0.0 {
            return true;
        }
        let left = self.scene.value(person, resource);
        if item.casting() == Some(Casting::WhileHeld) { left > 0.0 } else { left >= cost }
    }

    /// Whether the caster casts something with another hand while this would hide them. Looks for
    /// [other obstacles](Scene::obstacle) as well.
    fn hides_already(
        &mut self,
        item: &MagicItem<'_>,
        (person, hand): (ActorKey, Hand),
        magic: FormId,
    ) -> Result<bool, Option<Obstacle>> {
        let goes_on = self.channel.next_hit != 0.0;
        for (place, effect) in item.effects.iter().enumerate() {
            if let Some(obstacle) = self.scene.obstacle(person, magic, place, goes_on) {
                return Err(Some(obstacle));
            }
            let data = &effect.base.data;
            let hides = matches!(data.archetype, Some(Archetype::Invisibility | Archetype::Chameleon));
            if hides
                && data.delivery == Some(Delivery::Caster)
                && self.scene.hands_at_work(person).iter().any(|&other| other != hand)
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Takes what it costs to release some magic out of the weapon.
    pub(super) fn pay_for_release(&mut self, item: &MagicItem<'_>, (person, hand): (ActorKey, Hand), hits: u32) {
        let strikes_nobody =
            item.kind() == Some(SpellKind::Enchantment) && item.delivery() == Some(Delivery::Touched) && hits == 0;
        if item.is_food() || strikes_nobody || Payment::of(item, hand) != Some(Payment::OnRelease) {
            return;
        }
        let cost = self.cost_of(item, Some(person), self.channel.with_both_hands);
        if let Some(resource) = resource(item, hand)
            && cost > 0.0
        {
            self.pay(person, resource, cost);
        }
    }

    /// Takes a part of the cost while magic charges or is held. Breaks it off if there is not enough left.
    pub(super) fn pay_over_time(&mut self, item: &MagicItem<'_>, (person, hand): (ActorKey, Hand), seconds: f32) {
        let (Some(resource), Some(payment)) = (resource(item, hand), Payment::of(item, hand)) else { return };
        if self.casts_as_god(person) || self.channel.is_free {
            return;
        }
        let cost = self.current_cost(item, person);
        let due = match (payment, self.channel.progress) {
            (Payment::WhileHeld, Progress::Hitting) => {
                let due = cost * seconds;
                let left = self.scene.value(person, resource);
                if due >= left { left } else { due }
            }
            (Payment::WhileCharging, Progress::Charging) => {
                let mut due = cost * seconds / item.charge_seconds();
                self.channel.charged += due;
                if self.channel.charged > cost {
                    let excess = self.channel.charged - cost;
                    self.channel.charged -= excess;
                    due -= excess;
                }
                if cost - self.channel.charged > self.scene.value(person, resource) {
                    self.interrupt(false);
                    due = 0.0;
                }
                due
            }
            _ => return,
        };
        if due > 0.0 {
            self.pay(person, resource, due);
        }
    }

    /// Gives back what was paid while it charged.
    pub(super) fn refund(&mut self, item: &MagicItem<'_>, (person, hand): (ActorKey, Hand)) {
        let was_charging = matches!(
            self.channel.progress,
            Progress::Requested | Progress::Charging | Progress::Ready | Progress::Starting | Progress::Hitting
        );
        if Payment::of(item, hand) == Some(Payment::WhileCharging)
            && self.channel.charged > 0.0
            && was_charging
            && let Some(resource) = resource(item, hand)
        {
            self.pay(person, resource, -self.channel.charged);
        }
    }

    fn pay(&mut self, person: ActorKey, resource: Link<ActorValue>, cost: f32) {
        self.scene.change_value(person, Layer::Damage, resource, -cost, None);
    }

    /// What is cast costs this much. If that is not known, it is worked out.
    fn current_cost(&self, item: &MagicItem<'_>, person: ActorKey) -> f32 {
        if self.channel.cost == super::Channel::NO_COST {
            self.cost_of(item, Some(person), false)
        } else {
            self.channel.cost
        }
    }
}
