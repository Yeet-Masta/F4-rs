//! Questions about how somebody moves, and about mounts.

use std::f32::consts::TAU;

use f4_ai::conditions::{ParameterKind::Number, Question};
use f4_core::maths;
use f4_world::{ActorKey, ReferenceKey};
use glam::Vec3;

use super::{Function, Player, number, one, subject, two};

/// What these questions have to know.
pub trait Movement: Player {
    /// Whether somebody stands, sneaks or is in cover.
    fn stance(&self, actor: ActorKey) -> Stance;

    /// Whether somebody swims.
    fn is_swimming(&self, actor: ActorKey) -> bool;

    /// Whether somebody runs.
    fn is_running(&self, actor: ActorKey) -> bool;

    /// Whether somebody is in power armor.
    fn is_in_power_armor(&self, actor: ActorKey) -> bool;

    /// How somebody flies.
    fn flight(&self, actor: ActorKey) -> FlightState;

    /// Whether somebody can fly at all.
    fn can_fly(&self, actor: ActorKey) -> bool;

    /// Whether somebody can fly where they are.
    fn can_fly_here(&self, actor: ActorKey) -> bool;

    /// How fast somebody moves, in game units in a second.
    fn speed(&self, actor: ActorKey) -> f32;

    /// How fast somebody turns to a side, in radians in a second.
    fn turning(&self, actor: ActorKey) -> f32;

    /// In which direction somebody moves, as seen from themselves and in radians. Nothing if they stand.
    fn direction(&self, actor: ActorKey) -> Option<f32>;

    /// Where somebody goes, if they are so near that they do everything that they can.
    fn path(&self, actor: ActorKey) -> Option<Path>;

    /// Whether somebody should turn at once and not wait for an animation.
    fn turns_quickly(&self, actor: ActorKey) -> bool;

    /// Whether the package of somebody lets them have what the editor calls interactions with the world.
    fn interacts_with_world(&self, actor: ActorKey) -> bool;

    /// Whether somebody is something to ride on.
    fn is_mount(&self, actor: ActorKey) -> bool;

    /// How far somebody is with getting onto a mount or into furniture.
    fn interaction(&self, actor: ActorKey) -> InteractionState;

    /// Whether somebody rides on somebody, or is ridden.
    fn has_mount_or_rider(&self, actor: ActorKey) -> bool;

    /// On whom somebody rides.
    fn mount(&self, actor: ActorKey) -> Option<ActorKey>;

    /// Whether the player rides on somebody.
    fn carries_player(&self, actor: ActorKey) -> bool;

    /// On whom the player rode last.
    fn players_last_mount(&self) -> Option<ReferenceKey>;
}

/// How somebody stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[expect(missing_docs, reason = "the names say it")]
pub enum Stance {
    #[default]
    Normal,
    Sneaking,
    CoverVeryLow,
    CoverLow,
    CoverMiddle,
    CoverHigh,
}

/// How somebody flies.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[expect(missing_docs, reason = "the names say it")]
pub enum FlightState {
    #[default]
    None,
    TakingOff,
    Cruising,
    Hovering,
    Landing,
    /// They sit on something high.
    Perching,
    /// They do something special in the air.
    Acting,
}

/// How far somebody is with using a mount or furniture.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum InteractionState {
    /// They use nothing.
    #[default]
    None,
    /// They are about to begin.
    Beginning,
    /// They use it.
    Using,
    /// They are about to stop.
    Ending,
}

/// Where somebody goes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Path {
    /// How far it is to where they want to be next, as seen from themselves.
    pub offset: Vec3,
    /// How far they want to turn around each axis, in radians.
    pub turn: Vec3,
    /// How they move now, in game units in a second.
    pub velocity: Vec3,
    /// How they want to move.
    pub wanted_velocity: Vec3,
    /// The change of speed and direction for which an animation is wanted.
    pub change: MovementChange,
}

/// From what to what the movement of somebody changes. What the numbers mean is not known yet.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MovementChange {
    /// The speed and the direction before.
    pub from: [u32; 2],
    /// The speed and the direction after.
    pub to: [u32; 2],
}

