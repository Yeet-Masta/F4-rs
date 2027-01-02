//! What the player's hands want while one walks through a cell.

use std::{
    fs,
    io::{ErrorKind, Write},
    path::Path,
};

use anyhow::{Context as _, Result};
use f4_core::{name::Name, settings::settings};
use f4_gameplay::controls::{self, Hand, Looking, Situation};
use f4_platform::{
    input::{
        Hardware, Input, Settings,
        buttons::{Button, Device},
        controls::Context,
        event::{Event, Meaning, Press, Signal},
        rumble::Motor,
        tables::Tables,
    },
    settings::{SettingsFiles, folders::Folders},
};
use glam::Vec2;

settings! {
    /// Whether the gamepad shakes.
    struct Shaking {
        /// Whether the player wants that.
        is_on: bool = Preferences("bGamePadRumble:Controls", true),
    }
}

/// The program that has the original's table of controls.
const PROGRAM: &str = "Fallout4.exe";
/// The controls that the player has changed. The game keeps them beside its program.
const OWN_CONTROLS: &str = "ControlMap_Custom.txt";

/// What the player wants in a frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Wishes {
    /// How far to go ahead, to the right and up, each between -1 and 1.
    pub ways: [f32; 3],
    /// How far to turn to the right and up, in radians.
    pub turn: Vec2,
    /// Whether to run.
    pub runs: bool,
    /// Whether to begin to fly, or to end it.
    pub flies: bool,
    /// Whether time should go by faster.
    pub hurries: bool,
    /// Whether to let go of the mouse, or else to end.
    pub leaves: bool,
}

/// Input with the player's own settings and controls.
pub struct Hands {
    input: Input,
    looking: Looking,
    /// How looking around feels.
    pub settings: controls::Settings,
    /// The fastest turn to the right and up, in radians per second.
    fastest: Vec2,
}

impl Hands {
    /// Finds the controls and settings for the game with this `Data` folder. Says so if the game's own controls are not
    /// there, or the player's own ones cannot be used.
    pub fn load(out: &mut impl Write, data: &Path, fastest: Vec2) -> Result<Self> {
        let game = data.parent().filter(|game| !game.as_os_str().is_empty()).unwrap_or(Path::new("."));
        let folders = Folders::find(game);
        let files = folders.map(|folders| SettingsFiles::read(folders.documents)).transpose()?.unwrap_or_default();
        let settings = Settings { gamepad: files.group(), rumble: files.group(), light: files.group() };

        let program = read(&game.join(PROGRAM))?;
        let tables = program.as_deref().map(Tables::find).transpose();
        let tables = tables.with_context(|| format!("{PROGRAM} has no controls"))?;
        if tables.is_none() {
            writeln!(out, "there is no {PROGRAM} beside the Data folder, so only the usual keys work")?;
        }
        let mut input = Input::new(&tables.unwrap_or_default(), None, settings)?;
        if let Some(own) = read(&game.join(OWN_CONTROLS))?
            && let Err(problem) = input.controls.apply_custom(&own)
        {
            writeln!(out, "{OWN_CONTROLS} cannot be used: {problem}")?;
        }
        input.rumble.is_on = files.group::<Shaking>().is_on;
        Ok(Self::new(input, files.group(), fastest))
    }

    fn new(mut input: Input, settings: controls::Settings, fastest: Vec2) -> Self {
        input.controls.push(Context::Gameplay);
        Self { input, looking: Looking::default(), settings, fastest }
    }

