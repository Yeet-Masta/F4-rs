//! Using an object near the player, step by step.

use f4_forms::{Any, Link};
use f4_world::ReferenceKey;

use super::{
    super::space_of, Activation, Awaited, AwaitedEvent, Deed, Facing, Habits, Handler, Thing, Walk, available,
    ends_in_armor, furniture::Step, has_to_leave_armor, is_actor, is_furniture,
};
use crate::packages::tree::live::Posture;
use crate::packages::{
    choose::Closeness,
    places::{Area, Presence},
    rules::flags::Flags,
    tree::Outcome,
};

/// How far somebody is on their way.
#[derive(Clone, Copy, Debug)]
struct Progress {
    /// Whether they are there.
    is_at_target: bool,
    /// Whether they could not get there.
    has_failed: bool,
    /// Whether they have no way, or have come to its end.
    needs_way: bool,
    /// Whether they still move.
    is_walking: bool,
}

impl<W: Clone + PartialEq> Activation<W> {
    /// Goes on for a frame for somebody who is near the player.
    pub(super) fn go_on_near(
        &mut self,
        object: Link<Any>,
        habits: &Habits,
        seconds: f32,
        person: &mut impl Handler<Way = W>,
    ) -> Outcome {
        if self.remaining <= 0 {
            return Outcome::Succeeded;
        }
        let Some(known @ (target, presence, thing)) = self.target(person) else { return Outcome::Failed };
        let ends_in_armor = ends_in_armor(Some((target, thing)), person);
        let is_dead = presence.base == Some(object) && thing.is_dead;
        if thing.is_deleted || thing.is_disabled && !ends_in_armor || is_dead {
            return Outcome::Failed;
        }
        if ends_in_armor || has_to_leave_armor(target, person) {
            if person.has_room_to_leave_armor() {
                person.act(Deed::LeaveArmor);
                if ends_in_armor {
                    self.remaining = 0;
                }
            } else {
                person.act(Deed::MakeRoomToLeaveArmor);
            }
            return Outcome::Continues;
        }
        if is_actor(&presence) && person.can_mount(target) {
            person.act(Deed::Mount(target));
            return Outcome::Continues;
        }
        self.go_and_use(known, object, habits, seconds, person)
    }

    fn go_and_use(
        &mut self,
        known: (ReferenceKey, Presence, Thing),
        object: Link<Any>,
        habits: &Habits,
        seconds: f32,
        person: &mut impl Handler<Way = W>,
    ) -> Outcome {
        let (target, presence, thing) = known;
        person.take_late_way();
        let seat = person.occupied_furniture();
        let is_wrong = |seat| seat != target || !self.goal.is(seat, person);
        if person.closeness() != Some(Closeness::High) && person.rest() != Posture::Up && seat.is_some_and(is_wrong) {
            person.stand_up();
            return Outcome::Continues;
        }
        person.set_target(Some(target));
        // How near is near enough does not change in this frame, also if they choose another area.
        let radius = self.area.map_or(0.0, |area| area.radius(person));
        let mut is_at_target = false;
        if is_furniture(&presence)
            && self.approach((target, &presence, &thing), habits, &mut is_at_target, person) == Step::Wait
        {
            return Outcome::Continues;
        }

        let progress = self.progress(is_at_target, seat, person);
        if progress.is_at_target || progress.has_failed {
            let is_awake_player = target == person.player() && !progress.has_failed;
            if is_awake_player && !person.can_greet_player() {
                return Outcome::Continues;
            }
            return if progress.has_failed || progress.is_walking {
                self.use_on_the_way((target, &presence, &thing), object, progress, habits, person)
            } else if is_furniture(&presence) {
                self.get_into(target, seat, person)
            } else if is_actor(&presence) {
                self.use_actor(target, object, habits, person)
            } else {
                self.use_thing((target, &presence, &thing), object, habits, seconds, person)
            };
        }
        if self.follow((target, &presence, &thing), object, progress, radius, habits, person) == Step::Wait {
            return Outcome::Continues;
        }
        let manner = person.manner().flags;
        if person.is_in_combat() {
            person.act(Deed::Run);
        } else if manner.contains(Flags::HAS_SPEED) {
            person.act(Deed::TakeSpeed);
        } else if person.is_forced_to_run() {
            person.act(Deed::Run);
        }
        Outcome::Continues
    }

    /// Finds out how far they are. If they have another way now, theirs does not count any more.
    fn progress(&mut self, is_at_target: bool, seat: Option<ReferenceKey>, person: &impl Handler<Way = W>) -> Progress {
        let is_walking = person.is_walking();
        if is_at_target && seat.is_some_and(|seat| self.goal.is(seat, person)) {
            return Progress { is_at_target, has_failed: false, needs_way: true, is_walking: false };
        }
        let way = person.way();
        let is_theirs = way.is_some() && way == self.way || way.is_some_and(|way| person.is_landing(&way));
        if !is_theirs {
            self.way = None;
            return Progress { is_at_target: false, has_failed: false, needs_way: true, is_walking };
        }
        let (has_failed, needs_way) = (person.has_way_failed(), person.has_arrived());
        Progress { is_at_target: needs_way && !has_failed, has_failed, needs_way, is_walking }
    }

