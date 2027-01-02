//! Bumping into each other, and making way.
//!
//! Who is only brushed puts up with it for some seconds. Then, or at once after a hard bump, they stop, may say
//! something, and [go](Hurt::evade) a few steps away from who it was.

use f4_core::{maths, settings::settings};
use f4_world::ActorKey;
use glam::Vec3;

use super::{Deed, Hurt, Others};

settings! {
    /// How somebody makes way.
    pub struct BumpRules {
        /// Who has gone less than this has not made way, in game units.
        least_distance: f32 = Game("fBumpReactionMinMoveDist", 50.0),
        /// How far they want to go.
        distance: f32 = Game("fBumpReactionIdealMoveDist", 150.0),
        /// How far they go at most.
        most_distance: f32 = Game("fBumpReactionMaxMoveDist", 500.0),
        /// For how many seconds they put up with somebody who pushes gently.
        patience: f32 = Game("fBumpReactionSmallDelayTime", 5.0),
        /// For how many seconds they stand there before they go on with what they did.
        wait: f32 = Game("fBumpReactionSmallWaitTimer", 5.0),
        /// To how many degrees they turn to who bumped into them.
        facing: f32 = Game("fHeadingMarkerAngleTolerance", 5.0),
    }
}

/// How somebody was bumped into.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Bump {
    /// Gently.
    Small,
    /// Hard.
    Large,
}

/// What one has to know when somebody bumps into an actor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Meeting {
    /// Who it is.
    pub bumper: ActorKey,
    /// The clock of the AI, in seconds.
    pub now: f32,
    /// How fast the actor moves, in game units per second.
    pub speed: f32,
    /// Whether the actor is a ghost.
    pub is_ghost: bool,
    /// Whether the actor makes way for somebody already.
    pub makes_way: bool,
    /// Whether a quest that runs has something for the actor to say about it.
    pub has_complaint: bool,
}

/// A place to keep away from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sphere {
    /// Its middle.
    pub center: Vec3,
    /// How far one keeps away if one can, in game units.
    pub radius: f32,
    /// What a way costs more that goes through its middle nevertheless, as a part of the length of the way.
    pub cost: f32,
}

/// What one has to know while somebody makes way.
#[derive(Clone, Copy, Debug)]
pub struct Evading<'a> {
    /// The clock of the AI, in seconds.
    pub now: f32,
    /// Where the actor is.
    pub position: Vec3,
    /// How much room the actor needs.
    pub radius: f32,
    /// Where the one is who bumped into them, if there still is somebody.
    pub bumper: Option<Vec3>,
    /// Whether the way that they follow is the one from here. That is also so if there is neither.
    pub is_on_way: bool,
    /// Whether they are about to [choose something else to do](Deed::ChooseIdle), as after a hard bump.
    pub chooses_idle: bool,
    /// Whether they go somewhere.
    pub is_walking: bool,
    /// How far they have come on a way that was found.
    pub walked: Option<f32>,
    /// Whether they are in an animation that does not let them walk.
    pub is_held_by_idle: bool,
    /// Whether they can walk in another direction than they look.
    pub can_strafe: bool,
    /// Who else is near, without the player.
    pub crowd: &'a [Sphere],
    /// Where the player is, and how much room they need with what they ride on.
    pub player: Option<(Vec3, f32)>,
}

/// Where one can go.
pub trait Site {
    /// The nearest place at which the actor could stand, not more than 64 game units above or below.
    fn nearest(&self, place: Vec3) -> Option<Vec3>;

    /// The nearest place with room for somebody of this `radius`, not farther than `reach`, and outside of `avoided`.
    fn room(&self, place: Vec3, reach: f32, radius: f32, avoided: &[Sphere]) -> Option<Vec3>;
}

/// A way for somebody who makes room. They walk.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Way {
    /// Where it ends, or where they would want to go if they [flee](Self::flees).
    pub goal: Vec3,
    /// How far they go in any direction, as there is no good place.
    pub flees: Option<f32>,
    /// What it keeps away from: who bumped into them.
    pub avoids: Sphere,
}

/// What [`Hurt::evade`] does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Evasion {
    /// They begin to walk.
    Begins,
    /// They walk, or stand and wait.
    GoesOn,
    /// They are done.
    Ends,
}

