//! What commands need from the running game.

use f4_forms::FormId;

use super::{
    compile::Origin,
    forms::{Forms, Found},
    group::Group,
    own::{Session, is_own},
    table::Command,
};

/// What a command gets for a parameter.
#[derive(Clone, Debug, PartialEq)]
pub enum Argument {
    /// Nothing, as somebody typed `0` for a form. What is left out behind the last argument is not in the list at all.
    Nothing,
    /// A text.
    Text(String),
    /// A whole number, or one of a few words by its place. What the number means is in the
    /// [kind](super::Kind) of the parameter.
    Whole(i32),
    /// A number.
    Number(f32),
    /// A form.
    Form(Found),
    /// `X`, `Y` or `Z`.
    Axis(char),
    /// How somebody moves: how fast, and where to.
    Movement([u32; 2]),
}

/// A command that is carried out.
#[derive(Clone, Copy, Debug)]
pub struct Call<'a> {
    /// The command.
    pub command: &'a Command,
    /// The reference that it is about. It is there if the command needs one.
    pub about: Option<FormId>,
    /// What stands behind it.
    pub arguments: &'a [Argument],
}

/// What a command answers.
#[derive(Clone, Debug, PartialEq)]
pub struct Answer {
    /// The value that it has in an expression.
    pub value: f32,
    /// What the console prints, if it is something else than the value.
    pub line: Option<String>,
}

impl From<f32> for Answer {
    fn from(value: f32) -> Self {
        Self { value, line: None }
    }
}

/// The running game, as far as commands show or change it: one method for each [`Group`] of them.
///
/// Each method gives back the value that the command has in an expression, or nothing if it fails. Then the lines behind
/// it do not run. Commands print with [`print`](Self::print) what they have to say.
pub trait World: Forms {
    /// Writes a line into the console.
    fn print(&mut self, line: &str);

    /// The value of a global.
    fn global(&self, global: FormId) -> f32;

    /// Changes a global.
    fn set_global(&mut self, global: FormId, value: f32);

    /// Answers a question, which most of the time is one that conditions ask too. The console prints the answer.
    fn answer(&mut self, call: &Call<'_>) -> Option<Answer>;

    /// Changes people, quests or talk.
    fn change_people(&mut self, call: &Call<'_>) -> Option<f32>;

    /// Changes things, places, weather or time.
    fn change_world(&mut self, call: &Call<'_>) -> Option<f32>;

    /// Shows or changes scripts.
    fn change_scripts(&mut self, call: &Call<'_>) -> Option<f32>;

    /// Shows or changes what the game knows.
    fn change_state(&mut self, call: &Call<'_>) -> Option<f32>;

    /// Changes what one sees and hears.
    fn change_display(&mut self, call: &Call<'_>) -> Option<f32>;

    /// Carries out a command that is empty in the released game, and only has a name and help there.
    ///
    /// What was typed behind it can be wrong: then the arguments end before it. As in the original, nothing has to come of
    /// such a command.
    fn carry_out_empty(&mut self, _: &Call<'_>) -> Option<f32> {
        Some(0.0)
    }

    /// Everything in the world that is loaded, but for the player.
    fn references_around(&self) -> Vec<FormId>;

    /// The text of a batch file with this path from the folder of the game, if there is one.
    fn batch_file(&mut self, path: &str) -> Option<String>;

    /// Whether it is time for a block of a script, such as `begin GameMode`. What one types has none as a rule.
    fn is_time_for(&mut self, block: &Call<'_>) -> bool;
}

/// Hands a command to the method for its group. `origin` says whether an answer is for the console.
pub(super) fn carry_out(
    world: &mut (impl World + ?Sized),
    session: &mut Session,
    call: &Call<'_>,
    origin: Origin,
) -> Option<f32> {
    if is_own(&call.command.name) {
        return session.carry_out(call, origin, world);
    }
    match call.command.group {
        Group::Answers => {
            let Answer { value, line } = world.answer(call)?;
            if origin == Origin::Console {
                world.print(&line.unwrap_or_else(|| format!("{} >> {value:.2}", call.command.name)));
            }
            Some(value)
        }
        Group::People => world.change_people(call),
        Group::World => world.change_world(call),
        Group::Scripts => world.change_scripts(call),
        Group::State => world.change_state(call),
        Group::Display => world.change_display(call),
        Group::Silent => world.carry_out_empty(call),
        Group::Gone => None,
    }
}
