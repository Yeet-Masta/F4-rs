//! Picking a lock.
//!
//! [`Mechanism`] is the lock and the pick in it, with no picture. [`LockMenu`] is the menu around it, `LockpickingMenu`:
//! it lets the player turn both, tells the movie, and plays the animations of the models. The models themselves, with
//! sounds, rumble and everything about the world, belong to whoever implements [`Host`].

mod bar;
mod mechanism;

use std::{sync::Arc, time::Duration};

use f4_core::{
    formulas::locks::{LockLevel, Lockpicking},
    name::Name,
    random::Random,
};
use f4_platform::input::controls::Context;
use f4_world::{Message, MessageKind, Payload};

pub use self::{
    bar::{Bar, BarHost},
    mechanism::{Effect, Mechanism, Motor, SweetSpot, Turning},
};
use crate::{
    menu::{Action, Depth, Display, Features, Menu, MenuKind, Reach, Reaction},
    movie::{Object, Value},
};

/// The name of the menu, and of its movie.
const MENU: &str = "LockpickingMenu";
/// The path to what the menu is in the movie.
const ROOT: &str = "root1.LockpickingMenu_mc";
/// The menu that makes the edges of the picture darker.
const VIGNETTE: &str = "VignetteMenu";

/// What the menu needs from the rest of the game.
pub trait Host: BarHost {
    /// Random numbers for what the player can feel.
    fn random(&mut self) -> &mut Random;

    /// Sends a message to a menu.
    fn send(&mut self, message: Message);

    /// Plays a sound of menus.
    fn play(&mut self, sound: &'static str);

    /// Begins or ends the sound of a pick that is about to break, `UILockpickingPickTensionLPM`. It goes on until it is
    /// ended, and beginning it again changes nothing.
    fn set_strained(&mut self, is_strained: bool);

    /// Lets the gamepad rumble, from 0 for not at all to 1. It goes on until this is called again.
    fn rumble(&mut self, motor: Motor, strength: f32);

    /// The lock that the player picks.
    fn job(&self) -> Job;

    /// The settings of the formulas.
    fn lockpicking(&self) -> Lockpicking;

    /// The settings of the menu.
    fn turning(&self) -> Turning;

    /// The word for how hard the lock is, which is a game setting.
    fn level_name(&self) -> Arc<str>;

    /// How many lockpicks the player has.
    fn picks(&self) -> u32;

    /// Whether the player has the item that is a pick which never ends (the default object for a skeleton key).
    fn has_skeleton_key(&self) -> bool;

    /// How much the pick can still take, from 100 down to 0. It is a new one (100) at first, and the game remembers a worn
    /// one from lock to lock.
    fn pick_health(&mut self) -> &mut f32;

    /// Whether perks make picks unbreakable.
    fn is_unbreakable(&mut self) -> bool;

    /// The player turned the stick or moved the mouse since this was last asked, in this order. Buttons are not here, as the
    /// menu gets them as `RotateLock`.
    fn take_turns(&mut self) -> Vec<Turn>;

    /// Shows or hides the models of the lock and the pick, and switches the HUD to its mode `LockpickingMode`, and the
    /// colors of V.A.T.S. off.
    fn show_models(&mut self, is_shown: bool);

    /// Begins an animation of the models, and says how long it is in seconds.
    fn animate(&mut self, animation: Animation) -> f32;

    /// Shows an animation as it is after so many seconds.
    fn show_frame(&mut self, animation: Animation, seconds: f32);

    /// Turns the model of the lock, by so many degrees.
    fn turn_lock(&mut self, angle: f32);

    /// Turns the model of the pick by so many degrees, in a lock that is turned by `lock_angle`.
    fn turn_pick(&mut self, angle: f32, lock_angle: f32);

    /// Bends the model of the pick. 1 is for a new one, and 0 for one that breaks.
    fn bend_pick(&mut self, health: f32);

    /// Shows help about picking locks.
    fn show_help(&mut self);

    /// Tells the player that no lockpick is left (`sOutOfLockpicks`).
    fn show_no_picks(&mut self);

    /// A pick broke: takes one from the player, without a message about it.
    fn lose_pick(&mut self);

    /// How likely it is that picking this lock counts as a crime now: what perks make of 1, if the lock belongs to somebody
    /// and the player is seen. For a door without an owner, that is the owner of the cell behind it.
    fn risk(&mut self) -> Option<f32>;

    /// The player was caught: raises the alarm, or begins the escape from a prison.
    fn get_caught(&mut self);

    /// The lock is open: gives experience ([`LockExperience`](f4_core::formulas::locks::LockExperience)), unlocks, and tells
    /// scripts, quests and statistics.
    fn unlock(&mut self);

    /// How likely it is that the player finds the key of the lock in it, in percent, if it has one. Perks say so.
    fn key_chance(&mut self) -> Option<f32>;

    /// Gives the player the key of the lock.
    fn give_key(&mut self);

    /// Uses what was locked.
    fn use_unlocked(&mut self);
}

/// The lock that is picked, and who does it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Job {
    /// How hard the lock is.
    pub level: LockLevel,
    /// The player's `LockpickingSkill`.
    pub skill: f32,
    /// What perks make of 1 for the size of the sweet spot.
    pub sweet_spot_factor: f32,
    /// What perks make of 0 for how close to the sweet spot the pick is at first, in degrees. 0 is for the middle.
    pub first_distance: f32,
}

