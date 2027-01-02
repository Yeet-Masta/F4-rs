use std::collections::HashMap;

use f4_core::{formulas::locks::LockLevel, name::Name, random::Random};
use f4_world::{Message, MessageKind, Payload};

use super::{Bar, BarHost, Job, Mechanism, Motor, Turn, Turning, mechanism::Effect};
use crate::{
    buttons::Request,
    cursor::Cursor,
    menu::{Behavior, Depth, Features, Menu, Reach, Reaction, Surface},
    movie::{Calls, Input, Movie, Object, Value},
    objects::color::GameColors,
};

const JOB: Job = Job { level: LockLevel::Easy, skill: 0.0, sweet_spot_factor: 1.0, first_distance: 0.0 };

fn mechanism(random: &mut Random) -> Mechanism {
    Mechanism::new(JOB, &f4_core::formulas::locks::Lockpicking::default(), Turning::default(), 100.0, random)
}

/// The sweet spot of an easy lock is 17 * 0.82 = 13.94 degrees wide.
#[test]
fn a_lock_opens_with_the_pick_in_the_sweet_spot() {
    let random = &mut Random::new(3);
    let mut lock = mechanism(random);
    let spot = lock.sweet_spot();
    assert!((spot.length - 13.94).abs() < 1e-4);
    assert!(spot.center.abs() <= 90.0 - spot.length / 2.0);

    // The mouse turns the pick by 15 degrees in a second for each unit, and to the other side.
    let _ = lock.turn(Turn::PickByMouse(-1), spot.center / 15.0, false, random);
    assert!((lock.pick_angle() - spot.center).abs() < 1e-3);
    // A second would do for 80 degrees, and the lock opens at 90.
    assert!(!lock.turn(Turn::Lock(1.0), 1.0, false, random).contains(&Effect::Opened));
    assert!(lock.turn(Turn::Lock(1.0), 0.2, false, random).contains(&Effect::Opened));
    assert!(!lock.springs_back());
}

#[test]
fn a_pick_at_the_wrong_place_breaks_after_a_while() {
    let random = &mut Random::new(3);
    let mut lock = mechanism(random);
    let away = if lock.sweet_spot().center > 0.0 { 1 } else { -1 };
    let _ = lock.turn(Turn::PickByMouse(away), 6.0, false, random);
    assert_eq!(lock.pick_angle().abs(), 90.0);
    // Without skill, a pick lasts a second in an easy lock.
    let first = lock.turn(Turn::Lock(1.0), 0.75, false, random);
    assert!(first.contains(&Effect::Worn(25.0)) && first.contains(&Effect::Strained(true)));
    assert!(lock.turn(Turn::Lock(1.0), 0.25, true, random).contains(&Effect::Worn(25.0)), "perks");
    assert!(lock.turn(Turn::Lock(1.0), 0.25, false, random).contains(&Effect::Broke));
    assert_eq!(lock.pick_angle(), 0.0);
    lock.take_new_pick();
    assert!(lock.interrupt().is_empty(), "nobody turns it now");
}

#[test]
fn the_pick_stays_while_the_lock_is_turned() {
    let random = &mut Random::new(1);
    let mut lock = mechanism(random);
    let _ = lock.turn(Turn::Lock(0.5), 0.01, true, random);
    assert!(lock.turn(Turn::PickByStick(1.0), 0.1, true, random).is_empty());
    let end = lock.turn(Turn::Lock(0.0), 0.1, true, random);
    assert_eq!(end, [Effect::Strained(false), Effect::Rumble(Motor::Strain, 0.0)]);
    assert!(!lock.turn(Turn::PickByStick(1.0), 0.1, true, random).is_empty());
}

/// A menu with nothing but a bar.
#[derive(Default)]
struct OnlyBar(Bar);

#[derive(Default)]
struct Game(Vec<Request>);

impl BarHost for Game {
    fn colors(&self) -> GameColors {
        GameColors::default()
    }
    fn ask_bar(&mut self, request: Request) {
        self.0.push(request);
    }
}

impl Menu<Game> for OnlyBar {
    fn call(&mut self, function: &str, arguments: &[Value], reach: &mut Reach<'_, Game>) -> Value {
        self.0.call(function, arguments, reach);
        Value::Undefined
    }

