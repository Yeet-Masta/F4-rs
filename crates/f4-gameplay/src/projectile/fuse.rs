//! When projectiles explode, and how mines notice somebody.

use f4_core::settings::settings;
use f4_forms::{Link, explosion::Explosion, projectile::Projectile as Record};
use f4_world::ReferenceKey;
use glam::Vec3;

use super::{Event, Kind, Moment, Projectile, State, Struck, Target};

settings! {
    /// How mines notice somebody, and how they warn them.
    pub struct Mines {
        /// Seconds between noticing somebody and the explosion. For the player, the time in the record is added.
        shortest_delay: f32 = Game("fMinesDelayMin", 0.1),
        /// How many times as far as in rooms mines notice somebody outside.
        outside: f32 = Game("fMineExteriorRadiusMult", 1.0),
        /// The lamp blinks faster if fewer seconds than these are left.
        hurry: f32 = Game("fMinesBlinkMax", 2.0),
        /// Seconds between two blinks while there is time.
        slow_blink: f32 = Game("fMinesBlinkSlow", 0.25),
        /// Seconds between two blinks at the end.
        fast_blink: f32 = Game("fMinesBlinkFast", 0.1),
        /// Whether mines also notice the one who laid them, if it is above 0.
        notices_owner: i32 = Game("iProjectileMineShooterCanTrigger", 0),
        /// Seconds until something explodes that was put into a pocket.
        pocket_time: f32 = Game("fProjectileInventoryGrenadeTimer", 2.0),
        /// Seconds until the one with the pocket notices.
        pocket_notice: f32 = Game("fProjectileInventoryGrenadeFreakoutTime", 0.5),
    }
}

/// Somebody who may be near a mine.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Passerby {
    /// Who.
    pub key: ReferenceKey,
    /// Where they are.
    pub position: Vec3,
    /// Whether nothing notices them: a child, a ghost, or somebody who flies.
    pub is_ignored: bool,
    /// Whether they are dead.
    pub is_dead: bool,
    /// Whether they are in the faction that owns the mine, if nobody in particular laid it.
    pub is_of_owner: bool,
    /// Whether the one who laid it is a friend or ally of theirs, or commands them.
    pub is_friend: bool,
    /// For the player, with how many percent their perks let a mine notice them.
    pub player_chance: Option<f32>,
}

impl Mines {
    /// Whether a mine goes off for somebody who is near enough.
    pub fn notices(&self, passerby: &Passerby, owner: Option<ReferenceKey>) -> bool {
        (self.notices_owner > 0 || owner != Some(passerby.key))
            && !passerby.is_dead
            && !passerby.is_of_owner
            && !passerby.is_friend
    }

    /// The seconds until the lamp blinks again, if there are `left` until the explosion.
    pub fn next_blink(&self, left: f32) -> f32 {
        if left > self.hurry {
            self.slow_blink
        } else {
            (self.slow_blink - self.fast_blink) * (left / self.hurry) + self.fast_blink
        }
    }
}

/// An explosion that a projectile causes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blast {
    /// The explosion.
    pub explosion: Link<Explosion>,
    /// Where it is, unless the model has a node for it.
    pub place: Vec3,
    /// The heading and pitch of what exploded.
    pub angles: [f32; 2],
    /// How large it is.
    pub scale: f32,
    /// Who was hit by what exploded.
    pub struck: Option<ReferenceKey>,
    /// Who is to blame. Nobody is for what was put into a pocket.
    pub cause: Option<ReferenceKey>,
    /// Away from the surface that a missile hit.
    pub normal: Option<Vec3>,
    /// The one who set off a mine. They hear it.
    pub set_off_by: Option<ReferenceKey>,
    /// Who had it in their pocket, and dies.
    pub kills: Option<ReferenceKey>,
}

impl Projectile {
    /// Lets the timer run, and lets it explode if it is time or if it hit something.
    pub(super) fn check_explosion(&mut self, seconds: f32, moment: &mut Moment<'_>) {
        let Some(charge) = self.charge else { return };
        if self.state.contains(State::IS_OFF) {
            return;
        }
        if !self.state.contains(State::EXPLODES_NOW) {
            if self.design.is(Record::HAS_OTHER_TRIGGER) || self.state.contains(State::PLANTED) {
                if self.timer.is_none() && self.design.explosion_distance != 0.0 && !self.notice_somebody(moment) {
                    return;
                }
                let throws_on_hit =
                    charge.throws && !self.impacts.is_empty() && matches!(self.kind, Kind::Missile(_) | Kind::Arrow(_));
                if self.count_down(seconds, moment) && !throws_on_hit {
                    return;
                }
            } else if self.impacts.is_empty() {
                return;
            }
        }
        let blast = self.blast(charge.explosion, charge.hurts);
        moment.events.push(Event::Exploded(blast));
        if self.state.contains(State::ENDS_WITH_EXPLOSION) {
            self.end(moment.events);
        }
    }

