//! Small questions about people that stand for themselves.

use std::cmp::Ordering;

use f4_core::maths::rotation::{self, AngleOrder};
use f4_forms::{Link, cell::Cell, world::World};
use f4_world::{
    ActorKey,
    calendar::{Calendar, Date},
};
use glam::{Mat3, Vec3};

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

/// Somebody around the player.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Near {
    /// Who.
    pub key: ActorKey,
    /// Whether they are dead.
    pub is_dead: bool,
    /// Whether they go with the player.
    pub is_follower: bool,
    /// How far they are from the player, in game units.
    pub distance: f32,
    /// With whom they talk, if they do. It can be nobody that is still there.
    pub talks_to: Option<Option<ActorKey>>,
}

/// Puts those who are nearest first. Who is as far as another one stays where they were.
pub fn sort_by_distance(people: &mut [Near]) {
    people.sort_by(|one, other| one.distance.partial_cmp(&other.distance).unwrap_or(Ordering::Equal));
}

/// The followers who have to appear beside the player at once, as they are too far away.
pub fn left_behind(people: &[Near]) -> impl Iterator<Item = ActorKey> {
    const FAR: f32 = 350.0;
    let is_far = |near: &&Near| !near.is_dead && near.is_follower && near.distance * near.distance > FAR * FAR;
    people.iter().filter(is_far).map(|near| near.key)
}

/// Everybody who talks to somebody else than the player. They stop if all conversations have to end.
pub fn in_other_conversations(people: &[Near], player: ActorKey) -> impl Iterator<Item = ActorKey> {
    people.iter().filter(move |near| near.talks_to.is_some_and(|whom| whom != Some(player))).map(|near| near.key)
}

/// How far up or down somebody looks along their weapon, in radians. `weapon` is how the bone with the weapon is turned in
/// the world, if they have one for shooting. Otherwise, it is as far as they `want` to look.
pub fn aim_of_weapon(weapon: Option<&Mat3>, want: f32) -> f32 {
    weapon.map_or(want, |weapon| rotation::to_angles(AngleOrder::Zxy, weapon).x)
}

#[cfg(test)]
mod tests {
    use f4_forms::{FormId, Link};
    use glam::Vec3;

    use super::{HealthView, is_close_to_ground, is_guide_behind};

    #[test]
    fn guides_are_behind_if_the_player_is_nearer() {
        let [near, far] = [10.0, 20.0].map(|x| Vec3::new(x, 0.0, 0.0));
        let rooms = [1, 2].map(|id| Some(Link::new(FormId(id))));
        assert!(is_guide_behind(Vec3::ZERO, far, near, [None; 2]));
        assert!(!is_guide_behind(Vec3::ZERO, near, far, [None; 2]));
        assert!(!is_guide_behind(Vec3::ZERO, near, near, [None; 2]));
        assert!(!is_guide_behind(Vec3::ZERO, far, near, rooms));
        assert!(is_guide_behind(Vec3::ZERO, far, near, [rooms[0]; 2]));
    }

    #[test]
    fn who_has_no_hips_is_on_the_ground() {
        assert!(is_close_to_ground(None, Some(0.0), -1.0));
        assert!(is_close_to_ground(Some(60.0), Some(0.0), 60.0));
        assert!(!is_close_to_ground(Some(61.0), Some(0.0), 60.0));
    }

    #[test]
    fn only_who_is_hurt_shows_it() {
        let hurt = HealthView {
            health: 50.0,
            full_health: 100.0,
            is_dead: false,
            is_active: true,
            is_in_picture: true,
            distance: 700.0,
            angle: 0.0,
        };
        assert!(hurt.is_shown());
        let hidden = [
            HealthView { health: 100.0, ..hurt },
            HealthView { is_dead: true, ..hurt },
            HealthView { distance: 701.0, ..hurt },
            HealthView { angle: 2.0, ..hurt },
        ];
        assert!(hidden.iter().all(|view| !view.is_shown()));
    }
}
