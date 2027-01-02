//! People guard something for [`Guard`](super::steps::Step::Guard): they stand where they can warn others, warn who comes
//! too close, and attack who does not leave.

use std::f32::consts::PI;

use f4_core::{maths::raw_heading, settings};
use f4_forms::package::PlaceChoice;
use f4_world::ReferenceKey;
use glam::Vec3;

use super::deeds::{Deed, Post, PostGoal, Remark};
use crate::packages::made::GuardDuty;

settings! {
    /// How guards treat others.
    pub struct Strictness {
        /// How many seconds are between two warnings. This long a guard also remembers who left.
        pause: f32 = Game("fWarningTimer", 5.0),
        /// How many seconds a guard takes for a warning itself.
        warning_time: f32 = Game("fWarningWarnTimer", 1.0),
        /// How many degrees a guard may look past somebody whom they warn.
        tolerance: f32 = Game("fAIUseWeaponToleranceDegrees", 20.0),
        /// Who is farther away than that, in game units, is approached after a warning.
        far: f32 = Game("fGuardWarnStartApproachDistance", 950.0),
        /// How near a guard comes to them, in game units.
        near: f32 = Game("fGuardWarnApproachDistance", 450.0),
    }
}

/// A guard, with what they do that has an answer.
pub trait Sentinel {
    /// Does something.
    fn act(&mut self, deed: Deed);

    /// Whether they notice somebody, asked with [`Priority::Normal`](crate::detection::Priority::Normal).
    fn notices(&mut self, person: ReferenceKey) -> bool;

    /// Begins to fight somebody. Returns whether they do. They are angry at the player from then on, if it is the player.
    fn attacks(&mut self, person: ReferenceKey) -> bool;

    /// Flees from somebody whom they should attack.
    fn flees(&mut self, person: ReferenceKey);
}

/// What a guard is like in a frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Guardian {
    /// Who it is.
    pub person: ReferenceKey,
    /// Where they are.
    pub position: Vec3,
    /// The direction in which they look, as an angle from north in radians.
    pub heading: f32,
    /// How many seconds the frame took.
    pub seconds: f32,
    /// Whether they want to move.
    pub is_moving: bool,
    /// Whether they can move at all.
    pub can_move: bool,
    /// Whether they are on a way, or come to a halt.
    pub is_on_way: bool,
    /// Whether they say something.
    pub is_speaking: bool,
    /// Whether their weapon is out, or about to be.
    pub is_armed: bool,
    /// Whether their package wants the weapon out all the time.
    pub stays_armed: bool,
    /// Whether they would neither attack anybody nor stand their ground. These flee.
    pub is_timid: bool,
    /// Whether the package that they do now is the one that guards, and not something that they do first.
    pub is_own_package: bool,
    /// How they warn others.
    pub manner: Manner,
}

/// What matters when a guard warns somebody.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Manner {
    /// Whether they are free to play an animation.
    pub can_gesture: bool,
    /// Whether the player is being greeted, so that nobody else speaks.
    pub is_player_greeted: bool,
    /// Whether they never go to those who only come near.
    pub stays_put: bool,
    /// Whether their package has them warn others from somewhere else than where they are.
    pub has_warning_place: bool,
}

/// Somebody whom a guard warns.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Intruder {
    /// Who it is.
    pub person: ReferenceKey,
    /// Where they are.
    pub position: Vec3,
    /// Whether they can do nothing: dead or dying, unconscious, lying or paralyzed.
    pub is_helpless: bool,
    /// Whether they want to move.
    pub is_moving: bool,
    /// Whether they are where guards only warn.
    pub is_in_warned_area: bool,
    /// Whether they are where guards attack who does not leave.
    pub is_in_guarded_area: bool,
    /// Whether they are where guards attack at once.
    pub is_in_attacked_area: bool,
}

/// What a package says about where to guard something.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Whereabouts {
    /// How far the place from where to warn others reaches, if there is one.
    pub warning_radius: Option<f32>,
    /// The place of the package, and how far it reaches.
    pub place: Option<(PlaceChoice, f32)>,
    /// What is [at that place](crate::packages::places::Finder::reference_at), for those that are a reference.
    pub at_place: Option<ReferenceKey>,
    /// What was chosen for the place, if it is an object or a kind of them.
    pub chosen: Option<ReferenceKey>,
    /// What they guard.
    pub target: Option<ReferenceKey>,
    /// How far around the target is near enough, if the package says it.
    pub target_radius: Option<f32>,
}

/// What a guard was told.
#[derive(Clone, Copy, Debug)]
pub struct Orders<'a> {
    /// Where they stand. Nothing if there is no such place.
    pub post: Option<Post>,
    /// How often they warn somebody, if the package says it.
    pub most_warnings: Option<i32>,
    /// How strict all guards are.
    pub strictness: &'a Strictness,
}

/// Without any radius, guards stand so near to what they guard, in game units.
const USUAL_RADIUS: f32 = 30.0;

