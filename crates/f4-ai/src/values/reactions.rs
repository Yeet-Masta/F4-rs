//! What follows when a value changes.

use f4_forms::{
    Link,
    actor_value::{ActorValue, ActorValueKind},
};
use f4_world::ActorKey;

use super::{ActorValues, Fall, Known, Layer, Owner, Traits, Values};
use crate::perks::Place;

/// Something that other parts of the game do because a value changed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Consequence {
    /// Whoever listens to values hears that this one is another now. For some values the original says it twice.
    Changed(Link<ActorValue>),
    /// Effects that this value resists need another strength.
    ResistanceChanged(Link<ActorValue>),
    /// Somebody took health, or the health is below 0. Whether the actor dies is decided where that is known.
    LostHealth {
        /// Who did it.
        by: Option<ActorKey>,
        /// What was added to the damage, which is negative. If the health is below 0 after radiation, it is the health
        /// that is missing, and positive.
        change: f32,
    },
    /// The health of somebody who bleeds out changed.
    BleedingOut {
        /// The health before.
        before: f32,
        /// What was added to it.
        change: f32,
    },
    /// Somebody who cannot die falls down.
    FallsDown,
    /// A companion who lies on the ground gets up after this many seconds.
    StaysDown(f32),
    /// The health that somebody who bleeds out gets back in each second is known now. See
    /// [`State::bleedout_rate`](super::State::bleedout_rate).
    BleedoutRate(f32),
    /// Somebody looks injured from now on, or does not anymore.
    Injured(bool),
    /// The part of the health that the player has. One hears and sees when it is low.
    PlayerHealth(f32),
    /// Something took from a value of the player that recovers, and this part of it is left.
    PlayerDamaged(Link<ActorValue>, f32),
    /// The Pip-Boy of the player shows other rads.
    PlayerRads,
    /// Menus show other attributes of the player.
    PlayerAttributes,
    /// The player got experience.
    PlayerExperience {
        /// The experience before.
        before: f32,
        /// What was added to it.
        change: f32,
    },
    /// The player can move things from this far away.
    PlayerTelekinesis(f32),
    /// The player carries too much from now on.
    PlayerOverloaded,
    /// The player's head hurts, or does not anymore.
    PlayerConcussion(bool),
    /// The speeds have to be worked out again.
    Speeds,
    /// Weapons are reloaded at this speed, times that of the weapon.
    ReloadSpeed(f32),
    /// The protection of what the actor wears has to be worked out again, and for everybody near how dangerous the
    /// actor is to them.
    Armor,
    /// Somebody cannot move, or can again.
    Paralyzed(bool),
    /// Somebody is invisible, or is not anymore.
    Invisible(bool),
    /// Somebody who can fly has to stay on the ground, or can fly again.
    Grounded(bool),
    /// Somebody who fights has another confidence.
    Confidence(u8),
    /// The charge of what is in this hand is used up. A spell from it that goes on ends.
    ChargeUsedUp(Hand),
    /// Spells for wards end, as their power is used up.
    WardBroken,
    /// Something took from the power of a ward, which waits before it grows again.
    WardHit,
    /// The action points changed. Only matters in power armor.
    ActionPoints {
        /// The action points before.
        before: f32,
        /// What was added to them.
        change: f32,
    },
    /// The battery of the power armor changed.
    Battery {
        /// The charge before.
        before: f32,
        /// What was added to it.
        change: f32,
    },
    /// A limb is crippled, or is not anymore.
    Crippled {
        /// Its condition.
        condition: Link<ActorValue>,
        /// Whether it is now.
        is_crippled: bool,
        /// Whether any leg is crippled now, so that the actor limps.
        limps: bool,
        /// Who did it.
        by: Option<ActorKey>,
    },
    /// A limb looks damaged, or does not anymore. Only matters for races whose limbs are made of several parts.
    LimbDamaged(Link<ActorValue>, bool),
    /// The condition of a limb changed, which can destroy what is attached to it.
    Limb {
        /// The condition.
        condition: Link<ActorValue>,
        /// What it was before.
        before: f32,
        /// What was added to it.
        change: f32,
    },
}

