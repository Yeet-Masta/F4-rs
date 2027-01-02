//! Questions about commands of the player, and about the action for which an idle is looked for.

use f4_ai::conditions::{ParameterKind::Number, Question};
use f4_world::{ActorKey, ReferenceKey};

use super::{
    Function, number, one,
    positions::{Positions, Reach},
    subject,
};

/// What these questions have to know.
pub trait Commands: Positions {
    /// Who does what the player told them.
    fn commanded(&self) -> Option<ActorKey>;

    /// Where the player sent them, if something is there.
    fn place_of_command(&self) -> Option<ReferenceKey>;

    /// Whether somebody has a package because of a command.
    fn obeys(&self, actor: ActorKey) -> bool;

    /// The kind of the command that somebody got last, as a number of the game. Nothing if they do nothing now.
    fn kind_of_command(&self, actor: ActorKey) -> Option<i32>;

    /// What the game knows of the action for which it looks for an idle now.
    fn action(&self) -> Option<ActionNote>;
}

/// Four bytes that come with an action. Who starts the action decides what they mean.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct ActionNote(pub [u8; 4]);

/// The function with this number, if it is about these.
pub(super) fn function<W: Commands>(id: u16) -> Option<Function<W>> {
    about_commands(id).or_else(|| about_action(id))
}

fn about_commands<W: Commands>(id: u16) -> Option<Function<W>> {
    Some(
        match id {
            380 => Function::<W>::asked("GetCommandDistance", |world, _| {
                distance_of_commanded(world, Some(world.player().into()))
            }),
            381 => Function::<W>::asked("GetCommandLocationDistance", |world, _| {
                distance_of_commanded(world, world.place_of_command())
            }),
            536 => Function::<W>::asked("GetTypeCommandPerforming", kind_of_command),
            _ => return None,
        }
        .without_subject(),
    )
}

/// Functions that read the note of an action in different ways. Beyond its end and without a note, all of it is 0.
fn about_action<W: Commands>(id: u16) -> Option<Function<W>> {
    Some(
        match id {
            745 => Function::<W>::asked("GetActionData", |world, _| f32::from_le_bytes(note(world))),
            746 => Function::<W>::asked("GetActionDataShort", |world, question| {
                let [a, b, c, d] = note(world);
                let halves = [[a, b], [c, d]].map(i16::from_le_bytes);
                at(&halves, number(question, 0)).map_or(0.0, f32::from)
            })
            .with(one(Number)),
            747 => Function::<W>::asked("GetActionDataByte", |world, question| {
                at(&note(world).map(u8::cast_signed), number(question, 0)).map_or(0.0, f32::from)
            })
            .with(one(Number)),
            // The last bit never counts, as the original takes what it finds for a number below 0.
            748 => Function::<W>::whether_asked("GetActionDataFlag", |world, question| {
                let flag = 1_i32.checked_shl(number(question, 0)).unwrap_or(0);
                i32::from_le_bytes(note(world)) & flag > 0
            })
            .with(one(Number)),
            771 => Function::<W>::asked("GetActionDataInt", |world, _| i32::from_le_bytes(note(world)) as f32),
            _ => return None,
        }
        .without_subject(),
    )
}

fn note(world: &impl Commands) -> [u8; 4] {
    world.action().unwrap_or_default().0
}

fn at<T: Copy>(parts: &[T], place: u32) -> Option<T> {
    parts.get(usize::try_from(place).ok()?).copied()
}

fn distance_of_commanded(world: &impl Commands, place: Option<ReferenceKey>) -> f32 {
    let between = world.commanded().zip(place);
    between.map_or(0.0, |(actor, place)| world.distance_to(actor.into(), place, Reach::default()))
}

/// Of the subject, or if that is no actor, of whoever does what the player told them.
fn kind_of_command(world: &impl Commands, question: &Question<'_>) -> f32 {
    let commanded = world.commanded();
    subject(world, question)
        .or(commanded)
        .filter(|&actor| commanded.is_some() || world.obeys(actor))
        .and_then(|actor| world.kind_of_command(actor))
        .map_or(0.0, |kind| kind as f32)
}
