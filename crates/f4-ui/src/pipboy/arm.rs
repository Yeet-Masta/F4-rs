//! The arm that carries it: raising it, letting it sink, and turning it.
//!
//! Something is opened in three steps. [`Arm::open`] and its like say what is wanted. [`Arm::move_on`] lets the player
//! raise the arm a little later in the frame. When the animation says that it is up, [`Arm::hear`] shows the menu.
//! Closing goes the same way. Meanwhile, the arm can be [lowered](Arm::lower) for a menu that hides it, and comes back.

pub mod turn;

use std::mem;

use f4_core::{name::Name, settings};
use f4_forms::FormId;
use f4_world::{Message, MessageKind, Payload, ReferenceKey};

use self::turn::{Turn, Variables};
use super::names;
use crate::stack::Surroundings;

settings! {
    /// Settings for when the game is saved after the Pip-Boy was used.
    pub struct Saving {
        /// Whether that happens.
        is_on: bool = Preferences("bSaveOnPause", true),
        /// How many minutes have to go by from one time to the next.
        minutes: f32 = Preferences("fAutosaveEveryXMins:SaveGame", 10.0),
    }

    /// Where the mouse can go on the screen of the Pip-Boy while a gamepad moves it, in pixels.
    pub struct Area {
        /// How far it begins from the left.
        left: u32 = Ini("uPipboyConstraintTLX:Pipboy", 75),
        /// How far it begins from the top.
        top: u32 = Ini("uPipboyConstraintTLY:Pipboy", 95),
        /// How wide it is.
        width: u32 = Ini("uPipboyConstraintWidth:Pipboy", 725),
        /// How high it is.
        height: u32 = Ini("uPipboyConstraintHeight:Pipboy", 510),
        /// How far it begins from the left in power armor.
        left_in_power_armor: u32 = Ini("uPipboyConstraintTLX_PowerArmor:Pipboy", 160),
        /// How far it begins from the top in power armor.
        top_in_power_armor: u32 = Ini("uPipboyConstraintTLY_PowerArmor:Pipboy", 160),
        /// How wide it is in power armor.
        width_in_power_armor: u32 = Ini("uPipboyConstraintWidth_PowerArmor:Pipboy", 555),
        /// How high it is in power armor.
        height_in_power_armor: u32 = Ini("uPipboyConstraintHeight_PowerArmor:Pipboy", 380),
    }
}

/// Who carries the Pip-Boy: the player, with the part of the game that the arm works on.
pub trait Wearer: Surroundings {
    /// Lets the player do something with the Pip-Boy, and says whether that is possible now.
    fn play(&mut self, gesture: Gesture) -> bool;

    /// Changes something in the game.
    fn apply(&mut self, effect: Effect);

    /// Whether the player may use the Pip-Boy. Quests can forbid it.
    fn may_use_pipboy(&self) -> bool;

    /// Whether the player is in power armor, where nobody sees the arm.
    fn is_in_power_armor(&self) -> bool;

    /// Whether the light of the Pip-Boy is on.
    fn is_light_on(&self) -> bool;

    /// Whether a gamepad is connected, whatever the player uses.
    fn has_gamepad(&self) -> bool;

    /// Whether a menu is open.
    fn is_open(&self, menu: Name) -> bool;

    /// Whether the game may save by itself: not in a fight, and not in survival mode.
    fn may_save(&self) -> bool;

    /// Whether one looks through the eyes of the player, or the camera does something special. One does not if it is
    /// behind the player, or shows who talks.
    fn is_camera_near(&self) -> bool;

    /// For how long the game has been running, in milliseconds.
    fn now(&self) -> u64;
}

