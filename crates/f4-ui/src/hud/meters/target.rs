//! Whose health the meter of an enemy shows.
//!
//! In V.A.T.S. it is the target there, otherwise who the player aims at, and otherwise a companion who lies on the ground
//! and whom the player looks at. Who was aimed at stays for a while.

use std::sync::Arc;

use f4_core::{maths::raw_heading, settings::settings};
use f4_world::ReferenceKey;
use glam::Vec3;

use super::EnemyHealth;
use crate::hud::{
    DEGREES_IN_RADIAN,
    values::{Fact, Watch},
};

settings! {
    /// Whom the meter shows, and for how long.
    pub struct Choosing {
        /// For how many milliseconds somebody stays whom the player does not aim at any more.
        stays: i32 = Game("iEnemyHealthDisplayTime:Interface", 2000),
        /// By how many degrees the player can turn away from them.
        widest_angle: i32 = Game("iEnemyHealthDisplayAngle:Interface", 90),
        /// From how many levels above the player on there is a skull.
        levels_of_strong: i32 = Game("iHUDEnemyHealthSkullIconLevelDifference", 10),
    }
}

/// The target in V.A.T.S.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VatsTarget(pub ReferenceKey);

/// Whom the player aims at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AimTarget(pub ReferenceKey);

/// What the player looks at and could use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LookTarget(pub ReferenceKey);

/// The health that the target in V.A.T.S. will have after the planned actions, in percent.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlannedHealth(pub f32);

/// Somebody whom the meter can show.
#[derive(Clone, Debug, PartialEq)]
pub struct Person {
    /// The name.
    pub name: Arc<str>,
    /// Which share of all health is left.
    pub health: f32,
    /// The level.
    pub level: u16,
    /// Where they are, as seen from the player.
    pub offset: Vec3,
    /// Whether they are dead.
    pub is_dead: bool,
    /// Whether they are an enemy of the player.
    pub is_hostile: bool,
    /// Whether they fight against the player.
    pub fights_player: bool,
    /// Whether the last words in a conversation with the player were theirs.
    pub is_speaker: bool,
    /// Whether the scene that they play has the player in it.
    pub scene_has_player: bool,
    /// Whether they are a legendary enemy.
    pub is_legendary: bool,
    /// Whether they are protected from death, and lie on the ground.
    pub is_down: bool,
    /// Whether they follow the player.
    pub is_teammate: bool,
    /// Whether the player tells them what to do now.
    pub is_commanded: bool,
    /// Whether they would do the player a favor.
    pub does_favors: bool,
}

impl Person {
    fn talks_to_player(&self) -> bool {
        self.is_speaker && self.scene_has_player
    }

    /// Whether the player can help them up.
    fn needs_player(&self) -> bool {
        self.is_down && (self.is_commanded || self.is_teammate || self.does_favors)
    }
}

/// Whom the meter can show now, as others tell it.
#[derive(Clone, Debug, Default)]
pub struct Targets {
    /// V.A.T.S. tells it while it has one.
    pub vats: Fact<VatsTarget>,
    /// Who aims for the player tells it.
    pub aim: Fact<AimTarget>,
    /// Whoever finds out what the player looks at tells it.
    pub look: Fact<LookTarget>,
    /// V.A.T.S. tells it with each planned action.
    pub planned: Fact<PlannedHealth>,
}

impl Targets {
    /// Whom it would be best to show now.
    fn best(&self, people: &impl People) -> (Reason, Option<ReferenceKey>) {
        let vats = self.vats.get().map(|VatsTarget(target)| *target);
        if let Some(target) = vats.filter(|target| people.exists(*target)) {
            return (Reason::Vats, Some(target));
        }
        let (aim, look) = (self.existing_aim(people), self.looked_at(people));
        match (aim, look) {
            (Some(aim), look) if look != Some(aim) => (Reason::Aim, Some(aim)),
            (_, Some(look)) => (Reason::Look, Some(look)),
            (_, None) => (Reason::None, None),
        }
    }

    fn existing_aim(&self, people: &impl People) -> Option<ReferenceKey> {
        self.aim.get().map(|AimTarget(target)| *target).filter(|target| people.exists(*target))
    }

    /// Somebody who needs the player, and whom the player looks at.
    fn looked_at(&self, people: &impl People) -> Option<ReferenceKey> {
        let look = self.look.get().map(|LookTarget(target)| *target);
        look.filter(|target| people.person(*target).is_some_and(|person| person.needs_player()))
    }
}

/// Who is who, for [`Chooser`].
pub trait People {
    /// Whether this is still there.
    fn exists(&self, key: ReferenceKey) -> bool;

    /// Somebody, if they are still there and no mere thing.
    fn person(&self, key: ReferenceKey) -> Option<Person>;
}

/// What counts besides the people.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Situation {
    /// What time it is, in milliseconds.
    pub now: u64,
    /// The heading of the camera, in radians.
    pub camera: f32,
    /// The player's level.
    pub player_level: u16,
}