impl Whereabouts {
    /// How far the place reaches where they guard something.
    fn radius(&self) -> f32 {
        let of_place = || self.place.map(|(_, radius)| radius).or(self.target_radius);
        self.warning_radius.or_else(of_place).unwrap_or(USUAL_RADIUS)
    }

    /// Whether somebody is where they guard something, and how far that reaches.
    ///
    /// They are `at_warning_place` or `at_place` if they are in these, and so far from the target, squared.
    pub fn is_at_post(&self, at_warning_place: bool, at_place: bool, distance_squared: f32) -> (bool, f32) {
        let radius = self.radius();
        let is_there = if self.warning_radius.is_some() {
            at_warning_place
        } else if self.place.is_some() {
            at_place
        } else {
            distance_squared < radius * radius
        };
        (is_there, radius)
    }

    /// Where somebody stands who guards this.
    ///
    /// `interrupts` says that they do it first, and go on with their package later. What was chosen is for their package, so
    /// that it does not count then.
    pub fn post(&self, person: ReferenceKey, interrupts: bool) -> Option<Post> {
        /// They go this far into the radius, but never closer than the other one.
        const PART: f32 = 0.5;
        const LEAST: f32 = 15.0;

        let goal = if self.warning_radius.is_some() {
            PostGoal::WarningPlace
        } else {
            let reference = match self.place.map(|(place, _)| place) {
                Some(PlaceChoice::Start) => None,
                Some(PlaceChoice::Here) => Some(Some(person)),
                Some(PlaceChoice::Linked(_)) => Some(self.at_place),
                Some(_) => Some(self.at_place.or(self.chosen.filter(|_| !interrupts))),
                None => Some(None),
            };
            match reference {
                None => PostGoal::Start,
                Some(reference) => PostGoal::Reference(reference.or(self.target)?),
            }
        };
        Some(Post { goal, radius: (self.radius() * PART).max(LEAST) })
    }
}

impl GuardDuty {
    /// Goes to where they guard something, and waits there. Who cannot move begins where they are.
    pub fn take_post(&mut self, post: Option<Post>, can_move: bool, guard: &mut impl Sentinel) {
        if can_move {
            let Some(post) = post else { return };
            guard.act(Deed::TakePost(post));
        }
        self.is_waiting = true;
    }

    /// Watches the one whom they warn for a frame, if they [wait](Self::is_waiting). Returns whether they go on with it. If
    /// not, this was something that they did first.
    pub fn watch(
        &mut self,
        guardian: &Guardian,
        intruder: Option<&Intruder>,
        orders: &Orders<'_>,
        guard: &mut impl Sentinel,
    ) -> bool {
        /// So often a guard warns somebody, if the package does not say it.
        const WARNINGS: i32 = 3;

        let strictness = orders.strictness;

        if self.is_gesturing {
            self.since_warning += guardian.seconds;
            if self.since_warning >= strictness.warning_time {
                self.warnings += 1;
                self.since_warning = 0.0;
                self.is_gesturing = false;
            }
        }
        let person = intruder.map(|intruder| intruder.person);
        if !guardian.is_moving {
            guard.act(person.map_or(Deed::StopLooking, Deed::LookAt));
        }
        if guardian.is_speaking && !guardian.can_move {
            guard.act(Deed::KeepTalking(person));
        }
        let Some(intruder) = intruder.filter(|intruder| !intruder.is_helpless) else {
            if self.interrupts {
                guard.act(Deed::EndInterruption);
            } else {
                (self.warned, self.is_gesturing, self.is_waiting) = (None, false, false);
                self.take_post(orders.post, guardian.can_move, guard);
                self.begin_anew(strictness);
            }
            return !self.interrupts;
        };
        let attacks_at_once = intruder.is_in_attacked_area;
        if !attacks_at_once && !intruder.is_in_guarded_area && !intruder.is_in_warned_area {
            if !guardian.stays_armed {
                guard.act(Deed::LowerWeapon);
            }
            guard.act(Deed::StopLooking);
            if self.interrupts {
                guard.act(Deed::EndInterruption);
            } else {
                (self.is_waiting, self.warnings, self.since_warning) = (true, 0, 0.0);
            }
            return !self.interrupts;
        }
        guard.act(Deed::StayAlert(true));
        if !guardian.is_armed {
            guard.act(Deed::DrawWeapon);
        }
        if (guardian.is_speaking || self.is_gesturing) && !attacks_at_once {
            return true;
        }
        let warns = self.since_warning >= strictness.pause && !attacks_at_once && guard.notices(intruder.person);
        let attacks = attacks_at_once || self.warnings > orders.most_warnings.unwrap_or(WARNINGS);
        self.since_warning += guardian.seconds;
        if warns && (faces(guardian, intruder, strictness) || self.since_warning >= strictness.pause * 2.0) {
            warn(guardian, intruder, strictness, guard);
            if intruder.is_in_warned_area {
                // Warnings there never count.
                self.since_warning = -strictness.warning_time;
            } else {
                (self.since_warning, self.is_gesturing) = (0.0, true);
            }
            guard.act(Deed::AimAt(intruder.person));
        }
        if attacks {
            guard.act(Deed::Notice(intruder.person));
            let begins = if guardian.is_timid {
                guard.flees(intruder.person);
                true
            } else {
                guard.attacks(intruder.person)
            };
            if begins && guardian.is_own_package {
                self.is_waiting = false;
            }
        } else if guardian.is_moving && intruder.is_moving {
            guard.act(Deed::Approach(intruder.person, strictness.near));
        }
        true
    }