/// Something that the player does with the Pip-Boy, by what the game's `DFOB` records call it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Gesture {
    /// `ActionPipboy`: raises the arm.
    Raise,
    /// `ActionPipboyClose`: lets it sink.
    Lower,
    /// `ActionPipboyZoom`: holds it closer, or away again.
    Zoom,
    /// `ActionPipboyStats`: turns to the page with the player's state.
    Stats,
    /// `ActionPipboyInventory`: turns to the page with the player's things.
    Inventory,
    /// `ActionPipboyData`: turns to the page with quests.
    Data,
    /// `ActionPipboyMap`: turns to the map.
    Map,
    /// `ActionPipboyRadioOn`: turns to the radio.
    Radio,
    /// `ActionPipboyTab`: turns to the next part of a page.
    NextTab,
    /// `ActionPipboyTabPrevious`: turns to the last part of a page.
    PreviousTab,
    /// `ActionPipboyLoadHolotape`: puts a holotape in.
    LoadHolotape,
    /// `ActionPipboyInspect`: takes the arm away, to look at something else.
    Inspect,
    /// `ActionIdle`: waits for so long that something is to be seen.
    Idle,
    /// `ActionIdleStop`: waits no longer.
    StopIdle,
}

/// What the arm wants of the game.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Effect {
    /// The camera looks at the arm, or as before.
    Camera(bool),
    /// The Pip-Boy is in use, or not any more.
    ///
    /// While it is, the player holds no weapon, does not attack and gives no commands, and it hums. In power armor, it
    /// can be heard to come and go. Others ask for this too, such as the HUD.
    Active(bool),
    /// The player looks at the Pip-Boy, or not any more.
    ///
    /// While this is so, the world is not blurred by movement or hits, `PipboyMenuImod` changes the picture unless the
    /// player is invisible, and a model of what is selected can be seen.
    Look(bool),
    /// Its screen is drawn, or not.
    Screen(bool),
    /// Its light goes on or off.
    Light(bool),
    /// The mouse can only go to this part of the picture: its corner and its size, in pixels. Or everywhere.
    Bounds(Option<[[u32; 2]; 2]>),
    /// The animation of the arm gets to know how it is turned.
    Turn(Variables),
    /// The player's animation gets an event with this name.
    Animate(Name),
    /// The player and the camera move, although time stands still for everybody else.
    MoveWhilePaused,
    /// The game saves by itself.
    Save,
    /// The player goes to a place on the map.
    Travel(ReferenceKey),
    /// The player uses something that was chosen in the Pip-Boy, such as food: with an animation, if there is one.
    Use(FormId),
    /// Somebody speaks on a holotape.
    Listen(FormId),
    /// The program on a holotape begins, on the Pip-Boy.
    Start(FormId),
    /// A terminal is shown on the Pip-Boy.
    ShowTerminal(FormId),
    /// The perks are shown.
    ShowPerks,
    /// One of the player's things is shown from all sides.
    Examine(Item),
}

/// One of the player's things.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Item {
    /// Its number among the player's things.
    pub number: u32,
    /// Which of its stacks it is in.
    pub stack: u32,
}

/// Something that the player can put into the Pip-Boy.
#[derive(Clone, Copy, Debug)]
pub struct Holotape<'a> {
    /// Its record.
    pub form: FormId,
    /// The file of its program, or an empty name.
    pub program: &'a str,
    /// Whether it has the text of a terminal.
    pub has_terminal: bool,
}

/// Why the arm is lowered while the Pip-Boy stays open.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Reason {
    /// The player reads a book.
    Book,
    /// The player chooses a perk.
    Perks,
    /// The player looks at one of their things from all sides.
    Examine(Item),
}

/// How the Pip-Boy closes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Closing {
    /// The animation says when the arm is down.
    WithAnimation,
    /// There is nothing to wait for, as nobody sees the arm.
    InPowerArmor,
    /// At once. What was to happen afterwards does not.
    Forced,
}

/// A movement that begins with the next [`Arm::move_on`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Task {
    Open(Gesture),
    Close,
}