    /// Looks for a way, if there is none or the object has moved.
    fn follow(
        &mut self,
        known: (ReferenceKey, &Presence, &Thing),
        object: Link<Any>,
        progress: Progress,
        radius: f32,
        habits: &Habits,
        person: &mut impl Handler<Way = W>,
    ) -> Step {
        /// Which part of the radius something may move before they look for another way.
        const MOVED: f32 = 0.75;

        let (target, presence, thing) = known;
        let moved = person.last_seen().map_or(0.0, |last| last.distance(presence.position));
        if progress.needs_way || moved > habits.reach.moved.min(radius * MOVED) {
            let walk = if is_furniture(presence) {
                self.follow_furniture(known, habits, person)
            } else {
                Some(self.walk_to_object((target, presence, thing), object, radius, habits, person))
            };
            let Some(walk) = walk else { return Step::Wait };
            let (way, is_sought) = person.go(&walk, None);
            self.way = Some(way);
            if !is_sought {
                return Step::Wait;
            }
            person.act(Deed::Remember(presence.position));
            if progress.needs_way {
                return Step::Wait;
            }
        }
        if is_furniture(presence) && !self.has_checked_approach {
            return self.check_approach(habits, person);
        }
        Step::GoOn
    }

    /// The way to an object that is no furniture.
    fn walk_to_object(
        &self,
        (target, presence, thing): (ReferenceKey, &Presence, &Thing),
        object: Link<Any>,
        radius: f32,
        habits: &Habits,
        person: &impl Handler<Way = W>,
    ) -> Walk {
        let fetches = self.fetches((target, presence, thing), object, person);
        let walk = Walk {
            position: presence.position,
            space: presence.space,
            is_on_mesh: true,
            radius,
            stops_at_edge: fetches,
            facing: Some(Facing::At(presence.position)),
            may_end_early: Some(false),
            may_warp: true,
            has_exact_height: false,
            keeps_speed: false,
        };
        if !is_actor(presence) || person.rest_of(target) != Posture::Sitting {
            return walk;
        }
        if person.place_in_furniture().is_none() {
            return Walk { is_on_mesh: false, facing: None, may_end_early: None, ..walk };
        }
        let way_in = person.way_in();
        let tolerance = Some(habits.nearness.furniture_angle.to_radians());
        Walk {
            position: way_in.position,
            is_on_mesh: false,
            radius: habits.nearness.marker,
            facing: Some(Facing::Heading { heading: way_in.heading, tolerance }),
            ..walk
        }
    }

    /// Whether the person takes the object into the mouth, as Dogmeat does with a single one.
    fn fetches(
        &self,
        (target, presence, thing): (ReferenceKey, &Presence, &Thing),
        object: Link<Any>,
        person: &impl Handler<Way = W>,
    ) -> bool {
        let fits = person.is_portable(object) || person.is_person(object) && thing.is_dead;
        fits && available(target, presence, object, person).min(self.remaining) == 1
            && person.fetches()
            && !thing.resists_fetching
    }

    /// Reaches for an object while they still walk, and takes it in the next frame. Or tries again to get there.
    fn use_on_the_way(
        &mut self,
        known: (ReferenceKey, &Presence, &Thing),
        object: Link<Any>,
        progress: Progress,
        habits: &Habits,
        person: &mut impl Handler<Way = W>,
    ) -> Outcome {
        let (target, presence, _) = known;
        if is_furniture(presence) {
            return Outcome::Continues;
        }
        if person.must_complete() {
            if progress.needs_way
                && let Some(area) = &mut self.area
                && let Some(position) = area.find_position(person)
            {
                let walk = Walk {
                    position,
                    space: space_of(area, person),
                    is_on_mesh: false,
                    radius: area.radius(person),
                    stops_at_edge: false,
                    facing: heading_at_end(area, person),
                    may_end_early: Some(true),
                    may_warp: true,
                    has_exact_height: false,
                    keeps_speed: false,
                };
                self.way = Some(person.go(&walk, self.way.clone()).0);
            }
            return Outcome::Continues;
        }
        if progress.has_failed {
            self.has_reached = false;
            person.act(Deed::LookAway);
            self.try_again(known, object, habits, person);
            return Outcome::Continues;
        }
        if !std::mem::replace(&mut self.has_reached, true) {
            person.play_use(target);
            person.act(Deed::LookAt(target));
            return Outcome::Continues;
        }
        let count = available(target, presence, object, person).min(self.remaining);
        let has_it = target == person.me() && self.goal.is_own(person);
        if !has_it {
            person.activate(target, Some(object), count);
        }
        self.remaining -= count;
        person.act(Deed::FinishAction);
        self.finish_one(habits, person)
    }

