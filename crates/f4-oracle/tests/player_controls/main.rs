//! `f4_gameplay::player::controls` against the game: what keys, sticks and the mouse lead to.
//!
//! The game makes its own handlers (`PlayerControls::RegisterHandlers`) and runs `PlayerControls::PerformInputProcessing`
//! for hundreds of frames. The player, what they look at and everything that the handlers ask or call is made up here,
//! and both sides get the same answers, which change with what was asked for before. So one deed in another order, or
//! too many, leads to other answers at once.

mod stage;
mod stand_ins;

use f4_core::random::Random;
use f4_gameplay::player::{
    Controls,
    controls::{Action, ControlSettings, Deed, HeldKeys, Input, Press},
};
use f4_oracle::game::game;

use self::{
    stage::{Stage, chance},
    stand_ins::Original,
};

/// Keys that are down, with how far and for how long.
#[derive(Clone, Copy, Debug)]
struct Down {
    action: Action,
    value: f32,
    held: f32,
}

/// Somebody at the keys.
struct Hands {
    random: Random,
    down: Vec<Down>,
}

impl Hands {
    /// The keys that are used. The others are made by the game.
    const KEYS: [Action; 19] = [
        Action::Forward,
        Action::Back,
        Action::StrafeLeft,
        Action::StrafeRight,
        Action::Sprint,
        Action::ReadyWeapon,
        Action::AutoMove,
        Action::ToggleAlwaysRun,
        Action::Activate,
        Action::TakeItem,
        Action::Jump,
        Action::PrimaryAttack,
        Action::SecondaryAttack,
        Action::Run,
        Action::Sneak,
        Action::TogglePointOfView,
        Action::Melee,
        Action::PrimaryAttack,
        Action::SecondaryAttack,
    ];

    fn value(&mut self) -> f32 {
        if chance(&mut self.random, 0.5) { 1.0 } else { self.random.between(0.05, 1.0) }
    }

    /// What they do in a frame of this length.
    fn frame(&mut self, seconds: f32) -> Vec<Input> {
        let mut inputs = Vec::new();
        let ends = if chance(&mut self.random, 0.5) { 0.02 } else { 0.2 };
        for mut key in std::mem::take(&mut self.down) {
            key.held += seconds;
            key.value = if chance(&mut self.random, 0.3) { self.value() } else { key.value };
            let is_down = !chance(&mut self.random, ends);
            let value = if is_down { key.value } else { 0.0 };
            inputs.push(Input::Press(Press { action: key.action, value, held: key.held }));
            if is_down {
                self.down.push(key);
            }
        }
        while chance(&mut self.random, 0.3) {
            let action = Self::KEYS[self.random.below(Self::KEYS.len() as u32) as usize];
            if self.down.iter().all(|key| key.action != action) {
                let key = Down { action, value: self.value(), held: 0.0 };
                self.down.push(key);
                inputs.push(Input::Press(Press { action, value: key.value, held: 0.0 }));
            }
        }
        if chance(&mut self.random, 0.3) {
            let action = if chance(&mut self.random, 0.6) { Action::Move } else { Action::Look };
            let position = [(); 2].map(|()| self.random.between(-1.0, 1.0));
            inputs.push(Input::Stick { action, position });
        }
        if chance(&mut self.random, 0.3) {
            inputs.push(Input::Mouse([(); 2].map(|()| self.random.between(-20.0, 20.0) as i32)));
        }
        if chance(&mut self.random, 0.01) {
            inputs.push(Input::Connection);
        }
        // Devices come one after the other, so that any key can be before any other.
        for index in (1..inputs.len()).rev() {
            inputs.swap(index, self.random.below(index as u32 + 1) as usize);
        }
        inputs
    }
}

/// What happens around the controls between two frames.
#[derive(Clone, Copy, Debug)]
enum Happening {
    MenuOpens,
    MenuCloses,
    Dialogue,
    Waiting(bool),
    List(bool),
    Sits,
    MayNotMove,
    Blocked(bool),
    Saved,
    Loaded(HeldKeys),
    Reverted,
    TogglingForgotten,
    HeldForgotten,
}

