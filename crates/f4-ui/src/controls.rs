//! Which menu gets a key.
//!
//! [`Keys`] sees everything that the player does before menus and the rest of the game do. It makes keys for the movie
//! on top, opens the Pip-Boy, V.A.T.S. and the menu that stops the game, and stores and loads quickly. What it keeps for
//! itself goes no further. The rest is for favorites, then for the mouse ([`moves_cursor`]), and then for the open menus,
//! see [`Stack::act`](crate::stack::Stack::act).

pub mod extra;
pub mod remap;

use std::mem;

use f4_core::settings::settings;
use f4_platform::input::{
    Input,
    buttons::{Button, Device},
    event::{Event, Meaning, Press, Signal},
    gamepad::{Direction, Side},
    layers::{Actions, Features, LayerId, Layers, Sender},
};

use crate::{
    movie,
    names::{Named, named},
};

named! {
    /// An action of the control map that menus know, or that opens one.
    pub enum Known {
        /// Yes.
        Accept = "Accept",
        /// Using something in the world.
        Activate = "Activate",
        /// Walking back.
        Back = "Back",
        /// The camera goes along a path, for who makes the game.
        CameraPath = "CameraPath",
        /// No, or back.
        Cancel = "Cancel",
        /// The left button of the mouse.
        Click = "Click",
        /// The console.
        Console = "Console",
        /// Something for who makes the game, which does nothing any more.
        ConsoleToggles = "ConsoleToggles",
        /// The mouse.
        Cursor = "Cursor",
        /// Down in a menu.
        Down = "Down",
        /// Walking forward.
        Forward = "Forward",
        /// Down in a menu, with a key for letters.
        KeyDown = "KeyDown",
        /// Up in a menu, with a key for letters.
        KeyUp = "KeyUp",
        /// Landing a vertibird.
        Land = "Land",
        /// Left in a menu.
        Left = "Left",
        /// The left stick.
        LeftStick = "LeftStick",
        /// A page down.
        PageDown = "PageDown",
        /// A page up.
        PageUp = "PageUp",
        /// The menu that stops the game.
        Pause = "Pause",
        /// The Pip-Boy, or its light if the key is held.
        Pipboy = "Pipboy",
        /// The Pip-Boy with quests.
        QuickData = "QuickData",
        /// The Pip-Boy with items.
        QuickInventory = "QuickInventory",
        /// Loading what was stored quickly.
        Quickload = "Quickload",
        /// The Pip-Boy with the map.
        QuickMap = "QuickMap",
        /// The Pip-Boy with the radio.
        QuickRadio = "QuickRadio",
        /// Storing the game quickly.
        Quicksave = "Quicksave",
        /// The Pip-Boy with what the player is like.
        QuickStats = "QuickStats",
        /// Right in a menu.
        Right = "Right",
        /// A picture of the game.
        Screenshot = "Screenshot",
        /// Walking to the left.
        StrafeLeft = "StrafeLeft",
        /// Walking to the right.
        StrafeRight = "StrafeRight",
        /// Up in a menu.
        Up = "Up",
        /// V.A.T.S.
        Vats = "VATS",
        /// The camera comes nearer.
        ZoomIn = "ZoomIn",
        /// The camera goes away.
        ZoomOut = "ZoomOut",
    }
}

impl Known {
    /// What an event means, if the player may do it.
    fn allowed(event: &Event) -> Option<Self> {
        event.action().and_then(Self::find)
    }

    /// What an event means, whether the player may do it or not.
    fn meant(event: &Event) -> Option<Self> {
        match event.meaning {
            Meaning::Action(action) | Meaning::Forbidden(action) => Self::find(action),
            Meaning::Nothing => None,
        }
    }

    /// The key of Flash that always stands for this in a menu.
    fn menu_key(self) -> Option<u32> {
        Some(match self {
            Self::Accept | Self::Land => flash::ENTER,
            Self::Cancel => flash::ESCAPE,
            Self::PageUp => flash::PAGE_UP,
            Self::PageDown => flash::PAGE_DOWN,
            Self::Up | Self::KeyUp => flash::UP,
            Self::Down | Self::KeyDown => flash::DOWN,
            Self::Left => flash::LEFT,
            Self::Right => flash::RIGHT,
            _ => return None,
        })
    }

