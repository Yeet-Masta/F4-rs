//! How things break: in stages, each of which begins when less health is left.
//!
//! The health of a thing is a number of points, of which [`Destructible::health`] is all. `None` means that nothing ever
//! happened to it.

use std::ops::Range;

use f4_core::settings::settings;
use f4_forms::{
    Forms, Link,
    actor_value::ActorValue,
    combat::DamageType,
    destructible::{Destructible, DestructionStage},
    explosion::Explosion,
};

/// The flag of a thing whose explosions count as a danger for people.
const IS_DANGEROUS: u8 = 1 << 7;

/// Bits of [`DestructionStage::flags`].
pub mod stage_flags {
    /// A single hit does not get further than this stage.
    pub const STOPS_DAMAGE: u8 = 1;
    /// The thing vanishes.
    pub const DISABLES: u8 = 1 << 1;
    /// The thing is destroyed, and nobody can use it.
    pub const DESTROYS: u8 = 1 << 2;
    /// Only damage that the thing does to itself leads here.
    pub const ONLY_BY_ITSELF: u8 = 1 << 3;
    /// Physics moves it from now on.
    pub const MOVES: u8 = 1 << 4;
}

settings! {
    /// When something that can explode is a threat in a fight.
    pub struct Danger {
        /// How far its explosion has to reach.
        radius: f32 = Game("fDangerousObjectExplosionRadius", 100.0),
        /// How much damage its explosion has to do.
        damage: f32 = Game("fDangerousObjectExplosionDamage", 25.0),
        /// People flee from what explodes by itself within so many seconds.
        longest_time: f32 = Game("fCombatThreatTimedExplosionLength", 7.5),
        /// They also stay away from what explodes after less damage than this.
        health: f32 = Game("fCombatThreatDangerousObjectHealth", 30.0),
        /// For so many seconds.
        threat_time: f32 = Game("fCombatThreatExplosiveObjectThreatTime", 3.0),
    }
}

/// What a hit does to a thing.
#[derive(Clone, Debug, PartialEq)]
pub struct Broken {
    /// How much health is left.
    pub health: f32,
    /// How many stages the thing was through before, and now. Others are told if that changed.
    pub stages: Range<usize>,
    /// What happens to the thing, in this order.
    pub effects: Vec<Effect>,
    /// Whether it is a threat to those who fight near it.
    pub threat: Option<Threat>,
}

/// Something that happens to a thing that breaks. Stages are numbers of [`Destructible::stages`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    /// It is destroyed, and nobody can use it any more.
    Destroy,
    /// The model shows the damage with this number.
    ShowDamage(u8),
    /// From now on, it does so much damage to itself in each second. 0 is none.
    DamageItself(u32),
    /// It gets the model of a stage.
    Replace {
        /// The stage.
        stage: usize,
    },
    /// It vanishes.
    Disable,
    /// Pieces of a stage fly off.
    Debris {
        /// The stage.
        stage: usize,
        /// The number of the damage in the model whose marks say from where. Without marks, they come from the middle.
        marks: u8,
    },
    /// It explodes as a stage says.
    Explode {
        /// The stage.
        stage: usize,
        /// As for the pieces. Without marks, it explodes anywhere in the box around it.
        marks: u8,
    },
    /// The animation of a stage plays.
    Animate {
        /// The stage.
        stage: usize,
    },
    /// Physics moves it from now on.
    Move,
}

/// Something that may explode.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Threat {
    /// How.
    pub explosion: Link<Explosion>,
    /// For how many seconds people stay away.
    pub time: f32,
}

/// Health in percent, as stages have it. It is rounded up, and only its lowest byte counts.
fn percent(health: f32, full: u32) -> u8 {
    whole_percent(health * 100.0 / full as f32)
}

fn whole_percent(percent: f32) -> u8 {
    // What does not fit into a whole number is 0 in the original.
    if percent.abs() < 2_147_483_648.0 { percent.ceil() as i32 as u8 } else { 0 }
}

/// How many stages something is through, or nothing if it never took any damage.
pub fn stage(thing: &Destructible, health: Option<f32>) -> Option<usize> {
    let percent = percent(health?, thing.health);
    Some(thing.stages.iter().take_while(|stage| stage.health >= percent).count())
}

/// How much damage something does to itself in each second with so much health.
pub fn self_damage(thing: &Destructible, health: f32) -> u32 {
    if health == 0.0 {
        return 0;
    }
    let percent = percent(health, thing.health);
    thing.stages.iter().take_while(|stage| stage.health >= percent).last().map_or(0, |stage| stage.self_damage)
}

/// The number of the damage in the model that something shows, 0 for none.
pub fn shown_damage(thing: &Destructible, health: Option<f32>) -> u8 {
    let Some(health) = health else { return 0 };
    let percent = percent(health, thing.health);
    let passed = thing.stages.iter().take_while(|stage| stage.health >= percent);
    passed.map(|stage| stage.model_stage).filter(|&number| number != 0).last().unwrap_or(0)
}

