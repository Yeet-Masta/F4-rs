//! Aiming down the sights, which only the player does like this.
//!
//! Who stands close to a wall lowers their gun. If the player aims then, they look out beside the wall or over it, as far
//! as they have to, and step back when they are done ([`Cover`]).

use f4_ai::{
    combat::questions::directions,
    life::{Gun, Posture, Stance, Weapon as Out},
};
use f4_core::{maths, settings::settings};
use f4_forms::equipment::{Weapon, WeaponKind, WeaponStats};
use glam::{Vec3, Vec3Swizzles};

use super::{Action, Deed, Others, has};

settings! {
    /// How the player uses corners.
    pub struct CoverRules {
        /// Seconds between two looks for a wall before the gun.
        look_pause: f32 = Game("fPlayerCoverUpdateGunBlockedTime", 0.1),
        /// How close a wall has to be for the gun to go down.
        blocked_distance: f32 = Game("fPlayerCoverGunBlockedDistance", 96.0),
        /// Seconds until the gun goes down.
        lowers_after: f32 = Game("fPlayerCoverGunDownDelayTime", 0.25),
        /// Seconds until it comes up again.
        raises_after: f32 = Game("fPlayerCoverGunUpDelayTime", 0.1),
        /// Seconds to look out, or to come back.
        peek_seconds: f32 = Game("fPlayerCoverPeekTime", 0.25),
        /// How far one has to see beside the wall.
        free_distance: f32 = Game("fPlayerCoverPeekLOFDistance", 256.0),
        /// The steps in which a place beside the wall is looked for.
        step: f32 = Game("fPlayerCoverPeekIntervalDistance", 8.0),
        /// How much farther one has to be than such a step.
        buffer: f32 = Game("fPlayerCoverPeekBufferDistance", 4.0),
        /// How many steps to either side there are.
        steps: i32 = Game("iPlayerCoverPeekIntervalCount", 8),
        /// The same if one can also look over the wall.
        steps_if_over: i32 = Game("iPlayerCoverPeekOverIntervalCount", 2),
        /// Who has gone farther than this from where they looked out does not step back.
        stays_after: f32 = Game("fPlayerCoverPeekMaxMovementDistance", 16.0),
        /// How high above the ground the way to the side has to be free.
        way_height: f32 = Game("fPlayerCoverMoveHeightCheck", 32.0),
    }

    /// How a weapon sways before the eyes.
    pub struct SteadyRules {
        /// How much slower it sways after one second of holding the breath, and how much faster after that.
        change_per_second: f32 = Game("fAimStabilityHoldBreathSpeed", 1.33),
    }

    /// What is not in focus while one aims.
    pub struct BlurRules {
        /// The greatest distance that one can focus on.
        farthest: f32 = Game("fIronSightsDOFMaxDist", 4000.0),
        /// How fast the focus changes, in game units per second at the greatest distance.
        speed: f32 = Game("fIronSightsDOFRateOfChange", 7000.0),
        /// The least part of that speed, for what is close.
        least_speed: f32 = Game("fIronSightsDOFMinMult", 0.125),
    }
}

/// What others do for somebody at a corner, beside their [deeds](Others).
pub trait Surroundings: Others {
    /// Which part of a way is free, from 0 to 1. [`free_part`] says what counts as in the way.
    ///
    /// `is_shot` is for the way of a shot with the weapon that is held, and not for that of a body.
    fn reach(&mut self, from: Vec3, way: Vec3, is_shot: bool) -> f32;

    /// Lets the player hold the gun in another way. [`Gun::None`] is for raising it.
    fn change(&mut self, gun: Gun, posture: &mut Posture);
}

/// What ended a way through the world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Obstacle {
    /// At which part of the way it is.
    pub at: f32,
    /// Whether it is somebody who is dead or an enemy of the player. They are no reason to lower a gun.
    pub is_target: bool,
}

/// Which part of a way counts as free for the gun of the player.
pub fn free_part(obstacle: Option<Obstacle>) -> f32 {
    obstacle.filter(|obstacle| !obstacle.is_target).map_or(1.0, |obstacle| obstacle.at)
}

/// How the player looks out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Peek {
    /// They stand up behind something low.
    Over,
    /// They lean to the left.
    Left,
    /// They lean to the right.
    Right,
}

/// What is kept about the player at a wall.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Cover {
    /// How they look out now.
    peek: Option<Peek>,
    /// Where they stood before that.
    home: Vec3,
    /// Where they look out.
    outside: Vec3,
    /// For how many seconds they have been on their way there or back.
    moving: Option<f32>,
    /// Seconds since the last look for a wall.
    since_look: f32,
    /// Whether a wall is before the gun.
    is_blocked: bool,
    /// For how many seconds that has been so.
    blocked_for: f32,
}