    /// The key of Flash that this stands for while walking counts as a direction.
    fn walking_key(self) -> Option<u32> {
        Some(match self {
            Self::Forward => flash::UP,
            Self::Back => flash::DOWN,
            Self::StrafeLeft => flash::LEFT,
            Self::StrafeRight => flash::RIGHT,
            _ => return None,
        })
    }

    fn opens_pipboy(self) -> bool {
        matches!(
            self,
            Self::Pipboy
                | Self::QuickStats
                | Self::QuickInventory
                | Self::QuickData
                | Self::QuickMap
                | Self::QuickRadio
        )
    }
}

/// Numbers of keys in Flash.
mod flash {
    pub const ENTER: u32 = 13;
    pub const ESCAPE: u32 = 27;
    pub const PAGE_UP: u32 = 33;
    pub const PAGE_DOWN: u32 = 34;
    pub const LEFT: u32 = 37;
    pub const UP: u32 = 38;
    pub const RIGHT: u32 = 39;
    pub const DOWN: u32 = 40;
    /// The highest number that the original hands on.
    pub const LAST: u32 = 229;
}

settings! {
    /// How keys behave in menus and for the Pip-Boy.
    pub struct Settings {
        /// For how many seconds a key has to be held before it repeats itself in a menu.
        first_repeat: f32 = Ini("fKeyboardRepeatDelay:Controls", 0.3),
        /// The time between repeats later on, in seconds.
        later_repeat: f32 = Ini("fKeyboardRepeatRate:Controls", 0.05),
        /// For how many seconds the key of the Pip-Boy has to be held for its light.
        light_delay: f32 = Ini("fPipboyLightDelay:Controls", 0.3),
        /// For how many seconds the Pip-Boy does not open after the camera came nearer or went away.
        pipboy_after_zoom: f32 = Ini("fPipboyZoomDelay:Controls", 0.18),
        /// Whether the console opens in survival mode.
        console_in_survival: bool = Game("bEnableConsoleMenuDuringSurvival", false),
    }
}

/// What the game is doing, as far as it matters for who gets a key.
#[derive(Clone, Copy, Debug, Default)]
pub struct Situation {
    /// Whether the player types text somewhere.
    pub is_typing: bool,
    /// Whether a video plays over everything. Keys do nothing else then.
    pub plays_video: bool,
    /// Whether [an open menu stops time](crate::stack::Stack::is_paused).
    pub is_paused: bool,
    /// Whether [an open menu forbids](crate::stack::Stack::blocks_pause_menu) the one that stops the game.
    pub blocks_pause_menu: bool,
    /// Whether [an open menu](crate::stack::Stack::takes_walking_as_direction) takes the keys for walking as directions.
    pub walking_is_direction: bool,
    /// Whether the menu for V.A.T.S. is open.
    pub vats_is_open: bool,
    /// Whether V.A.T.S. does anything, also after its menu closed.
    pub vats_is_busy: bool,
    /// Whether a terminal is open.
    pub terminal_is_open: bool,
    /// Whether the picture gets dark or bright.
    pub is_fading: bool,
    /// Whether the menu that stops the game is open.
    pub pause_menu_is_open: bool,
    /// Whether all files of the game are there.
    pub data_is_ready: bool,
    /// Whether a new game was chosen in the main menu.
    pub starts_new_game: bool,
    /// Whether the game can be saved now.
    pub can_save: bool,
    /// Whether a save can be loaded now.
    pub can_load: bool,
    /// Whether it is survival mode.
    pub is_survival: bool,
    /// What the Pip-Boy does.
    pub pipboy: Pipboy,
    /// Whether the camera shows who talks.
    pub is_dialogue_camera: bool,
    /// The player, once there is one.
    pub player: Option<Player>,
}

/// What the Pip-Boy does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pipboy {
    /// Nothing.
    #[default]
    Away,
    /// The player lifts it.
    Opening,
    /// It is open, or the player lowers it.
    InUse,
}

