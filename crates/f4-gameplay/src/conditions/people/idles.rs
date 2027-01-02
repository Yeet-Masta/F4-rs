//! Questions about idles, and about animations of two people together.

use f4_ai::conditions::{ParameterKind::Form, Question};
use f4_forms::{Link, idle::Idle};
use f4_world::{ActorKey, ReferenceKey};

use super::{Function, Player, form, one, subject};

/// What these questions have to know.
pub trait Idles: Player {
    /// The idle that somebody played last.
    fn last_idle(&self, actor: ActorKey) -> Option<Link<Idle>>;

    /// Whether an idle of somebody has played once to its end.
    fn has_finished_idle(&self, actor: ActorKey) -> bool;

    /// Whether somebody or something plays an animation together with somebody else.
    fn is_in_paired_animation(&self, whose: ReferenceKey) -> bool;
}

/// The function with this number, if it is about these.
pub(super) fn function<W: Idles>(id: u16) -> Option<Function<W>> {
    Some(match id {
        // The original has no answer but this one.
        112 => Function::<W>::whether("IsIdlePlaying", |_, _| false),
        313 => Function::<W>::whether_asked("GetPairedAnimation", |world, question| {
            question.subject.is_some_and(|whose| world.is_in_paired_animation(whose))
        }),
        318 => Function::<W>::whether("GetIdleDoneOnce", W::has_finished_idle).without_subject(),
        450 => Function::<W>::whether_asked("IsLastIdlePlayed", was_last_idle).with(one(Form)),
        _ => return None,
    })
}

/// Also true if somebody has played none yet, and the condition names none.
fn was_last_idle(world: &impl Idles, question: &Question<'_>) -> bool {
    subject(world, question).is_some_and(|actor| world.last_idle(actor) == form(question, 0))
}
