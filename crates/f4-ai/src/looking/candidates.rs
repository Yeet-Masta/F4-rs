//! Who is worth looking at for somebody who has nothing better to do.

use std::f32::consts::{PI, TAU};

use f4_core::{formulas::BodySize, maths::heading, settings::settings};
use glam::Vec3;

settings! {
    /// How far away somebody can be to be looked at, in game units.
    pub struct HeadTracking {
        /// For most.
        distance: f32 = Game("fAIMaxHeadTrackDistance", 400.0),
        /// For dogs.
        distance_of_dogs: f32 = Game("fAIMaxHeadTrackDistanceFar", 3000.0),
        /// For very large creatures.
        distance_of_giants: f32 = Game("fAIMaxLargeCreatureHeadTrackDistance", 12000.0),
        /// For those who walk.
        distance_while_moving: f32 = Game("fAIMaxHeadTrackDistanceWhileMoving", 250.0),
        /// How far from the player people turn their heads at all. For very large creatures it is the distance for them.
        distance_from_player: f32 = Game("fAIMaxHeadTrackDistanceFromPC", 2000.0),
        /// The distance at which somebody is worth 1.
        best_distance: f32 = Game("fAIBestHeadTrackDistance", 500.0),
        /// Factor for whom they fight or follow anyway.
        for_own_target: f32 = Game("fAIActorPackTargetHeadTrackMod", 2.0),
    }
}

/// Somebody who looks around.
#[derive(Clone, Copy, Debug)]
pub struct Observer {
    /// Where they are.
    pub position: Vec3,
    /// Where they face, as an angle from north.
    pub heading: f32,
    /// How large their race is.
    pub size: BodySize,
    /// Whether they are a dog.
    pub is_dog: bool,
    /// Whether they are the player.
    pub is_player: bool,
    /// Whether they walk.
    pub is_moving: bool,
    /// Whether they sit or sleep.
    pub rests: bool,
    /// Whether they are in a scene in which the player talks.
    pub talks_with_player: bool,
    /// How far they are from the player, if they have a body in the physics. Negative if it is not known.
    pub from_player: Option<f32>,
}

/// Somebody or something that could be looked at.
#[derive(Clone, Copy, Debug)]
pub struct Candidate {
    /// Where it is.
    pub position: Vec3,
    /// The square of the distance from the observer, without what the two are wide.
    pub distance_squared: f32,
    /// Whether it is enabled and has a model.
    pub is_visible: bool,
    /// Whether the observer uses it at the moment, such as a chair.
    pub is_used: bool,
    /// Whether the observer looks at it now.
    pub is_target: bool,
    /// Whether it is what the observer's eyes and head [went to last](super::Attention::followed).
    pub is_followed: bool,
    /// What is known if it is an actor.
    pub actor: Option<Person>,
}

/// What matters about an actor who could be looked at.
#[derive(Clone, Copy, Debug)]
pub struct Person {
    /// Whether they are the player.
    pub is_player: bool,
    /// Whether they sit or sleep.
    pub rests: bool,
    /// What the observer sees of them. Without it, it is not asked for.
    pub sight: Option<Sight>,
}

/// How well an observer sees somebody.
#[derive(Clone, Copy, Debug)]
pub struct Sight {
    /// Whether they are in the field of view and nothing is in between.
    pub in_view: bool,
    /// Whether nothing is in between.
    pub unobstructed: bool,
    /// Whether the observer has noticed them: the level of detection is above 0.
    pub is_detected: bool,
}

/// How much somebody is worth looking at.
#[derive(Clone, Copy, Debug)]
pub struct Interest {
    /// How far away they are.
    pub distance: f32,
    /// Whether it is an actor.
    pub is_actor: bool,
    /// Whether the observer sees them. Things are always seen.
    pub in_view: bool,
    /// Whether they are dead.
    pub is_dead: bool,
    /// Whether the observer fights them, or their package is about them.
    pub is_own_target: bool,
}

impl HeadTracking {
    /// How far away something can be for somebody who stands still.
    pub fn reach(&self, size: BodySize, is_dog: bool) -> f32 {
        if is_dog {
            self.distance_of_dogs
        } else if size == BodySize::VeryLarge {
            self.distance_of_giants
        } else {
            self.distance
        }
    }

    /// Whether `observer` can turn the head to `candidate`. They must not be the same.
    pub fn can_look_at(&self, observer: &Observer, candidate: &Candidate) -> bool {
        !self.is_too_far_from_player(observer)
            && candidate.is_visible
            && !candidate.is_used
            && self.is_in_reach(observer, candidate)
            && candidate.actor.is_none_or(|person| sees(observer, candidate, person))
    }

    /// Nobody would notice heads that turn far away from the player.
    fn is_too_far_from_player(&self, observer: &Observer) -> bool {
        let is_giant = observer.size == BodySize::VeryLarge;
        let farthest = if is_giant { self.distance_of_giants } else { self.distance_from_player };
        !observer.is_player && observer.from_player.is_some_and(|distance| distance < 0.0 || distance > farthest)
    }