/// The player at a wall.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Site {
    /// Where they stand.
    pub feet: Vec3,
    /// The heading of their body.
    pub heading: f32,
    /// Where the middle of the picture begins, at the height of their eyes.
    pub eyes: Vec3,
    /// The direction in which they look, as a unit vector.
    pub look: Vec3,
    /// How high their eyes would be if they stood upright.
    pub upright_eyes: f32,
    /// Whether they look at somebody close with whom they talk. Nobody points a gun at them.
    pub faces_talker: bool,
    /// Whether the behavior graph has the gun down: `iSyncGunDown`. Nothing if it does not know of it.
    pub graph_lowers: Option<bool>,
}

/// Whether the player can use corners at all: with a gun or a bow that is out, and through their own eyes.
pub fn can_use_cover(weapon: Option<&WeaponStats>, out: Out, sees_themselves: bool) -> bool {
    let is_out = matches!(out, Out::Out | Out::WantsToPutAway | Out::PuttingAway);
    let is_shooter = weapon.is_some_and(|weapon| matches!(weapon.kind, Some(WeaponKind::Bow | WeaponKind::Gun)));
    !sees_themselves && is_shooter && is_out
}

fn is_sighted(posture: &Posture) -> bool {
    matches!(posture.gun, Gun::Aiming | Gun::FiringAimed)
}

impl Cover {
    /// How the player looks out now.
    pub fn peek(&self) -> Option<Peek> {
        self.peek
    }

    /// Whether a wall is before the gun.
    pub fn is_blocked(&self) -> bool {
        self.is_blocked
    }

    /// Looks for a wall, lowers the gun before one, and goes on with a step to the side. Once in each frame.
    pub fn update(
        &mut self,
        rules: &CoverRules,
        can_use: bool,
        site: &Site,
        posture: &mut Posture,
        seconds: f32,
        others: &mut impl Surroundings,
    ) {
        if !can_use {
            if self.is_blocked {
                others.change(Gun::None, posture);
                self.is_blocked = false;
            } else {
                self.moving = None;
            }
            return;
        }
        self.since_look += seconds;
        if self.since_look >= rules.look_pause {
            self.look(rules, site, posture, self.since_look, others);
            self.since_look = 0.0;
        }
        let Some(moving) = self.moving else { return };
        if moving >= rules.peek_seconds {
            self.moving = None;
            return;
        }
        let moving = moving + seconds;
        self.moving = Some(moving);
        let part = moving / rules.peek_seconds;
        let way = (self.goal() - site.feet) * if part >= 1.0 { 1.0 } else { part };
        let step = directions::without_body(Vec3::Z * site.heading, way);
        others.act(Deed::Step { step, seconds });
    }

    /// Where they are on their way to.
    fn goal(&self) -> Vec3 {
        if self.peek.is_some() { self.outside } else { self.home }
    }

    /// Looks for a wall before the gun. `seconds` have passed since the last time, or none if it has to be known now.
    fn look(
        &mut self,
        rules: &CoverRules,
        site: &Site,
        posture: &mut Posture,
        seconds: f32,
        others: &mut impl Surroundings,
    ) {
        let eyes = match self.moving {
            Some(_) => self.goal() + Vec3::Z * (site.eyes.z - site.feet.z),
            None => site.eyes,
        };
        let is_free = others.reach(eyes, site.look * rules.blocked_distance, true) >= 1.0;
        let is_blocked = !is_free || site.faces_talker;
        self.blocked_for = if is_blocked == self.is_blocked { seconds + self.blocked_for } else { 0.0 };
        self.is_blocked = is_blocked;
        if is_sighted(posture) || site.graph_lowers.is_none_or(|is_down| is_down == is_blocked) {
            return;
        }
        let pause = if is_blocked { rules.lowers_after } else { rules.raises_after };
        if self.blocked_for >= pause || seconds == 0.0 {
            others.change(if is_blocked { Gun::Down } else { Gun::None }, posture);
            others.act(Deed::PlayCoverSound { raises: !is_blocked });
        }
    }

    /// Whether the player can aim now. If a wall is in the way, it finds out how they have to look out for it.
    ///
    /// Nobody can while the button is held that changes between the two views, which the caller knows.
    pub fn can_aim(
        &mut self,
        rules: &CoverRules,
        place: AimingPlace,
        site: &Site,
        posture: &mut Posture,
        others: &mut impl Surroundings,
    ) -> bool {
        match place {
            AimingPlace::Ground => {
                self.look(rules, site, posture, 0.0, others);
                !self.is_blocked || self.find_peek(rules, site, posture, others)
            }
            AimingPlace::Furniture { sees_themselves } => !sees_themselves,
            AimingPlace::Other => true,
        }
    }

