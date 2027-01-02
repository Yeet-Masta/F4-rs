//! Messages in the corner, such as what the player picks up.
//!
//! They wait in the [`Corner`], and the [`MessageList`] of the movie takes one after the other when it has room. They also
//! wait while something else is at their place, and while the console is open.

use std::{collections::VecDeque, sync::Arc};

use f4_core::{name::Name, settings::settings};

use super::{
    Scene, Widget,
    modes::Part,
    notifications::{Countdown, Host, fits_mode},
    panel::Panel,
    values::{Fact, Watch},
};
use crate::{
    movie::{Object, Value},
    names::{GameMenu, Named},
    objects::{self, Clip},
};

settings! {
    /// Which messages are shown.
    pub struct Showing {
        /// Whether any are.
        is_on: bool = Ini("bShowHUDMessages:Interface", true),
        /// For how many milliseconds the same message does not come again. Only time in which one can see messages counts.
        pause: u32 = Ini("uHUDMessageThrottleTimeMS:Interface", 5000),
    }
}

/// Something that the game says in the corner.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    /// What one reads.
    pub text: Arc<str>,
    /// What one hears when it appears.
    pub sound: Option<Name>,
    /// Whether it does not come again while the same text is shown, or was shown [just before](Showing::pause).
    pub comes_once: bool,
    /// Whether the movie is told that it is a warning. That is said of nearly all.
    pub is_warning: bool,
    /// Whether it is about a radio station, which has a picture of its own.
    pub is_radio: bool,
}

impl Note {
    /// What nearly everybody in the game uses.
    pub fn new(text: impl Into<Arc<str>>) -> Self {
        Self { text: text.into(), sound: None, comes_once: true, is_warning: true, is_radio: false }
    }

    /// The player can hear a station, or cannot any more.
    pub fn radio(text: impl Into<Arc<str>>) -> Self {
        Self { is_warning: false, is_radio: true, ..Self::new(text) }
    }

    /// What is said about a change of the player's things. Whoever does something for which the game is silent, such as
    /// equipping somebody at the beginning, does not ask for it.
    pub fn item(change: &ItemChange, texts: &ItemTexts) -> Self {
        /// The original has room for so many bytes.
        const LONGEST: usize = 259;
        let ItemChange { name, count, is_added } = change;
        let what = if *is_added { &texts.added } else { &texts.removed };
        let text = if *count > 1 { format!("{name} ({count}) {what}") } else { format!("{name} {what}") };
        Self::new(&text[..text.floor_char_boundary(LONGEST)])
    }
}

/// The words for changes of the player's things, from the game's settings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ItemTexts {
    /// `sAddItemtoInventory`
    pub added: Arc<str>,
    /// `sRemoveItemfromInventory`
    pub removed: Arc<str>,
}

/// The player has more or fewer things of one kind than before.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ItemChange {
    /// The name of the thing, as lists show it.
    pub name: Arc<str>,
    /// How many.
    pub count: u32,
    /// Whether the player has them now, and did not before.
    pub is_added: bool,
}

/// Collects what is taken from several stacks of things at once, so that the player reads each name once.
#[derive(Clone, Debug, Default)]
pub struct Removals(Vec<ItemChange>);

impl Removals {
    /// Takes `count` things with this name from a stack.
    pub fn add(&mut self, name: &Arc<str>, count: u32) {
        if count == 0 {
            return;
        }
        match self.0.iter_mut().find(|change| change.name == *name) {
            Some(change) => change.count = change.count.wrapping_add(count),
            None => self.0.push(ItemChange { name: Arc::clone(name), count, is_added: false }),
        }
    }

    /// What was taken, in the order in which the names came.
    pub fn into_changes(self) -> Vec<ItemChange> {
        self.0
    }
}

/// Stands for the order to take all messages away.
#[derive(Clone, Copy, Debug)]
struct Cleared;

/// The messages that wait for their turn.
#[derive(Debug, Default)]
pub struct Corner {
    waiting: VecDeque<Note>,
    /// The one that the movie gets next, or got last.
    next: Fact<Note>,
    /// Texts that were sent, with how long they do not come again. The oldest is first.
    resting: VecDeque<(Arc<str>, Countdown)>,
    cleared: Fact<Cleared>,
    /// Whether the movie has room for another one.
    has_room: bool,
    is_showing: bool,
}