    /// Nobody was warned yet, and the next one is warned almost at once.
    fn begin_anew(&mut self, strictness: &Strictness) {
        const LITTLE: f32 = 0.1;

        (self.warnings, self.since_warning) = (0, strictness.pause - LITTLE);
    }
}

/// Whether a guard stands still, and looks at somebody.
///
/// The angles are not brought to the same turn first, as in the original: just beside north, who looks at somebody may seem
/// not to.
fn faces(guardian: &Guardian, intruder: &Intruder, strictness: &Strictness) -> bool {
    if guardian.is_on_way {
        return false;
    }
    let way = intruder.position - guardian.position;
    // Who is right above or below is nowhere, which the original says with the largest number.
    let heading = raw_heading(way).unwrap_or(f32::MAX);
    strictness.tolerance * (PI / 180.0) > (heading - guardian.heading).abs()
}

/// Warns somebody, and goes to them if they are far away.
fn warn(guardian: &Guardian, intruder: &Intruder, strictness: &Strictness, guard: &mut impl Sentinel) {
    let manner = guardian.manner;
    if manner.can_gesture {
        guard.act(Deed::Gesture);
    }
    if manner.is_player_greeted {
        return;
    }
    guard.act(Deed::Say(Remark::Trespass, intruder.person));
    let is_far = guardian.position.distance(intruder.position) > strictness.far;
    if is_far && !manner.stays_put && !manner.has_warning_place {
        guard.act(Deed::Approach(intruder.person, strictness.near));
    }
}

/// What a guard does besides watching somebody.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Round {
    /// Whether the game looks at them closely enough for all of it. If not, they only keep to their post.
    pub is_close: bool,
    /// What they guard: the target of the package, or whoever has it.
    pub thing: ReferenceKey,
    /// What they knew as their target until now.
    pub target: Option<ReferenceKey>,
    /// Whether they use furniture.
    pub uses_furniture: bool,
    /// Whether what guards is something that they do first.
    pub interrupts: bool,
    /// Whether they are where they guard something, and how far that reaches.
    pub at_post: (bool, f32),
    /// Whether they arrived, or never set out.
    pub has_arrived: bool,
    /// Whether they found no way.
    pub is_lost: bool,
    /// How many seconds ago they noticed the one whom they warn. Nothing if they do not know them.
    pub unnoticed: Option<f32>,
}

impl GuardDuty {
    /// Guards something for a frame. `found` is somebody new to warn, and `intruder` is asked for who that is now, or was
    /// before.
    pub fn guard(
        &mut self,
        round: &Round,
        guardian: &Guardian,
        found: Option<ReferenceKey>,
        intruder: impl FnOnce(ReferenceKey) -> Option<Intruder>,
        orders: &Orders<'_>,
        guard: &mut impl Sentinel,
    ) {
        if round.is_close {
            guard.act(Deed::StayAlert(false));
        }
        if round.target != Some(round.thing) {
            guard.act(Deed::TakeTarget(round.thing));
            guard.act(Deed::GuardThing(round.thing));
        }
        if round.uses_furniture && !round.interrupts {
            self.is_waiting = false;
            guard.act(Deed::GetUp);
            return;
        }
        self.warned = found.or(self.warned);
        if guardian.can_move {
            let (is_there, radius) = round.at_post;
            let has_to_go = (round.has_arrived && !is_there) || round.is_lost;
            if has_to_go && (self.is_waiting || !round.is_close) {
                self.take_post(orders.post, true, guard);
            }
            if round.is_close {
                guard.act(Deed::Hurry { near: radius, far: radius * 2.0 });
            }
        }
        let intruder = self.warned.and_then(intruder);
        if round.is_close {
            if self.is_waiting {
                if !self.watch(guardian, intruder.as_ref(), orders, guard) {
                    return;
                }
            } else {
                self.take_post(orders.post, guardian.can_move, guard);
                self.begin_anew(orders.strictness);
            }
        }
        let was_noticed = round.unnoticed.is_none_or(|seconds| seconds <= orders.strictness.pause);
        if round.interrupts && !(intruder.is_some() && was_noticed) {
            guard.act(Deed::EndInterruption);
        }
    }
}
