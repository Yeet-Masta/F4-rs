//! On whom each kind of effect works.

use f4_forms::magic::{Archetype, Delivery};
use f4_world::ActorKey;

use super::weapons::Obstacle;
use crate::magic::{
    Effect, MagicItem,
    active::{Affected, Death, Hit, Refusal, World},
};

/// On whom effects of an archetype work, as far as many share it.
#[derive(Clone, Copy, PartialEq)]
enum Need {
    /// On anything.
    Nothing,
    /// On people.
    Person,
    /// On people who live.
    Living,
    /// On people who live and whose level is not above the magnitude.
    Level,
    /// On something else each.
    Own,
}

impl Need {
    fn of(archetype: Archetype) -> Self {
        match archetype {
            Archetype::ValueModifier
            | Archetype::Absorb
            | Archetype::DualValueModifier
            | Archetype::Stimpak
            | Archetype::AccumulatingMagnitude
            | Archetype::PeakValueModifier
            | Archetype::Damage => Self::Living,
            Archetype::Calm | Archetype::Demoralize | Archetype::Frenzy | Archetype::Rally | Archetype::Banish => {
                Self::Level
            }
            Archetype::Invisibility
            | Archetype::Chameleon
            | Archetype::Darkness
            | Archetype::NightEye
            | Archetype::SummonCreature
            | Archetype::CureDisease
            | Archetype::CureParalysis
            | Archetype::CureAddiction
            | Archetype::CurePoison
            | Archetype::Etherealize
            | Archetype::Immunity
            | Archetype::Jetpack
            | Archetype::Dispel => Self::Person,
            Archetype::Script
            | Archetype::Cloak
            | Archetype::SpawnHazard
            | Archetype::BoundWeapon
            | Archetype::Unused1
            | Archetype::Unused2
            | Archetype::Concussion
            | Archetype::Telekinesis => Self::Nothing,
            Archetype::Disarm
            | Archetype::CommandSummoned
            | Archetype::Light
            | Archetype::Lock
            | Archetype::Open
            | Archetype::DetectLife
            | Archetype::Paralyze
            | Archetype::Reanimate
            | Archetype::SoulTrap
            | Archetype::TurnUndead
            | Archetype::Guide
            | Archetype::Stagger
            | Archetype::SlowTime
            | Archetype::EnhanceWeapon
            | Archetype::SpawnScriptedReference
            | Archetype::Disguise
            | Archetype::PermanentReanimate => Self::Own,
        }
    }
}

/// Nothing if it suits, and otherwise why not.
fn needs(suits: bool) -> Option<Refusal> {
    (!suits).then_some(Refusal::WrongTarget)
}

impl<W: World> Affected<'_, W> {
    /// Why an effect does not work on the owner of these effects.
    pub(in crate::magic) fn does_not_suit(
        &mut self,
        archetype: Archetype,
        item: &MagicItem<'_>,
        effect: &Effect<'_>,
        hit: &Hit,
    ) -> Option<Refusal> {
        let target = self.world.actor(self.whose);
        let lives = target.filter(|&target| !self.world.is_dead(target, Death::Real));
        match Need::of(archetype) {
            Need::Nothing => None,
            Need::Person => needs(target.is_some()),
            Need::Living => needs(lives.is_some()),
            Need::Level => match lives {
                Some(target) => self.is_too_strong(target, item, effect, hit),
                None => Some(Refusal::WrongTarget),
            },
            Need::Own => match target {
                Some(target) => self.does_not_suit_person(archetype, target, item, effect, hit),
                None => needs(match archetype {
                    Archetype::Lock | Archetype::Open => self.world.can_have_lock(self.whose),
                    Archetype::SpawnScriptedReference => self.came_from_explosion(effect, hit),
                    _ => false,
                }),
            },
        }
    }

    fn does_not_suit_person(
        &mut self,
        archetype: Archetype,
        target: ActorKey,
        item: &MagicItem<'_>,
        effect: &Effect<'_>,
        hit: &Hit,
    ) -> Option<Refusal> {
        let player = self.world.player();
        let is_by_player = player.is_some() && hit.caster == player;
        let can_act = !self.world.is_dead(target, Death::OrDown);
        let needs_level = match archetype {
            Archetype::Disarm => self.world.can_be_disarmed(target),
            Archetype::Reanimate | Archetype::PermanentReanimate => self.world.can_be_reanimated(target),
            Archetype::TurnUndead => !self.world.is_dead(target, Death::Real),
            Archetype::CommandSummoned => true,
            Archetype::Light => return needs(self.accepts_light(item.delivery() == Some(Delivery::Caster), hit)),
            Archetype::DetectLife => return needs(is_by_player),
            Archetype::Guide | Archetype::SlowTime => return needs(Some(target) == player),
            Archetype::Stagger => return needs(can_act),
            Archetype::EnhanceWeapon => return needs(can_act && Obstacle::for_weapons(&*self.world, target).is_none()),
            Archetype::Disguise => return needs(is_by_player && can_act && self.world.is_human(target)),
            Archetype::Paralyze => {
                return needs(!self.world.is_dead(target, Death::Real) && self.world.can_be_paralyzed(target));
            }
            Archetype::SoulTrap => return needs(self.has_free_soul(target, hit)),
            Archetype::SpawnScriptedReference => return needs(self.came_from_explosion(effect, hit)),
            _ => return Some(Refusal::WrongTarget),
        };
        if !needs_level {
            return Some(Refusal::WrongTarget);
        }
        self.is_too_strong(target, item, effect, hit).or_else(|| match archetype {
            Archetype::TurnUndead => needs(self.world.is_undead(target)),
            Archetype::CommandSummoned => {
                let commander = self.world.commander(target);
                needs(commander.is_some() && commander != hit.caster)
            }
            _ => None,
        })
    }

    fn is_too_strong(
        &mut self,
        target: ActorKey,
        item: &MagicItem<'_>,
        effect: &Effect<'_>,
        hit: &Hit,
    ) -> Option<Refusal> {
        let level = self.world.level(target);
        let suits = f32::from(level) <= self.highest_level(item, effect, hit);
        (!suits).then_some(Refusal::TooStrong)
    }

    fn has_free_soul(&self, target: ActorKey, hit: &Hit) -> bool {
        let player = self.world.player();
        hit.caster.is_some_and(|caster| {
            Some(target) != player
                && !self.world.is_dead(target, Death::OrDown)
                && !self.world.is_essential(target, Some(caster) == player)
                && self.world.has_soul(target)
        })
    }

    /// Whether the target came out of the explosion of an effect. Its scripts are for that.
    fn came_from_explosion(&self, effect: &Effect<'_>, hit: &Hit) -> bool {
        effect.base.data.explosion.is_some_and(|explosion| self.world.came_from(self.whose, explosion, hit.caster))
    }
}

/// Why somebody cannot cast an effect, which only its kind knows. See
/// [`Scene::obstacle`](crate::magic::cast::Scene::obstacle). Somebody who already holds something by telekinesis can go
/// on with it.
pub fn keeps_from_casting<W: World>(world: &W, who: ActorKey, archetype: Archetype, goes_on: bool) -> Option<Obstacle> {
    match archetype {
        Archetype::SlowTime => (world.slowdown() != 0.0).then_some(Obstacle::TimeIsSlow),
        Archetype::Telekinesis => {
            let can_grab = goes_on || world.player() == Some(who) && world.held_at().is_none();
            (!can_grab).then_some(Obstacle::HoldsSomething)
        }
        Archetype::EnhanceWeapon => Obstacle::for_weapons(world, who),
        _ => None,
    }
}