    /// What the player wants in a frame that takes `seconds`.
    pub fn read(&mut self, devices: &mut impl Hardware, seconds: f32) -> Wishes {
        let mut wishes = Wishes::default();
        let mut look = None;
        for Event { signal, meaning } in self.input.poll(devices, seconds) {
            match (signal, meaning) {
                (Signal::Button(press), Meaning::Action(action)) => self.press(&mut wishes, press, action),
                // The keyboard does nothing while there is a gamepad, but there must be a way out.
                (Signal::Button(press), Meaning::Forbidden(action)) if action == Name::new("Pause") => {
                    wishes.leaves |= press.is_new();
                }
                // Nothing in the game.
                (Signal::Button(press), Meaning::Nothing) => {
                    const G: Button = Button(0x47);
                    const T: Button = Button(0x54);
                    if press.device == Device::Keyboard {
                        wishes.flies |= press.button == G && press.is_new();
                        wishes.hurries |= press.button == T && !press.is_released();
                    }
                }
                (Signal::MouseMove(moved), Meaning::Action(_)) => look = Some(Hand::Mouse(moved)),
                (Signal::Stick { position, .. }, Meaning::Action(action)) if action == Name::new("Look") => {
                    look = Some(Hand::Stick(position));
                }
                (Signal::Stick { position: [right, ahead], .. }, Meaning::Action(action))
                    if action == Name::new("Move") =>
                {
                    [wishes.ways[0], wishes.ways[1]] = [ahead, right];
                }
                _ => {}
            }
        }
        // Nobody rides here, and nobody aims.
        let situation = Situation { seconds, fastest: self.fastest, is_riding: false, sights: None };
        let still = if self.input.gamepad.is_connected() { Hand::Stick([0.0; 2]) } else { Hand::Mouse([0; 2]) };
        wishes.turn = self.looking.turn(look.unwrap_or(still), &situation, &self.settings).speed * seconds;
        wishes
    }

    fn press(&mut self, wishes: &mut Wishes, press: Press, action: Name) {
        /// How long an attack shakes the gamepad, in seconds. There is nothing to hit, but one can feel that it works.
        const SHAKING: f32 = 0.3;

        let is = |name| action == Name::new(name);
        if press.is_released() {
            return;
        }
        let [ahead, right, up] = &mut wishes.ways;
        if is("Forward") {
            *ahead += 1.0;
        } else if is("Back") {
            *ahead -= 1.0;
        } else if is("StrafeRight") {
            *right += 1.0;
        } else if is("StrafeLeft") {
            *right -= 1.0;
        } else if is("Jump") {
            *up += 1.0;
        } else if is("Sneak") {
            *up -= 1.0;
        } else if is("Run") || is("Sprint") {
            wishes.runs = true;
        } else if is("Pause") {
            wishes.leaves |= press.is_new();
        } else if is("PrimaryAttack") && press.is_new() {
            self.input.rumble.shake(Motor::Heavy, 1.0, SHAKING);
        } else if is("SecondaryAttack") && press.is_new() {
            self.input.rumble.shake(Motor::Light, 1.0, SHAKING);
        }
    }
}

