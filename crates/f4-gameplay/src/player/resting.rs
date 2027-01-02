//! Sleeping and waiting: whether the player may, and what begins and ends with it. How time goes by meanwhile is
//! [`Rest`]'s work, and what it means for everybody else is in [`passing`]. Getting onto a bed or a chair is in
//! [`sitting`].

pub mod passing;
pub mod sitting;

use f4_core::settings::settings;
use f4_world::calendar::Rest;

settings! {
    /// When the game saves by itself as the player gets up.
    pub struct SavesAfterRest {
        /// After sleeping.
        after_sleep: bool = Preferences("bSaveOnRest", true),
        /// After waiting.
        after_waiting: bool = Preferences("bSaveOnWait", true),
    }
}

/// What the player rests on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RestingPlace {
    /// What is known about it if it is furniture. Other things are as good as none.
    pub furniture: Option<Furniture>,
    /// Whether it is a frame of power armor, which one can enter while enemies are near.
    pub is_power_armor: bool,
}

/// Furniture that the player wants to rest on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Furniture {
    /// Whether it has the keyword that forbids it.
    pub forbids_rest: bool,
    /// Whether one can sit or sleep on it at all.
    pub is_for_rest: bool,
    /// Whether the player is on it.
    pub is_used_by_player: bool,
    /// Whether a place on it is free.
    pub has_room: bool,
    /// Who minds that the player uses it.
    pub claim: Claim,
}

/// Who minds that the player uses furniture.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Claim {
    /// Nobody: it belongs to nobody, or to the player too, or using it is no crime.
    #[default]
    Nobody,
    /// It belongs to somebody, at a location where only it matters whether the player cleared that.
    Location {
        /// Whether they did.
        is_cleared: bool,
    },
    /// It belongs to a faction, and stands at no location.
    Faction {
        /// Whether a member is near.
        is_near: bool,
    },
    /// It belongs to a person, and stands at no location.
    Person(Owner),
}

/// How the owner of furniture is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Owner {
    /// Too far away to know. That counts as if they lived.
    Away,
    /// Near, and alive.
    Alive,
    /// Near, and dead.
    Dead,
}

impl Claim {
    fn allows_rest(self) -> bool {
        match self {
            Self::Nobody | Self::Person(Owner::Dead) => true,
            Self::Location { is_cleared } => is_cleared,
            Self::Faction { is_near } => !is_near,
            Self::Person(Owner::Away | Owner::Alive) => false,
        }
    }
}

/// What the player is in the middle of.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Situation {
    /// Whether the cell forbids to wait.
    pub is_forbidden_here: bool,
    /// Whether they swim.
    pub is_swimming: bool,
    /// Whether a script forbids it, as while the player is being made.
    pub is_forbidden_by_script: bool,
    /// Whether they trespass.
    pub is_trespassing: bool,
    /// Whether somebody in this cell told them to leave.
    pub is_told_to_leave: bool,
    /// Whether they jump or fall. Leave it out where that does not matter.
    pub is_in_air: bool,
    /// Whether guards are after them.
    pub is_pursued: bool,
    /// Whether enemies are near.
    pub has_enemies_near: bool,
    /// Whether an effect takes health from them.
    pub loses_health: bool,
    /// Whether an effect gives them radiation.
    pub is_irradiated: bool,
    /// Whether they are unconscious, or in an animation with somebody else.
    pub is_busy: bool,
}

/// Why the player may not rest now.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Obstacle {
    /// The furniture is not for that. Nobody tells the player.
    Furniture,
    /// Not in this cell, not while they swim, and not if a script forbids it.
    Place,
    /// They trespass.
    Trespassing,
    /// They were told to leave.
    ToldToLeave,
    /// They are in the air.
    InAir,
    /// Guards are after them.
    Pursued,
    /// Enemies are near.
    Enemies,
    /// They lose health.
    LosingHealth,
    /// They get radiation.
    Radiation,
    /// They are busy.
    Busy,
    /// Somebody else is on the furniture. The player is told that in any case.
    InUse,
    /// The furniture belongs to somebody.
    Owned,
}

impl Obstacle {
    /// The setting with what the player is told. It depends on whether they want to rest on something.
    pub fn message(self, is_on_something: bool) -> Option<&'static str> {
        let (sleep, wait) = match self {
            Self::Furniture => return None,
            Self::Place => ("sNoSleepInCell", "sNoWaitInCell"),
            Self::Trespassing => ("sNoSleepTrespass", "sNoWaitTrespass"),
            Self::ToldToLeave => ("sNoSleepWarnToLeave", "sNoWaitWarnToLeave"),
            Self::InAir => ("sNoSleepInAir", "sNoWaitInAir"),
            Self::Pursued => ("sNoSleepWhileAlarm", "sNoWaitWhileAlarm"),
            Self::Enemies => ("sNoSleepHostileActorsNear", "sNoWaitHostileActorsNear"),
            Self::LosingHealth => ("sNoSleepTakingHealthDamage", "sNoWaitTakingHealthDamage"),
            Self::Radiation => ("sNoSleepTakingRadDamage", "sNoWaitTakingRadDamage"),
            Self::Busy => ("sNoSleepDefault", "sNoWaitDefault"),
            Self::InUse => ("sObjectInUse", "sObjectInUse"),
            Self::Owned => ("sNoSleepInOwnedBed", "sNoSleepInOwnedBed"),
        };
        Some(if is_on_something { sleep } else { wait })
    }

    /// Whether the player is told even by who only wants to know whether they may rest.
    pub fn is_always_told(self) -> bool {
        self == Self::InUse
    }
}

