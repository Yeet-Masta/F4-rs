//! Questions about where things are, how far they are from each other, and about water.

use std::f32::consts::{PI, TAU};

use f4_ai::conditions::{
    ParameterKind::{Number, Reference},
    Question,
};
use f4_core::maths;
use f4_world::{ActorKey, ReferenceKey};
use glam::Vec3;

use super::{DEGREES_IN_RADIAN, Function, axis, number, objects::Objects, one, reference, subject, two};

/// What these questions have to know.
pub trait Positions: Objects {
    /// How far something is from something else, in game units, or [`f32::MAX`] if it cannot be reached.
    fn distance_to(&self, from: ReferenceKey, to: ReferenceKey, reach: Reach) -> f32;

    /// The square of that.
    fn distance_squared(&self, from: ReferenceKey, to: ReferenceKey, reach: Reach) -> f32;

    /// How far away the player can use something (`fActivatePickLength`).
    fn activation_distance(&self) -> f32;

    /// Where something was at the beginning.
    fn first_position(&self, reference: ReferenceKey) -> Vec3;

    /// How something was turned at the beginning, in radians.
    fn first_angle(&self, reference: ReferenceKey) -> Vec3;

    /// In which direction somebody looks, in radians, clockwise from north.
    fn heading(&self, actor: ActorKey) -> f32;

    /// Whether the player sees something.
    fn player_sees(&self, target: ReferenceKey) -> bool;

    /// Whether somebody saw somebody else when they looked last. They look again soon.
    fn looks_for(&mut self, observer: ActorKey, target: ActorKey) -> bool;

    /// How far the player is from where the radio station of something sends, in game units.
    fn distance_to_transmitter(&self, station: ReferenceKey) -> f32;

    /// How high the water is where something is.
    fn water_height(&self, reference: ReferenceKey) -> f32;

    /// Whether somebody is in water.
    fn is_wet(&self, actor: ActorKey) -> bool;

    /// Whether the water in the cell of something hurts.
    fn is_water_dangerous(&self, reference: ReferenceKey) -> bool;

    /// Whether the head of somebody is under water.
    fn is_under_water(&self, actor: ActorKey) -> bool;
}

/// What counts as out of reach. Something that is deleted always is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Reach {
    /// Whether something that is not there for now has a distance too.
    pub counts_disabled: bool,
    /// Whether something in another cell or worldspace has one too.
    pub counts_other_spaces: bool,
}

/// Something that is never saved, such as what the game only puts somewhere to ask about it.
const IS_TEMPORARY: u32 = 1 << 14;
/// The function with this number, if it is about these.
pub(super) fn function<W: Positions>(id: u16) -> Option<Function<W>> {
    about_positions(id).or_else(|| about_distances(id))
}

fn about_positions<W: Positions>(id: u16) -> Option<Function<W>> {
    Some(match id {
        6 => Function::<W>::asked("GetPos", |world, question| {
            on_axis(question, 0, question.subject.map_or(Vec3::ZERO, |whose| position(world, whose)))
        })
        .with(one(Number)),
        8 => Function::<W>::asked("GetAngle", |world, question| {
            let turned = question.subject.map_or(Vec3::ZERO, |whose| angle(world, whose));
            DEGREES_IN_RADIAN * on_axis(question, 0, turned)
        })
        .with(one(Number)),
        10 => Function::<W>::asked("GetStartingPos", |world, question| {
            on_axis(question, 0, question.subject.map_or(Vec3::ZERO, |whose| world.first_position(whose)))
        })
        .with(one(Number)),
        11 => Function::<W>::asked("GetStartingAngle", |world, question| {
            let angle = question.subject.map_or(Vec3::ZERO, |whose| world.first_angle(whose));
            DEGREES_IN_RADIAN * on_axis(question, 0, angle)
        })
        .with(one(Number)),
        99 => Function::<W>::asked("GetHeadingAngle", heading_to).with(one(Reference)),
        332 => Function::<W>::whether("IsInDangerousWater", |world, actor| {
            world.is_wet(actor) && world.is_water_dangerous(actor.into())
        }),
        584 => Function::<W>::asked("GetRelativeAngle", |world, question| {
            let Some((one, other)) = question.subject.zip(reference(question, 0)) else { return 0.0 };
            let turned = angle(world, one) - angle(world, other);
            DEGREES_IN_RADIAN * within_turn(on_axis(question, 1, turned))
        })
        .with(two(Reference, Number)),
        801 => Function::<W>::whether_asked("IsInWater", |world, question| {
            question.subject.is_some_and(|whose| world.water_height(whose) > position(world, whose).z)
        }),
        803 => Function::<W>::whether("IsUnderWater", W::is_under_water),
        _ => return None,
    })
}

