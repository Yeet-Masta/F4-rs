//! What the player can do with a thing beside using it. Perks add such choices, such as to hack a robot.

/// What perks add for the thing that the player looks at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choices<C> {
    /// The choices that perks add, in the order of the perks.
    pub added: Vec<C>,
    /// Whether the first of them takes the place of using the thing.
    pub replaces_use: bool,
}

/// What a button does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice<C> {
    /// It uses the thing.
    Use,
    /// It does what a perk added.
    Added(C),
}

impl<C> Default for Choices<C> {
    fn default() -> Self {
        Self { added: Vec::new(), replaces_use: false }
    }
}

impl<C> Choices<C> {
    /// Whether perks are asked for choices. They are not for things out of reach while a companion waits for a command,
    /// unless it is the companion.
    pub fn are_there(commands: bool, is_companion: bool, is_close: bool) -> bool {
        !commands || is_companion || is_close
    }

    /// What the prompt says for a button, by its number from 0. Without choices it has one line only, and this is
    /// nothing.
    pub fn shown(&self, button: usize) -> Option<Choice<&C>> {
        if self.added.is_empty() { None } else { self.pressed(button) }
    }

    /// What happens when a button is let go.
    pub fn pressed(&self, button: usize) -> Option<Choice<&C>> {
        let index = if self.replaces_use {
            button
        } else {
            match button.checked_sub(1) {
                Some(index) => index,
                None => return Some(Choice::Use),
            }
        };
        self.added.get(index).map(Choice::Added)
    }
}

/// The last line of a text, which is what the prompt says for using a thing beside other choices.
pub fn last_line(text: &str) -> &str {
    text.rsplit('\n').next().unwrap_or(text)
}