/// What is left of some damage against which something is protected by a value.
pub fn resisted(thing: &Destructible, damage: f32, value: Option<Link<ActorValue>>, forms: &Forms) -> f32 {
    thing.resistances.iter().fold(damage, |damage, &(kind, percent)| {
        let is_it = percent != 0 && forms.get(kind).is_some_and(|kind| kind.data.resistance == value);
        if is_it { damage * (1.0 - (percent as f32 * 0.01).min(1.0)) } else { damage }
    })
}

/// What is left of some damage of a kind, which [a value](DamageType::resistance) resists.
pub fn resisted_kind(thing: &Destructible, damage: f32, kind: &DamageType, forms: &Forms) -> f32 {
    resisted(thing, damage, kind.resistance, forms)
}

impl Danger {
    /// What `damage` does to a thing, or nothing if it has no health left.
    ///
    /// `is_by_itself` says whether the thing does it to itself.
    pub fn hit(
        &self,
        thing: &Destructible,
        health: Option<f32>,
        damage: f32,
        is_by_itself: bool,
        forms: &Forms,
    ) -> Option<Broken> {
        let full = thing.health;
        let before = health.unwrap_or(full as f32);
        if damage <= 0.0 || before == 0.0 {
            return None;
        }
        let part = 1.0 / full as f32;
        let old_percent = whole_percent(before * 100.0 * part);
        let mut left = above_zero(before - damage);
        let mut new_percent = whole_percent(left * 100.0 * part);
        if new_percent == 0 && left > 0.0 {
            new_percent = 1;
        }

        let only_by_itself = |stage: Option<&DestructionStage>| {
            !is_by_itself && stage.is_some_and(|stage| stage.flags & stage_flags::ONLY_BY_ITSELF != 0)
        };
        let (mut old, mut new) = (Passed::default(), Passed::default());
        let mut model_of = None;
        for (place, stage) in thing.stages.iter().enumerate() {
            if old_percent > stage.health && stage.health >= new_percent {
                new.pass(place, stage);
                if stage.model.is_some() {
                    model_of = Some(place);
                }
                if stage.flags & stage_flags::STOPS_DAMAGE != 0 || only_by_itself(thing.stages.get(place + 1)) {
                    left = u32::from(stage.health).wrapping_mul(full) as f32 * 0.01;
                    new_percent = stage.health;
                    break;
                }
            } else if old_percent <= stage.health && new_percent < stage.health {
                old.pass(place, stage);
            }
        }
        if only_by_itself(thing.stages.get(old.stages)) {
            new.stages = old.stages;
            left = before;
            new_percent = old_percent;
        }

        let goes_on = new.stages > old.stages && new.self_damage != 0 && left > 0.0;
        let damages_itself = if goes_on { new.self_damage } else { old.self_damage };
        Some(Broken {
            health: left,
            stages: old.stages..new.stages.max(old.stages),
            effects: effects(thing, left, old, new, model_of),
            threat: self.threat(thing, new_percent, damages_itself != 0, forms),
        })
    }

    /// Whether people should stay away from a thing.
    fn threat(&self, thing: &Destructible, percent: u8, damages_itself: bool, forms: &Forms) -> Option<Threat> {
        let soon = if damages_itself { self.time_to_explosion(thing, percent, forms) } else { None };
        if let Some(threat) = soon.filter(|threat| threat.time <= self.longest_time) {
            return Some(threat);
        }
        let (damage, explosion) = self.damage_to_explosion(thing, percent, forms)?;
        (damage < self.health).then_some(Threat { explosion, time: self.threat_time })
    }

    /// How much damage something takes until it explodes, and how it does.
    pub fn damage_to_explosion(
        &self,
        thing: &Destructible,
        percent: u8,
        forms: &Forms,
    ) -> Option<(f32, Link<Explosion>)> {
        let coming = thing.stages.iter().filter(|stage| stage.health < percent);
        let (stage, explosion) =
            coming.filter_map(|stage| Some((stage, stage.explosion?))).find(|&(_, it)| self.is_large(it, forms))?;
        Some((f32::from(percent - stage.health) * 0.01 * thing.health as f32, explosion))
    }

    /// When something explodes by the damage that it does to itself.
    pub fn time_to_explosion(&self, thing: &Destructible, percent: u8, forms: &Forms) -> Option<Threat> {
        let points = |percent: u8| thing.health as f32 * f32::from(percent) * 0.01;
        let (mut time, mut left, mut self_damage) = (0.0, points(percent), 0);
        for stage in &thing.stages {
            if stage.health < percent {
                if self_damage == 0 {
                    return None;
                }
                let then = points(stage.health);
                time += (left - then) / self_damage as f32;
                left = then;
                if let Some(explosion) = stage.explosion.filter(|&explosion| self.is_large(explosion, forms)) {
                    return Some(Threat { explosion, time });
                }
            }
            self_damage = stage.self_damage;
        }
        None
    }