    fn receive(&mut self, message: &Message, reach: &mut Reach<'_, Game>) -> Reaction {
        let Payload::Unsigned(button) = message.payload else { return Reaction::PassOn };
        Bar::click(button, self, |menu| &mut menu.0, reach);
        Reaction::Handled
    }
}

/// A movie with a bar that has one button. Its text changes when somebody clicks it.
#[derive(Default)]
struct Buttons {
    members: HashMap<(u64, String), Value>,
    functions: Vec<String>,
}

const MENU: u64 = 1;
const BAR: u64 = 2;
const LIST: u64 = 3;
const BUTTON: u64 = 4;
/// Functions of the game have the numbers from here on.
const FUNCTION: u64 = 100;

impl Movie for Buttons {
    fn variable(&mut self, _: &str) -> Value {
        Value::Undefined
    }
    fn member(&mut self, object: &Object, name: &str) -> Value {
        if let Some(value) = self.members.get(&(object.number(), name.to_owned())) {
            return value.clone();
        }
        match (object.number(), name) {
            (MENU, "ButtonHintBar_mc") => Object::new(BAR).into(),
            (BAR, "bRedirectToButtonBarMenu") => true.into(),
            (LIST, "length") => 1.into(),
            (LIST, "0") => Object::new(BUTTON).into(),
            _ => Value::Undefined,
        }
    }
    fn set_member(&mut self, object: &Object, name: &str, value: Value) {
        self.members.insert((object.number(), name.to_owned()), value);
    }
    fn create_object(&mut self, _: Option<&str>) -> Value {
        Value::Undefined
    }
    fn create_array(&mut self, _: &[Value]) -> Value {
        Value::Undefined
    }
    fn create_function(&mut self, name: &str) -> Value {
        self.functions.push(name.to_owned());
        Object::new(FUNCTION + self.functions.len() as u64 - 1).into()
    }
    fn elements(&mut self, _: &Object) -> Vec<Value> {
        Vec::new()
    }
    fn invoke(&mut self, object: &Object, function: &str, _: &[Value], game: &mut dyn Calls) -> Value {
        let (hook, arguments) = match (object.number(), function) {
            (BAR, "onAcquiredByNativeCode") => ((BAR, "SetButtonHintData"), vec![Object::new(LIST).into()]),
            (BUTTON, "onTextClick") => ((BUTTON, "onAnnounceDataChange"), Vec::new()),
            _ => return Value::Undefined,
        };
        let Some(Value::Object(hook)) = self.members.get(&(hook.0, hook.1.to_owned())) else {
            return Value::Undefined;
        };
        let name = self.functions[(hook.number() - FUNCTION) as usize].clone();
        game.call(self, &name, &arguments)
    }
    fn input(&mut self, _: Input, _: &mut dyn Calls) {}
    fn advance(&mut self, _: f32, _: &mut dyn Calls) {}
    fn resize(&mut self, _: [u32; 2]) {}
}

#[test]
fn a_button_can_change_while_it_is_clicked() {
    let (mut movie, mut game, mut cursor) = (Buttons::default(), Game::default(), Cursor::default());
    let mut behavior = Behavior {
        depth: Depth::Standard,
        features: Features::empty(),
        keys: None,
        surface: Surface::Screen,
        is_hidden: false,
    };
    let mut reach = Reach {
        movie: &mut movie,
        engine: &mut game,
        behavior: &mut behavior,
        cursor: &mut cursor,
        open: &[],
        functions: &[],
        added: &[],
    };
    let mut menu = OnlyBar::default();
    menu.0 = Bar::open("LockpickingMenu", &Object::new(MENU), &mut menu, &mut reach);
    menu.0.set_on_top(true, &mut reach);
    let name = Name::new("LockpickingMenu");
    let click = Message { menu: name, kind: MessageKind::Custom, payload: Payload::Unsigned(0) };
    assert_eq!(menu.receive(&click, &mut reach), Reaction::Handled);
    menu.0.close(&mut reach);

    let [Request::Show { menu: shown, buttons, .. }, Request::Change { index: 0, .. }, Request::Hide { .. }] = &*game.0
    else {
        panic!("{:?}", game.0)
    };
    assert_eq!((*shown, buttons.len()), (name, 1));
}