    fn find_peek(
        &mut self,
        rules: &CoverRules,
        site: &Site,
        posture: &Posture,
        others: &mut impl Surroundings,
    ) -> bool {
        let shot = site.look * rules.free_distance;
        let right = side(shot);
        self.peek = None;
        if posture.stance == Stance::Sneaking {
            let upright = site.eyes.with_z(site.upright_eyes + site.feet.z);
            if others.reach(upright, shot, true) >= 1.0 {
                self.peek = Some(Peek::Over);
            }
        }
        let steps = if self.peek.is_some() { rules.steps_if_over } else { rules.steps };
        let way_from = site.feet + Vec3::Z * rules.way_height;
        let farthest = steps as f32 * rules.step + rules.buffer;
        let mut room = |way: Vec3| others.reach(way_from, way * farthest, false) * farthest - rules.buffer;
        let room = [room(right), room(-right)];

        let mut away = Vec3::ZERO;
        for step in 1..=steps {
            let distance = step as f32 * rules.step;
            away = right * (rules.buffer + distance);
            let mut is_free = |room: f32, side: f32| {
                let sees_from =
                    |others: &mut dyn FnMut(Vec3) -> f32, away: Vec3| others(site.eyes + away * side) >= 1.0;
                let mut reach = |from: Vec3| others.reach(from, shot, true);
                distance <= room && sees_from(&mut reach, right * distance) && sees_from(&mut reach, away)
            };
            if is_free(room[0], 1.0) {
                self.peek = Some(Peek::Right);
            } else if is_free(room[1], -1.0) {
                self.peek = Some(Peek::Left);
            } else {
                continue;
            }
            break;
        }
        let Some(peek) = self.peek else { return false };
        self.home = site.feet;
        self.outside = match peek {
            Peek::Over => self.home,
            Peek::Right => away + self.home,
            Peek::Left => self.home - away,
        };
        self.moving = None;
        true
    }

    /// The player begins to aim, and looks out if they have to. Returns whether they do.
    ///
    /// Both this and [`leave`](Self::leave) are only for who [can use corners](can_use_cover).
    pub fn enter(
        &mut self,
        rules: &CoverRules,
        site: &Site,
        posture: &mut Posture,
        others: &mut impl Surroundings,
    ) -> bool {
        if self.peek.is_none() && (!self.can_aim(rules, AimingPlace::Ground, site, posture, others) || !self.is_blocked)
        {
            return false;
        }
        if self.peek == Some(Peek::Over) {
            others.animate(Action::ToggleSneaking, posture);
        } else {
            self.moving = Some(0.0);
        }
        others.act(Deed::PlayCoverSound { raises: true });
        true
    }

    /// The player does not aim any more, and goes back behind the wall unless they have left it.
    pub fn leave(
        &mut self,
        rules: &CoverRules,
        site: &Site,
        low_eyes: f32,
        posture: &mut Posture,
        others: &mut impl Surroundings,
    ) {
        let Some(peek) = self.peek else { return };
        let is_sneaking = posture.stance == Stance::Sneaking;
        let gone = (site.feet - self.outside).xy();
        if gone.y * gone.y + gone.x * gone.x < rules.stays_after * rules.stays_after {
            if peek != Peek::Over {
                self.moving = Some(0.0);
            } else if !is_sneaking {
                others.animate(Action::ToggleSneaking, posture);
            }
        } else if peek == Peek::Over && !is_sneaking {
            // They have left the wall: they only sneak again if that hides them.
            let low = site.eyes.with_z(low_eyes + site.feet.z);
            if others.reach(low, site.look * rules.blocked_distance, true) < 1.0 {
                others.animate(Action::ToggleSneaking, posture);
            }
        }
        self.peek = None;
        self.look(rules, site, posture, 0.0, others);
    }
}

/// From where the player wants to aim.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AimingPlace {
    /// They stand with something that [can use corners](can_use_cover).
    Ground,
    /// They use furniture from which one can fight.
    Furniture {
        /// Whether they see themselves from behind.
        sees_themselves: bool,
    },
    /// Anything else.
    Other,
}

/// The direction to the right of a way, or none if that goes straight up or down.
fn side(way: Vec3) -> Vec3 {
    maths::direction(way.cross(Vec3::Z))
}

