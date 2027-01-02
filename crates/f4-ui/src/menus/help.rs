//! Help with the controls: texts that come and go until the player has done what they are about.
//!
//! [`HelpMessages`] keeps them, and the HUD shows the current one: see
//! [`hud::messages`](crate::hud::messages). Saves have all of them.

use std::sync::Arc;

use f4_core::settings::settings;
use f4_forms::FormId;

use crate::names::{Named, Word};

settings! {
    /// Whether there is any help.
    pub struct Settings {
        /// Whether help is shown.
        is_shown: bool = Ini("bShowTutorials:Interface", true),
    }
}

/// Help that somebody asks for.
#[derive(Clone, Debug, PartialEq)]
pub struct Help {
    /// Its record.
    pub message: Option<FormId>,
    /// What the player has to do so that it ends: the name of an action, or whatever scripts call it. There is only one for
    /// each.
    pub event: Arc<str>,
    /// How long it is shown, in seconds. 0 and less is until the player has done it.
    pub seconds: f32,
    /// How many seconds after the beginning it comes again.
    pub pause: f32,
    /// How often it is shown. 0 and less is for ever.
    pub times: i32,
    /// The menu that has to be open. Empty for any time, and `NoMenu` for while the game is not paused.
    pub context: Arc<str>,
    /// Only help of one group is shown at a time. 0 is for none.
    pub group: i32,
    /// Whether it is a box, which is not shown at once.
    pub is_box: bool,
}

/// What a text for help looks like now.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Text {
    /// The text, with buttons in the place of actions.
    pub text: Arc<str>,
    /// For how many actions there is no button. With a gamepad, such help is left out.
    pub missing_buttons: u32,
}

/// Help that is shown now and then.
#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    /// Its record.
    pub message: Option<FormId>,
    /// See [`Help::event`].
    pub event: Arc<str>,
    /// What it says.
    pub text: Arc<str>,
    /// See [`Help::context`].
    pub context: Arc<str>,
    /// How long it is shown, in seconds.
    pub seconds: f32,
    /// How many seconds after the beginning it comes again.
    pub pause: f32,
    /// How often it is still shown.
    pub times_left: u32,
    /// How many seconds ago it was last shown, or came. Time only counts where it can be shown.
    pub elapsed: f32,
    /// See [`Help::group`].
    pub group: i32,
    /// Whether it still goes on.
    pub is_active: bool,
    /// Whether others are told when it is over.
    pub tells_end: bool,
}

impl Shown {
    /// The number for what is shown for ever.
    pub const ALWAYS: u32 = u32::MAX;

    fn new(help: Help, text: Arc<str>) -> Self {
        Self {
            message: help.message,
            event: help.event,
            text,
            context: help.context,
            seconds: if help.seconds > 0.0 { help.seconds } else { f32::MAX },
            pause: help.pause,
            times_left: u32::try_from(help.times).ok().filter(|times| *times > 0).unwrap_or(Self::ALWAYS),
            elapsed: 0.0,
            group: help.group,
            is_active: true,
            tells_end: true,
        }
    }
}

/// What the help has to know of the game.
pub trait Surroundings {
    /// Whether the game is paused by a menu.
    fn is_paused(&self) -> bool;

    /// Whether a menu is open.
    fn is_menu_open(&self, menu: &str) -> bool;

    /// Whether the player uses a gamepad.
    fn uses_gamepad(&self) -> bool;

    /// The text of a record, as it is now.
    fn text_of(&self, message: FormId) -> Text;
}

/// All help that goes on.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HelpMessages {
    /// Each that goes on.
    pub all: Vec<Shown>,
    /// The place of the one that is shown now.
    pub current: Option<usize>,
    /// The group of the one that is shown, or 0.
    pub group: i32,
    /// Whether texts have to be made anew, as buttons are different.
    is_stale: bool,
}

impl HelpMessages {
    /// What a save has.
    pub fn from_save(all: Vec<Shown>, current: Option<usize>, group: i32) -> Self {
        // The player can have another gamepad now.
        Self { all, current, group, is_stale: true }
    }

