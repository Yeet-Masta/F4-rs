//! Magic that calls somebody, who helps for as long as it lasts.
//!
//! First one sees that somebody comes. They are there when that has gone on for a while, or earlier if its animation
//! says so. Then they come out of it as soon as their model is loaded.

use f4_forms::{Any, Link};
use f4_world::ActorKey;
use glam::Vec3;

use super::{Arrival, Deed, Room, Step, Summons};
use crate::magic::active::{Affected, Death, EffectKey, World};

/// How far somebody is who is summoned.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Summoning {
    /// Where they appear. Nothing if that is not known yet.
    pub place: Option<Vec3>,
    /// Where they look to, as angles.
    pub rotation: Vec3,
    /// Who it is, once they are there.
    pub who: Option<ActorKey>,
    /// Whether they were put into the world.
    pub is_placed: bool,
    /// Whether they have appeared and obey.
    pub has_appeared: bool,
    /// Whether one sees that they come.
    pub is_shown: bool,
    /// Whether there is still something that shows it.
    pub is_arriving: bool,
}

impl<W: World> Affected<'_, W> {
    pub(super) fn summoning(&mut self, key: EffectKey) -> Option<&mut Summoning> {
        if let Some(Deed::Summoning(summoning)) = self.deed(key) { Some(summoning) } else { None }
    }

    /// Magic was cast at a place, where whom it summons is to appear.
    pub(in crate::magic) fn set_place(&mut self, key: EffectKey, place: Option<Vec3>) {
        if let Some(summoning) = self.summoning(key) {
            summoning.place = place.filter(|&place| place != Vec3::ZERO);
        }
    }

    pub(super) fn start_summoning(&mut self, step: &Step<'_>) {
        let (Some(summoner), Some(wanted)) = (step.target, self.summoning(step.key).map(|summoning| summoning.place))
        else {
            return;
        };
        let base = step.effect.base.data.associated;
        // The middle of the world stands for no place, also if they came there when the effect started before.
        let place = self.choose_place(summoner, base, wanted.filter(|&wanted| wanted != Vec3::ZERO));
        let (_, rotation) = self.world.stance(summoner);
        if let Some(summoning) = self.summoning(step.key) {
            (summoning.place, summoning.rotation, summoning.is_arriving) = (Some(place), rotation, true);
        }
        self.world.begin_arrival((self.whose, step.key), place);
    }

    /// Who flies calls somebody next to their enemy. Others do it where they wanted to, unless that is so close to them
    /// that there is a better place.
    fn choose_place(&mut self, summoner: ActorKey, base: Option<Link<Any>>, wanted: Option<Vec3>) -> Vec3 {
        if self.world.is_flying(summoner)
            && let Some(enemy) = self.world.enemy(summoner)
            && let Some(place) = self.find_place(enemy, base)
        {
            return place;
        }
        let (here, _) = self.world.stance(summoner);
        let Some(wanted) = wanted else { return self.find_place(summoner, base).unwrap_or(here) };
        let least = self.rules.tuning.effects.limits.summoning_distance;
        let distance = (wanted - here).length_squared();
        let is_close = distance < least * least;
        if is_close
            && let Some(other) = self.find_place(summoner, base)
            && (other - here).length_squared() > distance
        {
            return other;
        }
        wanted
    }

    /// Looks in front of somebody for a place with room.
    fn find_place(&mut self, near: ActorKey, base: Option<Link<Any>>) -> Option<Vec3> {
        let limits = &self.rules.tuning.effects.limits;
        let width = self.world.width(base?)?;
        let footing = self.world.footing(near);
        let taken_radius = width + footing.radius;
        let ahead = limits.summoning_search * 0.5 + taken_radius;
        let (sin, cos) = footing.facing.sin_cos();
        let wanted = Vec3::new(sin, cos, 0.0) * ahead + footing.ground;
        let reached = self.world.walk_straight(near, wanted, width > limits.large);
        self.world.find_ground(&Room {
            near: reached,
            search_radius: taken_radius + limits.summoning_search,
            radius: width,
            summoner: near,
            taken: footing.ground,
            taken_radius,
        })
    }

    pub(super) fn go_on_summoning(&mut self, step: &Step<'_>) {
        let Some(&mut summoning) = self.summoning(step.key) else { return };
        let of = (self.whose, step.key);
        let arrival = summoning.is_arriving.then(|| self.world.arrival(of));
        match (arrival, summoning.is_shown) {
            (None, false) => {
                self.end(step.key, false);
                return;
            }
            (Some(Arrival::Loading), false) => return,
            (Some(_), false) => {
                if let Some(summoner) = step.target {
                    self.world.show_arrival(of, summoner);
                }
                self.change_summoning(step.key, |summoning| summoning.is_shown = true);
            }
            (Some(Arrival::Over), true) => {
                self.change_summoning(step.key, |summoning| summoning.is_arriving = false);
            }
            _ => {}
        }
        let lives = |who: ActorKey| !self.world.is_dead(who, Death::OrDown);
        let living = summoning.who.filter(|&who| lives(who));
        let Some(summoner) = step.target.filter(|_| !summoning.is_placed || living.is_some()) else {
            self.end(step.key, false);
            return;
        };
        let latest = self.rules.tuning.effects.limits.arrival;
        let is_late = self.effects.get(step.key).is_some_and(|active| active.elapsed >= latest);
        if is_late && !summoning.is_placed {
            self.place_summoned(step.key);
        }
        if let Some(who) = living {
            self.go_on_with_summoned(step, summoner, who, summoning.has_appeared);
        }
    }

    fn change_summoning(&mut self, key: EffectKey, change: impl FnOnce(&mut Summoning)) {
        if let Some(summoning) = self.summoning(key) {
            change(summoning);
        }
    }

    fn go_on_with_summoned(&mut self, step: &Step<'_>, summoner: ActorKey, who: ActorKey, has_appeared: bool) {
        /// Nobody vanishes under somebody who rides on them: the time goes back by this much.
        const WHILE_RIDDEN: f32 = 0.9;

        if has_appeared {
            self.world.keep_commanding(who, summoner);
            let has_expired = self.effects.get(step.key).is_some_and(|active| self.has_expired(active, step.effect));
            if self.world.is_ridden(who)
                && has_expired
                && let Some(active) = self.effects.get_mut(step.key)
            {
                active.elapsed *= WHILE_RIDDEN;
            }
            return;
        }
        if self.world.thinks(who) && self.world.commander(who).is_none() {
            self.world.set_commander(who, summoner);
        }
        if self.world.is_whole(who) {
            self.world.appear(who);
            self.change_summoning(step.key, |summoning| summoning.has_appeared = true);
        }
    }

    /// The animation of an arrival says that somebody is to be there now.
    pub fn arrive(&mut self, key: EffectKey) {
        self.place_summoned(key);
    }

    /// Puts whom an effect summons into the world.
    fn place_summoned(&mut self, key: EffectKey) {
        let (Some(step), Some(&mut summoning)) = (self.step_of(key), self.summoning(key)) else { return };
        let (Some(summoner), Some(base)) = (step.target, step.effect.base.data.associated) else { return };
        if summoning.has_appeared {
            return;
        }
        let place = summoning.place.unwrap_or_default();
        let summons = Summons { base, summoner, place, rotation: summoning.rotation };
        let Some(who) = self.world.summon(&summons) else { return };
        self.world.keep(who, Some(summoner));
        self.change_summoning(key, |summoning| {
            (summoning.who, summoning.is_placed, summoning.has_appeared) = (Some(who), true, false);
        });
    }

    pub(super) fn finish_summoning(&mut self, step: &Step<'_>) {
        let Some(&mut summoning) = self.summoning(step.key) else { return };
        if let (Some(who), Some(summoner)) = (summoning.who, step.target) {
            if !self.world.is_removed(who) {
                if self.world.is_near(who) {
                    if !self.world.is_dead(who, Death::OrDown) {
                        self.world.kill(who);
                    }
                    self.world.fade_away(who);
                    self.world.release(who);
                } else {
                    self.world.release(who);
                    self.world.remove(who);
                }
            }
            self.world.let_go(who, Some(summoner));
        }
        if summoning.is_arriving {
            self.world.end_arrival((self.whose, step.key));
        }
    }

    pub(super) fn finish_loading_summons(&mut self, key: EffectKey) {
        let Some(step) = self.step_of(key) else { return };
        let Some(&mut summoning) = self.summoning(key) else { return };
        if summoning.is_arriving {
            self.world.resume_arrival((self.whose, key));
            if step.target.is_some() {
                self.change_summoning(key, |summoning| summoning.is_shown = false);
            }
        }
        let (Some(who), Some(summoner)) = (summoning.who, step.target) else { return };
        if !summoning.is_arriving {
            self.world.command(who, summoner);
        } else if self.world.thinks(who) {
            self.world.set_commander(who, summoner);
        }
    }
}