/// The state of the player's person.
#[derive(Clone, Copy, Debug, Default)]
pub struct Player {
    /// Whether they die or are dead.
    pub is_dying: bool,
    /// Whether they aim through their weapon's sights.
    pub is_aiming: bool,
    /// Whether they get into power armor or out of it at the moment.
    pub changes_power_armor: bool,
    /// Whether the game moves them and not the player.
    pub is_led: bool,
    /// Whether their animations (`bBlockPipboy`) or another part of the game forbid the Pip-Boy.
    pub blocks_pipboy: bool,
    /// Whether they can turn on the light. In power armor that depends on the helmet.
    pub has_light: bool,
    /// Who waits for a command of theirs.
    pub commands: Commanded,
}

/// Who waits for a command of the player. The key for the Pip-Boy ends that, and does not open it then.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Commanded {
    /// Nobody.
    #[default]
    Nobody,
    /// A companion.
    Somebody,
    /// A companion who is to heal somebody. Nothing ends that.
    Healer,
}

/// Something that the game has to do because of a key.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Request {
    /// Gives this to the movie on top, with [`Stack::input`](crate::stack::Stack::input).
    Movie(movie::Input),
    /// Tells the movie on top where a stick is, to the right and up. Flash has nothing for this: Scaleform has an event
    /// of its own, `GamePadAnalogEvent`.
    Stick {
        /// Which one.
        side: Side,
        /// How far, up to 1.
        position: [f32; 2],
    },
    /// The player uses another device than before. All menus have to know, and pictures of buttons change.
    DeviceChanged {
        /// Whether it is a gamepad.
        is_gamepad: bool,
    },
    /// Saves the game in the place for quick saves, with a picture.
    QuickSave,
    /// Loads the last quick save.
    QuickLoad,
    /// The key for V.A.T.S. is pressed, held or let go.
    Vats(Press),
    /// Opens the console, or closes it.
    ToggleConsole,
    /// Lets the camera go along a path, for who makes the game.
    StartCameraPath,
    /// Opens the menu that stops the game, or closes it.
    TogglePauseMenu {
        /// Whether the picture of the world is kept first, for a save.
        keeps_picture: bool,
    },
    /// Shows the menu that stops the game, which is open already, once more.
    ShowPauseMenuAgain,
    /// The window went to the back, or came back to the front.
    Paused(bool),
    /// Tells the player that the Pip-Boy cannot be used now: `sPipboyUnavailable`.
    PipboyUnavailable,
    /// Turns the light on or off.
    ToggleLight,
    /// The companion does not wait for a command any more. The player says so, unless one is carried out.
    EndCommand,
    /// The player lifts the Pip-Boy, after the picture of the world was kept for a save. The action of the key says which page it has.
    /// With [`Known::Pipboy`], that is the last one.
    OpenPipboy(Known),
}

/// What became of the events of a frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HandedOut {
    /// What the game has to do, in this order.
    pub requests: Vec<Request>,
    /// What is left for others, in order.
    pub rest: Vec<Event>,
}

/// Whether an event goes on to others.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fate {
    GoesOn,
    Ends,
}

/// What became of the key for the Pip-Boy since it went down.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum PipboyKey {
    #[default]
    Up,
    /// It can still open the Pip-Boy.
    Down,
    /// It was held for the light.
    Used,
}

/// Forbids the Pip-Boy for a moment.
#[derive(Clone, Copy, Debug)]
struct Zoom {
    layer: LayerId,
    seconds: f32,
}

/// Hands out keys, and remembers what it has to for that.
#[derive(Clone, Debug, Default)]
pub struct Keys {
    /// How keys behave.
    pub settings: Settings,
    /// For how long the key that repeats itself in a menu was held when it did so last.
    last_repeat: Option<f32>,
    pipboy_key: PipboyKey,
    zoom: Option<Zoom>,
    /// Whether a key opened a menu in this frame. Only one can.
    has_opened: bool,
    wants_screenshot: bool,
}

/// What belongs to one event.
struct Desk<'a> {
    situation: &'a Situation,
    input: &'a mut Input,
    requests: &'a mut Vec<Request>,
}