fn about_distances<W: Positions>(id: u16) -> Option<Function<W>> {
    Some(match id {
        1 => Function::<W>::asked("GetDistance", |world, question| {
            let Some((from, to)) = question.subject.zip(reference(question, 0)) else { return 0.0 };
            // For something temporary it does not matter where it is.
            let counts_other_spaces = [from, to].into_iter().any(|one| is_temporary(world, one));
            world.distance_to(from, to, Reach { counts_disabled: true, counts_other_spaces })
        })
        .with(one(Reference)),
        27 => Function::<W>::special("GetLineOfSight", |world, question| Some(super::truth(sees(world, question))))
            .with(one(Reference)),
        577 => Function::<W>::whether_asked("IsCloserToAThanB", |world, question| {
            let (Some(whose), Some(one), Some(other)) =
                (question.subject, reference(question, 0), reference(question, 1))
            else {
                return false;
            };
            let [near, far] = [one, other].map(|from| world.distance_squared(from, whose, Reach::default()));
            near < far
        })
        .with(two(Reference, Reference)),
        // The original takes the bits of the distance for a whole number. That is right for conditions that have one,
        // but 1000.0 becomes more than a billion, and so everything in the same place is near enough.
        639 => Function::<W>::whether_asked("GetWithinDistance", |world, question| {
            is_near(world, question, number(question, 1) as f32)
        })
        .with(two(Reference, Number)),
        799 => Function::<W>::asked("GetTransmitterDistance", |world, question| {
            question.subject.map_or(f32::MAX, |station| world.distance_to_transmitter(station))
        }),
        802 => Function::<W>::whether_asked("GetWithinActivateDistance", |world, question| {
            is_near(world, question, world.activation_distance())
        })
        .with(one(Reference)),
        _ => return None,
    })
}

/// Where something is.
fn position(world: &impl Positions, whose: ReferenceKey) -> Vec3 {
    world.references().get(whose).map_or(Vec3::ZERO, |thing| thing.position)
}

/// How something is turned around each axis, in radians.
fn angle(world: &impl Positions, whose: ReferenceKey) -> Vec3 {
    world.references().get(whose).map_or(Vec3::ZERO, |thing| thing.angle)
}

fn is_temporary(world: &impl Positions, whose: ReferenceKey) -> bool {
    world.references().get(whose).is_some_and(|thing| thing.flags & IS_TEMPORARY != 0)
}

/// The part of a vector on the axis that a parameter names, or 0 if it names none.
fn on_axis(question: &Question<'_>, parameter: usize, vector: Vec3) -> f32 {
    axis(question, parameter).map_or(0.0, |axis| vector[axis])
}

/// An angle between 0 and a whole turn, in radians.
fn within_turn(angle: f32) -> f32 {
    let rest = angle % TAU;
    if rest < 0.0 { rest + TAU } else { rest }
}

/// Whether the first parameter is nearer to the subject than this, in the same place. It does not have to be there now.
fn is_near(world: &impl Positions, question: &Question<'_>, distance: f32) -> bool {
    const REACH: Reach = Reach { counts_disabled: true, counts_other_spaces: false };

    question
        .subject
        .zip(reference(question, 0))
        .is_some_and(|(from, to)| world.distance_squared(from, to, REACH) < distance * distance)
}

/// How far somebody has to turn to look at something, in degrees between -180 and 180. Less than 0 is to the left.
fn heading_to(world: &impl Positions, question: &Question<'_>) -> f32 {
    let Some((actor, target)) = subject(world, question).zip(reference(question, 0)) else { return 0.0 };
    let way = position(world, target) - position(world, actor.into());
    let Some(direction) = maths::heading(way) else { return 0.0 };
    let mut turn = direction - world.heading(actor);
    while turn < -PI {
        turn += TAU;
    }
    while turn > PI {
        turn -= TAU;
    }
    DEGREES_IN_RADIAN * turn
}

/// The player sees anything, and others only people.
fn sees(world: &mut impl Positions, question: &Question<'_>) -> bool {
    let Some((observer, target)) = subject(world, question).zip(reference(question, 0)) else { return false };
    if observer == world.player() {
        return world.player_sees(target);
    }
    world.actor(target).is_some_and(|target| world.looks_for(observer, target))
}

#[cfg(test)]
mod tests {
    use super::{PI, TAU, within_turn};

    #[test]
    fn a_whole_turn_is_none() {
        assert_eq!([0.0, 1.0, TAU].map(within_turn), [0.0, 1.0, 0.0]);
        assert!((within_turn(-PI / 2.0) - 1.5 * PI).abs() < 1e-5);
    }
}