impl Happening {
    fn any(random: &mut Random) -> Self {
        let is_so = chance(random, 0.4);
        match random.below(16) {
            0 | 1 => Self::MenuOpens,
            2..=4 => Self::MenuCloses,
            5 => Self::Dialogue,
            6 => Self::Waiting(is_so),
            7 => Self::List(is_so),
            8 => Self::Sits,
            9 => Self::MayNotMove,
            10 => Self::Blocked(is_so),
            11 => Self::Saved,
            12 => Self::Loaded(HeldKeys { sprints: is_so, attacks: chance(random, 0.5), runs: chance(random, 0.5) }),
            13 => Self::Reverted,
            14 => Self::TogglingForgotten,
            _ => Self::HeldForgotten,
        }
    }

    fn happen(self, controls: &mut Controls, settings: &ControlSettings, clock: u64, stage: &mut Stage) {
        match self {
            Self::MenuOpens => controls.note_held(),
            Self::MenuCloses => controls.resume(),
            Self::Dialogue => controls.begin_dialogue(settings, clock, stage),
            Self::Waiting(is_open) => controls.set_waiting(is_open),
            Self::List(is_open) => controls.set_list_open(is_open),
            Self::Sits => controls.sit_down(),
            Self::MayNotMove => controls.forbid_movement(stage),
            Self::Blocked(is_blocked) => controls.is_blocked = is_blocked,
            Self::Saved => {}
            Self::Loaded(keys) => controls.load(keys),
            Self::Reverted => controls.revert(),
            Self::TogglingForgotten => controls.forget_toggling(),
            Self::HeldForgotten => controls.forget_attack_held(),
        }
    }
}

fn lines(items: impl IntoIterator<Item = impl std::fmt::Debug>) -> String {
    items.into_iter().map(|item| format!("{item:?}\n")).collect()
}

/// Both sides go through the same frames. `is_calm` leaves out what happens between them.
fn compare(seed: u32, frames: usize, is_calm: bool) {
    let mut game = game();
    let settings: ControlSettings = game.settings(seed);
    let mut random = Random::new(seed);
    let mut original = Original::new(&mut game, &settings);
    let mut ours = Stage::new(Random::new(seed ^ 0x5555));
    original.set_stage(ours.clone());
    let mut controls = Controls::new(&settings);
    let mut hands = Hands { random: Random::new(seed ^ 0xaaaa), down: Vec::new() };
    let mut clock = 1000;

    // What led to the frame that differs.
    let mut before = std::collections::VecDeque::new();
    for frame in 0..frames {
        // The same changes on both sides, from the same numbers.
        let change = random.below(1 << 30);
        ours.drift(change);
        original.with_stage(|stage| stage.drift(change));
        if !is_calm && chance(&mut random, 0.1) {
            let happening = Happening::any(&mut random);
            happening.happen(&mut controls, &settings, clock, &mut ours);
            let saved = original.happen(happening, clock);
            if let Some(saved) = saved {
                assert_eq!(controls.saved(), saved, "seed {seed}, frame {frame}");
            }
        }
        let milliseconds = 1 + u64::from(random.below(60));
        clock += milliseconds;
        let seconds = milliseconds as f32 * 0.001;
        let inputs = hands.frame(seconds);

        let steps = controls.frame(&settings, &inputs, clock, seconds, &mut ours);
        let theirs = original.frame(&inputs, clock, seconds);

        let (ours_did, original_did) = (ours.take_deeds(), original.with_stage(Stage::take_deeds));
        // `RememberUsed` only sets a field of the player there, which the state below has.
        let ours_did: Vec<_> = ours_did.into_iter().filter(|deed| !matches!(deed, Deed::RememberUsed(_))).collect();
        before.push_back((frame, inputs, ours_did.clone()));
        if before.len() > 8 {
            before.pop_front();
        }
        assert_eq!(ours_did, original_did, "seed {seed}, {settings:?}, after\n{}", lines(&before));
        let state = stand_ins::State::of(&controls, steps, &ours);
        assert_eq!(state, theirs, "seed {seed}, {settings:?}, after\n{}", lines(&before));
        assert_eq!(ours.now, original.with_stage(|stage| stage.now), "seed {seed}, frame {frame}");
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn the_same_keys_do_the_same() {
    for seed in 0..400 {
        compare(seed, 400, true);
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn menus_and_saves_let_go_of_the_same_keys() {
    for seed in 0..400 {
        compare(seed, 400, false);
    }
}