impl Keys {
    /// Hands out the events of a frame that takes `seconds`.
    pub fn hand_out(&mut self, events: &[Event], seconds: f32, situation: &Situation, input: &mut Input) -> HandedOut {
        let mut out = HandedOut::default();
        self.has_opened = false;
        if situation.plays_video {
            out.rest = events.to_vec();
        } else {
            for event in events {
                let desk = &mut Desk { situation, input: &mut *input, requests: &mut out.requests };
                if self.hand_on(event, desk) == Fate::GoesOn {
                    out.rest.push(*event);
                }
            }
        }
        self.follow_zoom(seconds, &mut input.layers);
        out
    }

    fn hand_on(&mut self, event: &Event, desk: &mut Desk<'_>) -> Fate {
        self.tell_movie(event, desk);
        let press = match event.signal {
            Signal::Connection(is_gamepad) => {
                desk.requests.push(Request::DeviceChanged { is_gamepad });
                return Fate::GoesOn;
            }
            Signal::Button(press) => press,
            Signal::Stick { .. } | Signal::MouseMove(_) | Signal::Cursor(_) | Signal::Typed(_) => return Fate::GoesOn,
        };
        let Some(known) = Known::allowed(event) else { return Fate::GoesOn };
        match known {
            Known::Click => {
                if press.is_new() || press.is_released() {
                    desk.movie(movie::Input::MouseButton { button: 0, is_down: press.is_new() });
                }
                Fate::GoesOn
            }
            Known::Quicksave | Known::Quickload if !desk.situation.is_paused => {
                save_or_load(known, &press, desk);
                Fate::Ends
            }
            Known::CameraPath | Known::Pause | Known::Console | Known::ConsoleToggles | Known::Vats => {
                self.open_menu(known, &press, desk);
                Fate::Ends
            }
            Known::Screenshot if desk.situation.data_is_ready => {
                self.wants_screenshot |= press.is_released();
                Fate::Ends
            }
            Known::ZoomIn | Known::ZoomOut => {
                if press.is_released() {
                    self.block_pipboy(&mut desk.input.layers);
                }
                Fate::GoesOn
            }
            _ if known.opens_pipboy() && can_use_pipboy(desk.situation) => self.use_pipboy(known, &press, desk),
            _ => Fate::GoesOn,
        }
    }

    /// Gives the movie on top what it can use. Others get the event as well.
    fn tell_movie(&mut self, event: &Event, desk: &mut Desk<'_>) {
        let is_typing = desk.situation.is_typing;
        let uses_gamepad = desk.input.gamepad.is_connected();
        match event.signal {
            Signal::Typed(letter) if is_typing => desk.movie(movie::Input::Letter(letter)),
            Signal::Stick { side, position, before, now } => {
                desk.requests.push(Request::Stick { side, position });
                if Known::allowed(event) == Some(Known::LeftStick) {
                    match (before, now) {
                        (Some(before), None) => desk.movie(movie::Input::Key { code: arrow(before), is_down: false }),
                        (None, Some(now)) => desk.movie(movie::Input::Key { code: arrow(now), is_down: true }),
                        (None, None) | (Some(_), Some(_)) => {}
                    }
                }
            }
            Signal::Button(press) => match press.device {
                Device::Mouse if !uses_gamepad => {
                    if let Some(input) = mouse_input(&press) {
                        desk.movie(input);
                    }
                }
                Device::Keyboard if !uses_gamepad || is_typing => self.tell_key(event, &press, desk),
                Device::Gamepad => self.tell_key(event, &press, desk),
                Device::Keyboard | Device::Mouse => {}
            },
            Signal::Typed(_) | Signal::MouseMove(_) | Signal::Cursor(_) | Signal::Connection(_) => {}
        }
    }