    /// Adds help, unless there is some for the same event. It is shown at once if nothing else is.
    pub fn add(&mut self, help: Help, settings: &Settings, game: &impl Surroundings) {
        if !settings.is_shown || self.all.iter().any(|other| is_event(other, &help.event)) {
            return;
        }
        let Text { text, missing_buttons } = help.message.map(|message| game.text_of(message)).unwrap_or_default();
        if missing_buttons > 0 && game.uses_gamepad() {
            return;
        }
        let is_box = help.is_box;
        self.all.push(Shown::new(help, text));
        if !is_box {
            self.show(self.all.len() - 1, game);
        }
    }

    /// The player does something. Ends the help for it, and tells others.
    pub fn act(&mut self, event: &str) {
        if let Some(place) = self.all.iter().position(|help| is_event(help, event)) {
            self.end(place);
        }
    }

    /// Ends the help for an event, without telling others.
    pub fn reset(&mut self, event: &str) {
        self.end_silently(|help| is_event(help, event));
    }

    /// Ends the help with a record, without telling others.
    pub fn end_message(&mut self, message: FormId) {
        self.end_silently(|help| help.message == Some(message));
    }

    /// Ends all help, without telling others.
    pub fn end_all(&mut self) {
        for place in 0..self.all.len() {
            if self.all[place].is_active {
                self.all[place].tells_end = false;
                self.end(place);
            }
        }
    }

    /// The buttons mean something else now, or the player uses another device.
    pub fn buttons_changed(&mut self) {
        self.is_stale = true;
    }

    /// Lets time go by, and gives the text that is shown now. The records of help that is over go to `over`.
    pub fn go_on(
        &mut self,
        seconds: f32,
        game: &impl Surroundings,
        over: &mut Vec<Option<FormId>>,
    ) -> Option<Arc<str>> {
        if std::mem::take(&mut self.is_stale) {
            for help in &mut self.all {
                if let Some(message) = help.message {
                    help.text = game.text_of(message).text;
                }
            }
        }
        let mut place = 0;
        while place < self.all.len() {
            if self.all[place].is_active {
                self.pass(place, seconds, game);
                place += 1;
            } else {
                let help = self.all.remove(place);
                if help.tells_end {
                    over.push(help.message);
                }
                self.current = self.current.map(|current| if place < current { current - 1 } else { current });
            }
        }
        let shown = self.current.and_then(|current| self.all.get(current));
        self.group = shown.map_or(0, |help| help.group);
        shown.map(|help| Arc::clone(&help.text))
    }

    /// Lets time go by for one of them.
    fn pass(&mut self, place: usize, seconds: f32, game: &impl Surroundings) {
        let is_current = self.current == Some(place);
        let help = &mut self.all[place];
        if is_in_context(help, game) {
            help.elapsed += seconds;
            if is_current && help.elapsed >= help.seconds {
                self.stop_showing();
            } else if !is_current && help.elapsed >= help.pause {
                self.show(place, game);
            }
        } else if is_current {
            // It was not seen to the end, so this time does not count.
            if help.times_left != Shown::ALWAYS {
                help.times_left += 1;
            }
            self.stop_showing();
        }
    }

    /// Shows one, if none is shown and its group may be.
    fn show(&mut self, place: usize, game: &impl Surroundings) {
        if self.current.is_some_and(|current| current < self.all.len()) {
            return;
        }
        let help = &mut self.all[place];
        if is_in_context(help, game) && (self.group == 0 || self.group == help.group) {
            help.times_left = help.times_left.wrapping_sub(1);
            help.elapsed = 0.0;
            self.current = Some(place);
        }
    }

    fn stop_showing(&mut self) {
        if let Some(help) = self.current.take().and_then(|current| self.all.get_mut(current)) {
            help.is_active = help.times_left != 0;
        }
    }

    fn end(&mut self, place: usize) {
        if self.current == Some(place) {
            self.all[place].times_left = 0;
            self.stop_showing();
        } else {
            self.all[place].is_active = false;
        }
    }