/// What one has to know when the player begins to aim, or ends it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[expect(clippy::struct_excessive_bools, reason = "each of them is a fact of its own")]
pub struct Aiming<'a> {
    /// What they hold.
    pub weapon: Option<&'a WeaponStats>,
    /// Whether they sprint.
    pub is_sprinting: bool,
    /// Whether the menu of V.A.T.S. is open.
    pub is_vats_open: bool,
    /// Whether V.A.T.S. is used in any way.
    pub is_in_vats: bool,
    /// Whether the camera looks at them while they stand at a workbench or the like.
    pub is_at_workbench: bool,
    /// Whether the trigger is held.
    pub holds_trigger: bool,
}

impl Aiming<'_> {
    /// The animation has the sights before the eyes, or away from them (`is_sighted`). Returns whether anything changes.
    ///
    /// After it, [`Cover::enter`] or [`Cover::leave`] has to come, and then [`finish`](Self::finish).
    pub fn set(&self, is_sighted: bool, posture: &mut Posture, others: &mut impl Others) -> bool {
        if is_sighted == self::is_sighted(posture) {
            return false;
        }
        if is_sighted && self.is_sprinting {
            others.act(Deed::StopSprinting);
        }
        aim(is_sighted, posture, others);
        let has_scope = self.weapon.is_some_and(|weapon| has(weapon, Weapon::HAS_SCOPE));
        if is_sighted && has_scope && !self.is_vats_open && !self.is_at_workbench {
            others.act(Deed::OpenScope);
        }
        others.act(Deed::TellScope { is_sighted });
        if let Some(weapon) = self.weapon {
            if is_sighted
                && self.holds_trigger
                && weapon.kind == Some(WeaponKind::Gun)
                && has(weapon, Weapon::IS_AUTOMATIC)
            {
                others.animate(super::loading::attack_with(self.weapon), posture);
            }
            others.act(Deed::PlaySightSound { is_sighted });
        }
        true
    }

    /// What comes after the player has taken their place at the corner, or left it.
    pub fn finish(&self, is_sighted: bool, others: &mut impl Others) {
        if !is_sighted {
            others.act(Deed::EndBlur);
        }
        if !self.is_in_vats && !self.is_at_workbench {
            others.act(Deed::ShowSights(is_sighted));
        }
    }
}

/// Anybody aims, or ends it. The behavior graph hears of it as `iSyncSightedState`.
pub fn aim(is_sighted: bool, posture: &mut Posture, others: &mut impl Others) {
    if is_sighted {
        posture.gun.begin(Gun::Aiming);
    } else {
        posture.gun.end(Gun::Aiming);
    }
    others.act(Deed::SetSighted(is_sighted));
}

/// What the player does as soon as a gun is loaded, if they held a button all the time: aim, or shoot.
pub fn after_loading(weapon: Option<&WeaponStats>, holds_aim: bool, holds_trigger: bool) -> Option<Action> {
    weapon.filter(|weapon| weapon.kind == Some(WeaponKind::Gun))?;
    if holds_aim { Some(Action::Aim) } else { holds_trigger.then(|| super::loading::attack_with(weapon)) }
}

impl SteadyRules {
    /// How fast a weapon sways before the eyes of the player, from 0 to 1, after the seconds of a frame:
    /// `fAimWobbleSpeedMult` of the behavior graph. Who holds their breath makes it slower.
    pub fn sway(&self, now: f32, holds_breath: bool, seconds: f32) -> f32 {
        let change = self.change_per_second * seconds;
        if holds_breath {
            let slower = now - change;
            if slower < 0.0 { 0.0 } else { slower }
        } else {
            let faster = now + change;
            if faster > 1.0 { 1.0 } else { faster }
        }
    }
}

impl BlurRules {
    /// Lets the focus come closer to the distance of what the player aims at. `now` is where it is, and 0 as they begin.
    /// It changes more slowly for what is near.
    pub fn focus(&self, now: f32, wanted: f32, seconds: f32) -> f32 {
        let time = if wanted > now { seconds } else { -seconds } * self.speed;
        let scale = if self.farthest > 0.0 { self.farthest } else { 1.0 };
        let part = now / scale;
        let part = if self.least_speed > part { self.least_speed } else { part };
        let step = (part * part + self.least_speed) * time;
        let missing = (wanted - now).abs();
        let step = if step > missing {
            missing
        } else if step < -missing {
            -missing
        } else {
            step
        };
        let focus = step + now;
        if focus > self.farthest {
            self.farthest
        } else if focus < 0.0 {
            0.0
        } else {
            focus
        }
    }
}