    fn tell_key(&mut self, event: &Event, press: &Press, desk: &mut Desk<'_>) {
        let Situation { is_typing, walking_is_direction, .. } = *desk.situation;
        let meant = Known::meant(event);
        let walking = meant
            .filter(|_| walking_is_direction && press.device == Device::Keyboard && !is_typing)
            .and_then(Known::walking_key);
        if meant == Some(Known::Activate) && !is_typing {
            self.press_key(flash::ENTER, press, desk);
        }
        // A gamepad's button without a meaning counts as the key with the same number, as in the original.
        let code = walking
            .or_else(|| Known::allowed(event).and_then(Known::menu_key))
            .or_else(|| desk.input.names(Device::Keyboard).menu_key(press.button));
        if let Some(code) = code {
            self.press_key(code, press, desk);
        }
    }

    /// Tells the movie that a key of Flash goes down or up, or repeats itself.
    fn press_key(&mut self, code: u32, press: &Press, desk: &mut Desk<'_>) {
        if !(1..=flash::LAST).contains(&code) {
            return;
        }
        if press.is_released() {
            self.last_repeat = None;
        } else if !press.is_new() {
            let next = self.last_repeat.map_or(self.settings.first_repeat, |last| self.settings.later_repeat + last);
            if next > press.held {
                return;
            }
            self.last_repeat = Some(press.held);
        }
        desk.movie(movie::Input::Key { code, is_down: !press.is_released() });
    }

    fn open_menu(&mut self, known: Known, press: &Press, desk: &mut Desk<'_>) {
        let Situation { is_paused, player, .. } = *desk.situation;
        let is_dying = player.is_some_and(|player| player.is_dying);
        let changes_armor = player.is_some_and(|player| player.changes_power_armor);
        let is_free = !is_paused && !is_dying;

        let allows_vats = desk.input.layers.allow_actions(Actions::VATS | Actions::FIGHTING)
            && desk.input.layers.allow_features(Features::VATS);
        if known == Known::Vats && is_free && allows_vats && !changes_armor {
            desk.requests.push(Request::Vats(*press));
            self.has_opened = true;
            return;
        }

        let is_always_allowed = matches!(known, Known::Pause | Known::Console);
        let allows_menus = desk.input.layers.allow_actions(Actions::MENU) && !desk.situation.vats_is_busy;
        if !press.is_released() || self.has_opened || !(allows_menus || is_always_allowed) {
            return;
        }
        let allows_console =
            desk.situation.data_is_ready && (!desk.situation.is_survival || self.settings.console_in_survival);
        match known {
            Known::Console if allows_console => {
                desk.requests.push(Request::ToggleConsole);
                self.has_opened = true;
            }
            // It opens nothing any more, but still counts.
            Known::ConsoleToggles if allows_console => self.has_opened = true,
            Known::CameraPath if is_free => desk.requests.push(Request::StartCameraPath),
            Known::Pause if can_pause(desk.situation) => {
                desk.requests.push(Request::TogglePauseMenu { keeps_picture: true });
                self.has_opened = true;
            }
            _ => {}
        }
    }

    fn use_pipboy(&mut self, known: Known, press: &Press, desk: &mut Desk<'_>) -> Fate {
        let is_released = press.is_released();
        let is_unavailable =
            is_released && !desk.input.layers.allow_actions(Actions::PIPBOY) && !desk.situation.terminal_is_open;
        if is_unavailable {
            desk.requests.push(Request::PipboyUnavailable);
        }
        let Some(player) = desk.situation.player.filter(|player| !player.is_led) else { return Fate::GoesOn };

        let mut fate = Fate::GoesOn;
        if press.is_new() {
            self.pipboy_key = PipboyKey::Down;
        }
        if self.pipboy_key == PipboyKey::Down && known == Known::Pipboy && press.is_held_for(self.settings.light_delay)
        {
            if desk.input.layers.allow_features(Features::PIPBOY_LIGHT) && player.has_light {
                desk.requests.push(Request::ToggleLight);
                fate = Fate::Ends;
            }
            self.pipboy_key = PipboyKey::Used;
        }
        if is_released && mem::take(&mut self.pipboy_key) == PipboyKey::Down {
            let is_blocked = player.is_dying || player.changes_power_armor || player.blocks_pipboy;
            if player.commands != Commanded::Nobody {
                if player.commands == Commanded::Somebody {
                    desk.requests.push(Request::EndCommand);
                }
                fate = Fate::Ends;
            } else if !is_blocked && !is_unavailable {
                desk.requests.push(Request::OpenPipboy(known));
                fate = Fate::Ends;
            }
        }
        fate
    }