impl Corner {
    /// Takes a message, if it is not one that was just there.
    pub fn add(&mut self, note: Note, showing: &Showing) {
        if !showing.is_on || note.text.is_empty() || (note.comes_once && self.is_resting(&note.text)) {
            return;
        }
        if note.comes_once {
            self.resting.push_back((Arc::clone(&note.text), Countdown::new(showing.pause)));
        }
        self.waiting.push_back(note);
    }

    fn is_resting(&self, text: &str) -> bool {
        let next = self.next.get().map(|note| &note.text);
        let mut others = self.resting.iter().map(|(text, _)| text);
        next.is_some_and(|next| next.eq_ignore_ascii_case(text)) || others.any(|other| other.eq_ignore_ascii_case(text))
    }

    /// Takes all messages away, also those that are shown.
    pub fn clear(&mut self) {
        self.waiting.clear();
        self.resting.clear();
        self.next.forget();
        self.cleared.tell(Cleared);
    }

    /// Whether the player reads any now.
    pub fn is_showing(&self) -> bool {
        self.is_showing
    }

    /// The message that the movie gets next, or got last.
    pub fn next(&self) -> &Fact<Note> {
        &self.next
    }

    /// Goes on for a frame in which nothing keeps messages from being shown.
    pub(super) fn update(&mut self, seconds: f32) {
        for (_, rest) in &mut self.resting {
            rest.go_on(seconds);
        }
        while self.resting.pop_front_if(|(_, rest)| rest.is_over()).is_some() {}

        if !self.has_room {
            return;
        }
        if let Some(note) = self.waiting.pop_front() {
            self.next.tell(note);
            // The movie says so again in each frame. While there is none, all others wait.
            self.has_room = false;
        } else if !self.is_showing {
            self.next.forget();
        }
    }
}

/// Shows the messages.
#[derive(Debug)]
pub struct MessageList {
    panel: Panel,
    /// What the movie has not begun to show.
    list: Option<Object>,
    next: Watch<Note>,
    cleared: Watch<Cleared>,
}

impl MessageList {
    /// Makes it from what it is in the movie.
    pub fn new<E: Host>(scene: &mut Scene<'_, '_, E>, clip: Clip) -> Self {
        let list = scene.reach.movie.member(clip.object(), "MessageArray").object().cloned();
        let corner = &mut scene.reach.engine.told().corner;
        (corner.has_room, corner.is_showing) = (false, false);
        Self { panel: scene.panel(clip, Part::Messages), list, next: Watch::default(), cleared: Watch::default() }
    }

    fn clear<E: Host>(&mut self, scene: &mut Scene<'_, '_, E>) {
        self.panel.hide();
        if let Some(list) = &self.list {
            objects::clear(scene.reach.movie, list);
        }
        // What the movie would do with `true` was not looked at. The original never says it here.
        scene.with_movie(|movie, game| {
            movie.invoke(self.panel.clip().object(), "RemoveMessages", &[false.into()], game);
        });
    }

    /// Gives the movie the next message, if it has begun with all others.
    fn add_next<E: Host>(&mut self, scene: &mut Scene<'_, '_, E>) {
        let Some(list) = self.list.as_ref().filter(|_| !self.has_more(scene)) else { return };
        let news = self.next.news(&scene.reach.engine.told().corner.next).flatten().cloned();
        if let Some(Note { text, sound, is_warning, is_radio, .. }) = news {
            let arguments = [text.into(), is_warning.into(), is_radio.into()];
            let item = scene.reach.movie.construct("HUDMessageItemData", &arguments);
            objects::push(scene.reach.movie, list, item);
            scene.play(sound);
        }
    }

    fn has_more<E: Host>(&self, scene: &mut Scene<'_, '_, E>) -> bool {
        self.list.as_ref().is_some_and(|list| scene.reach.movie.member(list, "length").unsigned() > 0)
    }
}