/// Why somebody is shown. The first one counts most.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
enum Reason {
    Vats,
    Aim,
    Look,
    #[default]
    None,
}

/// Chooses whose health is shown.
#[derive(Debug, Default)]
pub struct Chooser {
    /// What the meter shows.
    pub shown: Fact<EnemyHealth>,
    target: Option<ReferenceKey>,
    reason: Reason,
    /// Until when the target stays, if it does not stay for ever.
    until: Option<u64>,
    vats: Watch<VatsTarget>,
    aim: Watch<AimTarget>,
}

impl Chooser {
    /// Finds out how it is now.
    pub fn update(&mut self, targets: &Targets, people: &impl People, situation: &Situation, choosing: &Choosing) {
        let vats_ended = self.vats.news(&targets.vats) == Some(None) && self.reason == Reason::Vats;
        let is_over = self.until.is_some_and(|until| situation.now >= until);
        if vats_ended || is_over || self.reason == Reason::Look {
            self.forget();
            self.until = None;
        }

        let (reason, target) = targets.best(people);
        // Somebody new has to be as important as who is there.
        let is_found = reason <= self.reason;
        if is_found {
            (self.reason, self.target) = (reason, target);
        }

        // While there is a target in V.A.T.S., news about aiming is left for later.
        let aim_news = if reason == Reason::Vats { None } else { self.aim.news(&targets.aim) };
        let person = self.target.filter(|_| self.reason != Reason::None).and_then(|target| people.person(target));
        let looks_at_somebody = targets.looked_at(people).is_some();
        let person = person.filter(|person| self.is_shown(person, looks_at_somebody, situation, choosing));
        let has_aim = targets.existing_aim(people).is_some();
        self.set_timer(person.is_some(), is_found, aim_news.as_ref(), has_aim, situation.now, choosing);

        if let Some(person) = person {
            let enemy = self.describe(person, is_found, targets.planned.get(), situation.player_level, choosing);
            self.shown.update(enemy);
        } else {
            self.forget();
            self.shown.forget();
        }
    }

    /// What the meter shows of somebody.
    fn describe(
        &self,
        person: Person,
        is_found: bool,
        planned: Option<&PlannedHealth>,
        player_level: u16,
        choosing: &Choosing,
    ) -> EnemyHealth {
        let warns = match self.shown.get() {
            // Who is dead keeps the color.
            Some(before) if person.is_dead && !is_found => before.warns,
            _ if self.reason == Reason::Vats => person.is_hostile,
            _ => person.fights_player,
        };
        let health = if person.is_dead { 0.0 } else { percent(person.health) };
        let (percent, percent_behind) = match planned {
            Some(PlannedHealth(planned)) if self.reason == Reason::Vats => (*planned, health),
            _ => (health, 0.0),
        };
        let levels_above = i32::from(person.level) - i32::from(player_level);
        EnemyHealth {
            name: person.name,
            percent,
            percent_behind,
            warns,
            is_legendary: person.is_legendary,
            is_strong: levels_above >= choosing.levels_of_strong,
        }
    }

    fn forget(&mut self) {
        self.target = None;
        self.reason = Reason::None;
    }

    fn is_shown(&self, person: &Person, looks_at_somebody: bool, situation: &Situation, choosing: &Choosing) -> bool {
        let is_in_fight = || {
            let angle = angle_to(person.offset, situation.camera);
            !person.is_dead && angle <= choosing.widest_angle && !person.talks_to_player() && person.fights_player
        };
        self.reason == Reason::Vats || is_in_fight() || looks_at_somebody
    }

    /// Lets the target stay for a while, or for as long as the player aims at it.
    fn set_timer(
        &mut self,
        is_shown: bool,
        is_found: bool,
        aim_news: Option<&Option<&AimTarget>>,
        has_aim: bool,
        now: u64,
        choosing: &Choosing,
    ) {
        let is_aimed_at = self.reason == Reason::Aim && aim_news.is_some() && has_aim;
        let aim_ended = self.reason == Reason::Aim && aim_news == Some(&None);
        if !is_shown || self.reason == Reason::Vats || is_aimed_at {
            self.until = None;
        } else if is_found || aim_ended {
            self.until = Some(now + u64::from(choosing.stays.cast_unsigned()));
        }
    }
}

/// By how many whole degrees somebody is beside the middle of the picture. To the right, parts count as one degree.
fn angle_to(offset: Vec3, camera: f32) -> i32 {
    use std::f32::consts::{PI, TAU};
    let Some(heading) = raw_heading(offset) else { return 0 };
    let turn = match heading - camera {
        turn if turn > PI => turn - TAU,
        turn if turn <= -PI => turn + TAU,
        turn => turn,
    };
    ((turn * DEGREES_IN_RADIAN).ceil() as i32).abs()
}

/// A share of all health in percent. As long as there is anything, it is at least one percent.
fn percent(share: f32) -> f32 {
    if share == 0.0 { 0.0 } else { (share * 100.0).clamp(1.0, 100.0) }
}