    /// Lets the timer run and the lamp blink. Gives whether there is time left.
    fn count_down(&mut self, seconds: f32, moment: &mut Moment<'_>) -> bool {
        if let Some(timer) = &mut self.timer {
            *timer -= seconds;
        }
        let left = self.timer.unwrap_or(f32::MAX);
        if left > 0.0 {
            self.blink -= seconds;
            if self.blink <= 0.0 {
                self.blink = moment.rules.mines.next_blink(left);
                moment.events.push(Event::Blinked);
            }
        }
        left > 0.0
    }

    /// Looks for somebody who is near, and starts the timer for the first one whom it notices.
    fn notice_somebody(&mut self, moment: &mut Moment<'_>) -> bool {
        const ALL: u32 = 100;

        let mines = &moment.rules.mines;
        let outside = if moment.surroundings.is_outside() { mines.outside } else { 1.0 };
        let radius = self.design.explosion_distance * outside;
        let mut noticed = None;
        let mut spares_player = self.state.contains(State::SPARES_PLAYER);
        moment.surroundings.passersby(self, &mut |passerby| {
            let is_near = (passerby.position - self.position).length_squared() < radius * radius;
            if passerby.is_ignored || !is_near || !mines.notices(passerby, self.shooter) {
                return false;
            }
            if let Some(chance) = passerby.player_chance {
                if spares_player {
                    return false;
                }
                // A mine asks once for each player who comes near, and never again.
                // (A chance below 0 always notices them, as in the original.)
                if moment.random.below(u32::MAX) % ALL >= chance as i64 as u32 {
                    spares_player = true;
                    return false;
                }
            }
            noticed = Some(*passerby);
            true
        });
        self.state.set(State::SPARES_PLAYER, spares_player);
        let Some(passerby) = noticed else { return false };
        let warning = if passerby.player_chance.is_some() { self.design.explosion_time } else { 0.0 };
        self.timer = Some(warning + mines.shortest_delay);
        self.target = Some(Target { key: passerby.key, is_person: true, limb: None });
        true
    }

    fn blast(&self, explosion: Link<Explosion>, hurts: bool) -> Blast {
        let target = self.target.map(|target| target.key);
        let first = self.impacts.first().map(|impact| &impact.contact);
        let in_front = first.filter(|_| self.state.contains(State::EXPLODES_AT_HIT));
        let is_planted = self.state.contains(State::PLANTED);
        let is_mine = matches!(self.kind, Kind::Grenade { .. }) && self.design.is_mine();
        Blast {
            explosion,
            place: in_front.map_or(self.position, |contact| contact.point + contact.normal),
            angles: [self.heading, self.pitch],
            scale: self.scale,
            struck: first.and_then(|contact| match contact.struck {
                Struck::Person(person) => Some(person.key),
                _ => None,
            }),
            cause: self.shooter.filter(|_| !is_planted),
            normal: first
                .filter(|_| matches!(self.kind, Kind::Missile(_) | Kind::Arrow(_)))
                .map(|contact| contact.normal),
            set_off_by: target.filter(|_| is_mine && !(is_planted && hurts)),
            kills: target.filter(|_| is_planted && hurts),
        }
    }

    /// Switches it off, if it can be. Gives whether it was on until now.
    pub fn disarm(&mut self) -> bool {
        let is_disarmed = self.design.is(Record::CAN_BE_TURNED_OFF) && !self.state.contains(State::IS_OFF);
        if is_disarmed {
            self.state |= State::IS_OFF;
        }
        is_disarmed
    }

    /// Lets it explode in the next moment, as when something flies through a mine.
    pub fn set_off(&mut self) {
        if let Kind::Grenade { .. } = self.kind {
            self.state |= State::EXPLODES_NOW;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Mines;

    #[test]
    fn lamps_blink_faster_at_the_end() {
        let mines = Mines::default();
        assert_eq!(mines.next_blink(5.0), 0.25);
        assert_eq!(mines.next_blink(2.0), 0.25);
        assert_eq!(mines.next_blink(0.0), 0.1);
    }
}
