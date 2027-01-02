//! What the player's hands want.

use std::f32::consts::PI;

use f4_core::name::Name;
use f4_forms::Forms;
use f4_gameplay::{
    camera::third_person::{self, Press as ViewPress},
    controls::{self, Hand, Looking, Situation, fastest_turn},
};
use f4_platform::input::{
    Hardware, Input,
    buttons::{Button, Device},
    controls::Context,
    event::{Event, Meaning, Press, Signal},
    layers::{Features, LayerId, Sender},
    rumble::Motor,
};
use glam::Vec2;

/// What the player wants in a frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Wishes {
    /// How far to go ahead, to the right and up, each between -1 and 1.
    pub ways: [f32; 3],
    /// How far to turn to the right and up, in radians.
    pub turn: Vec2,
    /// The same as a part of the fastest turn, for a camera that turns by itself.
    pub look: Vec2,
    /// Whether they use a gamepad.
    pub uses_gamepad: bool,
    /// The button that changes the view, while it is down and when it is let go.
    pub toggle: Option<third_person::Button>,
    /// Whether the camera should come nearer or go away.
    pub zoom: Option<ViewPress>,
    /// Whether to run.
    pub runs: bool,
    /// Whether to use what one looks at.
    pub uses: bool,
    /// Whether to begin to fly, or to end it.
    pub flies: bool,
    /// Whether time should go by faster.
    pub hurries: bool,
    /// Whether to leave the game. The original opens a menu for that.
    pub leaves: bool,
}

impl Wishes {
    /// How fast one gets on who wants to go all the way, each second. This stands for the speeds of the player's race.
    pub fn top_speed(&self) -> f32 {
        const SPEED: f32 = 400.0;
        const RUN: f32 = 8.0;
        if self.runs { SPEED * RUN } else { SPEED }
    }

    /// How fast they want to go over the ground.
    pub fn speed(&self) -> f32 {
        let [ahead, right, _] = self.ways;
        self.top_speed() * Vec2::new(ahead, right).length().min(1.0)
    }
}

/// Input with the player's own settings and controls.
pub struct Hands {
    input: Input,
    looking: Looking,
    /// How looking around feels.
    pub settings: controls::Settings,
    /// The fastest turn to the right and up, in radians per second.
    pub fastest: Vec2,
    /// What the console allows and forbids, once it did so.
    console: Option<LayerId>,
}

impl Hands {
    /// The hands of somebody who uses the player's controls and turns as fast as people do.
    pub fn new(mut input: Input, settings: controls::Settings, forms: &Forms) -> Self {
        input.controls.push(Context::Gameplay);
        Self { input, looking: Looking::default(), settings, fastest: fastest(forms), console: None }
    }

    /// Lets the heavy motor and the light one of the gamepad shake, each as hard as that from 0 to 1.
    pub fn shake(&mut self, [heavy, light]: [f32; 2], seconds: f32) {
        self.input.rumble.shake(Motor::Heavy, heavy, seconds);
        self.input.rumble.shake(Motor::Light, light, seconds);
    }

    /// Lets the player travel over the map, or not, as somebody types it into the console.
    pub fn allow_fast_travel(&mut self, is_allowed: bool) {
        let layers = &mut self.input.layers;
        self.console = self.console.or_else(|| layers.allocate("Console/old script system"));
        if let Some(layer) = self.console {
            layers.set_features(layer, Features::FAST_TRAVEL, is_allowed, Sender::Script);
        }
    }

    /// Whether the player may travel over the map.
    pub fn may_fast_travel(&self) -> bool {
        self.input.layers.allow_features(Features::FAST_TRAVEL)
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
                    const T: Button = Button(0x54);
                    const G: Button = Button(0x47);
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
        wishes.uses_gamepad = self.input.gamepad.is_connected();
        let still = if wishes.uses_gamepad { Hand::Stick([0.0; 2]) } else { Hand::Mouse([0; 2]) };
        let turn = self.looking.turn(look.unwrap_or(still), &situation, &self.settings);
        (wishes.turn, wishes.look) = (turn.speed * seconds, turn.part);
        wishes
    }

    fn press(&mut self, wishes: &mut Wishes, press: Press, action: Name) {
        /// How long an attack shakes the gamepad, in seconds. There is nothing to hit, but one can feel that it works.
        const SHAKING: f32 = 0.3;

        let is = |name| action == Name::new(name);
        if is("TogglePOV") {
            wishes.toggle = Some(third_person::Button { is_down: !press.is_released(), held: press.held });
        }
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
        } else if is("Activate") {
            wishes.uses |= press.is_new();
        } else if is("Pause") {
            wishes.leaves |= press.is_new();
        } else if is("ZoomIn") && press.is_new() {
            wishes.zoom = Some(ViewPress::ZoomIn);
        } else if is("ZoomOut") && press.is_new() {
            wishes.zoom = Some(ViewPress::ZoomOut);
        } else if is("PrimaryAttack") && press.is_new() {
            self.input.rumble.shake(Motor::Heavy, 1.0, SHAKING);
        } else if is("SecondaryAttack") && press.is_new() {
            self.input.rumble.shake(Motor::Light, 1.0, SHAKING);
        }
    }
}

/// The fastest that people can turn who stand, to the right and up, in radians per second.
fn fastest(forms: &Forms) -> Vec2 {
    /// What a way to move has that says nothing else.
    const USUAL: Vec2 = Vec2::splat(PI);
    let race = forms.named(Name::new("HumanRace")).and_then(|id| forms.races.get(id));
    let speeds = race.and_then(|race| {
        let walking = race.data.movements[0]?;
        let own = race.data.speeds.iter().find(|(movement, _)| *movement == Some(walking));
        Some(own.map_or(&forms.get(walking)?.data.speeds, |(_, speeds)| speeds))
    });
    speeds.map_or(USUAL, |speeds| fastest_turn(speeds, 0.0, false))
}

#[cfg(test)]
mod tests {
    use f4_platform::input::{
        Settings,
        gamepad::{Buttons, State},
        keyboard::Keyboard,
        mouse::Mouse,
        rumble::Strength,
        tables::Tables,
    };

    use super::*;

    const W: i32 = 0x57;
    const A: i32 = 0x41;
    const SPACE: i32 = 0x20;
    const LEFT_SHIFT: i32 = 0xa0;
    const ESCAPE: i32 = 0x1b;
    const E: i32 = 0x45;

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
        let input = Input::new(&Tables::default(), None, Settings::default()).unwrap();
        Hands::new(input, settings, &Forms::default())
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
        assert_eq!([(); 2].map(|()| hands.read(&mut made, 0.02).flies), [true, false]);
        made.keys = vec![E];
        assert_eq!([(); 2].map(|()| hands.read(&mut made, 0.02).uses), [true, false]);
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
        assert_eq!(wishes, Wishes { leaves: true, uses_gamepad: true, ..Wishes::default() });
    }
}
