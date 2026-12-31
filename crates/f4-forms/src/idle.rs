//! Animations that somebody can play for a while.

use f4_formats::plugin::Tag;

use crate::{Any, FormType, Link, condition::Conditions, record::Field};

/// An animation, or a group of them. They form trees.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Idle {
    /// When it can be played.
    pub conditions: Conditions,
    /// The file with the behavior that has the animation.
    pub behavior: Option<String>,
    /// The event that begins the animation.
    pub event: Option<String>,
    /// A file with an animation, instead of the one that the behavior has.
    pub animation: Option<String>,
    /// What it is below: another one of these, or an action.
    pub parent: Option<Link<Any>>,
    /// The one that comes before it, below the same parent.
    pub previous: Option<Link<Idle>>,
    /// How often it is repeated at least and at most.
    pub loops: [u8; 2],
    /// Bits for how it is chosen and played.
    pub flags: u8,
    /// How long it takes until it can be played again.
    pub replay_delay: u16,
}

impl FormType for Idle {
    const TAG: Tag = Tag(*b"IDLE");

    fn read(&mut self, field: &mut Field<'_>) {
        let text = |field: &mut Field<'_>, value: &mut Option<String>| {
            // The original keeps the old one if this one is empty.
            let text = field.text();
            if !text.is_empty() {
                *value = Some(text);
            }
        };
        match &field.tag.0 {
            b"CTDA" | b"CIS1" | b"CIS2" => self.conditions.read(field),
            b"DNAM" => text(field, &mut self.behavior),
            b"ENAM" => text(field, &mut self.event),
            b"GNAM" => text(field, &mut self.animation),
            b"ANAM" => {
                self.parent = field.link();
                self.previous = field.link();
            }
            b"DATA" => {
                field.set_all(&mut self.loops);
                field.set(&mut self.flags);
                // A byte without a meaning.
                field.bytes(1);
                field.set(&mut self.replay_delay);
            }
            _ => {}
        }
    }
}