    /// Forbids the Pip-Boy until [`Settings::pipboy_after_zoom`] is over.
    fn block_pipboy(&mut self, layers: &mut Layers) {
        let layer = layers.allocate("Camera Zoom Disable Pipboy");
        if let Some(old) = mem::replace(&mut self.zoom, layer.map(|layer| Zoom { layer, seconds: 0.0 })) {
            layers.release(old.layer);
        }
        if let Some(layer) = layer {
            layers.set_actions(layer, Actions::PIPBOY, false, Sender::Menu);
        }
    }

    fn follow_zoom(&mut self, seconds: f32, layers: &mut Layers) {
        let Some(zoom) = &mut self.zoom else { return };
        zoom.seconds += seconds;
        if zoom.seconds >= self.settings.pipboy_after_zoom {
            layers.release(zoom.layer);
            self.zoom = None;
        }
    }

    /// Stops the game because its window went to the back, and says when it is in front again.
    pub fn window_changed(&mut self, is_in_front: bool, situation: &Situation) -> Vec<Request> {
        if is_in_front {
            return vec![Request::Paused(false)];
        }
        let stops = if !situation.is_paused && !situation.is_fading {
            let can_open = can_pause(situation) && !self.has_opened;
            self.has_opened |= can_open;
            can_open.then_some(Request::TogglePauseMenu { keeps_picture: true })
        } else if situation.pause_menu_is_open {
            Some(Request::ShowPauseMenuAgain)
        } else {
            Some(Request::TogglePauseMenu { keeps_picture: false })
        };
        stops.into_iter().chain([Request::Paused(true)]).collect()
    }

    /// Asks for a picture of the game, as the key does. Says whether nobody had done so yet.
    pub fn ask_for_screenshot(&mut self) -> bool {
        !mem::replace(&mut self.wants_screenshot, true)
    }

    /// Whether somebody wants a picture of the game. Whoever asks has to make it.
    pub fn take_screenshot(&mut self) -> bool {
        mem::take(&mut self.wants_screenshot)
    }
}

impl Desk<'_> {
    fn movie(&mut self, input: movie::Input) {
        self.requests.push(Request::Movie(input));
    }
}

/// Whether an event is for the [mouse in menus](crate::cursor::Cursor).
pub fn moves_cursor(event: &Event) -> bool {
    matches!(event.signal, Signal::Cursor(_)) || Known::allowed(event) == Some(Known::Cursor)
}

fn arrow(direction: Direction) -> u32 {
    match direction {
        Direction::Up => flash::UP,
        Direction::Right => flash::RIGHT,
        Direction::Down => flash::DOWN,
        Direction::Left => flash::LEFT,
    }
}

/// What a movie gets for a button of the mouse. The left one is not here, as it is an action of its own: `Click`.
fn mouse_input(press: &Press) -> Option<movie::Input> {
    let is_down = press.is_new();
    match press.button {
        Button(button @ 1..=2) if is_down || press.is_released() => {
            Some(movie::Input::MouseButton { button: button as u8, is_down })
        }
        Button::WHEEL_UP if is_down => Some(movie::Input::Wheel(1.0)),
        Button::WHEEL_DOWN if is_down => Some(movie::Input::Wheel(-1.0)),
        _ => None,
    }
}

fn save_or_load(known: Known, press: &Press, desk: &mut Desk<'_>) {
    let Situation { data_is_ready, can_save, can_load, is_survival, .. } = *desk.situation;
    if !press.is_released() || !data_is_ready {
        return;
    }
    if known == Known::Quicksave && can_save && !is_survival {
        desk.requests.push(Request::QuickSave);
    } else if known == Known::Quickload && can_load {
        desk.requests.push(Request::QuickLoad);
    }
}

fn can_pause(situation: &Situation) -> bool {
    !situation.blocks_pause_menu && situation.pipboy != Pipboy::Opening && !situation.starts_new_game
}