    fn end_silently(&mut self, is_meant: impl Fn(&Shown) -> bool) {
        if let Some(place) = self.all.iter().position(is_meant) {
            self.all[place].tells_end = false;
            self.end(place);
        }
    }
}

fn is_event(help: &Shown, event: &str) -> bool {
    help.event.eq_ignore_ascii_case(event)
}

fn is_in_context(help: &Shown, game: &impl Surroundings) -> bool {
    match &*help.context {
        "" => true,
        menu if menu.eq_ignore_ascii_case(Word::NoMenu.text()) => !game.is_paused(),
        menu => game.is_menu_open(menu),
    }
}

#[cfg(test)]
mod tests {
    use f4_forms::FormId;

    use super::{Help, HelpMessages, Settings, Shown, Surroundings, Text};

    struct Game {
        menu: &'static str,
        is_paused: bool,
    }

    impl Surroundings for Game {
        fn is_paused(&self) -> bool {
            self.is_paused
        }
        fn is_menu_open(&self, menu: &str) -> bool {
            self.menu == menu
        }
        fn uses_gamepad(&self) -> bool {
            true
        }
        fn text_of(&self, FormId(number): FormId) -> Text {
            Text { text: number.to_string().into(), missing_buttons: u32::from(number == 13) }
        }
    }

    const PLAYING: Game = Game { menu: "", is_paused: false };

    fn help(number: u32, times: i32) -> Help {
        Help {
            message: Some(FormId(number)),
            event: format!("event {number}").into(),
            seconds: 2.0,
            pause: 5.0,
            times,
            context: "".into(),
            group: 0,
            is_box: false,
        }
    }

    fn go_on(messages: &mut HelpMessages, seconds: f32, game: &Game) -> (Option<String>, usize) {
        let mut over = Vec::new();
        let text = messages.go_on(seconds, game, &mut over);
        (text.map(|text| text.to_string()), over.len())
    }

    #[test]
    fn help_comes_again_until_it_was_shown_often_enough() {
        let mut messages = HelpMessages::default();
        messages.add(help(1, 2), &Settings::default(), &PLAYING);
        let shown = [1.0; 9].map(|seconds| go_on(&mut messages, seconds, &PLAYING).0.is_some());
        // It comes again 5 seconds after it came.
        assert_eq!(shown, [true, false, false, false, true, true, false, false, false]);
        assert!(messages.all.is_empty());
    }

    #[test]
    fn what_the_player_has_done_needs_no_help() {
        let mut messages = HelpMessages::default();
        for number in [1, 1, 2, 13] {
            messages.add(help(number, 0), &Settings::default(), &PLAYING);
        }
        assert_eq!(messages.all.len(), 2, "each event counts once, and help without a button is left out");
        messages.act("EVENT 1");
        assert_eq!(go_on(&mut messages, 1.0, &PLAYING), (None, 1));
        messages.reset("event 2");
        assert_eq!(go_on(&mut messages, 1.0, &PLAYING), (None, 0));
    }

    #[test]
    fn help_for_a_menu_waits_for_it() {
        let mut messages = HelpMessages::default();
        messages.add(Help { context: "PipboyMenu".into(), ..help(1, 3) }, &Settings::default(), &PLAYING);
        messages.add(Help { context: "NoMenu".into(), ..help(2, 0) }, &Settings::default(), &PLAYING);
        assert_eq!(go_on(&mut messages, 0.5, &PLAYING).0.as_deref(), Some("2"));
        let in_menu = Game { menu: "PipboyMenu", is_paused: true };
        assert_eq!(go_on(&mut messages, 0.5, &in_menu), (None, 0));
        assert_eq!(go_on(&mut messages, 5.0, &in_menu).0.as_deref(), Some("1"));
        assert_eq!(messages.all[0].times_left, 2);
        assert_eq!(messages.all[1].times_left, Shown::ALWAYS, "it was not seen to the end");
    }
}