/// The arm with the Pip-Boy.
#[derive(Clone, Debug, Default)]
pub struct Arm {
    /// When the game is saved.
    pub saving: Saving,
    /// Where a gamepad can move the mouse.
    pub area: Area,
    /// How the arm is turned.
    pub turn: Turn,
    /// What is used when the arm is down.
    pub to_use: Option<FormId>,
    /// Where the player goes when the arm is down.
    pub destination: Option<ReferenceKey>,
    /// The menu that opens when the arm is up.
    menu: Option<Name>,
    holotape: Option<FormId>,
    terminal: Option<FormId>,
    /// What the animation says when the arm is up. Without this, the menu opens at once.
    up: Option<Name>,
    closing: Option<Closing>,
    lowered: Option<Reason>,
    tasks: Vec<Task>,
    is_active: bool,
    is_opening: bool,
    is_closing: bool,
    is_coming_back: bool,
    /// Whether the player turns the arm with the mouse or a stick.
    is_turning: bool,
    /// Whether it was turned meanwhile.
    was_turned: bool,
    is_close: bool,
    closes_menu: bool,
    saves: bool,
    saved_at: u64,
    /// Whether its light has to go on again.
    had_light: bool,
}

impl Arm {
    /// Whether the Pip-Boy is in use, from the time when the arm begins to move until it is down again.
    pub fn is_active(&self) -> bool {
        self.is_active
    }

    /// Whether the arm is moving or lowered, so that nothing can be done with the Pip-Boy.
    pub fn is_busy(&self) -> bool {
        self.is_opening || self.is_closing || self.lowered.is_some()
    }

    /// Why the arm is lowered, if it is.
    pub fn lowered(&self) -> Option<Reason> {
        self.lowered
    }

    /// Whether the player turns the arm, and nothing in the menu.
    pub fn is_turning(&self) -> bool {
        self.is_turning
    }

    /// The holotape that is being put in.
    pub fn holotape(&self) -> Option<FormId> {
        self.holotape
    }

    /// Raises the arm to open a menu, which is mostly `PipboyMenu`. It does nothing while something else is opened.
    pub fn open(&mut self, menu: Name, wearer: &mut impl Wearer) {
        if self.is_opening {
            return;
        }
        self.is_opening = true;
        self.menu = Some(menu);
        wearer.apply(Effect::Camera(true));
        self.up = Some(*names::UP);
        self.tasks.push(Task::Open(Gesture::Raise));
    }

    /// Raises the arm to show a terminal. If one is about to be shown, it is this one now.
    pub fn open_terminal(&mut self, terminal: FormId, wearer: &mut impl Wearer) {
        self.terminal = Some(terminal);
        self.open(*names::TERMINAL, wearer);
    }

    /// Puts a holotape in, also while the Pip-Boy is open. Without `is_animated`, one does not see that.
    pub fn load(&mut self, tape: Holotape<'_>, is_animated: bool, wearer: &mut impl Wearer) {
        self.is_opening |= is_animated;
        self.holotape = Some(tape.form);
        if tape.program.to_ascii_lowercase().contains(".swf") {
            self.menu = Some(*names::PROGRAM);
        } else if tape.program.is_empty() {
            self.menu = Some(if tape.has_terminal { *names::TERMINAL } else { *names::VOICE });
        }
        wearer.apply(Effect::Camera(true));
        send(wearer, *names::WAITING, MessageKind::Update, Payload::None);
        if is_animated {
            self.up = Some(*names::LOADED);
            self.tasks.push(Task::Open(Gesture::LoadHolotape));
        } else if !self.is_opening {
            self.up = None;
            self.begin(wearer);
        }
    }

    /// Opens another menu on the Pip-Boy, with an animation of its own. That is not seen without `is_animated`, or in
    /// power armor.
    pub fn open_with(&mut self, menu: Name, animation: Name, is_animated: bool, wearer: &mut impl Wearer) {
        if self.is_opening {
            return;
        }
        self.is_opening = is_animated && !wearer.is_in_power_armor();
        self.menu = Some(menu);
        self.up = None;
        wearer.apply(Effect::Camera(true));
        if self.is_opening {
            wearer.apply(Effect::Animate(animation));
        }
        self.begin(wearer);
    }