/// Whether the keys of the Pip-Boy are for it now, and not for an open menu or nobody.
fn can_use_pipboy(situation: &Situation) -> bool {
    let is_busy = situation.player.is_some_and(|player| player.is_dying || player.is_aiming);
    let is_elsewhere = situation.vats_is_open || situation.is_paused || situation.is_dialogue_camera;
    !is_busy && !is_elsewhere && situation.pipboy == Pipboy::Away
}

#[cfg(test)]
pub(crate) mod tests {
    use f4_platform::input::{
        self, Input,
        buttons::{Button, Device},
        controls::Context,
        event::{Event, Meaning, Press, Signal},
        layers::{Actions, Sender},
        tables::Tables,
    };

    use super::{Keys, Known, Player, Request, Situation, moves_cursor};
    use crate::{movie, names::Named};

    /// A few made-up actions and buttons.
    pub(crate) fn input() -> Input {
        let program = b"Forward\t0x57\t0xff\t0xff\t1\t1\t0\t0x1\n\
            Activate\t0x45\t0xff\t0x1000\t1\t1\t1\t0x04\n\
            Attack\t0xff\t0x0\t0x000a\t1\t1\t1\t0x40\n\
            Look\t0xff\t0xa00\t0xc\t0\t0\t0\t0x2\n\0\
            DPad_Up\t0x1\nXenon_A\t0x1000\n\0Backspace\t0x08\t8\nE\t0x45\t69\nW\t0x57\t87\nF13\t0x7C\t0\n\0\
            \xb4\t0xBA\0\xe8\t0xBA\0\xe0\t0x30\0\xfc\t0xBA\0Mouse1\t0x0\t0\n\0";
        let mut input = Input::new(&Tables::find(program).unwrap(), None, input::Settings::default()).unwrap();
        input.controls.push(Context::Gameplay);
        input
    }

    /// A key that is down (1) or goes up (0), after it was held for some seconds.
    fn key(button: i32, meaning: Option<Known>, value: f32, held: f32) -> Event {
        let press = Press { device: Device::Keyboard, button: Button(button), value, held };
        let meaning = meaning.map_or(Meaning::Nothing, |known| Meaning::Action(known.name()));
        Event { signal: Signal::Button(press), meaning }
    }

    fn for_movie(code: u32, is_down: bool) -> Request {
        Request::Movie(movie::Input::Key { code, is_down })
    }

    const E: i32 = 0x45;

    #[test]
    fn a_movie_gets_keys_and_repeats() {
        let (mut keys, mut input, situation) = (Keys::default(), input(), Situation::default());
        let mut press = |known, value, held| {
            let out = keys.hand_out(&[key(E, known, value, held)], 0.1, &situation, &mut input);
            assert_eq!(out.rest.len(), 1);
            out.requests
        };
        assert_eq!(press(None, 1.0, 0.0), [for_movie(69, true)]);
        assert_eq!(press(None, 1.0, 0.2), []);
        assert_eq!(press(None, 1.0, 0.3), [for_movie(69, true)]);
        assert_eq!(press(None, 1.0, 0.33), []);
        assert_eq!(press(None, 1.0, 0.36), [for_movie(69, true)]);
        assert_eq!(press(None, 0.0, 0.4), [for_movie(69, false)]);
        // What a key means comes before the key itself, and using something is both.
        assert_eq!(press(Some(Known::Cancel), 1.0, 0.0), [for_movie(27, true)]);
        assert_eq!(press(Some(Known::Activate), 1.0, 0.0), [for_movie(13, true), for_movie(69, true)]);
    }

    #[test]
    fn walking_is_a_direction_only_in_some_menus() {
        let (mut keys, mut input) = (Keys::default(), input());
        let forward = key(0x57, Some(Known::Forward), 1.0, 0.0);
        let forbidden = Event { meaning: Meaning::Forbidden(Known::Forward.name()), ..forward };
        for (walking_is_direction, code) in [(false, 87), (true, 38)] {
            let situation = Situation { walking_is_direction, ..Situation::default() };
            for event in [forward, forbidden] {
                let out = keys.hand_out(&[event], 0.1, &situation, &mut input);
                assert_eq!(out.requests, [for_movie(code, true)]);
            }
        }
    }

