//! Keys that count again and again while they are down.

use f4_core::{name::Name, settings::settings};

use crate::menu::Action;

settings! {
    /// How often keys count that are down.
    pub struct Repeating {
        /// How many seconds pass before one counts for the second time.
        first: f32 = Ini("fLooksMenuDirectionRepeatRateLong:Interface", 0.2),
        /// How many seconds pass each time after that.
        others: f32 = Ini("fLooksMenuDirectionRepeatRateShort:Interface", 0.05),
    }
}

/// The bumpers of a gamepad.
const BUMPERS: [&str; 2] = ["LShoulder", "RShoulder"];
const TRIGGERS: [&str; 2] = ["LTrigger", "RTrigger"];
const SIDEWAYS: [&str; 4] = ["Left", "Right", "KeyLeft", "KeyRight"];
const UP_AND_DOWN: [&str; 4] = ["Up", "Down", "KeyUp", "KeyDown"];

fn is_one_of(key: &str, keys: &[&str]) -> bool {
    keys.iter().any(|other| key.eq_ignore_ascii_case(other))
}

/// Whether the movie is told for how long a key is down.
pub(super) fn is_timed(key: &str) -> bool {
    is_one_of(key, &BUMPERS) || is_one_of(key, &["KeyLeft", "KeyRight"])
}

/// What a key did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Press {
    /// It went down or up.
    Changed,
    /// It is down, and nothing happens.
    Waits,
    /// It counts once more.
    Counts(Name),
}

/// Keys that share a time. Only one of them counts.
#[derive(Clone, Copy, Debug, Default)]
struct Keys {
    /// The one that is down.
    down: Option<Name>,
    /// When it counts again, in seconds.
    next: f32,
}

/// Which keys count again at the moment.
#[derive(Clone, Copy, Debug)]
pub(super) struct Repeats {
    /// Bumpers and triggers, keys for the sides, and keys for up and down.
    groups: [Keys; 3],
    /// Whether the player changes a region with all keys.
    is_sculpting: bool,
    /// Whether the player chooses something in a list.
    is_choosing: bool,
    has_bumpers: bool,
}

impl Default for Repeats {
    fn default() -> Self {
        Self { groups: Default::default(), is_sculpting: false, is_choosing: false, has_bumpers: true }
    }
}

impl Repeats {
    const SIDEWAYS: usize = 1;
    const UP_AND_DOWN: usize = 2;

    /// Whether a key counts again now if it stays down.
    pub fn takes(&self, key: &str) -> bool {
        if self.has_bumpers && is_one_of(key, &BUMPERS) {
            return true;
        }
        if self.is_sculpting {
            // Somebody who goes sideways cannot go up at the same time.
            return is_one_of(key, &TRIGGERS)
                || is_one_of(key, &SIDEWAYS) && self.groups[Self::UP_AND_DOWN].down.is_none()
                || is_one_of(key, &UP_AND_DOWN) && self.groups[Self::SIDEWAYS].down.is_none();
        }
        self.is_choosing && (is_one_of(key, &TRIGGERS) || is_one_of(key, &["KeyLeft", "KeyRight"]))
    }

    /// Takes a key at a time in seconds.
    pub fn press(&mut self, action: &Action, now: f32, repeating: &Repeating) -> Press {
        let group = if is_one_of(&action.name, &SIDEWAYS) {
            Self::SIDEWAYS
        } else if is_one_of(&action.name, &UP_AND_DOWN) {
            Self::UP_AND_DOWN
        } else {
            0
        };
        let keys = &mut self.groups[group];
        if action.is_new() && keys.down != Some(action.name) {
            *keys = Keys { down: Some(action.name), next: now + repeating.first };
            return Press::Changed;
        }
        if action.is_released() {
            keys.down = None;
            return Press::Changed;
        }
        if action.value != 0.0 && action.held >= 0.0 && now > keys.next {
            keys.next = now + repeating.others;
            // One that went down before it could count is none, which the movie hears of all the same.
            return Press::Counts(keys.down.unwrap_or_else(|| Name::new("")));
        }
        Press::Waits
    }

    /// Begins or ends changing a region.
    ///
    /// A trigger that is down stays so for us, as in the original, which only tries to forget it. That holds for bumpers
    /// in [`set_bumpers`](Self::set_bumpers), too.
    pub fn set_sculpting(&mut self, is_on: bool) {
        if self.is_sculpting != is_on {
            self.is_sculpting = is_on;
            if !is_on {
                self.groups[Self::SIDEWAYS].down = None;
                self.groups[Self::UP_AND_DOWN].down = None;
            }
        }
    }

    /// Whether the player changes a region.
    pub fn is_sculpting(&self) -> bool {
        self.is_sculpting
    }

    /// Begins or ends choosing something in a list.
    pub fn set_choosing(&mut self, is_on: bool) {
        if self.is_choosing != is_on {
            self.is_choosing = is_on;
            if !is_on {
                self.groups[Self::SIDEWAYS].down = None;
            }
        }
    }

    /// Says whether bumpers count again.
    pub fn set_bumpers(&mut self, is_on: bool) {
        self.has_bumpers = is_on;
    }
}

#[cfg(test)]
mod tests {
    use f4_core::name::Name;

    use super::{Press, Repeating, Repeats};
    use crate::menu::Action;

    fn key(name: &str, value: f32, held: f32) -> Action {
        Action { name: Name::new(name), value, held, is_forbidden: false }
    }

    #[test]
    fn keys_count_again_after_a_while() {
        let (mut repeats, repeating) = (Repeats::default(), Repeating::default());
        let mut press = |value, held, now| repeats.press(&key("LShoulder", value, held), now, &repeating);
        assert_eq!(press(1.0, 0.0, 10.0), Press::Changed);
        assert_eq!(press(1.0, 0.1, 10.1), Press::Waits);
        assert_eq!(press(1.0, 0.25, 10.25), Press::Counts(Name::new("LShoulder")));
        assert_eq!(press(1.0, 0.28, 10.28), Press::Waits);
        assert_eq!(press(1.0, 0.31, 10.31), Press::Counts(Name::new("LShoulder")));
        assert_eq!(press(0.0, 0.32, 10.32), Press::Changed);
    }

    #[test]
    fn regions_change_in_one_direction_at_a_time() {
        let (mut repeats, repeating) = (Repeats::default(), Repeating::default());
        assert!(!repeats.takes("Left") && !repeats.takes("LTrigger"));
        repeats.set_sculpting(true);
        assert!(repeats.takes("Left") && repeats.takes("Up"));
        repeats.press(&key("Left", 1.0, 0.0), 1.0, &repeating);
        assert!(!repeats.takes("Up") && repeats.takes("Right"));
        repeats.press(&key("Left", 0.0, 0.3), 1.3, &repeating);
        repeats.press(&key("Up", 1.0, 0.0), 1.4, &repeating);
        assert!(repeats.takes("Down") && !repeats.takes("Right"));
        repeats.set_sculpting(false);
        repeats.set_choosing(true);
        assert!(repeats.takes("KeyLeft") && !repeats.takes("Left"));
        repeats.set_bumpers(false);
        assert!(!repeats.takes("LShoulder"));
    }
}
