//! What the game tells players.

use f4_formats::plugin::Tag;

use crate::{Any, FormType, Link, condition::Conditions, record::Field};

/// A text for players, in a corner or in a box with buttons.
#[derive(Clone, Debug, PartialEq)]
pub struct Message {
    /// What is above the text.
    pub title: Option<String>,
    /// A shorter `title`.
    pub short_title: Option<String>,
    /// The text.
    pub text: Option<String>,
    /// A picture.
    pub icon: Option<Link<Any>>,
    /// The quest that it belongs to.
    pub quest: Option<Link<Any>>,
    /// A film that is shown with it.
    pub film: Option<String>,
    /// Bits for how it is shown: 1 for a box.
    pub flags: u32,
    /// How long it is shown if it is not a box, in seconds.
    pub time: u32,
    /// The buttons of the box.
    pub buttons: Vec<Button>,
}

/// A button of a [`Message`].
#[derive(Clone, Debug, PartialEq)]
pub struct Button {
    /// What it says.
    pub text: String,
    /// When it is there.
    pub conditions: Conditions,
}

impl Default for Message {
    fn default() -> Self {
        Self {
            title: None,
            short_title: None,
            text: None,
            icon: None,
            quest: None,
            film: None,
            flags: 0,
            time: 2,
            buttons: Vec::new(),
        }
    }
}

impl FormType for Message {
    const TAG: Tag = Tag(*b"MESG");

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"FULL" => self.title = Some(field.translated()),
            b"NNAM" => self.short_title = Some(field.translated()),
            b"DESC" => self.text = Some(field.description()),
            b"INAM" => self.icon = field.link(),
            b"QNAM" => self.quest = field.link(),
            b"SNAM" => self.film = Some(field.text()),
            b"DNAM" => field.set(&mut self.flags),
            b"TNAM" => field.set(&mut self.time),
            b"ITXT" => self.buttons.push(Button { text: field.translated(), conditions: Conditions::default() }),
            b"CTDA" | b"CIS1" | b"CIS2" => {
                // The original ignores those before the first button.
                match self.buttons.last_mut() {
                    Some(button) => button.conditions.read(field),
                    None => field.skip(),
                }
            }
            _ => {}
        }
    }
}