/// A movement of the player.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Turn {
    /// The stick for the pick, from -1 to 1.
    PickByStick(f32),
    /// The mouse, in its own units to the right.
    PickByMouse(i32),
    /// The stick for the lock, or how far a button for it is down.
    Lock(f32),
}

/// An animation of the models.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Animation {
    /// The lock appears.
    LockAppears,
    /// A pick is put into the lock.
    PickAppears,
    /// The pick breaks.
    PickBreaks,
}

/// Why a lock cannot be picked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Obstacle {
    /// Nobody can open it like this (`sImpossibleLock`).
    Impossible,
    /// The player has nothing to do it with (`sOutOfLockpicks`).
    NoPicks,
}

/// What opens the menu, if the player can begin to pick a lock.
///
/// Whoever sends the message has to know the lock, as it is not in there: see [`Host::job`].
///
/// # Errors
///
/// If the lock `is_impossible`, as it needs its key or is broken, or if the player has nothing to pick it with.
pub fn opening(is_impossible: bool, host: &impl Host) -> Result<Message, Obstacle> {
    if is_impossible {
        Err(Obstacle::Impossible)
    } else if host.picks() == 0 && !host.has_skeleton_key() {
        Err(Obstacle::NoPicks)
    } else {
        Ok(message(MENU, MessageKind::Show))
    }
}

fn message(menu: &str, kind: MessageKind) -> Message {
    Message { menu: Name::new(menu), kind, payload: Payload::None }
}

/// The game's half of `LockpickingMenu`. A message of the kind [`MessageKind::Custom`] with a number says which button was
/// clicked in the bar above all menus.
#[derive(Debug, Default)]
pub struct LockMenu {
    /// The menu in the movie.
    root: Option<Object>,
    bar: Bar,
    mechanism: Option<Mechanism>,
    /// Whether the models are there, which is from the first frame on.
    has_models: bool,
    lock_animation: Option<Running>,
    pick_animation: Option<Running>,
    /// Whether it is the menu on top, which shows what its buttons do.
    is_on_top: bool,
    /// Whether the help opens now.
    is_helping: bool,
    /// What the player did since the last frame.
    turns: Vec<Turn>,
    /// How long ago the lock opened.
    opened: Option<Duration>,
    was_caught: bool,
    is_over: bool,
}

/// An animation that runs.
#[derive(Clone, Copy, Debug)]
struct Running {
    animation: Animation,
    seconds: f32,
    length: f32,
}

/// How the menu is registered.
pub fn kind<E: Host>() -> MenuKind<E> {
    const FUNCTIONS: [&str; 0] = [];
    let features = Features::PAUSES | Features::FREEZES_WORLD | Features::BLURS_WORLD | Features::HAS_BUTTONS;
    let mut kind = MenuKind::new(MENU, ROOT, Depth::Standard, features, FUNCTIONS, |_| Box::new(LockMenu::default()));
    kind.behavior.keys = Some(Context::Lockpicking);
    kind
}

impl LockMenu {
    fn open<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        self.root = reach.movie.variable(ROOT).object().cloned();
        if let Some(root) = self.root.clone() {
            self.bar = Bar::open(MENU, &root, self, reach);
        }
        let turning = reach.engine.turning();
        let limits = [-turning.pick_limit, turning.pick_limit].map(Value::from);
        self.tell(reach, "SetPickMinMax", &limits);
        self.tell(reach, "InitLockpickingMenu", &[]);
        reach.engine.send(message(VIGNETTE, MessageKind::Show));

