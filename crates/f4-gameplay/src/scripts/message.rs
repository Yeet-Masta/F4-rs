//! Functions of `Message`: what the player is told, in a corner, in a box with buttons, or as help with the controls.

mod numbers;

use std::sync::Arc;

use f4_core::name::Name;
use f4_forms::{Link, condition::Conditions, message};
use f4_script::{Call, Natives, Object, Waiting};

pub use self::numbers::{MOST_NUMBERS, with_numbers};
use super::{Basics, classes::Message, complain_about, link};

/// Who shows messages.
pub trait Screen: Basics {
    /// The text of a message in the language of the player, with what its tags stand for: names from its quest, and
    /// buttons of the gamepad or the keyboard.
    fn text_of(&self, message: Link<message::Message>) -> String;

    /// Whether conditions are true for the player.
    fn holds_for_player(&self, conditions: &Conditions) -> bool;

    /// Shows a text in the corner.
    fn show_notice(&mut self, text: &str);

    /// Shows a box with a text and buttons. `waiting` wants to know which one was pressed, counted from 0. A button that
    /// cannot be pressed now is only a space, and counts too.
    fn show_box(&mut self, text: String, buttons: Vec<String>, waiting: Waiting<i32>);

    /// Shows help with the controls, now and then until the player did what it is about.
    fn show_help(&mut self, help: Help);

    /// Ends help with this message.
    fn end_help(&mut self, message: Link<message::Message>);

    /// Ends all help.
    fn end_all_help(&mut self);

    /// Lets help for an event be shown as often again as at first.
    fn reset_help(&mut self, event: &str);
}

/// Help with the controls.
#[derive(Clone, Debug, PartialEq)]
pub struct Help {
    /// What it says.
    pub message: Link<message::Message>,
    /// What the player has to do so that it ends, such as `Jump`.
    pub event: Arc<str>,
    /// How long it is shown, in seconds.
    pub seconds: f32,
    /// How long it is hidden after that.
    pub pause: f32,
    /// How often it is shown at most.
    pub times: i32,
    /// The controls with which it is shown, such as those of a menu. Empty for all.
    pub context: Arc<str>,
    /// Which one is shown if there are several.
    pub priority: i32,
}

/// Adds the functions of this class.
pub fn add_to<W: Screen>(natives: &mut Natives<W>) {
    natives
        .class::<Message>()
        .method("Show", show)
        .method("ShowAsHelpMessage", show_as_help)
        .method("UnshowAsHelpMessage", end_help)
        .function("ClearHelpMessages", |_: &mut Call<'_>, world: &mut W| world.end_all_help())
        .function("ResetHelpMessage", |_: &mut Call<'_>, world: &mut W, event: Arc<str>| world.reset_help(&event));
}

/// `int Function Show(float afArg1 = 0.0, [...] float afArg9 = 0.0) native`, with numbers for the text.
///
/// It gives the button that was pressed. For a message in the corner, that is -1 at once.
#[expect(clippy::too_many_arguments, reason = "scripts give all of them")]
fn show<W: Screen>(
    call: &mut Call<'_>,
    world: &mut W,
    message: Object<Message>,
    a: f32,
    b: f32,
    c: f32,
    d: f32,
    e: f32,
    f: f32,
    g: f32,
    h: f32,
    i: f32,
) -> Option<Waiting<i32>> {
    const IS_BOX: u32 = 1;
    const IN_CORNER: i32 = -1;

    let message = link(Some(message))?;
    let plain = world.text_of(message);
    let text = with_numbers(&plain, [a, b, c, d, e, f, g, h, i]).unwrap_or_else(|| {
        let problem = "contains an invalid message format string and so will not have numbers inserted";
        complain_about(call, world, message.id, problem);
        plain
    });
    let waiting = call.waiting();
    if world.forms().get(message).is_some_and(|message| message.data.flags & IS_BOX != 0) {
        let buttons = buttons(world, message);
        world.show_box(text, buttons, waiting);
    } else {
        if !text.is_empty() {
            world.show_notice(&text);
        }
        world.requests().push(waiting.done(IN_CORNER));
    }
    Some(waiting)
}

/// The buttons of a box. Those whose conditions are not true are a space. If there is none otherwise, "OK" comes last.
fn buttons(world: &impl Screen, message: Link<message::Message>) -> Vec<String> {
    let all = world.forms().get(message).map_or(&[][..], |message| &message.data.buttons);
    let is_shown: Vec<_> = all.iter().map(|button| world.holds_for_player(&button.conditions)).collect();
    let text = |(button, is_shown): (&message::Button, &bool)| {
        let text = if *is_shown { button.text.as_str() } else { " " };
        text.to_owned()
    };
    let mut buttons: Vec<_> = all.iter().zip(&is_shown).map(text).collect();
    if !is_shown.contains(&true) {
        buttons.push(world.forms().settings.text(Name::new("sOk")).unwrap_or("OK").to_owned());
    }
    buttons
}

/// `Function ShowAsHelpMessage(string asEvent, float afDuration, float afInterval, int aiMaxTimes, string asContext = "",
/// int aiPriority = 0) native`
#[expect(clippy::too_many_arguments, reason = "scripts give all of them")]
fn show_as_help<W: Screen>(
    _: &mut Call<'_>,
    world: &mut W,
    message: Object<Message>,
    event: Arc<str>,
    seconds: f32,
    pause: f32,
    times: i32,
    context: Arc<str>,
    priority: i32,
) {
    if let Some(message) = link(Some(message)) {
        world.show_help(Help { message, event, seconds, pause, times, context, priority });
    }
}

/// `Function UnshowAsHelpMessage() native`
fn end_help<W: Screen>(_: &mut Call<'_>, world: &mut W, message: Object<Message>) {
    if let Some(message) = link(Some(message)) {
        world.end_help(message);
    }
}