    /// Closes the Pip-Boy, if it is in use. With `is_forced`, it is closed at once.
    pub fn close(&mut self, is_forced: bool, wearer: &mut impl Wearer) {
        if self.is_closing || !self.is_active {
            return;
        }
        self.is_closing = true;
        if is_forced {
            self.closing = Some(Closing::Forced);
            self.sink(wearer);
        } else if wearer.is_in_power_armor() {
            self.closing = Some(Closing::InPowerArmor);
        } else {
            self.closing = Some(Closing::WithAnimation);
        }
        self.tasks.push(Task::Close);
    }

    /// Begins the movements that were asked for since the last time.
    pub fn move_on(&mut self, wearer: &mut impl Wearer) {
        for task in mem::take(&mut self.tasks) {
            match task {
                Task::Open(gesture) if wearer.may_use_pipboy() && wearer.play(gesture) => self.begin(wearer),
                Task::Open(_) => {
                    wearer.apply(Effect::Camera(false));
                    self.forget_what_opens();
                }
                Task::Close if wearer.play(Gesture::Lower) => self.sink(wearer),
                Task::Close => self.forget_what_opens(),
            }
        }
    }

    /// Takes what the player's animation says, such as that the arm is up.
    pub fn hear(&mut self, event: Name, wearer: &mut impl Wearer) {
        if self.is_opening && self.up == Some(event) {
            self.show(wearer);
        } else if self.closing == Some(Closing::WithAnimation) && event == *names::DOWN {
            self.finish(wearer);
        } else if let Some(reason) = self.lowered
            && event == *names::LOWERED
        {
            self.make_room(reason, wearer);
        } else if self.is_coming_back && event == *names::BACK {
            self.lowered = None;
            self.is_coming_back = false;
        }
    }

    /// Takes the arm away for another menu, while the Pip-Boy stays open.
    pub fn lower(&mut self, reason: Reason, wearer: &mut impl Wearer) {
        if self.lowered.is_some() {
            return;
        }
        self.lowered = Some(reason);
        wearer.apply(Effect::Bounds(None));
        let is_possible = if reason == Reason::Perks || wearer.is_in_power_armor() {
            self.make_room(reason, wearer);
            true
        } else {
            wearer.play(Gesture::Inspect)
        };
        let Reason::Examine(item) = reason else { return };
        if is_possible {
            wearer.apply(Effect::Examine(item));
        } else {
            self.lowered = None;
            self.keep_mouse_on_screen(wearer);
        }
    }

    /// Brings the arm back after it was lowered.
    pub fn raise(&mut self, wearer: &mut impl Wearer) {
        let Some(reason) = self.lowered else { return };
        self.is_coming_back = true;
        wearer.apply(Effect::Screen(true));
        self.keep_mouse_on_screen(wearer);
        if reason == Reason::Perks || wearer.is_in_power_armor() {
            self.lowered = None;
            self.is_coming_back = false;
        } else {
            wearer.play(Gesture::Raise);
        }
    }

    /// Lets the player turn the arm.
    pub fn start_turning(&mut self) {
        self.is_turning = true;
        self.was_turned = false;
    }

    /// Lets the player turn the arm no longer. Who did not turn it wanted to hold it closer, or away again.
    pub fn stop_turning(&mut self, wearer: &mut impl Wearer) {
        if !self.was_turned && !wearer.has_gamepad() {
            wearer.play(Gesture::Zoom);
            self.is_close = !self.is_close;
        }
        self.is_turning = false;
        self.was_turned = false;
    }

    /// Ends the turning without anything else, as the menu closes while the player holds the key. Says whether that was so.
    pub(super) fn cancel_turning(&mut self) -> bool {
        self.was_turned = false;
        mem::take(&mut self.is_turning)
    }

    /// Lets the player wait, as nothing has been done with the menu for a while, or not any more.
    pub fn rest(&self, is_idle: bool, wearer: &mut impl Wearer) {
        wearer.play(if is_idle { Gesture::Idle } else { Gesture::StopIdle });
    }

