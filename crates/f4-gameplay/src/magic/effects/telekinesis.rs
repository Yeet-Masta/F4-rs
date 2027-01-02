//! Magic by which the player pulls things close, holds them, and throws them away.

use f4_ai::perks::Place;
use f4_world::ReferenceKey;
use glam::Vec3;

use super::{Deed, Step};
use crate::magic::active::{Affected, EffectKey, Marks, PerkQuestion, World};

/// What is held by telekinesis, and how.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Telekinesis {
    /// The thing that the player looked at.
    pub what: Option<ReferenceKey>,
    /// Whether it still comes closer.
    pub grip: Grip,
    /// How fast it comes closer, in game units per second.
    pub speed: f32,
    /// How much faster it flies away as it was held for a while.
    pub throw: f32,
    /// Whether it flies away when the player lets go, and does not just fall.
    pub throws: bool,
}

/// How something is held by telekinesis.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Grip {
    /// It comes closer.
    #[default]
    Pulls,
    /// It is as close as it comes.
    Holds,
}

impl Telekinesis {
    /// Changes the speeds while something is held.
    fn go_on(&mut self, tuning: &super::TelekinesisTuning, seconds: f32) {
        match self.grip {
            Grip::Pulls => {
                if tuning.first_speed > self.speed {
                    self.speed = tuning.first_speed;
                }
                self.speed += tuning.acceleration * seconds;
                if self.speed > tuning.highest_speed {
                    self.speed = tuning.highest_speed;
                }
            }
            Grip::Holds => {
                self.speed = 0.0;
                if self.throw < tuning.longest_throw {
                    self.throw += tuning.throw_acceleration * seconds;
                    self.throws |= self.throw > 0.0;
                }
            }
        }
    }
}

impl<W: World> Affected<'_, W> {
    fn telekinesis(&mut self, key: EffectKey) -> Option<&mut Telekinesis> {
        if let Some(Deed::Telekinesis(telekinesis)) = self.deed(key) { Some(telekinesis) } else { None }
    }

    pub(super) fn start_telekinesis(&mut self, step: &Step<'_>) {
        let what = self.world.telekinesis_target();
        if let Some(telekinesis) = self.telekinesis(step.key) {
            telekinesis.what = what;
        }
        if step.caster.is_some() && what.is_some_and(|what| self.grab_all(step.key, what)) {
            self.world.sound_of_telekinesis();
        } else {
            self.end(step.key, false);
        }
    }

    /// Takes something, and with both hands up to three other things that lie around it.
    fn grab_all(&mut self, key: EffectKey, what: ReferenceKey) -> bool {
        const MOST_OTHERS: usize = 3;

        if !self.world.can_be_moved(what) {
            return false;
        }
        let others = if self.has(key, Marks::BOTH_HANDS) { self.world.things_near(what) } else { Vec::new() };
        self.world.drop_all();
        if !self.world.grab(what, None) {
            return false;
        }
        self.world.disturb(what);
        let (eyes, direction) = self.world.eyes();
        let distance = direction.dot(self.world.held_at().unwrap_or(Vec3::ZERO) - eyes);
        self.world.set_hold(distance);
        let mut count = 0;
        for other in others {
            if count == MOST_OTHERS {
                break;
            }
            if other != what && self.world.can_be_moved(other) && self.world.grab(other, Some(distance)) {
                self.world.disturb(other);
                count += 1;
            }
        }
        true
    }

    pub(super) fn go_on_with_telekinesis(&mut self, step: &Step<'_>, seconds: f32) {
        let tuning = self.rules.tuning.effects.telekinesis;
        let what = self.telekinesis(step.key).and_then(|telekinesis| telekinesis.what);
        if !self.world.holds_by_telekinesis(what) {
            self.end(step.key, false);
            return;
        }
        let hold = self.world.hold();
        let Some(telekinesis) = self.telekinesis(step.key) else { return };
        telekinesis.go_on(&tuning, seconds);
        let mut distance = hold.distance - seconds * telekinesis.speed;
        let is_far = distance >= tuning.least_distance;
        if !is_far {
            distance = tuning.least_distance;
            telekinesis.grip = Grip::Holds;
        }
        let most = tuning.reach * hold.reach;
        self.world.set_hold(if distance > most { most } else { distance });
        self.world.move_held();
        self.teach(step.key, seconds);
    }

    pub(super) fn finish_telekinesis(&mut self, step: &Step<'_>) {
        /// What perks make of how much things hurt that fly by telekinesis.
        const DAMAGE: Place = Place(24);

        let tuning = self.rules.tuning.effects.telekinesis;
        let with_both_hands = self.has(step.key, Marks::BOTH_HANDS);
        let Some(&mut telekinesis) = self.telekinesis(step.key) else { return };
        if let (Some(player), true) = (self.world.player(), self.world.held_at().is_some()) {
            let damage = if with_both_hands { tuning.both_hands_damage } else { tuning.damage };
            let question = PerkQuestion { place: DAMAGE, magic: None, other: None, damage: None };
            let damage = self.world.ask_perks(player, question, damage);
            let speed = telekinesis.throws.then(|| {
                let speed = tuning.throw + telekinesis.throw;
                if with_both_hands { speed * tuning.both_hands_throw } else { speed }
            });
            self.world.let_fly(damage, speed);
        }
        self.world.drop_all();
    }
}

#[cfg(test)]
mod tests {
    use super::{Grip, Telekinesis};
    use crate::magic::effects::TelekinesisTuning;

    #[test]
    fn things_come_faster_and_fly_farther_with_time() {
        let tuning = TelekinesisTuning::default();
        let mut held = Telekinesis::default();
        // At least 50, and 400 more each second, up to 1000.
        held.go_on(&tuning, 0.5);
        assert_eq!(held.speed, 250.0);
        held.go_on(&tuning, 10.0);
        assert_eq!((held.speed, held.throw, held.throws), (1000.0, 0.0, false));
        held.grip = Grip::Holds;
        held.go_on(&tuning, 2.0);
        assert_eq!((held.speed, held.throw, held.throws), (0.0, 20.0, true));
    }
}