    #[test]
    fn a_held_key_is_the_light_and_a_short_one_the_pipboy() {
        let situation =
            Situation { player: Some(Player { has_light: true, ..Player::default() }), ..Situation::default() };
        let (mut keys, mut input) = (Keys::default(), input());
        let mut press = |value, held| {
            let event = key(0x7c, Some(Known::Pipboy), value, held);
            keys.hand_out(&[event], 0.1, &situation, &mut input).requests
        };
        assert_eq!(press(1.0, 0.0), []);
        assert_eq!(press(0.0, 0.1), [Request::OpenPipboy(Known::Pipboy)]);
        assert_eq!(press(1.0, 0.0), []);
        assert_eq!(press(1.0, 0.3), [Request::ToggleLight]);
        assert_eq!(press(1.0, 0.4), []);
        assert_eq!(press(0.0, 0.5), []);
    }

    #[test]
    fn the_pipboy_waits_after_zooming() {
        let situation = Situation { player: Some(Player::default()), ..Situation::default() };
        let (mut keys, mut input) = (Keys::default(), input());
        let short = [key(0x7c, Some(Known::Pipboy), 1.0, 0.0), key(0x7c, Some(Known::Pipboy), 0.0, 0.1)];
        let zoom = key(0x7c, Some(Known::ZoomIn), 0.0, 0.1);
        keys.hand_out(&[zoom], 0.1, &situation, &mut input);
        assert_eq!(keys.hand_out(&short, 0.1, &situation, &mut input).requests, [Request::PipboyUnavailable]);
        let opens = [Request::OpenPipboy(Known::Pipboy)];
        assert_eq!(keys.hand_out(&short, 0.1, &situation, &mut input).requests, opens);
        assert_eq!(input.layers.held().count(), 0);
    }

    #[test]
    fn one_key_opens_one_menu_in_a_frame() {
        let situation = Situation { data_is_ready: true, ..Situation::default() };
        let (mut keys, mut input) = (Keys::default(), input());
        let layer = input.layers.allocate("Quest").unwrap();
        input.layers.set_actions(layer, Actions::MENU, false, Sender::Script);
        let events = [Known::Console, Known::Pause].map(|known| key(0x7c, Some(known), 0.0, 0.1));
        // Also while a quest forbids menus.
        let out = keys.hand_out(&events, 0.1, &situation, &mut input);
        assert_eq!((out.requests, out.rest), (vec![Request::ToggleConsole], vec![]));
        let out = keys.hand_out(&events[1..], 0.1, &situation, &mut input);
        assert_eq!(out.requests, [Request::TogglePauseMenu { keeps_picture: true }]);
    }

    #[test]
    fn nothing_happens_under_a_video() {
        let situation = Situation { plays_video: true, data_is_ready: true, ..Situation::default() };
        let pause = key(E, Some(Known::Pause), 0.0, 0.1);
        let out = Keys::default().hand_out(&[pause], 0.1, &situation, &mut input());
        assert_eq!((out.requests, out.rest), (vec![], vec![pause]));
    }

    #[test]
    fn pictures_are_taken_once() {
        let (mut keys, mut input) = (Keys::default(), input());
        let screenshot = key(0x7c, Some(Known::Screenshot), 0.0, 0.1);
        let situation = Situation { data_is_ready: true, ..Situation::default() };
        assert_eq!(keys.hand_out(&[screenshot], 0.1, &situation, &mut input).rest, []);
        assert!(!keys.ask_for_screenshot());
        assert!(keys.take_screenshot());
        assert!(!keys.take_screenshot());
    }

    #[test]
    fn the_mouse_moves_with_the_pointer_and_its_stick() {
        let cursor = Event { signal: Signal::Cursor([1, 2]), meaning: Meaning::Nothing };
        assert!(moves_cursor(&cursor));
        assert!(moves_cursor(&key(E, Some(Known::Cursor), 1.0, 0.0)));
        assert!(!moves_cursor(&key(E, Some(Known::Accept), 1.0, 0.0)));
    }
}