    /// Turns the arm with the right stick. `seconds` is how long the frame is.
    pub fn follow_stick(&mut self, stick: [f32; 2], seconds: f32, wearer: &mut impl Wearer) {
        self.turn.wanted = stick;
        self.was_turned = true;
        wearer.apply(Effect::Turn(self.turn.follow(seconds)));
    }

    /// Turns the arm with the mouse, which moved by so many pixels. `seconds` is how long the frame is.
    pub fn follow_mouse(&mut self, movement: [i32; 2], seconds: f32, wearer: &mut impl Wearer) {
        if wearer.uses_gamepad() {
            return;
        }
        self.turn.add_mouse(movement, wearer.now());
        self.was_turned = true;
        wearer.apply(Effect::Turn(self.turn.follow(seconds)));
    }

    /// Lets a frame pass. `waits` is whether a menu stops the time, but not the one that stops the whole game.
    pub fn update(&mut self, seconds: f32, waits: bool, wearer: &mut impl Wearer) {
        if self.is_active {
            if !self.is_turning {
                self.turn.wanted = [0.0; 2];
            }
            if turn::length(self.turn.wanted) == 0.0 {
                wearer.apply(Effect::Turn(self.turn.follow(seconds)));
            }
            if waits {
                wearer.apply(Effect::MoveWhilePaused);
            }
        } else {
            self.save(wearer);
        }
        if mem::take(&mut self.closes_menu) {
            send(wearer, *names::PIPBOY, MessageKind::Hide, Payload::Bool(true));
        }
    }

    /// Forgets what it was doing, before another game is loaded.
    pub fn reset(&mut self, wearer: &mut impl Wearer) {
        self.turn.stop();
        self.holotape = None;
        self.terminal = None;
        self.lowered = None;
        self.is_turning = false;
        self.was_turned = false;
        self.is_opening = false;
        self.is_closing = false;
        self.set_active(false, wearer);
        self.saves = false;
        self.to_use = None;
        self.destination = None;
    }

    /// The arm begins to rise.
    fn begin(&mut self, wearer: &mut impl Wearer) {
        if !self.is_active {
            wearer.apply(Effect::Look(true));
            self.keep_mouse_on_screen(wearer);
            self.had_light = !wearer.is_in_power_armor() && wearer.is_light_on();
            if self.had_light {
                wearer.apply(Effect::Light(false));
            }
            self.set_active(true, wearer);
        }
        if self.up.is_none() {
            self.show(wearer);
        }
        if self.menu == Some(*names::PIPBOY) {
            send(wearer, *names::PIPBOY, MessageKind::Show, Payload::None);
        }
    }

    /// The arm is up.
    fn show(&mut self, wearer: &mut impl Wearer) {
        self.is_opening = false;
        match (self.menu, self.holotape, self.terminal) {
            (Some(menu), tape, _) if menu == *names::VOICE => {
                if !wearer.is_open(*names::PIPBOY) {
                    self.close(false, wearer);
                } else if self.up.is_none()
                    && let Some(tape) = tape
                {
                    wearer.apply(Effect::Listen(tape));
                }
            }
            (Some(menu), tape, _) if menu == *names::PROGRAM => {
                // It is gone if another game was loaded meanwhile.
                if let Some(tape) = tape {
                    wearer.apply(Effect::Start(tape));
                }
            }
            (Some(menu), _, Some(terminal)) if menu == *names::TERMINAL => {
                wearer.apply(Effect::ShowTerminal(terminal));
            }
            (Some(menu), ..) if menu == *names::PIPBOY => {
                send(wearer, menu, MessageKind::Update, Payload::Text(names::OPENING.into()));
            }
            (Some(menu), ..) => send(wearer, menu, MessageKind::Show, Payload::None),
            (None, ..) => {}
        }
        if wearer.has_gamepad() && !self.is_close {
            self.is_close = wearer.play(Gesture::Zoom);
        }
    }