    /// Looks for a way to the object once more after they could not get there.
    fn try_again(
        &mut self,
        known: (ReferenceKey, &Presence, &Thing),
        object: Link<Any>,
        habits: &Habits,
        person: &mut impl Handler<Way = W>,
    ) {
        /// By how much somebody has to be nearer than their reach to take something into the mouth.
        const NEARER: f32 = 10.0;

        let Some(area) = self.area else { return };
        let fetches = self.fetches(known, object, person);
        let radius = area.radius(person);
        let (_, presence, _) = known;
        let walk = Walk {
            position: presence.position,
            space: presence.space,
            is_on_mesh: true,
            radius: if fetches { radius.min(habits.reach.distance - NEARER) } else { radius },
            stops_at_edge: fetches,
            facing: heading_at_end(&area, person),
            may_end_early: Some(true),
            may_warp: false,
            has_exact_height: false,
            keeps_speed: false,
        };
        self.way = Some(person.go(&walk, self.way.clone()).0);
    }

    /// Takes or uses something that is neither furniture nor somebody.
    fn use_thing(
        &mut self,
        known: (ReferenceKey, &Presence, &Thing),
        object: Link<Any>,
        habits: &Habits,
        seconds: f32,
        person: &mut impl Handler<Way = W>,
    ) -> Outcome {
        /// For how many seconds they pretend to do something if there is no animation.
        const PAUSE: f32 = 1.0;

        let (target, presence, _) = known;
        person.act(Deed::LookAt(target));
        if self.fetches(known, object, person) {
            if self.awaited.is_none() {
                let own_height = person.presence(person.me()).map_or(0.0, |me| me.position.z);
                person.act(Deed::ReachFor(presence.position.z - own_height));
                if person.play_use(target) {
                    self.awaited = Some(Awaited { event: AwaitedEvent::Fetched, person: person.me(), target });
                }
            }
            return Outcome::Continues;
        }
        if !std::mem::replace(&mut self.has_reached, true) {
            person.act(Deed::LookAt(target));
            self.seconds_left = PAUSE;
            if person.play_use(target) {
                return Outcome::Continues;
            }
        }
        if self.seconds_left > 0.0 {
            self.seconds_left -= seconds;
            return Outcome::Continues;
        }
        let count = available(target, presence, object, person).min(self.remaining);
        person.activate(target, Some(object), count);
        self.remaining -= count;
        person.act(Deed::FinishAction);
        self.finish_one(habits, person)
    }

    /// Gets into furniture that they have reached.
    fn get_into(
        &mut self,
        target: ReferenceKey,
        seat: Option<ReferenceKey>,
        person: &mut impl Handler<Way = W>,
    ) -> Outcome {
        match person.rest() {
            Posture::Up | Posture::WantsToSit | Posture::WaitsToSit | Posture::WantsToStand | Posture::WaitsToSleep => {
                if person.closeness() == Some(Closeness::High) {
                    person.act(Deed::Enter);
                    self.way = person.way();
                    return Outcome::Continues;
                }
                let chosen = person.place_in_furniture();
                let has_place =
                    person.furniture() == Some(target) && person.user_of_place(target, chosen) == Some(person.me());
                let place = if has_place { chosen } else { person.take_free_place(target) };
                person.act(Deed::BeUp);
                person.act(Deed::ChooseFurniture(target));
                person.set_target(Some(target));
                person.act(Deed::UseAtOnce { furniture: target, place });
                Outcome::Continues
            }
            Posture::Sitting | Posture::Sleeping if seat == Some(target) => {
                person.act(Deed::FinishAction);
                self.remaining -= 1;
                Outcome::Succeeded
            }
            Posture::Sitting | Posture::Sleeping => {
                person.act(Deed::ForgetFurniture);
                person.set_target(None);
                Outcome::Continues
            }
            Posture::WantsToSleep | Posture::WantsToWake => Outcome::Continues,
        }
    }

    /// Takes something from somebody, or talks to them.
    fn use_actor(
        &mut self,
        target: ReferenceKey,
        object: Link<Any>,
        habits: &Habits,
        person: &mut impl Handler<Way = W>,
    ) -> Outcome {
        let has_it = target == person.me() && self.goal.is_own(person);
        if !has_it {
            if person.is_entering_furniture(target) {
                person.act(Deed::LetStandUp(target));
                return Outcome::Continues;
            }
            if !person.activate(target, Some(object), self.remaining) {
                return Outcome::Continues;
            }
        }
        // It counts as one, however many they took, as in the original.
        self.remaining -= 1;
        person.act(Deed::FinishAction);
        self.finish_one(habits, person)
    }
}

/// The heading at the end of a way to an area, if it has one.
fn heading_at_end(area: &Area, person: &impl Handler) -> Option<Facing> {
    area.turns_at_end(person).then(|| Facing::Heading { heading: area.heading(person), tolerance: None })
}