/// A hand, for spells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hand {
    /// The left one.
    Left,
    /// The right one.
    Right,
}

/// How a value changed.
#[derive(Clone, Copy, Debug)]
struct Step {
    value: Link<ActorValue>,
    before: f32,
    change: f32,
    by: Option<ActorKey>,
}

impl Step {
    fn after(&self) -> f32 {
        self.before + self.change
    }

    /// Whether there was some before, and is none now.
    fn is_used_up(&self) -> bool {
        self.before > 0.0 && self.after() <= 0.0
    }
}

impl<O: Owner> ActorValues<'_, O> {
    /// Lets happen what follows from a change that was made.
    pub(super) fn react(&mut self, value: Link<ActorValue>, before: f32, change: f32, by: Option<ActorKey>) {
        let step = Step { value, before, change, by };
        self.delay_recovery(value, change);
        if self.rules.kind(value) == ActorValueKind::Condition {
            self.condition_changed(step);
        } else if let Some(known) = Known::of(value) {
            self.known_changed(known, step);
        }
        if self.rules.kind(value) == ActorValueKind::Resistance {
            self.consequences.push(Consequence::ResistanceChanged(value));
        }
        self.consequences.push(Consequence::Changed(value));
    }

    fn known_changed(&mut self, known: Known, step: Step) {
        let Step { value, before, change, .. } = step;
        let is_player = self.owner.state().is_player;
        match known {
            Known::Health => self.health_changed(step),
            Known::ActionPoints => {
                self.note_damage(value, before, change);
                self.tell(value);
                self.consequences.push(Consequence::ActionPoints { before, change });
            }
            Known::Stamina => {
                self.note_damage(value, before, change);
                self.tell(value);
            }
            Known::Rads => self.rads_changed(step),
            Known::Fatigue => self.fatigue_changed(step),
            Known::Strength
            | Known::Perception
            | Known::Endurance
            | Known::Charisma
            | Known::Intelligence
            | Known::Agility
            | Known::Luck => self.attribute_changed(known, step),
            Known::CarryWeight => self.carry_weight_changed(step),
            Known::Speed => self.consequences.push(Consequence::Speeds),
            Known::WeaponReloadSpeed => {
                self.consequences.push(Consequence::ReloadSpeed(before + 1.0 + change));
            }
            Known::Experience => {
                if is_player {
                    self.consequences.push(Consequence::PlayerExperience { before, change });
                }
                self.tell(value);
            }
            Known::Telekinesis if is_player => {
                self.consequences.push(Consequence::PlayerTelekinesis(step.after()));
            }
            Known::DamageResistance => {
                // It follows from what the actor wears, so that no other base stays for long.
                self.values.stored.forget_base(value);
                self.consequences.push(Consequence::Armor);
            }
            Known::Confidence => {
                // The original only keeps the lowest byte of the whole number.
                self.consequences.push(Consequence::Confidence(step.after() as i64 as u8));
            }
            Known::Paralysis => self.switched(step, Consequence::Paralyzed),
            Known::Invisibility => self.switched(step, Consequence::Invisible),
            Known::Dragonrend => {
                if before == 0.0 && change > 0.0 {
                    self.consequences.push(Consequence::Grounded(true));
                } else if step.is_used_up() {
                    self.consequences.push(Consequence::Grounded(false));
                }
            }
            Known::LeftItemCharge if step.is_used_up() => {
                self.consequences.push(Consequence::ChargeUsedUp(Hand::Left));
            }
            Known::RightItemCharge if step.is_used_up() => {
                self.consequences.push(Consequence::ChargeUsedUp(Hand::Right));
            }
            Known::WardPower => self.ward_changed(step),
            Known::CombatHealthRecovery if change > 0.0 => self.delay(Known::Health.link(), 0.0),
            Known::PowerArmorBattery => self.consequences.push(Consequence::Battery { before, change }),
            _ => {}
        }
    }

    /// Says that something begins when a value is not 0 anymore, and ends when it is 0 again.
    fn switched(&mut self, step: Step, consequence: impl FnOnce(bool) -> Consequence) {
        if step.before == 0.0 {
            self.consequences.push(consequence(true));
        } else if step.after() == 0.0 {
            self.consequences.push(consequence(false));
        }
    }

    /// Tells whoever listens that a value changed, and with it all that are worked out from it.
    fn tell(&mut self, value: Link<ActorValue>) {
        let dependents = Known::of(value).map_or(&[][..], Known::dependents);
        self.consequences.push(Consequence::Changed(value));
        self.consequences.extend(dependents.iter().map(|value| Consequence::Changed(value.link())));
    }

    fn health_changed(&mut self, step: Step) {
        let Step { value, before, change, .. } = step;
        let after = step.after();
        let state = self.owner.state();
        self.note_damage(value, before, change);
        match state.fall {
            Fall::BleedingOut => self.consequences.push(Consequence::BleedingOut { before, change }),
            Fall::Essential if change > 0.0 && after >= 1.0 && state.is_companion && !state.is_down_for_now => {
                self.consequences.push(Consequence::StaysDown(self.rules.tuning.limits.companion_down));
            }
            Fall::Essential | Fall::Stands => {}
        }

        let whole = self.permanent(value);
        if state.injured_part > 0.0 {
            let injured = whole * state.injured_part;
            if injured >= before && injured < after {
                self.consequences.push(Consequence::Injured(false));
            } else if injured < before && injured >= after {
                self.consequences.push(Consequence::Injured(true));
            }
        }
        if state.is_player && whole > 0.0 {
            self.consequences.push(Consequence::PlayerHealth(after / whole));
        }
        self.tell(value);
    }

    /// Radiation takes health: as much as it leaves room for, and with some perks also gives it.
    fn rads_changed(&mut self, step: Step) {
        let Step { value, before, change, by } = step;
        let health = Known::Health.link();
        self.note_damage(value, before, change);
        if self.owner.state().is_player {
            self.consequences.push(Consequence::PlayerRads);
        }
        if change > 0.0 {
            let health_for_rads = self.owner.ask_perks(Place::HEALTH_FROM_RADS, 0.0);
            if health_for_rads != 0.0 {
                self.change(Layer::Damage, health, health_for_rads * change, None);
            }
        }
        let most = self.now(Known::RadHealthMax.link());
        let now = self.now(health);
        if now > most {
            self.change(Layer::Damage, health, most - now, by);
        } else if now < 0.0 {
            self.consequences.push(Consequence::LostHealth { by, change: -now });
        }
    }

    /// Fatigue does to action points what radiation does to health.
    fn fatigue_changed(&mut self, step: Step) {
        let Step { value, before, change, by } = step;
        let action_points = Known::ActionPoints.link();
        self.note_damage(value, before, change);
        if change > 0.0 {
            let for_fatigue = self.owner.ask_perks(Place::ACTION_POINTS_FROM_FATIGUE, 0.0);
            if for_fatigue != 0.0 {
                self.change(Layer::Damage, action_points, for_fatigue * change, None);
            }
        }
        let most = self.now(Known::FatigueActionPointsMax.link());
        let now = self.now(action_points);
        if now > most {
            self.change(Layer::Damage, action_points, most - now, by);
        }
    }

    /// Nobody dies because an attribute is lower: then 1 point of health is left.
    fn attribute_changed(&mut self, known: Known, step: Step) {
        if self.owner.state().is_player {
            self.consequences.push(Consequence::PlayerAttributes);
        }
        self.tell(step.value);
        if step.change < 0.0 && known.dependents().contains(&Known::Health) {
            let health = Known::Health.link();
            let now = self.now(health);
            if now <= 0.0 {
                self.restore(health, 1.0 - now);
            }
        }
    }

    fn carry_weight_changed(&mut self, step: Step) {
        self.consequences.push(Consequence::Speeds);
        let state = self.owner.state();
        if state.is_player && step.change < 0.0 {
            // Parts of a pound do not count. Who can carry less than nothing counts as somebody who can carry a lot,
            // as in the original.
            let [carried, before, after] =
                [state.carried, step.before, step.after()].map(|weight| weight as i64 as u32);
            if carried <= before && carried > after {
                self.consequences.push(Consequence::PlayerOverloaded);
            }
        }
        self.tell(step.value);
    }

    fn ward_changed(&mut self, step: Step) {
        if step.is_used_up() {
            // The next ward begins whole.
            let damage = self.values.change(Layer::Damage, step.value);
            self.change(Layer::Damage, step.value, -damage, None);
            self.consequences.push(Consequence::WardBroken);
        } else if step.change < 0.0 {
            self.consequences.push(Consequence::WardHit);
        }
    }

    /// The condition of a limb changed.
    fn condition_changed(&mut self, step: Step) {
        let Step { value, before, change, by } = step;
        let after = step.after();
        if self.now(Known::IgnoreCrippledLimbs.link()) == 0.0 {
            let is_crippled = after <= 0.0;
            if (before <= 0.0) != is_crippled {
                match Known::of(value) {
                    Some(Known::PerceptionCondition) => self.head_changed(is_crippled),
                    Some(Known::BrainCondition) => self.brain_changed(is_crippled),
                    _ => {}
                }
                let limps = [Known::LeftMobilityCondition, Known::RightMobilityCondition]
                    .into_iter()
                    .any(|leg| self.now(leg.link()) <= 0.0);
                self.consequences.push(Consequence::Crippled { condition: value, is_crippled, limps, by });
            }
            let limit = self.rules.tuning.limits.damaged_limb as f32;
            let is_damaged = after <= limit;
            if (before <= limit) != is_damaged {
                self.consequences.push(Consequence::LimbDamaged(value, is_damaged));
            }
        }
        self.consequences.push(Consequence::Limb { condition: value, before, change });
        if Known::of(value) == Some(Known::RotationSpeedCondition) {
            self.consequences.push(Consequence::Speeds);
        }
        self.tell(value);
    }

    /// Somebody with a crippled head perceives nothing.
    fn head_changed(&mut self, is_crippled: bool) {
        let perception = Known::Perception.link();
        if is_crippled {
            let whole = self.permanent(perception);
            self.change(Layer::Damage, perception, -whole, None);
        } else {
            let damage = self.values.change(Layer::Damage, perception);
            self.restore(perception, -damage);
        }
        if self.owner.state().is_player {
            self.consequences.push(Consequence::PlayerConcussion(is_crippled));
        }
    }

    /// Somebody with a crippled brain attacks everybody.
    fn brain_changed(&mut self, is_crippled: bool) {
        const ATTACKS_EVERYBODY: f32 = 3.0;

        let aggression = if is_crippled { ATTACKS_EVERYBODY } else { self.owner.state().aggression.into() };
        self.set_base(Known::Aggression.link(), aggression);
    }

    /// Notes whether a value has to recover, after a change that was made.
    pub(super) fn note_damage(&mut self, value: Link<ActorValue>, before: f32, change: f32) {
        let after = before + change;
        let permanent = self.unlimited_permanent(value);
        let whole = self.values.change(Layer::Temporary, value) + permanent;
        let (is_damaged, is_whole) = if self.rules.traits(value).contains(Traits::GROWS_WITH_HARM) {
            (change > 0.0 && after > whole, change < 0.0 && after == whole)
        } else {
            (change < 0.0 && after < whole, change > 0.0 && after >= whole)
        };
        if (is_damaged || is_whole)
            && let Some(place) = Values::place_apart(value)
        {
            self.values.is_damaged[place] = is_damaged;
        }
        if is_damaged && self.owner.state().is_player && whole > 0.0 {
            self.consequences.push(Consequence::PlayerDamaged(value, after / whole));
        }
    }

    /// Notes whether a value has to recover, whatever happened to it.
    pub(super) fn check_damage(&mut self, value: Link<ActorValue>) {
        let permanent = self.permanent(value);
        let now = self.now(value);
        self.note_damage(value, permanent, now - permanent);
    }
}