    /// The arm begins to sink.
    fn sink(&mut self, wearer: &mut impl Wearer) {
        const MINUTES_PER_MILLISECOND: f32 = 1.666_666_7e-5;

        if wearer.is_open(*names::PIPBOY) {
            self.closes_menu = true;
        }
        if self.is_active {
            if mem::take(&mut self.had_light) {
                wearer.apply(Effect::Light(true));
            }
            wearer.apply(Effect::Bounds(None));
            wearer.apply(Effect::Look(false));
        }
        let minutes = wearer.now().wrapping_sub(self.saved_at) as f32 * MINUTES_PER_MILLISECOND;
        if self.saving.is_on && self.destination.is_none() && minutes > self.saving.minutes && wearer.may_save() {
            self.saves = true;
        }
        match self.closing {
            Some(Closing::Forced) => {
                self.saves = false;
                self.to_use = None;
                self.destination = None;
                self.finish(wearer);
            }
            Some(Closing::InPowerArmor) => self.finish(wearer),
            Some(Closing::WithAnimation) | None => {}
        }
    }

    /// The arm is down.
    fn finish(&mut self, wearer: &mut impl Wearer) {
        if self.is_active {
            self.set_active(false, wearer);
            wearer.apply(Effect::Camera(false));
        }
        let is_opening = self.is_opening;
        self.forget_what_opens();
        self.is_opening = is_opening;
        send(wearer, *names::WAITING, MessageKind::Update, Payload::None);
        self.save(wearer);
        if wearer.is_camera_near()
            && let Some(item) = self.to_use.take()
        {
            wearer.apply(Effect::Use(item));
        }
        if let Some(place) = self.destination.take() {
            wearer.apply(Effect::Travel(place));
        }
    }

    /// Shows the menu for which the arm is lowered.
    fn make_room(&mut self, reason: Reason, wearer: &mut impl Wearer) {
        if reason != Reason::Perks || wearer.is_in_power_armor() {
            wearer.apply(Effect::Screen(false));
        }
        match reason {
            Reason::Book => send(wearer, *names::BOOK, MessageKind::Show, Payload::None),
            Reason::Perks => wearer.apply(Effect::ShowPerks),
            // Its menu was told at once, and waits for this by itself.
            Reason::Examine(_) => {}
        }
    }

    fn forget_what_opens(&mut self) {
        self.menu = None;
        self.holotape = None;
        self.terminal = None;
        self.up = None;
        self.closing = None;
        self.is_opening = false;
        self.is_closing = false;
    }

    fn keep_mouse_on_screen(&self, wearer: &mut impl Wearer) {
        let Area { left, top, width, height, .. } = self.area;
        let Area { left_in_power_armor, top_in_power_armor, width_in_power_armor, height_in_power_armor, .. } =
            self.area;
        let bounds = match (wearer.uses_gamepad(), wearer.is_in_power_armor()) {
            (false, _) => None,
            (true, false) => Some([[left, top], [width, height]]),
            (true, true) => {
                Some([[left_in_power_armor, top_in_power_armor], [width_in_power_armor, height_in_power_armor]])
            }
        };
        wearer.apply(Effect::Bounds(bounds));
    }

    fn set_active(&mut self, is_active: bool, wearer: &mut impl Wearer) {
        if self.is_active != is_active {
            self.is_active = is_active;
            wearer.apply(Effect::Active(is_active));
        }
    }

    fn save(&mut self, wearer: &mut impl Wearer) {
        if mem::take(&mut self.saves) {
            wearer.apply(Effect::Save);
            self.saved_at = wearer.now();
        }
    }
}

fn send(wearer: &mut impl Wearer, menu: Name, kind: MessageKind, payload: Payload) {
    wearer.messages().push(Message { menu, kind, payload });
}

#[cfg(test)]
mod tests {
    use f4_core::name::Name;
    use f4_platform::input::controls::Context;
    use f4_world::{Message, MessageKind, Payload};

