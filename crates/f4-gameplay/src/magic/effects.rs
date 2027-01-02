//! What each kind of effect does when it starts, as time goes by, and when it ends.
//!
//! [`active`](super::active) says when that is. It looks here for what the [`Archetype`] of an effect does then:
//!
//! | Module | Kinds |
//! |---|---|
//! | `valued` | All that change an actor value, and do something else beside it |
//! | `growing` | Wards, and others that get stronger while they last |
//! | `feelings` | Calm, frenzy and the like |
//! | `weapons` | Enchantments for the weapons in somebody's hands |
//! | `jetpack` | Jetpacks |
//! | `simple` | Those that do one thing and have nothing to remember |
//! | `cloak` | Spells that hit everybody near |
//! | `light` | Light that somebody carries |
//! | `obeying` | Commanding somebody, and bringing the dead back |
//! | `summoning` | Calling somebody |
//! | `disguise`, `slow_time`, `guide`, `telekinesis` | What only the player does |
//! | `hazard` | What lies on the ground |
//!
//! Everything that they change or ask in the world goes through [`Deeds`]. What they remember for that is a [`Deed`],
//! or stands in the [`ValueKind`](super::active::ValueKind) of those that change a value. `saved` says what a save has
//! of it.
//!
//! Four archetypes do nothing at all, as the game has nothing for them: two that were never used, weapons that appear
//! in a hand, and concussions. Those that run scripts do nothing here either. The scripts of an effect hear of its
//! start and its end as those of any other effect do.

mod cloak;
mod deeds;
mod disguise;
mod feelings;
mod growing;
mod guide;
mod hazard;
mod jetpack;
mod light;
mod obeying;
pub(super) mod saved;
mod simple;
mod slow_time;
mod suits;
mod summoning;
mod telekinesis;
mod tuning;
mod valued;
mod weapons;

pub use deeds::{Arrival, Deeds, Footing, Goal, Held, Hold, Message, Motion, MotionState, Room, Spill, Summons, Way};
pub use disguise::Sight;
pub use growing::Growth;
pub use jetpack::Jetpack;
pub use obeying::Obedience;
pub use saved::SavedWork;
pub use slow_time::SlowTime;
pub use suits::keeps_from_casting;
pub use summoning::Summoning;
pub use telekinesis::{Grip, Telekinesis};
pub use tuning::{Flight, Limits, TelekinesisTuning, Tuning};
pub use weapons::Obstacle;

use f4_forms::magic::Archetype;
use f4_world::{ActorKey, ReferenceKey};

use super::{
    Effect, MagicItem,
    active::{ActiveEffect, Affected, EffectKey, Work, World},
};

/// What an effect has to remember that does something else than to change a value.
#[derive(Clone, Debug, PartialEq)]
pub enum Deed {
    /// Nothing.
    Plain,
    /// Whether it shines. Only the strongest light of somebody does.
    Light(bool),
    /// When it looks the next time who is near, by the [clock](Deeds::milliseconds).
    Cloak(u64),
    /// Who obeys.
    Obedience(Obedience),
    /// Who was summoned.
    Summoning(Summoning),
    /// The hazards that show a way.
    Guide(Vec<ReferenceKey>),
    /// Whether time is slow.
    SlowTime(SlowTime),
    /// The hazard that it put onto the ground.
    Hazard(Option<ReferenceKey>),
    /// Whether the disguise works.
    Disguise(Sight),
    /// How something is held.
    Telekinesis(Telekinesis),
}

impl Deed {
    /// What an effect of this archetype begins with.
    pub(super) fn of(archetype: Option<Archetype>) -> Self {
        match archetype {
            Some(Archetype::Light) => Self::Light(false),
            Some(Archetype::Cloak) => Self::Cloak(0),
            Some(Archetype::Reanimate | Archetype::PermanentReanimate) => Self::Obedience(Obedience::default()),
            Some(Archetype::SummonCreature) => Self::Summoning(Summoning::default()),
            Some(Archetype::Guide) => Self::Guide(Vec::new()),
            Some(Archetype::SlowTime) => Self::SlowTime(SlowTime::default()),
            Some(Archetype::SpawnHazard) => Self::Hazard(None),
            Some(Archetype::Disguise) => Self::Disguise(Sight::default()),
            Some(Archetype::Telekinesis) => Self::Telekinesis(Telekinesis::default()),
            _ => Self::Plain,
        }
    }
}

/// An effect that does something, with what it needs for that.
struct Step<'a> {
    key: EffectKey,
    item: &'a MagicItem<'a>,
    effect: &'a Effect<'a>,
    archetype: Archetype,
    /// Whom or what it works on.
    whom: ReferenceKey,
    /// The same, if it is a person.
    target: Option<ActorKey>,
    caster: Option<ActorKey>,
}