    fn is_in_reach(&self, observer: &Observer, candidate: &Candidate) -> bool {
        const CLOSE: f32 = 100.0;

        let (degrees, reach) = if observer.is_moving {
            (90.0f32, self.distance_while_moving)
        } else {
            let degrees = if keeps_looking(observer, candidate) { 180.0 } else { 120.0 };
            (degrees, self.reach(observer.size, observer.is_dog))
        };
        let is_player = candidate.actor.is_some_and(|person| person.is_player);
        let is_too_close = candidate.distance_squared < CLOSE * CLOSE && !is_player && !candidate.is_followed;
        if candidate.distance_squared > reach * reach || is_too_close {
            return false;
        }
        let Some(heading) = heading(candidate.position - observer.position) else { return false };
        let turn = heading - observer.heading;
        let turn = if turn > PI { turn - TAU } else { turn };
        let turn = if turn < -PI { turn + TAU } else { turn };
        turn.abs() <= degrees.to_radians()
    }

    /// How much something is worth looking at. What is nearest is worth most, and what is far away less than nothing.
    /// Things count twice, as only those that were made to be looked at are candidates.
    pub fn worth(&self, observer_moves: bool, interest: Interest) -> f32 {
        /// From here on it is worth nothing.
        const FAR: f32 = 1000.0;

        let mut worth = (FAR - interest.distance) / (FAR - self.best_distance);
        if !interest.in_view || observer_moves {
            worth *= 0.5;
        }
        if interest.is_dead {
            worth *= 0.5;
        }
        if interest.is_own_target && interest.is_actor {
            worth *= self.for_own_target;
        }
        if !interest.is_actor {
            worth *= 2.0;
        }
        worth
    }
}

/// Whether the observer looks at the candidate already, or is in a scene, and so turns the head farther.
fn keeps_looking(observer: &Observer, candidate: &Candidate) -> bool {
    observer.talks_with_player || candidate.is_target
}

fn sees(observer: &Observer, candidate: &Candidate, person: Person) -> bool {
    let both_rest = observer.rests && person.rests;
    if both_rest && !observer.is_player && !person.is_player {
        return false;
    }
    person.sight.is_none_or(|sight| {
        let is_hidden = person.is_player && keeps_looking(observer, candidate) && !sight.unobstructed;
        (observer.is_player || sight.is_detected) && !is_hidden && (!observer.is_moving || sight.in_view)
    })
}

/// The one that is most worth looking at. Of several that are worth the same, it is the first.
///
/// The player comes first, then the other actors who are near, and then things. Their [worth](HeadTracking::worth) has
/// to be known.
pub fn best_target<K>(candidates: impl IntoIterator<Item = (K, f32)>) -> Option<K> {
    /// What is this far from worth anything is not looked at.
    const LEAST: f32 = -1.0;

    let best = candidates.into_iter().fold(
        (None, LEAST),
        |(best, most), (key, worth)| {
            if worth > most { (Some(key), worth) } else { (best, most) }
        },
    );
    best.0
}

#[cfg(test)]
mod tests {
    use super::*;

    const OBSERVER: Observer = Observer {
        position: Vec3::ZERO,
        heading: 0.0,
        size: BodySize::Medium,
        is_dog: false,
        is_player: false,
        is_moving: false,
        rests: false,
        talks_with_player: false,
        from_player: None,
    };

    fn at(position: Vec3) -> Candidate {
        Candidate {
            position,
            distance_squared: position.length_squared(),
            is_visible: true,
            is_used: false,
            is_target: false,
            is_followed: false,
            actor: None,
        }
    }

    #[test]
    fn heads_turn_only_so_far() {
        let settings = HeadTracking::default();
        let behind = at(Vec3::new(10.0, -200.0, 0.0));
        assert!(settings.can_look_at(&OBSERVER, &at(Vec3::X * 200.0)));
        assert!(!settings.can_look_at(&OBSERVER, &behind));
        assert!(settings.can_look_at(&OBSERVER, &Candidate { is_target: true, ..behind }));
        assert!(!settings.can_look_at(&OBSERVER, &at(Vec3::X * 401.0)));
        assert!(!settings.can_look_at(&OBSERVER, &at(Vec3::X * 99.0)), "too close");
        assert!(!settings.can_look_at(&Observer { is_moving: true, ..OBSERVER }, &at(Vec3::Y * 300.0)));
    }

    #[test]
    fn who_is_near_and_in_view_is_worth_most() {
        let settings = HeadTracking::default();
        let person = Interest { distance: 500.0, is_actor: true, in_view: true, is_dead: false, is_own_target: false };
        assert_eq!(settings.worth(false, person), 1.0);
        assert_eq!(settings.worth(true, person), 0.5);
        assert_eq!(settings.worth(false, Interest { is_dead: true, ..person }), 0.5);
        assert_eq!(settings.worth(false, Interest { is_own_target: true, ..person }), 2.0);
        assert_eq!(settings.worth(false, Interest { is_actor: false, ..person }), 2.0);
        assert_eq!(best_target([("a", 1.0), ("b", 2.0), ("c", 2.0)]), Some("b"));
        assert_eq!(best_target([("far", -1.0)]), None);
    }
}