    use super::{Arm, Effect, Gesture, Reason, Wearer, names};
    use crate::stack::{Change, Surroundings};

    /// A player who can always move.
    #[derive(Default)]
    struct Player {
        messages: Vec<Message>,
        gestures: Vec<Gesture>,
        effects: Vec<Effect>,
        may_use: bool,
    }

    impl Surroundings for Player {
        fn messages(&mut self) -> &mut Vec<Message> {
            &mut self.messages
        }
        fn add_keys(&mut self, _: Context) {}
        fn remove_keys(&mut self, _: Context) -> bool {
            false
        }
        fn has_button_for(&self, _: Name) -> bool {
            false
        }
        fn uses_gamepad(&self) -> bool {
            false
        }
        fn tell(&mut self, _: Change) {}
    }

    impl Wearer for Player {
        fn play(&mut self, gesture: Gesture) -> bool {
            self.gestures.push(gesture);
            true
        }
        fn apply(&mut self, effect: Effect) {
            self.effects.push(effect);
        }
        fn may_use_pipboy(&self) -> bool {
            self.may_use
        }
        fn is_in_power_armor(&self) -> bool {
            false
        }
        fn is_light_on(&self) -> bool {
            false
        }
        fn has_gamepad(&self) -> bool {
            false
        }
        fn is_open(&self, _: Name) -> bool {
            true
        }
        fn may_save(&self) -> bool {
            false
        }
        fn is_camera_near(&self) -> bool {
            true
        }
        fn now(&self) -> u64 {
            0
        }
    }

    fn opened() -> (Arm, Player) {
        let (mut arm, mut player) = (Arm::default(), Player { may_use: true, ..Player::default() });
        arm.open(*names::PIPBOY, &mut player);
        arm.move_on(&mut player);
        arm.hear(*names::UP, &mut player);
        (arm, player)
    }

    #[test]
    fn the_menu_opens_when_the_arm_moves_and_is_told_when_it_is_up() {
        let (arm, player) = opened();
        let sent: Vec<_> = player.messages.iter().map(|message| (message.kind, message.payload.clone())).collect();
        let is_up = Payload::Text("OnPipboyOpening".into());
        assert_eq!(sent, [(MessageKind::Show, Payload::None), (MessageKind::Update, is_up)]);
        assert_eq!(player.gestures, [Gesture::Raise]);
        assert!(arm.is_active() && !arm.is_busy());
    }

    #[test]
    fn a_quest_can_forbid_it() {
        let (mut arm, mut player) = (Arm::default(), Player::default());
        arm.open(*names::PIPBOY, &mut player);
        assert!(arm.is_busy());
        arm.move_on(&mut player);
        assert!(!arm.is_busy() && !arm.is_active());
        assert_eq!(player.effects, [Effect::Camera(true), Effect::Camera(false)]);
        assert!(player.messages.is_empty() && player.gestures.is_empty());
    }

    #[test]
    fn it_is_in_use_until_the_arm_is_down() {
        let (mut arm, mut player) = opened();
        arm.close(false, &mut player);
        arm.move_on(&mut player);
        player.messages.clear();
        arm.update(0.1, false, &mut player);
        assert_eq!(player.messages[0].payload, Payload::Bool(true), "the menu may close now");
        assert!(arm.is_active() && arm.is_busy());
        arm.hear(*names::DOWN, &mut player);
        assert!(!arm.is_active() && !arm.is_busy());
    }

    #[test]
    fn it_makes_room_for_a_book_and_comes_back() {
        let (mut arm, mut player) = opened();
        player.messages.clear();
        arm.lower(Reason::Book, &mut player);
        assert!(player.messages.is_empty(), "the arm is still in the way");
        arm.hear(*names::LOWERED, &mut player);
        assert_eq!(player.messages[0].menu, *names::BOOK);
        arm.raise(&mut player);
        assert_eq!(arm.lowered(), Some(Reason::Book));
        arm.hear(*names::BACK, &mut player);
        assert_eq!(arm.lowered(), None);
    }
}