/// The function with this number, if it is about these.
pub(super) fn function<W: Movement>(id: u16) -> Option<Function<W>> {
    Some(match id {
        26 => Function::<W>::how_much("IsTurning", turning),
        185 => Function::<W>::whether("IsSwimming", W::is_swimming),
        // The original has no answer but this one.
        282 => Function::<W>::whether("IsHorseStolen", |_, _| false),
        286 => Function::<W>::whether("IsSneaking", is_sneaking),
        287 => Function::<W>::whether("IsRunning", W::is_running),
        327 => Function::<W>::whether("IsRidingMount", is_riding),
        339 => Function::<W>::whether_asked("IsPlayersLastRiddenMount", |world, question| {
            question.subject.is_some_and(|whose| world.players_last_mount() == Some(whose))
        }),
        503 => Function::<W>::whether_asked("GetAllowWorldInteractions", |world, question| {
            subject(world, question).is_none_or(|actor| world.interacts_with_world(actor))
        }),
        589 => Function::<W>::how_much("GetMovementDirection", quarter),
        594 => Function::<W>::whether("GetIsFlying", is_flying),
        619 => Function::<W>::asked("GetPathingTargetOffset", |world, question| {
            on_axis(question, path(world, question).map_or(Vec3::ZERO, |path| path.offset))
        })
        .with(one(Number)),
        620 => Function::<W>::asked("GetPathingTargetAngleOffset", |world, question| {
            in_degrees(on_axis(question, path(world, question).map_or(Vec3::ZERO, |path| path.turn)))
        })
        .with(one(Number)),
        621 => Function::<W>::asked("GetPathingTargetSpeed", |world, question| {
            path(world, question).map_or(0.0, |path| path.wanted_velocity.length())
        }),
        622 => Function::<W>::asked("GetPathingTargetSpeedAngle", angle_of_speed).with(one(Number)),
        623 => Function::<W>::how_much("GetMovementSpeed", W::speed),
        633 => Function::<W>::how_much("GetFlyingState", |world, actor| {
            let mount = world.mount(actor).filter(|&mount| is_flying(world, mount));
            f32::from(world.flight(mount.unwrap_or(actor)) as u8)
        }),
        698 => Function::<W>::whether("IsAllowedToFly", W::can_fly),
        714 => Function::<W>::whether("IsBeingRidden", is_ridden),
        729 => Function::<W>::how_much("GetActorStance", |world, actor| f32::from(world.stance(actor) as u8)),
        735 => Function::<W>::whether("CanFlyHere", W::can_fly_here),
        744 => Function::<W>::whether_asked("MovementIdleMatches", matches_change)
            .with(two(Number, Number))
            .without_subject(),
        784 => Function::<W>::whether("IsPlayerRiding", W::carries_player),
        812 => Function::<W>::whether("GetPathingRequestedQuickTurn", W::turns_quickly),
        _ => return None,
    })
}

/// Who swims does not sneak, but for who walks on the ground of the water in power armor.
fn is_sneaking(world: &impl Movement, actor: ActorKey) -> bool {
    world.stance(actor) == Stance::Sneaking
        && (!world.is_swimming(actor) || world.is_in_power_armor(actor))
        && !is_on_mount(world, actor)
}

/// Whether somebody is on a mount, or about to get on or off.
fn is_on_mount(world: &impl Movement, actor: ActorKey) -> bool {
    !world.is_mount(actor) && world.has_mount_or_rider(actor)
}

/// Whether somebody sits on a mount.
fn is_riding(world: &impl Movement, actor: ActorKey) -> bool {
    world.interaction(actor) == InteractionState::Using && world.has_mount_or_rider(actor)
}

/// Whether somebody rides on somebody.
fn is_ridden(world: &impl Movement, actor: ActorKey) -> bool {
    world.is_mount(actor) && world.has_mount_or_rider(actor)
}

/// Whether somebody is in the air. Who perches is not.
fn is_flying(world: &impl Movement, actor: ActorKey) -> bool {
    !matches!(world.flight(actor), FlightState::None | FlightState::Perching)
}

/// To which side somebody turns: 1 is left, 2 is right, and 0 neither.
fn turning(world: &impl Movement, actor: ActorKey) -> f32 {
    /// Slower turns do not count: a degree in a second.
    const LEAST: f32 = 1.0_f32.to_radians();

    match world.turning(actor) {
        speed if speed.abs() <= LEAST => 0.0,
        speed if speed > 0.0 => 2.0,
        _ => 1.0,
    }
}

/// In which direction somebody moves, as seen from themselves: 1 forward, 2 right, 3 back, 4 left, and 0 if they stand.
fn quarter(world: &impl Movement, actor: ActorKey) -> f32 {
    let Some(direction) = world.direction(actor) else { return 0.0 };
    // Each quarter reaches an eighth of a turn to both sides.
    let quarters = (within(direction, TAU) / TAU + 0.125) * 4.0;
    (quarters % 4.0).floor() + 1.0
}