        let (job, lockpicking) = (reach.engine.job(), reach.engine.lockpicking());
        let health = *reach.engine.pick_health();
        let mechanism = Mechanism::new(job, &lockpicking, turning, health, reach.engine.random());
        let SweetSpot { center, length, partial } = mechanism.sweet_spot();
        self.tell(reach, "UpdateSweetSpot", &[center, length, partial].map(Value::from));
        self.mechanism = Some(mechanism);
    }

    /// Calls a function of the movie.
    fn tell<E: Host>(&mut self, reach: &mut Reach<'_, E>, function: &str, arguments: &[Value]) {
        if let Some(root) = self.root.clone() {
            reach.invoke(self, &root, function, arguments);
        }
    }

    /// Whether the player can turn something now.
    fn is_ready(&self) -> bool {
        self.is_on_top && self.has_models && !self.is_animated() && !self.is_helping
    }

    fn is_animated(&self) -> bool {
        self.lock_animation.is_some() || self.pick_animation.is_some()
    }

    /// Shows the lock, and begins to put a pick into it.
    fn appear<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        reach.engine.show_models(true);
        self.has_models = true;
        self.show_lock(reach);
        self.lock_animation = Some(Running::begin(Animation::LockAppears, reach.engine));
        self.take_pick(reach);
        self.show_pick(reach);
    }

    /// Tells the movie how hard the lock is, and how many picks there are.
    fn show_lock<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        let about = [Value::Text(reach.engine.level_name()), reach.engine.picks().into()];
        self.tell(reach, "SetLockInfo", &about);
    }

    /// Takes the next pick, or closes the menu if there is none.
    fn take_pick<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        let host = &mut *reach.engine;
        if host.picks() > 0 || host.has_skeleton_key() {
            self.pick_animation = Some(Running::begin(Animation::PickAppears, host));
            host.play("UILockpickingEnter");
        } else {
            host.show_no_picks();
            host.send(message(MENU, MessageKind::Hide));
        }
    }

    fn show_pick<E: Host>(&self, reach: &mut Reach<'_, E>) {
        if let Some(mechanism) = &self.mechanism {
            reach.engine.turn_pick(mechanism.pick_angle(), mechanism.lock_angle());
        }
    }

    fn turn<E: Host>(&mut self, turn: Turn, seconds: f32, reach: &mut Reach<'_, E>) {
        let Some(mechanism) = &mut self.mechanism else { return };
        let is_unbreakable = matches!(turn, Turn::Lock(_)) && reach.engine.is_unbreakable();
        let effects = mechanism.turn(turn, seconds, is_unbreakable, reach.engine.random());
        self.carry_out(effects, reach);
    }

    fn carry_out<E: Host>(&mut self, effects: Vec<Effect>, reach: &mut Reach<'_, E>) {
        for effect in effects {
            let host = &mut *reach.engine;
            match effect {
                Effect::Sound(sound) => host.play(sound),
                Effect::Strained(is_strained) => host.set_strained(is_strained),
                Effect::Rumble(motor, strength) => host.rumble(motor, strength),
                Effect::LockTurns(angle) => host.turn_lock(angle),
                Effect::PickTurns { angle, lock_angle } => host.turn_pick(angle, lock_angle),
                Effect::PickBends(health) => host.bend_pick(health),
                Effect::ShowPickAngle(angle) => self.tell(reach, "UpdatePickAngle", &[angle.into()]),
                Effect::ShowLockAngle(angle) => self.tell(reach, "UpdateLockAngle", &[angle.into()]),
                Effect::Worn(health) => {
                    *host.pick_health() = health;
                    self.tell(reach, "UpdatePickHealth", &[health.into()]);
                }
                Effect::Breaks => {
                    self.pick_animation = Some(Running::begin(Animation::PickBreaks, host));
                }
                Effect::Broke => {
                    host.lose_pick();
                    *host.pick_health() = Mechanism::NEW_PICK;
                    if self.is_caught(host) {
                        host.send(message(MENU, MessageKind::Hide));
                    }
                }
                Effect::Opened => self.opened = Some(Duration::ZERO),
            }
        }
    }

    /// Whether somebody saw the player do this, now or before.
    fn is_caught(&mut self, host: &mut impl Host) -> bool {
        if let Some(risk) = host.risk()
            && host.random().unit() < risk
        {
            host.get_caught();
            self.was_caught = true;
        }
        self.was_caught
    }

    /// Lets the animations go on.
    fn go_on<E: Host>(&mut self, seconds: f32, reach: &mut Reach<'_, E>) {
        if let Some(running) = &mut self.pick_animation {
            if running.is_over() {
                let animation = running.animation;
                self.pick_animation = None;
                self.end(animation, seconds, reach);
            } else {
                running.show(reach.engine);
                running.go_on(seconds);
            }
        }
        if let Some(running) = &mut self.lock_animation {
            running.show(reach.engine);
            if running.is_over() {
                let animation = running.animation;
                self.lock_animation = None;
                self.end(animation, seconds, reach);
            } else {
                running.go_on(seconds);
            }
        }
    }

    fn end<E: Host>(&mut self, animation: Animation, seconds: f32, reach: &mut Reach<'_, E>) {
        match animation {
            Animation::LockAppears => {
                reach.engine.show_help();
                self.is_helping = true;
            }
            Animation::PickAppears => {}
            Animation::PickBreaks => {
                *reach.engine.pick_health() = Mechanism::NEW_PICK;
                if let Some(mechanism) = &mut self.mechanism {
                    mechanism.take_new_pick();
                }
                self.take_pick(reach);
                self.go_on(seconds, reach);
                self.show_pick(reach);
                self.show_lock(reach);
            }
        }
    }

    /// The lock is open, and the door or container behind it opens too.
    fn finish<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        let host = &mut *reach.engine;
        if !self.was_caught {
            self.is_caught(host);
        }
        host.unlock();
        if let Some(chance) = host.key_chance()
            && host.random().below(u32::MAX) % 100 < chance as i64 as u32
        {
            host.give_key();
        }
        self.clean_up(host);
        host.use_unlocked();
        host.send(message(MENU, MessageKind::Hide));
    }

    /// Takes back what the menu did to the rest of the game.
    fn clean_up(&mut self, host: &mut impl Host) {
        if !std::mem::replace(&mut self.is_over, true) {
            host.rumble(Motor::Strain, 0.0);
            host.rumble(Motor::Turning, 0.0);
            host.show_models(false);
            host.set_strained(false);
            self.has_models = false;
        }
    }
}

