//! Aims that go with somebody, or keep from aiming.

use f4_world::time::Timer;
use glam::Vec3;

use super::{Aim, AimFlags, Following, Moment, Rank, Surroundings, angles};
use crate::detection::BodyPart;

impl Aim {
    /// Goes with the target for as long as the fighter knows where it is.
    pub(super) fn follow_target(&mut self, following: Following, moment: &mut Moment<'_, impl Surroundings>) {
        let was_following = self.flags.contains(AimFlags::ACTIVE) && !self.flags.contains(AimFlags::INACTIVE);
        self.flags.remove(AimFlags::ACTIVE);
        if let Some(place) = self.place_to_follow(following, was_following, moment) {
            self.place = place;
            self.flags.insert(AimFlags::ACTIVE);
        }
        self.timer = Timer::start(moment.settings.follow_interval, moment.clock);
    }

    fn place_to_follow(
        &self,
        Following { max_distance, remembers }: Following,
        was_following: bool,
        moment: &mut Moment<'_, impl Surroundings>,
    ) -> Option<Vec3> {
        let target = self.target(moment)?;
        let reach = max_distance + moment.world.extents();
        if max_distance != f32::MAX && moment.world.distance_squared(target) >= reach * reach {
            return None;
        }
        if remembers
            && was_following
            && !self.is_unobstructed(moment)
            && let Some(place) = self.seen_place(moment)
        {
            return Some(place);
        }
        let person = moment.world.person(target);
        if self.is_known(moment.settings.follow_memory, moment) {
            let height = person.map_or(0.0, |_| moment.world.spot(target, Some(BodyPart::Torso)).z);
            return moment.world.place(target).map(|place| place + Vec3::Z * height);
        }
        if remembers && let Some(place) = self.suspected_place(moment) {
            return Some(place);
        }
        if moment.world.is_mobile() {
            return None;
        }
        // Who cannot walk there, such as a turret, looks to where they noticed anything.
        /// For so many seconds they remember it.
        const MEMORY: f32 = 10.0;
        let noticed = person.and_then(|person| moment.world.noticed(person));
        let noticed = noticed.filter(|known| known.noticed_at.elapsed(moment.clock) < MEMORY);
        noticed.map(|known| known.noticed_place).or_else(|| self.hint_place(moment))
    }

    /// Goes with a target that the fighter sees and wants to strike.
    pub(super) fn follow_for_strike(
        &mut self,
        following: Following,
        near: f32,
        moment: &mut Moment<'_, impl Surroundings>,
    ) {
        /// What a target within reach has.
        const NEAR: Rank = Rank::VeryHigh;

        self.flags.remove(AimFlags::ACTIVE);
        self.current_rank = self.rank;
        if self.is_unobstructed(moment) {
            self.follow_target(following, moment);
            let is_following = self.flags.contains(AimFlags::ACTIVE) && !self.flags.contains(AimFlags::INACTIVE);
            if is_following && moment.world.may_attack() {
                let reach = moment.world.extents() + near;
                let distance = self.target(moment).map_or(0.0, |target| moment.world.distance_squared(target));
                if distance < reach * reach {
                    self.current_rank = NEAR;
                }
            }
        }
        let settings = moment.settings;
        let interval = if self.current_rank != NEAR {
            settings.strike_interval
        } else if self.is_for_player(moment) {
            settings.player_strike_interval
        } else {
            settings.near_strike_interval
        };
        self.timer = Timer::start(interval, moment.clock);
    }

    fn is_for_player<W: Surroundings>(&self, moment: &Moment<'_, W>) -> bool {
        let person = match self.target {
            Some(target) => moment.world.person(target),
            None => moment.aimer.target,
        };
        person.is_some_and(|person| moment.world.is_player(person))
    }

    /// Goes to where the target aims or looks.
    pub(super) fn copy_aim(&mut self, moment: &mut Moment<'_, impl Surroundings>) {
        self.flags.remove(AimFlags::ACTIVE);
        let world = &*moment.world;
        let person = self.target(moment).and_then(|target| Some((world.person(target)?, world.place(target)?)));
        if let Some((person, place)) = person {
            self.place = world.looks_at(person).unwrap_or_else(|| {
                let eyes = place + Vec3::Z * world.eye_level(person);
                angles::forward(world.direction(person)) * moment.settings.copy_distance + eyes
            });
            self.flags.insert(AimFlags::ACTIVE);
        }
        self.timer = Timer::start(moment.settings.copy_interval, moment.clock);
    }

    /// Keeps a fighter from aiming. With [`AimFlags::NO_ATTACKS`] they also may not attack until it [ends](Self::end).
    /// The flags are those that only count here.
    pub fn disable(flags: AimFlags, rank: Rank, world: &mut impl Surroundings) -> Self {
        let flags = flags | AimFlags::ACTIVE | AimFlags::NO_AIMING;
        let aim = Self { flags, ..Self::new(super::Manner::Disable, rank) };
        if flags.contains(AimFlags::NO_ATTACKS) {
            world.allow_attacks(false);
        }
        aim
    }

    /// Lets an attack that goes on come to its end.
    pub(super) fn update_disabled(&mut self, moment: &mut Moment<'_, impl Surroundings>) {
        self.timer = Timer::start(0.0, moment.clock);
        if self.flags.contains(AimFlags::NOT_WHILE_ATTACKING) {
            self.current_rank = if moment.world.is_attacking() { Rank::None } else { self.rank };
            self.end(moment.world);
        }
    }

    /// Lets go of what it kept the fighter from. Call it when the aim is taken away from them.
    pub fn end(&mut self, world: &mut impl Surroundings) {
        if matches!(self.manner, super::Manner::Disable) && self.flags.contains(AimFlags::NO_ATTACKS) {
            self.flags.remove(AimFlags::NO_ATTACKS);
            world.allow_attacks(true);
        }
    }
}
