//! Doors, and where they lead.

use f4_core::maths::{
    inverse,
    rotation::{AngleOrder, from_angles, to_angles},
};
use f4_forms::{Link, furnishing::Door};
use f4_world::{ReferenceKey, door};
use glam::{Mat3, Vec3};

use super::{Activation, Arrival, Fade, Remark, Request, Surroundings, Task, User};

/// The flag of a door that opens as soon as somebody comes near.
pub(super) const OPENS_BY_ITSELF: u8 = 1 << 1;

impl<S: Surroundings> Activation<'_, S> {
    /// Lets somebody open or close a door, or go through it.
    pub(super) fn use_door(&mut self, door: &Door, task: &Task, link: u32) -> bool {
        let &Task { thing, by, actor, is_player, .. } = task;
        if self.references.get(thing).is_none_or(|reference| reference.flags & super::IS_DESTROYED != 0) {
            return false;
        }
        let exit = self.references.extra.doors.get(thing).cloned();
        let user = actor.map(|actor| self.surroundings.user(actor));
        if let Some(user) = user {
            let is_held = user.is_riding && !(is_player && self.player.is_made_to_use);
            let is_busy = user.furniture.is_some() && user.is_seated || is_held && exit.is_some();
            if !user.has_mind || is_busy {
                return false;
            }
            if is_player {
                self.say(Remark::DoorOrContainer, thing);
            }
            if let Some(result) = self.pass_door_lock(task, link) {
                return result;
            }
        }
        // Without an actor, such as from a switch, a lock does not hold.
        if exit.is_none() && self.references.lock_holder(thing).is_some() {
            self.unlock(thing);
        }
        let has_way = exit.as_ref().is_some_and(|exit| exit.cell.is_some());
        if actor.is_none() || is_player || !has_way {
            self.requests.push(Request::Swing { thing, by });
        }
        let (Some(user), Some(exit)) = (user, exit) else {
            if is_player {
                self.requests.push(Request::LookAgain);
                if self.player.is_sentenced {
                    self.requests.push(Request::Escape { is_over: false });
                }
            }
            return true;
        };
        self.go_through(door, &exit, &user, task)
    }

    /// Lets somebody past the lock of a door, if they can. Gives what came of it if nothing more happens.
    fn pass_door_lock(&mut self, task: &Task, link: u32) -> Option<bool> {
        let &Task { thing, actor, is_player, .. } = task;
        let (who, lock) = (actor?, self.locked(thing)?);
        if self.surroundings.can_pass_lock(who, thing, true, true) {
            return None;
        }
        if let Some(key) = lock.key.filter(|_| self.has_key(who, lock.key)) {
            if !is_player {
                return None;
            }
            self.open_with_key(thing, who, key, link);
            return Some(true);
        }
        if is_player {
            self.try_lock(thing, &lock);
            return Some(false);
        }
        let has_lockpick = self.labels.lockpick.is_some_and(|pick| self.surroundings.has_item(who, Link::new(pick.id)));
        if !has_lockpick {
            return Some(false);
        }
        if self.has_owner(thing) {
            self.requests.push(Request::Trespass { who, thing });
        }
        self.unlock(thing);
        None
    }

    /// Lets somebody go through a door that leads somewhere.
    fn go_through(&mut self, door: &Door, exit: &door::Door, user: &User, task: &Task) -> bool {
        let &Task { thing, actor: Some(who), is_player, .. } = task else { return false };
        let opens_by_itself = door.flags & OPENS_BY_ITSELF != 0;
        let is_vanishing = user.fade == Some(Fade::Leaving) || user.fade == Some(Fade::Out) && opens_by_itself;
        if self.player.is_asleep || !user.is_near || is_vanishing {
            if !is_player {
                self.requests.push(Request::GoThrough { who, door: thing });
            }
            return true;
        }
        if let Some(sound) = door.open_sound {
            self.requests.push(if is_player {
                Request::MenuSound(sound)
            } else {
                Request::DoorSound { sound, door: thing }
            });
        }
        if !is_player {
            if user.fade.is_none() {
                self.requests.push(Request::FadeOut { who, door: thing });
            }
            return false;
        }
        if let Some(way) = exit.cell {
            let is_inside = self.references.get(who.into()).is_some_and(|player| player.cell == Some(way));
            self.requests.push(if is_inside {
                Request::LeaveWay { door: thing }
            } else {
                Request::ShowWay { door: thing }
            });
        } else if exit.flags & door::Door::IS_RELATIVE != 0
            && let Some(arrival) = self.arrival(thing, exit, opens_by_itself)
        {
            self.requests.push(Request::PlacePlayer(arrival));
            self.requests.push(Request::SetOpen { thing, is_open: false, at_once: true });
        }
        if self.player.is_sentenced {
            self.requests.push(Request::Escape { is_over: true });
        }
        true
    }

    /// Where the player comes out of a door that one passes without noticing it: as far from the other door as they are
    /// from this one.
    fn arrival(&self, here: ReferenceKey, exit: &door::Door, opens_by_itself: bool) -> Option<Arrival> {
        let linked = || self.references.key(self.references.linked(here, None)?.id);
        let door = Some(opens_by_itself)
            .filter(|&is| is)
            .and_then(|_| linked())
            .or_else(|| self.references.other_door(here))?;
        let [player, here, there] =
            [self.player.key.into(), here, door].map(|key| self.references.get(key).map(|it| (it.position, it.angle)));
        let (position, angle) = place_beyond(player?, here?, there?);
        Some(Arrival {
            door,
            position,
            angle,
            can_save: exit.flags & door::Door::IS_INSTANT == 0,
            walks_out: !opens_by_itself,
        })
    }
}

/// Where somebody is at a place and with angles who is at `player`, if the door `here` were the door `there`.
fn place_beyond(player: (Vec3, Vec3), here: (Vec3, Vec3), there: (Vec3, Vec3)) -> (Vec3, Vec3) {
    let turned = |(_, angle): (Vec3, Vec3)| from_angles(AngleOrder::Xyz, angle);
    // People stand upright wherever they look.
    let heading = from_angles(AngleOrder::Zxy, Vec3 { z: player.1.z, ..Vec3::ZERO });
    let difference = inverse(&turned(there)).unwrap_or(Mat3::IDENTITY) * turned(here);
    let back = difference.transpose();
    let position = there.0 + back * (player.0 - here.0);
    let angle = to_angles(AngleOrder::Xyz, &(heading * back));
    // Whoever looks up or down goes on doing so.
    (position, Vec3 { x: player.1.x, ..angle })
}