impl Running {
    fn begin(animation: Animation, host: &mut impl Host) -> Self {
        Self { animation, seconds: 0.0, length: host.animate(animation) }
    }

    fn is_over(&self) -> bool {
        self.seconds >= self.length
    }

    fn show(&self, host: &mut impl Host) {
        host.show_frame(self.animation, self.seconds);
    }

    fn go_on(&mut self, seconds: f32) {
        self.seconds = (self.seconds + seconds).min(self.length);
    }
}

impl<E: Host> Menu<E> for LockMenu {
    fn call(&mut self, function: &str, arguments: &[Value], reach: &mut Reach<'_, E>) -> Value {
        self.bar.call(function, arguments, reach);
        Value::Undefined
    }

    fn receive(&mut self, message: &Message, reach: &mut Reach<'_, E>) -> Reaction {
        match message.kind {
            MessageKind::Show => self.open(reach),
            MessageKind::Hide | MessageKind::ForceHide => {
                self.clean_up(reach.engine);
                self.bar.close(reach);
                reach.engine.send(self::message(VIGNETTE, MessageKind::Hide));
            }
            MessageKind::Custom => {
                // The number of a button that was clicked in the bar above all menus.
                let Payload::Unsigned(button) = message.payload else { return Reaction::PassOn };
                Bar::click(button, self, |menu| &mut menu.bar, reach);
            }
            _ => return Reaction::PassOn,
        }
        Reaction::Handled
    }

    fn wants(&self, action: &Action) -> bool {
        !action.is_forbidden && (*action.name == *"RotateLock" || action.is_new() || action.is_released())
    }

    fn act(&mut self, action: &Action, reach: &mut Reach<'_, E>) -> bool {
        if *action.name == *"RotateLock" {
            self.turns.push(Turn::Lock(action.value));
            return true;
        }
        let closes = *action.name == *"Cancel" && action.is_released() && self.is_ready() && self.opened.is_none();
        if closes {
            reach.engine.send(message(MENU, MessageKind::Hide));
        }
        closes
    }

    fn update(&mut self, seconds: f32, reach: &mut Reach<'_, E>) {
        if let Some(opened) = &mut self.opened {
            *opened = opened.saturating_add(Duration::try_from_secs_f32(seconds).unwrap_or_default());
        }
        let mut turns = std::mem::take(&mut self.turns);
        turns.extend(reach.engine.take_turns());
        for turn in turns {
            if self.is_ready() {
                self.turn(turn, seconds, reach);
            }
        }

        if !self.has_models && !self.is_over {
            self.appear(reach);
        }
        self.is_helping = false;
        self.go_on(seconds, reach);

        // The lock springs back when nobody holds it.
        if let Some(mechanism) = &mut self.mechanism
            && mechanism.springs_back()
        {
            let is_unbreakable = reach.engine.is_unbreakable();
            let effects = mechanism.spring_back(seconds, is_unbreakable, reach.engine.random());
            self.carry_out(effects, reach);
        }

        if self.is_on_top {
            if self.opened.is_some_and(|opened| opened.as_secs_f32() > reach.engine.turning().delay) {
                self.opened = None;
                self.finish(reach);
            }
        } else if let Some(mechanism) = &mut self.mechanism {
            let effects = mechanism.interrupt();
            self.carry_out(effects, reach);
        }
    }

    fn redisplay(&mut self, display: Display, reach: &mut Reach<'_, E>) {
        self.is_on_top = display.is_shown && display.has_buttons;
        self.bar.set_on_top(self.is_on_top, reach);
    }
}

#[cfg(test)]
mod tests;