    fn is_large(&self, explosion: Link<Explosion>, forms: &Forms) -> bool {
        forms
            .get(explosion)
            .is_some_and(|explosion| self.radius <= explosion.data.outer_radius && self.damage <= explosion.data.damage)
    }
}

/// The stages that something is through.
#[derive(Clone, Copy, Debug, Default)]
struct Passed {
    /// How many.
    stages: usize,
    shown_damage: u8,
    self_damage: u32,
}

impl Passed {
    fn pass(&mut self, place: usize, stage: &DestructionStage) {
        self.stages = place + 1;
        if stage.model_stage != 0 {
            self.shown_damage = stage.model_stage;
        }
        self.self_damage = stage.self_damage;
    }
}

/// What happens between two stages, with so much health left. `model_of` is the stage whose model the thing gets.
fn effects(thing: &Destructible, left: f32, old: Passed, new: Passed, model_of: Option<usize>) -> Vec<Effect> {
    let mut effects = Vec::new();
    if left <= 0.0 {
        effects.push(Effect::Destroy);
    }
    if new.stages <= old.stages {
        return effects;
    }
    if model_of.is_none() && new.shown_damage > old.shown_damage {
        effects.push(Effect::ShowDamage(new.shown_damage));
    }
    effects.push(Effect::DamageItself(if left > 0.0 { new.self_damage } else { 0 }));
    let mut marks = old.shown_damage;
    for (stage, it) in thing.stages.iter().enumerate().take(new.stages).skip(old.stages) {
        if it.model_stage != 0 {
            marks = it.model_stage;
        }
        let has = |flag| it.flags & flag != 0;
        let happens = [
            (model_of == Some(stage), Effect::Replace { stage }),
            (has(stage_flags::DISABLES), Effect::Disable),
            (has(stage_flags::DESTROYS), Effect::Destroy),
            (it.debris.is_some() && it.debris_count != 0, Effect::Debris { stage, marks }),
            (it.explosion.is_some(), Effect::Explode { stage, marks }),
            // The model that it had until now does not move any more.
            (it.sequence.is_some() && model_of.is_none_or(|model| stage >= model), Effect::Animate { stage }),
            (stage + 1 == new.stages && has(stage_flags::MOVES), Effect::Move),
        ];
        effects.extend(happens.into_iter().filter_map(|(is_so, effect)| is_so.then_some(effect)));
    }
    effects
}

fn above_zero(health: f32) -> f32 {
    if health > 0.0 { health } else { 0.0 }
}

/// All explosions of something within `time` seconds, if it takes `damage_per_second`, with when each comes.
pub fn explosions_within(
    thing: &Destructible,
    health: Option<f32>,
    damage_per_second: f32,
    time: f32,
    forms: &Forms,
) -> Vec<(Link<Explosion>, f32)> {
    let mut explosions = Vec::new();
    let now = health.map_or(100, |health| percent(health, thing.health));
    if thing.flags & IS_DANGEROUS == 0 || now == 0 {
        return explosions;
    }
    let mut passed = 0.0;
    let mut before: Option<&DestructionStage> = None;
    for stage in &thing.stages {
        if passed >= time {
            break;
        }
        if stage.health < now {
            let from = before.map_or(now, |before| before.health);
            let part = u32::from(from).wrapping_sub(stage.health.into());
            let damage = thing.health.wrapping_mul(part) as f32 * 0.01;
            passed += damage / (before.map_or(0, |before| before.self_damage) as f32 + damage_per_second);
            if let Some(explosion) = stage.explosion
                && forms.get(explosion).is_some_and(|explosion| explosion.data.damage > 0.0)
                && passed < time
            {
                explosions.push((explosion, passed));
            }
        }
        before = Some(stage);
    }
    explosions
}

/// How something is after the player was away for long, if it was damaging itself: the health that is left, and the stage
/// whose model it has. Nothing if it stays as it is.
pub fn burnt_out(thing: &Destructible, health: f32) -> Option<(f32, Option<usize>)> {
    let now = percent(health, thing.health);
    let (mut end, mut self_damage, mut model_of) = (100, 0, None);
    for (place, stage) in thing.stages.iter().enumerate() {
        if stage.health < now {
            if self_damage == 0 {
                break;
            }
            if stage.model.is_some() {
                model_of = Some(place);
            }
        }
        end = stage.health;
        self_damage = stage.self_damage;
    }
    (end < now).then(|| (f32::from(end) * 0.01 * thing.health as f32, model_of))
}