impl<E: Host> Widget<E> for MessageList {
    fn panel(&mut self) -> &mut Panel {
        &mut self.panel
    }

    fn update(&mut self, scene: &mut Scene<'_, '_, E>) {
        if let Some(Some(Cleared)) = self.cleared.news(&scene.reach.engine.told().corner.cleared) {
            self.clear(scene);
        }
        let is_covered = scene.reach.engine.told().covers_messages();
        if !is_covered && fits_mode(scene, Part::Messages) && !scene.reach.is_open(GameMenu::Console.name()) {
            self.add_next(scene);
            scene.with_movie(|movie, game| movie.invoke(self.panel.clip().object(), "Update", &[], game));
        }

        let mut member = |name| -> Value { scene.reach.movie.member(self.panel.clip().object(), name) };
        let is_showing = member("ShownCount").integer() > 0;
        let can_add = member("CanAddMessage").is_true();
        self.panel.set_shown(is_showing && !is_covered);
        let has_room = can_add && !self.has_more(scene);
        let corner = &mut scene.reach.engine.told().corner;
        (corner.has_room, corner.is_showing) = (has_room, is_showing);
        self.panel.update(scene.reach.movie, &scene.now);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::{Corner, ItemChange, ItemTexts, Note, Removals, Showing};

    #[test]
    fn the_same_text_rests_in_any_case() {
        let showing = Showing::default();
        let mut corner = Corner::default();
        for text in ["Too heavy", "TOO HEAVY", "", "Saved"] {
            corner.add(Note::new(text), &showing);
        }
        corner.add(Note { comes_once: false, ..Note::new("Saved") }, &showing);
        let mut shown = Vec::new();
        for _ in 0..4 {
            corner.has_room = true;
            corner.update(1.0);
            shown.push(corner.next.get().map(|note| note.text.to_string()));
        }
        // Nothing is shown, as there is no movie, so that the last one is forgotten.
        assert_eq!(shown, [Some("Too heavy".into()), Some("Saved".into()), Some("Saved".into()), None]);
        corner.add(Note::new("too heavy"), &showing);
        assert!(corner.waiting.is_empty());
        corner.update(1.0);
        corner.add(Note::new("too heavy"), &showing);
        assert_eq!(corner.waiting.len(), 1);
    }

    #[test]
    fn what_is_shown_does_not_come_again() {
        let without_pause = Showing { pause: 0, ..Showing::default() };
        let mut corner = Corner { has_room: true, ..Corner::default() };
        corner.add(Note::new("Too heavy"), &without_pause);
        corner.update(0.1);
        for (text, is_new) in [("TOO HEAVY", false), ("Saved", true)] {
            let before = corner.waiting.len();
            corner.add(Note::new(text), &without_pause);
            assert_eq!(corner.waiting.len() > before, is_new, "{text}");
        }
    }

    #[test]
    fn messages_wait_for_the_movie() {
        let mut corner = Corner { has_room: true, ..Corner::default() };
        for text in ["First", "Second"] {
            corner.add(Note::new(text), &Showing::default());
        }
        // The HUD closes after it had room for one.
        for _ in 0..3 {
            corner.update(0.1);
        }
        assert_eq!(corner.next.get().map(|note| &*note.text), Some("First"));
        assert_eq!(corner.waiting.len(), 1);
    }

    #[test]
    fn things_of_one_name_are_counted_together() {
        let mut removals = Removals::default();
        let (fuse, screw): (Arc<str>, Arc<str>) = ("Fuse".into(), "Screw".into());
        for (name, count) in [(&fuse, 1), (&screw, 1), (&fuse, 2), (&fuse, 0)] {
            removals.add(name, count);
        }
        let texts = ItemTexts { added: "Added".into(), removed: "Removed".into() };
        let notes: Vec<_> = removals.into_changes().iter().map(|change| Note::item(change, &texts).text).collect();
        assert_eq!(notes, [Arc::from("Fuse (3) Removed"), Arc::from("Screw Removed")]);
        let long = ItemChange { name: "\u{e9}".repeat(200).into(), count: 1, is_added: true };
        assert_eq!(Note::item(&long, &texts).text.len(), 258);
    }
}