/// Where somebody goes, if the question is about somebody near.
fn path(world: &impl Movement, question: &Question<'_>) -> Option<Path> {
    world.path(subject(world, question)?)
}

/// The axis in the first parameter, as a letter.
fn axis(question: &Question<'_>) -> Option<char> {
    char::from_u32(number(question, 0)).filter(|letter| ('X'..='Z').contains(letter))
}

/// The part of a vector on the axis in the first parameter.
fn on_axis(question: &Question<'_>, vector: Vec3) -> f32 {
    match axis(question) {
        Some('X') => vector.x,
        Some('Y') => vector.y,
        Some('Z') => vector.z,
        _ => 0.0,
    }
}

/// An angle between 0 and a whole turn, which itself stays as it is.
fn within(angle: f32, turn: f32) -> f32 {
    if angle > turn {
        angle % turn
    } else if angle < 0.0 {
        angle % turn + turn
    } else {
        angle
    }
}

/// An angle in degrees, between 0 and a whole turn.
fn in_degrees(radians: f32) -> f32 {
    /// As the game has it, which is a little less than it should be.
    const DEGREES_IN_RADIAN: f32 = 57.295_776;

    within(DEGREES_IN_RADIAN * radians, 360.0)
}

/// For X, how far somebody wants to go up or down; for Z, in which direction they move now. In degrees.
fn angle_of_speed(world: &impl Movement, question: &Question<'_>) -> f32 {
    let Some(path) = path(world, question) else { return 0.0 };
    let angle = match axis(question) {
        Some('X') => {
            let wanted = path.wanted_velocity;
            let steepness = angle_from_level(wanted);
            if wanted.z > 0.0 { -steepness } else { steepness }
        }
        Some('Z') => maths::heading(path.velocity).unwrap_or(0.0),
        _ => 0.0,
    };
    in_degrees(angle)
}

/// The angle between a vector and the ground, in radians. For no vector at all it is half a turn, as in the original.
fn angle_from_level(vector: Vec3) -> f32 {
    let flat = vector.x * vector.x + vector.y * vector.y;
    let part = flat.sqrt() / (vector.z * vector.z + flat).sqrt();
    if part > -1.0 { part.min(1.0).acos() } else { std::f32::consts::PI }
}

/// Whether the movement of somebody changes as the parameters say. Numbers that stand for nothing match no change.
fn matches_change(world: &impl Movement, question: &Question<'_>) -> bool {
    /// How many directions there are before and after the change.
    const DIRECTIONS: [u32; 2] = [4, 7];

    let [from, to] = [0, 1].map(|place| speed_and_direction(number(question, place), DIRECTIONS[place]));
    from.zip(to).zip(path(world, question)).is_some_and(|((from, to), path)| path.change == MovementChange { from, to })
}

/// A speed, which a parameter has in its upper half, and one of so many directions, which it has in the lower one.
fn speed_and_direction(number: u32, directions: u32) -> Option<[u32; 2]> {
    const SPEEDS: u32 = 3;

    let [speed, direction] = [number >> 16, number & 0xffff];
    (speed < SPEEDS && direction < directions).then_some([speed, direction])
}

#[cfg(test)]
mod tests {
    use super::{Vec3, angle_from_level, in_degrees, speed_and_direction, within};

    #[test]
    fn angles_are_within_a_turn() {
        assert_eq!(within(-90.0, 360.0), 270.0);
        assert_eq!(within(450.0, 360.0), 90.0);
        // A whole turn stays one, as in the original.
        assert_eq!(within(360.0, 360.0), 360.0);
        assert!((in_degrees(-std::f32::consts::FRAC_PI_2) - 270.0).abs() < 0.001);
    }

    #[test]
    fn steepness_is_measured_from_the_ground() {
        assert_eq!(angle_from_level(Vec3::new(3.0, 4.0, 0.0)), 0.0);
        assert!((angle_from_level(Vec3::new(0.0, 5.0, -5.0)).to_degrees() - 45.0).abs() < 0.001);
        assert_eq!(angle_from_level(Vec3::ZERO), std::f32::consts::PI);
    }

    #[test]
    fn only_known_speeds_and_directions_count() {
        assert_eq!(speed_and_direction(0x0002_0003, 4), Some([2, 3]));
        assert_eq!(speed_and_direction(0x0002_0004, 4), None);
        assert_eq!(speed_and_direction(0x0003_0000, 4), None);
    }
}
