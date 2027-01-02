//! Commands that change people, and the quests and talk that they are in.
//!
//! Each of them looks at what was typed and at who it is about, and then does [`Deed`]s one after the other. It asks and
//! acts through [`Society`], so that all of them can be compared with the original before the parts of the game exist
//! that they need. A command that needs one that does not exist says that it is not there yet.
//!
//! | Module | Commands |
//! |---|---|
//! | [`deeds`] | What commands can do, and what they have to know |
//! | `values` | Actor values, levels and classes |
//! | `life` | Who lives, who dies, and who is unconscious |
//! | `fights` | Fights, weapons, and being pushed around |
//! | `factions` | Factions, relationships, crimes and owners |
//! | `things` | What people have and wear, and leveled lists |
//! | `magic` | Spells, perks, and what magic looks like |
//! | `looks` | How people look, and their animations |
//! | `behavior` | What people do by themselves, and who rides on whom |
//! | `quests` | Quests and talk |
//! | `player` | What is only about the player |
//! | `society` | What the running game knows and can do of all this |

mod behavior;
pub mod deeds;
mod factions;
mod fights;
mod life;
mod looks;
mod magic;
mod player;
mod quests;
mod society;
mod things;
mod values;

use deeds::Known;
pub use deeds::{Deed, NotThereYet, Society};
use f4_forms::{FormId, Link};
use f4_script::console::{Argument, Call, Found};
use f4_world::{ActorKey, ReferenceKey};
pub use society::{Parts, QuestsNow};

use super::Running;

/// Carries out a command, and gives back the value that it has in an expression, or nothing if it fails. Some fail
/// without a word in the original, and here with a line that says so.
pub fn carry_out(game: &mut Running<'_>, call: &Call<'_>) -> Option<f32> {
    let lines_before = game.lines.len();
    let Ok(value) = change(game, call) else { return game.not_there_yet(call) };
    if value.is_none() && game.lines.len() == lines_before {
        game.lines.push(format!("{} failed.", call.command.name));
    }
    value
}

/// Carries out a command in any world. Gives back its value, or nothing if it fails as it does in the original.
///
/// # Errors
///
/// If it needs a part of the game that does not exist yet.
pub fn change<W: Society>(world: &mut W, call: &Call<'_>) -> Known<Option<f32>> {
    let asked = Asked { about: call.about.and_then(|id| world.reference(id)), call };
    values::carry_out(world, asked)
        .or_else(|| life::carry_out(world, asked))
        .or_else(|| fights::carry_out(world, asked))
        .or_else(|| factions::carry_out(world, asked))
        .or_else(|| things::carry_out(world, asked))
        .or_else(|| magic::carry_out(world, asked))
        .or_else(|| looks::carry_out(world, asked))
        .or_else(|| behavior::carry_out(world, asked))
        .or_else(|| quests::carry_out(world, asked))
        .or_else(|| player::carry_out(world, asked))
        .unwrap_or(Err(NotThereYet))
}

/// What came of a command: its value, or nothing if it failed.
type Outcome = Known<Option<f32>>;

/// The command did what it could. Most of them have no other value.
const DONE: Outcome = Ok(Some(0.0));

/// The command failed, and the lines behind it do not run.
const FAILED: Outcome = Ok(None);

/// A command whose reference was looked up.
#[derive(Clone, Copy)]
struct Asked<'a> {
    about: Option<ReferenceKey>,
    call: &'a Call<'a>,
}

impl<'a> Asked<'a> {
    fn name(self) -> &'a str {
        &self.call.command.name
    }

    /// The actor that the command is about, if it is one.
    fn somebody(self, world: &impl Society) -> Option<ActorKey> {
        world.actor(self.about?)
    }

    /// What the command is about, or the player if nothing is selected.
    fn about_or_player(self, world: &impl Society) -> Known<ReferenceKey> {
        match self.about {
            Some(about) => Ok(about),
            None => Ok(world.reference_of(world.player()?)),
        }
    }

    fn found(self, place: usize) -> Option<Found> {
        match self.call.arguments.get(place)? {
            Argument::Form(form) => Some(*form),
            _ => None,
        }
    }

    fn form(self, place: usize) -> Option<FormId> {
        self.found(place).map(|form| form.id)
    }

    fn link<T>(self, place: usize) -> Option<Link<T>> {
        self.form(place).map(Link::new)
    }

    fn reference(self, place: usize, world: &impl Society) -> Option<ReferenceKey> {
        world.reference(self.form(place)?)
    }

    fn actor(self, place: usize, world: &impl Society) -> Option<ActorKey> {
        world.actor(self.reference(place, world)?)
    }

    /// A whole number, or this one if it was left out.
    fn whole_or(self, place: usize, usual: i32) -> i32 {
        match self.call.arguments.get(place) {
            Some(Argument::Whole(number)) => *number,
            _ => usual,
        }
    }

    /// A whole number, or 0 if it was left out.
    fn whole(self, place: usize) -> i32 {
        self.whole_or(place, 0)
    }

    fn is_not_0(self, place: usize) -> bool {
        self.whole(place) != 0
    }

    /// A number, or this one if it was left out.
    fn number_or(self, place: usize, usual: f32) -> f32 {
        match self.call.arguments.get(place) {
            Some(Argument::Number(number)) => *number,
            _ => usual,
        }
    }

    fn number(self, place: usize) -> f32 {
        self.number_or(place, 0.0)
    }

    fn text(self, place: usize) -> &'a str {
        match self.call.arguments.get(place) {
            Some(Argument::Text(text)) => text,
            _ => "",
        }
    }
}

/// Does several deeds one after the other.
fn do_all(world: &mut impl Society, deeds: impl IntoIterator<Item = Deed>) -> Outcome {
    for deed in deeds {
        world.do_deed(deed)?;
    }
    DONE
}