impl<'a, W: World> Affected<'a, W> {
    /// What an effect is, if its magic is there.
    fn step_of(&self, key: EffectKey) -> Option<Step<'a>> {
        let active = self.effects.get(key)?;
        let rules = self.rules;
        let (item, effect) = rules.parts(active)?;
        let archetype = effect.base.data.archetype?;
        let target = self.world.actor(active.target);
        Some(Step { key, item, effect, archetype, whom: active.target, target, caster: active.caster })
    }

    /// How strong an effect is now.
    fn strength_of(&self, key: EffectKey) -> f32 {
        let Some(active) = self.effects.get(key) else { return 0.0 };
        self.rules.parts(active).map_or(active.magnitude, |(_, effect)| active.strength(effect))
    }

    /// What an effect remembers.
    fn deed(&mut self, key: EffectKey) -> Option<&mut Deed> {
        match self.effects.get_mut(key) {
            Some(ActiveEffect { work: Work::Deed(deed), .. }) => Some(deed),
            _ => None,
        }
    }

    /// An effect is in the list now.
    pub(super) fn join_deed(&mut self, key: EffectKey) {
        let commanded = self.world.actor(self.whose);
        if let Some(Deed::Obedience(obedience)) = self.deed(key) {
            obedience.who = commanded;
        }
    }

    /// An effect starts. It can end at once.
    pub(super) fn start_deed(&mut self, key: EffectKey) {
        let Some(step) = self.step_of(key) else { return };
        match step.archetype {
            Archetype::Dispel => self.start_dispel(&step),
            Archetype::CureDisease | Archetype::CurePoison | Archetype::CureAddiction | Archetype::CureParalysis => {
                self.start_cure(step.archetype);
            }
            Archetype::Disarm => self.start_disarm(&step),
            Archetype::Stagger => {
                if let Some(target) = step.target {
                    self.start_stagger(&step, target);
                }
            }
            Archetype::Etherealize => {
                if let Some(target) = step.target {
                    self.world.set_ghost(target, true);
                }
            }
            Archetype::Lock if step.target.is_none() => self.start_lock(key, step.whom),
            Archetype::Open if step.target.is_none() => self.start_open(key, step.whom),
            Archetype::CommandSummoned => {
                if let Some(target) = step.target {
                    self.world.hand_over(target, step.caster);
                }
            }
            Archetype::Reanimate | Archetype::PermanentReanimate => self.start_reanimating(&step),
            Archetype::SummonCreature => self.start_summoning(&step),
            Archetype::Disguise => self.start_disguise(&step),
            Archetype::SlowTime => self.start_slow_time(&step),
            Archetype::Guide => self.start_guide(&step),
            Archetype::SpawnHazard => self.start_hazard(&step),
            Archetype::Telekinesis => self.start_telekinesis(&step),
            _ => {}
        }
    }

    /// Time goes by for an effect.
    pub(super) fn go_on_with_deed(&mut self, key: EffectKey, seconds: f32) {
        let Some(step) = self.step_of(key) else { return };
        match step.archetype {
            Archetype::Disarm => self.go_on_disarming(&step),
            Archetype::SoulTrap => self.go_on_trapping(&step),
            Archetype::DetectLife => self.teach(key, seconds),
            Archetype::Cloak => self.go_on_cloaking(&step, seconds),
            Archetype::Light => self.go_on_shining(&step),
            Archetype::Reanimate | Archetype::PermanentReanimate => self.go_on_reanimating(&step),
            Archetype::SummonCreature => self.go_on_summoning(&step),
            Archetype::SlowTime => self.go_on_with_slow_time(&step, seconds),
            Archetype::Telekinesis => self.go_on_with_telekinesis(&step, seconds),
            _ => {}
        }
    }

    /// An effect that has started ends.
    pub(super) fn finish_deed(&mut self, key: EffectKey) {
        let Some(step) = self.step_of(key) else { return };
        match step.archetype {
            Archetype::Etherealize => {
                if let Some(target) = step.target {
                    self.world.set_ghost(target, false);
                }
            }
            Archetype::Light => self.finish_shining(&step),
            Archetype::Reanimate | Archetype::PermanentReanimate => self.finish_reanimating(&step),
            Archetype::SummonCreature => self.finish_summoning(&step),
            Archetype::Disguise => self.finish_disguise(&step),
            Archetype::SlowTime => self.finish_slow_time(),
            Archetype::Guide => self.finish_guide(key),
            Archetype::SpawnHazard => self.finish_hazard(key),
            Archetype::Telekinesis => self.finish_telekinesis(&step),
            _ => {}
        }
    }

    /// An effect leaves the list, whether it has ended or not.
    pub(super) fn leave_deed(&mut self, key: EffectKey) {
        match self.deed(key) {
            Some(Deed::Obedience(_)) => self.leave_obedience(key),
            Some(Deed::SlowTime(_)) => self.world.slow_time(0.0, 1.0),
            Some(Deed::Summoning(_)) => {
                let target = self.effects.get(key).and_then(|active| self.world.actor(active.target));
                if let Some(target) = target {
                    self.world.forget_command(target);
                }
            }
            Some(
                Deed::Plain
                | Deed::Light(_)
                | Deed::Cloak(_)
                | Deed::Guide(_)
                | Deed::Hazard(_)
                | Deed::Disguise(_)
                | Deed::Telekinesis(_),
            )
            | None => {}
        }
    }

    /// An effect came back with a saved game, and everybody is there now. Gives whether it goes on.
    pub(super) fn begin_loading_deed(&mut self, key: EffectKey) -> bool {
        self.finish_loading_obedience(key);
        self.finish_loading_weapons(key)
    }

    /// The same, after what all effects do then.
    pub(super) fn finish_loading_deed(&mut self, key: EffectKey) {
        match self.deed(key) {
            Some(Deed::Summoning(_)) => self.finish_loading_summons(key),
            Some(Deed::Disguise(_)) => self.finish_loading_disguise(key),
            Some(
                Deed::Plain
                | Deed::Light(_)
                | Deed::Cloak(_)
                | Deed::Obedience(_)
                | Deed::Guide(_)
                | Deed::SlowTime(_)
                | Deed::Hazard(_)
                | Deed::Telekinesis(_),
            ) => {}
            None => self.finish_loading_valued(key),
        }
    }
}
