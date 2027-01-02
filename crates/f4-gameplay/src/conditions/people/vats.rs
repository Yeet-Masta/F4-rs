//! Questions about V.A.T.S., most of them about where its camera has room.

use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI};

use f4_ai::conditions::{ParameterKind::Reference, Question};
use f4_world::{ActorKey, ReferenceKey};

use super::{Function, Player, one, reference, subject};

/// What these questions have to know. Directions are in radians, clockwise from where the actor looks.
pub trait Vats: Player {
    /// What V.A.T.S. does now, as a number of the game. 0 is nothing.
    fn vats_mode(&self) -> u32;

    /// How many different targets wait for a shot.
    fn queued_targets(&self) -> u32;

    /// The shot that is shown now, or the one for which a camera is looked for.
    fn shot(&self) -> Option<Shot>;

    /// How high the point is at which the player sees somebody, if they look again now.
    fn height_of_seen_point(&mut self, actor: ActorKey) -> f32;

    /// How high the middle of something is, if it has a model now.
    fn height_of_middle(&self, reference: ReferenceKey) -> Option<f32>;

    /// How high something stands.
    fn height(&self, reference: ReferenceKey) -> f32;

    /// How much room there is next to somebody in a direction, if they shoot at a target.
    fn free_area(&self, actor: ActorKey, target: Option<ReferenceKey>, direction: f32) -> f32;

    /// How well one sees the target of somebody from this side of them.
    fn visible_part(&self, actor: ActorKey, target: Option<ReferenceKey>, direction: f32) -> f32;

    /// Whether one sees the limb at which somebody aims.
    fn is_limb_visible(&self, actor: ActorKey, target: Option<ReferenceKey>) -> bool;
}

/// A shot in V.A.T.S.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Shot {
    /// At whom or what.
    pub target: Option<ReferenceKey>,
    /// Whether it is aimed at a limb, and not at the whole.
    pub has_limb: bool,
}

const FRONT: f32 = 0.0;
const RIGHT: f32 = FRAC_PI_2;
const BACK: f32 = PI;
const LEFT: f32 = PI + FRAC_PI_2;
/// Where the camera stands if it looks over a shoulder from behind, as an angle from straight behind.
const OVER_SHOULDER: f32 = 20.0_f32.to_radians();

/// The function with this number, if it is about these.
pub(super) fn function<W: Vats>(id: u16) -> Option<Function<W>> {
    Some(match id {
        224 => Function::<W>::asked("GetVATSMode", |world, _| world.vats_mode() as f32).without_subject(),
        235 => {
            Function::<W>::special("GetVatsTargetHeight", |world, _| Some(height_of_target(world))).without_subject()
        }
        515 => camera("GetVATSRightAreaFree", |world, question| room(world, question, RIGHT)),
        516 => camera("GetVATSLeftAreaFree", |world, question| room(world, question, LEFT)),
        517 => camera("GetVATSBackAreaFree", |world, question| room(world, question, BACK)),
        518 => camera("GetVATSFrontAreaFree", |world, question| room(world, question, FRONT)),
        522 => camera("GetVATSRightTargetVisible", |world, question| sight(world, question, RIGHT)),
        523 => camera("GetVATSLeftTargetVisible", |world, question| sight(world, question, LEFT)),
        524 => camera("GetVATSBackTargetVisible", |world, question| sight(world, question, BACK)),
        525 => camera("GetVATSFrontTargetVisible", |world, question| sight(world, question, FRONT)),
        720 => camera("GetTargetHeight", |world, question| {
            let heights = question.subject.zip(reference(question, 0));
            heights.map_or(0.0, |(whose, target)| world.height(target) - world.height(whose))
        }),
        772 => camera("GetVATSRightMinusLeftAreaFree", |world, question| {
            room(world, question, RIGHT) - room(world, question, LEFT)
        }),
        796 => Function::<W>::asked("GetVATSQueuedTargetsUnique", |world, _| world.queued_targets() as f32)
            .without_subject(),
        806 => camera("GetVATSBackRightAreaFree", |world, question| room(world, question, BACK - FRAC_PI_4)),
        807 => camera("GetVATSBackLeftAreaFree", |world, question| room(world, question, BACK + FRAC_PI_4)),
        808 => camera("GetVATSBackRightTargetVisible", |world, question| sight(world, question, BACK - OVER_SHOULDER)),
        809 => camera("GetVATSBackLeftTargetVisible", |world, question| sight(world, question, BACK + OVER_SHOULDER)),
        810 => Function::<W>::whether_asked("GetVATSTargetLimbVisible", |world, question| {
            subject(world, question).is_some_and(|actor| world.is_limb_visible(actor, reference(question, 0)))
        })
        .with(one(Reference)),
        _ => return None,
    })
}

/// A function that helps to choose a camera for a shot at the target in its parameter.
const fn camera<W: Vats>(name: &'static str, number: fn(&W, &Question<'_>) -> f32) -> Function<W> {
    Function::asked(name, number).with(one(Reference))
}

fn room(world: &impl Vats, question: &Question<'_>, direction: f32) -> f32 {
    subject(world, question).map_or(0.0, |actor| world.free_area(actor, reference(question, 0), direction))
}

fn sight(world: &impl Vats, question: &Question<'_>, direction: f32) -> f32 {
    subject(world, question).map_or(0.0, |actor| world.visible_part(actor, reference(question, 0), direction))
}

/// How much higher the target of the shot is than the player: the point that they see of a limb, otherwise the middle.
fn height_of_target(world: &mut impl Vats) -> f32 {
    let Some(Shot { target: Some(target), has_limb }) = world.shot() else { return 0.0 };
    let height = match world.actor(target) {
        Some(actor) if has_limb => world.height_of_seen_point(actor),
        _ => world.height_of_middle(target).unwrap_or_else(|| world.height(target)),
    };
    height - world.height(world.player().into())
}