impl BumpRules {
    /// The way to make room for somebody at `bumper`.
    fn way(&self, scene: &Evading<'_>, bumper: Vec3, site: &impl Site) -> Way {
        let is_far = |place: &Vec3| (*place - scene.position).length_squared() > self.least_distance.powi(2);
        let wanted = scene.position + maths::direction(scene.position - bumper) * self.distance;
        let found = site.nearest(wanted);

        let player =
            scene.player.map(|(center, radius)| Sphere { center, radius: radius + scene.radius, cost: radius });
        let avoided: Vec<_> = scene.crowd.iter().copied().chain(player).collect();
        let near = found.unwrap_or(wanted);
        let room = site.room(near, self.most_distance - self.distance, scene.radius, &avoided);
        Way {
            goal: room.filter(is_far).unwrap_or(near),
            flees: (!found.is_some_and(|place| is_far(&place))).then_some(self.distance),
            avoids: Sphere { center: bumper, radius: self.distance, cost: self.distance },
        }
    }
}

impl<O: Others> Hurt<'_, O> {
    /// Somebody touches them as they pass.
    pub fn be_brushed(&mut self, meeting: &Meeting) {
        let Some(close) = &mut self.wounds.close else { return };
        match (close.bump, close.pushed_since) {
            (None, _) => close.pushed_since = None,
            (Some(_), None) => close.pushed_since = Some(meeting.now),
            (Some(_), Some(since)) if meeting.now - since >= self.rules.bumps.patience => {
                self.be_bumped(meeting, Bump::Small, false);
            }
            (Some(_), Some(_)) => {}
        }
    }

    /// Lets them stop and make way for somebody, unless they do so already. Who is at a workbench says nothing, and ends
    /// first what they do there.
    pub fn be_bumped(&mut self, meeting: &Meeting, bump: Bump, is_at_workbench: bool) {
        /// Who is faster gets some more seconds to stop.
        const FAST: f32 = 5.0;

        if meeting.is_ghost || !self.body.thinks || meeting.makes_way {
            return;
        }
        if let Some(close) = &mut self.wounds.close {
            close.waits_since = (meeting.speed >= FAST).then_some(meeting.now + self.rules.bumps.wait);
        }
        self.others.act(Deed::Halt);
        self.others.act(Deed::MakeWay { bumper: meeting.bumper, interrupts: !is_at_workbench });
        if bump == Bump::Large {
            for deed in [Deed::Halt, Deed::ChooseIdle, Deed::PlayBumped] {
                self.others.act(deed);
            }
        }
        if !is_at_workbench && meeting.has_complaint {
            self.others.act(Deed::StopTalking);
            self.others.act(Deed::Complain(meeting.bumper));
        }
        self.others.act(Deed::IgnorePlayerDeed);
    }

    /// Goes on with making way for a frame.
    ///
    /// They look for a place on the other side of who bumped into them, or go anywhere if there is none. It ends when
    /// they have come far enough, or have stood for some seconds. Nothing happens for those at whom nobody looks
    /// closely.
    pub fn evade(&mut self, scene: &Evading<'_>, site: &impl Site) -> Evasion {
        let rules = &self.rules.bumps;
        let Some(close) = &mut self.wounds.close else { return Evasion::GoesOn };
        if let Some(bumper) = scene.bumper
            && !scene.is_on_way
            && (close.bump == Some(Bump::Small) || scene.chooses_idle)
        {
            close.pushed_since = None;
            self.others.act(Deed::Follow(rules.way(scene, bumper, site)));
            if scene.can_strafe {
                self.others.act(Deed::KeepLooking);
            }
            return Evasion::Begins;
        }

        let is_done = if scene.is_walking {
            let bumper = scene.bumper.filter(|_| scene.is_on_way);
            let is_far = bumper.is_some_and(|bumper| match scene.walked {
                Some(walked) => walked > rules.most_distance,
                None => (scene.position - bumper).length_squared() > rules.most_distance.powi(2),
            });
            if scene.is_held_by_idle {
                self.others.act(Deed::StopIdle);
            }
            is_far
        } else {
            // The clock only starts in this frame if it did not run yet.
            let waited = close.waits_since.map(|since| scene.now - since);
            close.waits_since.get_or_insert(scene.now);
            waited.is_some_and(|waited| waited >= rules.wait)
        };
        if !is_done {
            return Evasion::GoesOn;
        }
        for deed in [Deed::Halt, Deed::ForgetLookTarget, Deed::NextStep] {
            self.others.act(deed);
        }
        close.bump = None;
        close.waits_since = None;
        if let Some(place) = scene.bumper.filter(|_| !scene.can_strafe) {
            self.others.act(Deed::TurnTo { place, within: rules.facing.to_radians() });
        }
        Evasion::Ends
    }
}