/// The contents of a file, or nothing if it is not there.
fn read(path: &Path) -> Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Err(problem) if problem.kind() == ErrorKind::NotFound => Ok(None),
        contents => Ok(Some(contents.with_context(|| format!("cannot read {}", path.display()))?)),
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::PI;

    use f4_platform::input::{
        gamepad::{Buttons, State},
        keyboard::Keyboard,
        mouse::Mouse,
        rumble::Strength,
    };

    use super::*;

    const W: i32 = 0x57;
    const A: i32 = 0x41;
    const SPACE: i32 = 0x20;
    const LEFT_SHIFT: i32 = 0xa0;
    const ESCAPE: i32 = 0x1b;

    /// Devices that do what a test says.
    #[derive(Default)]
    struct Made {
        keys: Vec<i32>,
        moved: [i32; 2],
        gamepad: Option<State>,
        strength: Strength,
    }

    impl Hardware for Made {
        fn read(&mut self, keyboard: &mut Keyboard, mouse: &mut Mouse) -> Option<State> {
            (0..256).for_each(|key| keyboard.set(Button(key), self.keys.contains(&key)));
            mouse.move_by(self.moved);
            self.gamepad
        }

        fn shake(&mut self, strength: Strength) {
            self.strength = strength;
        }

        fn shine(&mut self, _: Option<[u32; 3]>) {}
    }

    fn hands(settings: controls::Settings) -> Hands {
        Hands::new(Input::new(&Tables::default(), None, Settings::default()).unwrap(), settings, Vec2::splat(PI))
    }

    #[test]
    fn keys_move_the_player() {
        let mut hands = hands(controls::Settings::default());
        let mut made = Made { keys: vec![W, A, SPACE, LEFT_SHIFT], ..Made::default() };
        let wishes = hands.read(&mut made, 0.02);
        assert_eq!(wishes, Wishes { ways: [1.0, -1.0, 1.0], runs: true, ..Wishes::default() });
        made.keys = vec![ESCAPE];
        assert!(hands.read(&mut made, 0.02).leaves);
        assert!(!hands.read(&mut made, 0.02).leaves, "holding it is not pressing it again");
        made.keys = vec![0x54];
        assert!(hands.read(&mut made, 0.02).hurries);
        made.keys = vec![0x47];
        assert!(hands.read(&mut made, 0.02).flies);
        assert!(!hands.read(&mut made, 0.02).flies, "holding it does not end it again");
    }

    #[test]
    fn the_player_can_give_keys_another_meaning() {
        let mut hands = hands(controls::Settings::default());
        assert!(hands.input.controls.remap(Name::new("Forward"), Device::Keyboard, Button(0x49)));
        let mut made = Made { keys: vec![W], ..Made::default() };
        assert_eq!(hands.read(&mut made, 0.02).ways, [0.0; 3]);
        made.keys = vec![0x49];
        assert_eq!(hands.read(&mut made, 0.02).ways, [1.0, 0.0, 0.0]);
    }

    #[test]
    fn the_mouse_turns_as_far_at_any_speed_of_pictures() {
        // 100 steps, times 0.03 and 0.021, of half a turn in a second. Up and down it is 0.5625 of that.
        let expected = 100.0 * 0.03 * 0.021 * PI;
        for seconds in [0.005, 0.1] {
            let mut made = Made { moved: [100, 100], ..Made::default() };
            let turn = hands(controls::Settings::default()).read(&mut made, seconds).turn;
            assert!((turn - Vec2::new(expected, -expected * 0.5625)).length() < 1e-6, "{turn}");
        }
        let settings = controls::Settings { is_inverted: true, mouse_speed: 0.06, ..Default::default() };
        let mut made = Made { moved: [0, 100], ..Made::default() };
        let turn = hands(settings).read(&mut made, 0.1).turn;
        assert!((turn - Vec2::new(0.0, expected * 2.0 * 0.5625)).length() < 1e-6, "{turn}");
    }

    #[test]
    fn a_gamepad_moves_turns_and_shakes() {
        let mut hands = hands(controls::Settings::default());
        let buttons = Buttons::Y | Buttons::LEFT_STICK;
        let state = State { buttons, left: [0, i16::MAX], right: [i16::MAX, 0], triggers: [0, 255] };
        let mut made = Made { gamepad: Some(state), ..Made::default() };
        // It is there from the second frame on.
        hands.read(&mut made, 0.02);
        let wishes = hands.read(&mut made, 0.02);
        assert_eq!((wishes.ways, wishes.runs), ([1.0, 0.0, 1.0], true));
        assert!(wishes.turn.x > 0.0 && wishes.turn.y == 0.0, "{wishes:?}");
        hands.read(&mut made, 0.02);
        assert_eq!(made.strength, Strength { heavy: u16::MAX, light: 0 });

        // The keyboard only leaves now.
        made.keys = vec![W, ESCAPE];
        made.gamepad = Some(State::default());
        let wishes = hands.read(&mut made, 0.02);
        assert_eq!(wishes, Wishes { leaves: true, ..Wishes::default() });
    }
}
