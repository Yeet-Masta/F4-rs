//! What a player does in the menu for building, and what happens around them.

use f4_core::random::Random;
use f4_ui::{
    menus::workshop::{Hand, News},
    names::Named,
};
use glam::Vec2;

use crate::stage::pick;

/// Something that happens.
#[derive(Clone, Debug)]
pub enum Step {
    Act {
        action: &'static str,
        value: f32,
        held: f32,
        is_forbidden: bool,
    },
    Hand(Hand),
    /// The player looks at something else, or at something else about it.
    Look {
        is_other: bool,
    },
    Tell(News),
    /// Time passes, and some models come.
    Wait(u64),
    Change,
    /// The player chooses other colors.
    Recolor,
}

/// All actions that mean something to the menu, and one that does not.
const ACTIONS: [&str; 39] = [
    "RShoulder",
    "RShoulder",
    "RShoulder",
    "YButton",
    "YButton",
    "Accept",
    "Accept",
    "Accept",
    "Activate",
    "Accept",
    "Accept",
    "Accept",
    "YButton",
    "RShoulder",
    "LShoulder",
    "ZoomIn",
    "ZoomOut",
    "LTrigger",
    "RTrigger",
    "AlternateControlsKey",
    "Cancel",
    "Accept",
    "Accept",
    "Activate",
    "XButton",
    "YButton",
    "RShoulder",
    "LShoulder",
    "CloseMenu",
    "Up",
    "Up",
    "Down",
    "Left",
    "Right",
    "Forward",
    "Back",
    "StrafeLeft",
    "StrafeRight",
    "Pause",
];

/// What a player does, who presses most keys for a moment.
pub struct Player {
    /// The key that is down, and for how long.
    key: Option<(&'static str, f32)>,
    /// How many rows they go through first.
    rows: u32,
}

impl Player {
    /// Somebody who goes through so many rows first.
    pub fn new(rows: u32) -> Self {
        Self { key: None, rows }
    }

    /// What they do next. Nobody goes through a menu that they do not see yet: if they go back before the glass is there,
    /// the game shows the things of another row later.
    pub fn next(&mut self, has_glass: bool, random: &mut Random) -> Step {
        if !has_glass {
            return if random.below(3) == 0 { Step::Look { is_other: true } } else { Step::Wait(16) };
        }
        if let Some((action, held)) = self.key {
            // Meanwhile they can move a stick, or press something else.
            match random.below(6) {
                0 => return Step::Hand(some_hand(random)),
                1 => {
                    let usual = ["RShoulder", "LShoulder", "ZoomIn", "ZoomOut"];
                    let action = if random.below(2) == 0 { pick(random, &usual) } else { pick(random, &ACTIONS) };
                    return Step::Act { action, value: 1.0, held: 0.0, is_forbidden: false };
                }
                _ => {}
            }
            let is_up = random.below(2) == 0;
            let held = held + [0.1, 0.3, 1.1][random.below(3) as usize];
            self.key = (!is_up).then_some((action, held));
            let is_forbidden = random.below(12) == 0;
            return Step::Act { action, value: if is_up { 0.0 } else { 1.0 }, held, is_forbidden };
        }
        if self.rows > 0 {
            self.rows -= 1;
            self.key = Some(("Up", 0.0));
            return Step::Act { action: "Up", value: 1.0, held: 0.0, is_forbidden: false };
        }
        match random.below(20) {
            0..=2 => Step::Hand(some_hand(random)),
            3 => Step::Look { is_other: random.below(3) != 0 },
            4 => Step::Tell(News::ALL[random.below(News::ALL.len() as u32) as usize]),
            5..=7 => Step::Wait([16, 100, 700][random.below(3) as usize]),
            8 if random.below(5) == 0 => Step::Recolor,
            8 => Step::Change,
            _ => {
                let action = pick(random, &ACTIONS);
                let value = if random.below(8) == 0 { 0.6 } else { 1.0 };
                self.key = Some((action, 0.0));
                Step::Act { action, value, held: 0.0, is_forbidden: random.below(12) == 0 }
            }
        }
    }
}

/// A movement of a stick or the mouse, which often ends it.
fn some_hand(random: &mut Random) -> Hand {
    let stick = Vec2::new(random.below(3) as f32 - 1.0, random.below(5) as f32 / 2.0 - 1.0);
    match random.below(6) {
        0 | 1 => Hand::LeftStick(stick),
        2 => Hand::RightStick(stick),
        3 => Hand::LeftStick(Vec2::ZERO),
        _ => Hand::Mouse([0, 1].map(|_| random.below(21) as i32 - 10)),
    }
}
