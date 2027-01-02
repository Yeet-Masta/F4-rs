//! How things break: in stages, each of which begins when less health is left.
//!
//! The health of a thing is a number of points, of which [`Destructible::health`] is all. `None` means that nothing ever
//! happened to it.

use f4_core::settings::settings;
use f4_forms::{
    Forms, Link,
    actor_value::ActorValue,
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
        radius: f32 = Game("fDangerousObjectExplosionRadius", 120.0),
        /// How much damage its explosion has to do.
        damage: f32 = Game("fDangerousObjectExplosionDamage", 1.0),
        /// People flee from what explodes by itself within so many seconds.
        longest_time: f32 = Game("fCombatThreatTimedExplosionLength", 10.0),
        /// They also stay away from what explodes after less damage than this.
        health: f32 = Game("fCombatThreatDangerousObjectHealth", 100.0),
        /// For so many seconds.
        threat_time: f32 = Game("fCombatThreatExplosiveObjectThreatTime", 5.0),
    }
}

/// What a hit does to a thing.
#[derive(Clone, Debug, PartialEq)]
pub struct Broken {
    /// How much health is left.
    pub health: f32,
    /// The stage before, and the one now, each as the number of stages that it went through. What happens is that of each
    /// stage in between, one after the other.
    pub stages: std::ops::Range<usize>,
    /// Which damage of its model is shown from now on, if that changes and the model stays.
    pub shown_damage: Option<u8>,
    /// The stage whose model it gets.
    pub model_of: Option<usize>,
    /// How much damage it does to itself in each second from now on. `None` if that does not change.
    pub self_damage: Option<u32>,
    /// Whether it is a threat to those who fight near it.
    pub threat: Option<Threat>,
}

/// Something that may explode.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Threat {
    /// How.
    pub explosion: Option<Link<Explosion>>,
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

/// How many stages something is through, 0 for what is as good as new.
pub fn stage(thing: &Destructible, health: Option<f32>, full: u32) -> usize {
    let Some(health) = health else { return 0 };
    let percent = percent(health, full);
    thing.stages.iter().take_while(|stage| stage.health >= percent).count()
}

/// How much damage something does to itself in each second with so much health.
pub fn self_damage(thing: &Destructible, health: f32, full: u32) -> u32 {
    if health == 0.0 {
        return 0;
    }
    let percent = percent(health, full);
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

        let gets_worse = new.stages > old.stages;
        let goes_on = new.self_damage != 0 && left > 0.0;
        let self_damage = gets_worse.then_some(if goes_on { new.self_damage } else { 0 });
        let damages_itself = if gets_worse && goes_on { new.self_damage } else { old.self_damage };
        let shows_more = gets_worse && model_of.is_none() && new.shown_damage > old.shown_damage;
        Some(Broken {
            health: left,
            stages: old.stages..new.stages.max(old.stages),
            shown_damage: shows_more.then_some(new.shown_damage),
            model_of,
            self_damage,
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
        (damage < self.health).then_some(Threat { explosion: Some(explosion), time: self.threat_time })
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
                    return Some(Threat { explosion: Some(explosion), time });
                }
            }
            self_damage = stage.self_damage;
        }
        None
    }

    fn is_large(&self, explosion: Link<Explosion>, forms: &Forms) -> bool {
        forms.get(explosion).is_some_and(|explosion| {
            self.radius <= explosion.data.outer_radius && self.damage <= explosion.data.damage
        })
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
