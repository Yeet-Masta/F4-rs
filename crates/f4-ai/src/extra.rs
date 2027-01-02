//! Small questions about people that stand for themselves.

use f4_forms::{Link, cell::Cell, world::World};
use f4_world::calendar::{Calendar, Date};
use glam::Vec3;

/// Where somebody is, as far as ways to others need it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Whereabouts {
    /// The world, if they are in one.
    pub world: Option<Link<World>>,
    /// The cell.
    pub cell: Option<Link<Cell>>,
}

impl Whereabouts {
    /// Whether somebody in a fight has to look for a way at once, as their target is in another cell.
    pub fn needs_way_at_once(&self, target: &Self) -> bool {
        self != target
    }
}

/// Whether somebody who leads the player somewhere is farther from the goal than the player is.
///
/// `rooms` are the rooms of the goal and of the player, where there are any. In different ones, nobody is behind.
pub fn is_guide_behind(goal: Vec3, guide: Vec3, player: Vec3, rooms: [Option<Link<Cell>>; 2]) -> bool {
    let is_elsewhere = matches!(rooms, [Some(goal), Some(player)] if goal != player);
    !is_elsewhere && guide.distance(goal) > player.distance(goal)
}

/// Whether somebody is at most so high above the ground. `hips` and `feet` are the heights of the lowest bone of the
/// back and of the body that walks. Whoever has none is not in the air.
pub fn is_close_to_ground(hips: Option<f32>, feet: Option<f32>, height: f32) -> bool {
    hips.zip(feet).is_none_or(|(hips, feet)| height >= hips - feet)
}

/// What one has to know of somebody to show their health above them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HealthView {
    /// Their health now.
    pub health: f32,
    /// The health that their record gives them.
    pub full_health: f32,
    /// Whether they are dead.
    pub is_dead: bool,
    /// Whether they are so near that they do everything that people do.
    pub is_active: bool,
    /// Whether the camera has them in its picture.
    pub is_in_picture: bool,
    /// How far they are from the player, in game units.
    pub distance: f32,
    /// By how much the player would have to turn to look at them, in radians.
    pub angle: f32,
}

impl HealthView {
    /// Whether one would show it: of those who are hurt, near and in front of the player. The player never has one.
    pub fn is_shown(&self) -> bool {
        const FARTHEST: f32 = 700.0;
        self.health < self.full_health
            && !self.is_dead
            && self.is_active
            && self.is_in_picture
            && self.distance * self.distance <= FARTHEST * FARTHEST
            && self.angle < std::f32::consts::FRAC_PI_2
    }
}

/// When the game last had time for somebody who is far away.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LastTurn {
    /// The day.
    pub date: Date,
    /// The hour of the day.
    pub hour: f32,
}

impl LastTurn {
    /// How long ago that was. It counts at most one midnight, and another month is no time at all.
    ///
    /// The original gives this out as seconds, but it multiplies the hours with 100 times 60.
    pub fn time_since(&self, now: &Calendar) -> f32 {
        const PART: [f32; 2] = [100.0, 60.0];
        let today = now.today();
        let (day, month) = self.date.day_and_month();
        let (day_now, month_now) = today.day_and_month();
        let hours = if (month, self.date.year) == (month_now, today.year) {
            let past_midnight = if day == day_now { 0.0 } else { 24.0 };
            now.hour + past_midnight - self.hour
        } else {
            0.0
        };
        hours * PART[0] * PART[1] / now.time_scale
    }
}
