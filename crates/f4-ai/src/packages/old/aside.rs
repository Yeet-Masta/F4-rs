//! People get out of the way: of somebody, out of the water, and out of their power armor.

use f4_core::settings;
use f4_world::ReferenceKey;
use glam::{Vec3, Vec3Swizzles};

use super::deeds::{Deed, Retreat, Walk};
use crate::packages::tree::guard::{Others, Stage, Way, WayId, distance_squared, there};

settings! {
    /// When people are out of the way.
    pub struct Room {
        /// How far away somebody has to be, in game units.
        least_distance: f32 = Game("fAvoidPlayerDistance", 100.0),
        /// For how many hours of the calendar people wait because something blocks them.
        wait: f32 = Ini("fMovementBlockedTimer:Pathfinding", 0.02),
    }
}

/// Somebody who can look for their target.
pub trait Seeker {
    /// Does something. After [`Deed::FindTarget`], [`target`](Self::target) can be somebody else.
    fn act(&mut self, deed: Deed);

    /// The target of the package. It can be gone.
    fn target(&self) -> Option<ReferenceKey>;

    /// The way that they go now, if any.
    fn way(&self) -> Option<Way>;

    /// Asks for a way, and gives its number.
    fn retreat(&mut self, retreat: Retreat) -> WayId;
}

/// Somebody steps out of the way, for [`AvoidReference`](super::steps::Step::AvoidReference).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StepAside {
    /// The way that they asked for last.
    pub way: Option<WayId>,
    /// How many seconds they wait once they are out of the way.
    pub wait: f32,
}

impl StepAside {
    /// Goes on for a frame.
    pub fn go_on(
        &mut self,
        person: ReferenceKey,
        seconds: f32,
        world: &impl Others,
        room: &Room,
        seeker: &mut impl Seeker,
    ) {
        const DISTANCE: f32 = 50.0;
        const GOAL_RADIUS: f32 = 20.0;

        if self.is_aside(person, world, room, seeker) {
            if seeker.way().is_none_or(|way| !matches!(way.stage, Stage::Queued | Stage::Going)) {
                self.wait_or_end(seconds, seeker);
            }
            return;
        }
        seeker.act(Deed::FindTarget);
        let is_on_own_way = self.way == seeker.way().map(|way| way.id);
        if there(seeker.target(), world).is_none() || is_on_own_way {
            return self.wait_or_end(seconds, seeker);
        }
        seeker.act(Deed::HoldLook);
        self.way = Some(seeker.retreat(Retreat {
            distance: DISTANCE,
            radius: GOAL_RADIUS,
            hazards: Vec::new(),
            faces: None,
            runs: false,
        }));
    }

    /// Whether the target is there, and far enough away.
    fn is_aside(&self, person: ReferenceKey, world: &impl Others, room: &Room, seeker: &impl Seeker) -> bool {
        let Some((_, target)) = there(seeker.target(), world) else { return false };
        let Some((_, person)) = there(Some(person), world) else { return false };
        // Somewhere else is as far away as can be.
        distance_squared(&target, &person, world)
            .is_none_or(|distance| distance >= room.least_distance * room.least_distance)
    }

    fn wait_or_end(&mut self, seconds: f32, seeker: &mut impl Seeker) {
        if self.wait > 0.0 {
            self.wait -= seconds;
        } else {
            seeker.act(Deed::GoOn(1));
            seeker.act(Deed::ReleaseLook);
        }
    }
}

/// Waits because something is in the way, for [`MovementBlocked`](super::steps::Step::MovementBlocked).
///
/// `since` is the hour of the day when that began, and `hour` the one now. The wait ends at midnight, as in the
/// original, which takes that for a long time. It also ends if the calendar stands still.
pub fn wait_for_room(hour: f32, since: f32, time_scale: f32, room: &Room) -> Vec<Deed> {
    let is_over = time_scale <= 0.0 || (hour - since).abs() >= room.wait;
    if is_over { vec![Deed::GoOn(1), Deed::MarkPackage] } else { Vec::new() }
}

/// What somebody is like who comes up for air.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Diver {
    /// Where they are.
    pub position: Vec3,
    /// Whether they have been under water for longer than they can hold their breath.
    pub needs_air: bool,
    /// How high the water reaches.
    pub water_height: f32,
    /// How far they are with their way, if they are on one.
    pub way: Option<Stage>,
    /// The player, if they follow them.
    pub leader: Option<Leader>,
}

/// The player, for somebody who follows them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Leader {
    /// Where they are.
    pub position: Vec3,
    /// Where they look, as a direction along the ground with the length 1.
    pub heading: Vec3,
    /// Whether they swim.
    pub swims: bool,
}

/// Comes up for air, for [`Surface`](super::steps::Step::Surface).
///
/// Who finds no way and follows the player is put behind them, unless the player swims as well.
pub fn surface(diver: &Diver) -> Vec<Deed> {
    /// How far to go beyond the player, or how far behind them to appear.
    const FROM_PLAYER: f32 = 200.0;
    /// So much higher than the water they want to get.
    const ABOVE_WATER: f32 = 25.0;
    const GOAL_RADIUS: f32 = 25.0;

    if !diver.needs_air {
        return vec![Deed::EndShortInterruption, Deed::Halt];
    }
    if matches!(diver.way, Some(Stage::Queued | Stage::Going)) {
        return Vec::new();
    }
    let mut position = diver.position;
    if diver.way == Some(Stage::Failed)
        && let Some(leader) = diver.leader
    {
        if !leader.swims {
            let behind = leader.position - leader.heading * FROM_PLAYER;
            return vec![Deed::Appear(behind), Deed::EndShortInterruption, Deed::Halt];
        }
        position = leader.position + direction_to(leader.position, diver.position) * FROM_PLAYER;
    }
    position.z = diver.water_height + ABOVE_WATER;
    vec![Deed::Walk(Walk { position, radius: Some(GOAL_RADIUS), walks: false })]
}

/// The direction to a position along the ground. Without any, it is zero.
fn direction_to(position: Vec3, from: Vec3) -> Vec3 {
    let way = (position - from).xy();
    let distance = way.length();
    if distance == 0.0 { Vec3::ZERO } else { (way / distance).extend(0.0) }
}

/// How far somebody is with getting into power armor or out of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ArmorUse {
    /// They wear it.
    Worn,
    /// They get in or out.
    Changing,
    /// They wear none, or are out of it.
    Left,
}

/// Makes room to get out of power armor, and gets out, for
/// [`ClearPowerArmorExit`](super::steps::Step::ClearPowerArmorExit).
///
/// `has_room` tells whether there is room behind them. If not, `find_position` gives any position close by that one can
/// walk to, unless they are `on_way` to one.
pub fn clear_power_armor_exit(
    armor: ArmorUse,
    on_way: bool,
    has_room: impl FnOnce() -> bool,
    find_position: impl FnOnce() -> Vec3,
) -> Vec<Deed> {
    match armor {
        ArmorUse::Left => vec![Deed::GoOn(1)],
        ArmorUse::Changing => Vec::new(),
        ArmorUse::Worn if has_room() => vec![Deed::Halt, Deed::LeavePowerArmor],
        ArmorUse::Worn if on_way => Vec::new(),
        ArmorUse::Worn => vec![Deed::Walk(Walk { position: find_position(), radius: None, walks: true })],
    }
}
