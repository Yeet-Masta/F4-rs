//! What the HUD knows about what one looks at, from one change to the next.

use f4_core::name::Name;
use f4_platform::input::{controls::Context, event::Press};
use f4_world::ReferenceKey;

use super::{rules::Prompt, sight::Sight};
use crate::hud::{
    crosshair::{Aim, IsCrime},
    values::Fact,
};

/// What the key for using things would use, as far as the HUD says something about it. Nothing for a door that one
/// passes without using it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InReach(pub Option<ReferenceKey>);

/// What the rest of the game has to do when what one looks at has changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Told {
    /// The keys do no longer what this says.
    RemoveKeys(Context),
    /// The keys do what this says.
    AddKeys(Context),
}

/// Keeps what the HUD says about what one looks at.
///
/// It has to look [again](Self::look) whenever something changes that a [`Sight`] has, and when the HUD opens.
#[derive(Clone, Debug, Default)]
pub struct Finder {
    /// What one reads, or nothing.
    pub prompt: Fact<Prompt>,
    /// Whether using it is a crime.
    pub is_crime: Fact<IsCrime>,
    /// What the key for using things would use.
    pub in_reach: Fact<InReach>,
    /// What the crosshair is for.
    pub aim: Fact<Aim>,
    context: Option<Context>,
    /// The action whose button is down.
    pressed: Option<Name>,
}

impl Finder {
    /// The two actions that [choices](super::sight::Sight::choices) have, in their order.
    const ACTIONS: [&str; 2] = ["SpecialActivate", "SecondaryActivate"];

    /// Finds out anew what to say.
    pub fn look<S>(&mut self, sight: &Sight<'_, S>) -> Vec<Told> {
        let mut told = Vec::new();
        if let Some(shown) = sight.shown() {
            let is_other_context = self.context != shown.context;
            if is_other_context {
                told.extend(self.context.map(Told::RemoveKeys));
                told.extend(shown.context.map(Told::AddKeys));
                self.context = shown.context;
            }
            self.prompt.tell(shown.prompt);
            self.is_crime.update(IsCrime(shown.is_crime));
            let is_other_thing = self.in_reach.update(InReach(shown.target));
            if is_other_context || is_other_thing {
                self.pressed = None;
            }
        } else {
            told.extend(self.context.take().map(Told::RemoveKeys));
            self.pressed = None;
            self.prompt.forget();
            self.is_crime.forget();
            self.in_reach.forget();
        }
        self.aim.update(sight.aim());
        told
    }

    /// Takes a button, and says which of the [choices](super::sight::Sight::choices) the player has made, if any.
    ///
    /// A button counts when it is let go, if it went down while the player looked at the same thing.
    pub fn press(&mut self, action: Name, press: &Press) -> Option<usize> {
        self.prompt.get()?;
        let choice = Self::ACTIONS.iter().position(|name| Name::new(name) == action)?;
        if press.is_new() {
            self.pressed = Some(action);
            return None;
        }
        let is_let_go = press.is_released() && press.held >= 0.0;
        let pressed = self.pressed.take_if(|_| is_let_go)?;
        (pressed == action).then_some(choice)
    }
}