impl Situation {
    /// Says what keeps the player from resting, if anything does: the first of all reasons.
    pub fn obstacle(&self, place: Option<&RestingPlace>) -> Option<Obstacle> {
        let furniture = place.and_then(|place| place.furniture);
        let braves_enemies = place.is_some_and(|place| place.is_power_armor);
        let reasons = [
            (furniture.is_some_and(|furniture| furniture.forbids_rest), Obstacle::Furniture),
            (self.is_forbidden_here || self.is_swimming || self.is_forbidden_by_script, Obstacle::Place),
            (self.is_trespassing, Obstacle::Trespassing),
            (self.is_told_to_leave, Obstacle::ToldToLeave),
            (self.is_in_air, Obstacle::InAir),
            (self.is_pursued, Obstacle::Pursued),
            (self.has_enemies_near && !braves_enemies, Obstacle::Enemies),
            (self.loses_health, Obstacle::LosingHealth),
            (self.is_irradiated, Obstacle::Radiation),
            (self.is_busy, Obstacle::Busy),
        ];
        let reason = reasons.into_iter().find_map(|(holds, obstacle)| holds.then_some(obstacle));
        reason.or_else(|| furniture?.obstacle())
    }
}

impl Furniture {
    fn obstacle(self) -> Option<Obstacle> {
        if !self.is_for_rest {
            Some(Obstacle::Furniture)
        } else if self.is_used_by_player {
            None
        } else if !self.has_room {
            Some(Obstacle::InUse)
        } else if !self.claim.allows_rest() {
            Some(Obstacle::Owned)
        } else {
            None
        }
    }
}

/// Which way the player rests.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    /// They sleep, and get up healed.
    #[default]
    Sleep,
    /// They wait.
    Wait,
}

/// The player's rest.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Resting {
    /// How long it still lasts, if they rest.
    pub rest: Option<Rest>,
    /// Which way they rest. Who gets up without having waited has slept.
    kind: Kind,
    was_interrupted: bool,
}

/// The player began to rest, which scripts are told.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Began {
    /// Which way.
    pub kind: Kind,
    /// The time, in days since the game began.
    pub now: f32,
    /// When they want to get up, in days since the game began.
    pub until: f32,
}

/// The player got up, which scripts are told.
///
/// Who slept gets all health back, and no bed is theirs any more.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GotUp {
    /// Which way they rested.
    pub kind: Kind,
    /// Whether something woke them.
    pub was_interrupted: bool,
    /// Whether the game saves now.
    pub saves: bool,
}

impl Resting {
    /// Lets the player rest for some hours.
    ///
    /// Scripts are not told of a sleep that takes no time, but they are of such a wait. If the player sleeps on
    /// furniture with a spell, whoever calls this has to cast it on them, whatever the hours are.
    pub fn begin(&mut self, kind: Kind, hours: i32, days_passed: f32) -> Option<Began> {
        /// The original multiplies by this, and does not divide by 24.
        const DAYS_PER_HOUR: f32 = 1.0 / 24.0;

        self.was_interrupted = false;
        self.rest = Rest::new(hours);
        if kind == Kind::Wait {
            self.kind = kind;
        }
        let is_told = kind == Kind::Wait || self.rest.is_some();
        is_told.then_some(Began { kind, now: days_passed, until: hours as f32 * DAYS_PER_HOUR + days_passed })
    }

    /// Wakes the player because of something that happened.
    pub fn interrupt(&mut self, saves: &SavesAfterRest, is_survival: bool) -> GotUp {
        self.was_interrupted = true;
        self.get_up(saves, is_survival)
    }

    /// Ends the rest. In survival mode the game saves after each sleep, and never after waiting.
    pub fn get_up(&mut self, saves: &SavesAfterRest, is_survival: bool) -> GotUp {
        self.rest = None;
        let kind = std::mem::take(&mut self.kind);
        let was_interrupted = self.was_interrupted;
        let saves = match kind {
            Kind::Sleep => {
                self.was_interrupted = false;
                saves.after_sleep || is_survival
            }
            Kind::Wait => saves.after_waiting && !is_survival,
        };
        GotUp { kind, was_interrupted, saves }
    }
}

#[cfg(test)]
mod tests {
    use super::{Claim, Furniture, Kind, Obstacle, Owner, Resting, RestingPlace, SavesAfterRest, Situation};

    #[test]
    fn a_bed_of_somebody_is_free_once_they_are_dead() {
        let bed = |claim| {
            let furniture = Furniture { is_for_rest: true, has_room: true, claim, ..Furniture::default() };
            let place = RestingPlace { furniture: Some(furniture), is_power_armor: false };
            Situation::default().obstacle(Some(&place))
        };
        assert_eq!(bed(Claim::Person(Owner::Alive)), Some(Obstacle::Owned));
        assert_eq!(bed(Claim::Person(Owner::Away)), Some(Obstacle::Owned));
        assert_eq!(bed(Claim::Person(Owner::Dead)), None);
        assert_eq!(bed(Claim::Faction { is_near: false }), None);
    }

    #[test]
    fn survival_mode_saves_only_after_sleep() {
        let (never, mut resting) = (SavesAfterRest { after_sleep: false, after_waiting: true }, Resting::default());
        resting.begin(Kind::Sleep, 8, 1.5);
        assert!(resting.get_up(&never, true).saves);
        resting.begin(Kind::Wait, 1, 1.5);
        assert!(!resting.get_up(&never, true).saves);
        resting.begin(Kind::Wait, 1, 1.5);
        assert!(resting.get_up(&never, false).saves);
    }
}
