//! Questions about workshops of settlements, and about building robots.

use f4_ai::conditions::ParameterKind::Form;
use f4_forms::{Any, Link, actor_value::ActorValue};
use f4_world::{ActorKey, ReferenceKey};

use super::{Function, Player, form, one};

/// What these questions have to know.
pub trait Workshops: Player {
    /// Whether something in a settlement can make anything now.
    fn can_produce(&self, reference: ReferenceKey) -> bool;

    /// How many of something stand in the settlement where the player builds.
    fn count_built(&self, object: Link<Any>) -> u32;

    /// How much of what a settlement makes is lost through damage. Nothing if the reference is no workshop.
    fn lost_production(&self, workshop: ReferenceKey, value: Link<ActorValue>) -> Option<f32>;

    /// Whether the player builds in a settlement.
    fn is_building(&self) -> bool;

    /// The robot on which the player works at a workbench for robots, if they do. It can be gone.
    fn robot_at_workbench(&self) -> Option<Option<ActorKey>>;
}

/// The function with this number, if it is about these.
pub(super) fn function<W: Workshops>(id: u16) -> Option<Function<W>> {
    Some(match id {
        661 => Function::<W>::asked("GetWorkshopResourceDamage", |world, question| {
            let asked = question.subject.zip(form(question, 0));
            asked.and_then(|(workshop, value)| world.lost_production(workshop, value)).unwrap_or(0.0)
        })
        .with(one(Form)),
        691 => Function::<W>::asked("GetWorkshopObjectCount", |world, question| {
            form(question, 0).map_or(0.0, |object| world.count_built(object) as f32)
        })
        .with(one(Form))
        .without_subject(),
        734 => Function::<W>::whether_asked("CanProduceForWorkshop", |world, question| {
            question.subject.is_some_and(|whose| world.can_produce(whose))
        }),
        792 => Function::<W>::whether_asked("IsInWorkshopMode", |world, _| world.is_building()).without_subject(),
        817 => Function::<W>::whether("IsInRobotWorkbench", |world, actor| {
            world.robot_at_workbench().is_some_and(|robot| actor == world.player() || robot == Some(actor))
        })
        .without_subject(),
        _ => return None,
    })
}
