use std::{cell::RefCell, rc::Rc};

use f4_core::{formulas::stealing::Loot, name::Name};
use f4_forms::{FormId, Forms, Link};
use f4_platform::input::controls::Context;
use f4_world::{Message, MessageKind, Payload, item::Item};

use super::{
    Acquired, Container, Deed, Ending, EquipCheck, Exchange, Host, Load, Mode, Move, Opening, Outcome, Purse, Reason,
    Refusal, Side, TakingAll, Transfer, View, Visit, Wish, kind,
};
use crate::{
    items::{
        KnownForms, Object, Thing, Worn,
        card::{Numbers, Ratings},
        list::Entry,
        testing::{Plain, junk, thing},
    },
    menu::{Action, Features, Menus},
    movie::{Calls, Input, Movie, Object as MovieObject, Value},
    stack::{Change, Player, Stack, Surroundings},
};

/// The rest of the game while things change hands. Nobody notices a thief unless they are awake.
#[derive(Default)]
struct World {
    deeds: Vec<Deed>,
    is_awake: bool,
}

impl Exchange for World {
    fn perform(&mut self, deed: Deed) {
        self.deeds.push(deed);
    }

    fn pick_pocket(&mut self, _: Wish<'_>) -> bool {
        !self.is_awake
    }

    fn plant(&mut self, _: FormId) -> bool {
        true
    }

    fn lying(&self, _: &Entry) -> Option<FormId> {
        None
    }

    fn shares_quest(&self, _: &Entry) -> bool {
        false
    }

    fn steal_value(&self, wish: Wish<'_>) -> u32 {
        wish.amount * 10
    }

    fn is_own(&self, _: FormId) -> bool {
        false
    }
}

const CUP: FormId = FormId(2);

fn entry(stacks: &[u16]) -> Entry {
    Entry { object: CUP, stacks: stacks.to_vec() }
}

/// Moves up to `amount` of 3 and 4 cups, of which the last are worn on the head.
fn move_cups(mode: Mode, from: Side, amount: u32, world: &mut World) -> (Outcome, Visit) {
    let (item, cup, forms, known) = (Item::default(), junk(CUP.0, "Cup", &[]), Forms::default(), KnownForms::default());
    let worn = Thing { worn: Worn::FIRST, ..thing(Object::Misc(&cup), 1, 4, &item) };
    let things = [thing(Object::Misc(&cup), 0, 3, &item), worn];
    let transfer = Transfer { mode, container: Container::default(), can_plant: false, known: &known, forms: &forms };
    let mut visit = Visit::default();
    let wish = Wish { entry: &entry(&[0, 1]), amount, from };
    (transfer.move_things(wish, &things, &mut visit, world), visit)
}

fn moved(from: Side, count: u32, reason: Reason) -> Deed {
    Deed::Move(Move { from, object: CUP, stacks: vec![0, 1], count, reason, is_kept: true })
}

#[test]
fn stealing_counts_what_is_gone() {
    let mut world = World::default();
    let (outcome, visit) = move_cups(Mode::Steal, Side::Container, 99, &mut world);
    assert_eq!(outcome, Outcome::Done);
    assert_eq!(visit, Visit { has_taken: true, has_planted: false, stolen: 70 });
    let stolen = Deed::Acquire(CUP, Acquired::Stolen);
    assert_eq!(
        world.deeds,
        [Deed::PlaySound { object: CUP, is_taken: true }, stolen, moved(Side::Container, 7, Reason::Theft)]
    );
}

#[test]
fn a_thief_who_is_noticed_gets_nothing() {
    let mut world = World { is_awake: true, ..World::default() };
    let (outcome, visit) = move_cups(Mode::Pickpocket, Side::Container, 1, &mut world);
    assert_eq!((outcome, visit), (Outcome::Caught, Visit::default()));
    assert_eq!(world.deeds, [Deed::PlaySound { object: CUP, is_taken: true }]);
}

#[test]
fn a_container_for_other_things_refuses() {
    let (item, cup, forms, known) = (Item::default(), junk(CUP.0, "Cup", &[]), Forms::default(), KnownForms::default());
    let things = [thing(Object::Misc(&cup), 0, 3, &item)];
    for (only, outcome) in [(FormId(9), Outcome::Impossible), (CUP, Outcome::Done)] {
        let only = [Some(Link::new(only))];
        let container = Container { only: Some(&only), ..Container::default() };
        let transfer = Transfer { mode: Mode::Loot, container, can_plant: false, known: &known, forms: &forms };
        let mut world = World::default();
        let wish = Wish { entry: &entry(&[0]), amount: 1, from: Side::Player };
        assert_eq!(transfer.move_things(wish, &things, &mut Visit::default(), &mut world), outcome);
        assert_eq!(world.deeds[0] == Deed::Tell(Refusal::WrongThing), outcome == Outcome::Impossible);
    }
}

#[test]
fn somebody_can_carry_only_so_much() {
    let (item, cup) = (Item::default(), junk(CUP.0, "Cup", &[]));
    let cup = Thing { weight: 2.0, ..thing(Object::Misc(&cup), 0, 9, &item) };
    let load = Load { now: 10.0, most: 15.0 };
    assert_eq!((load.room_for(&cup, 2), load.room_for(&cup, 3)), (2, 2));
    assert_eq!(load.room_for(&Thing { weight: 0.0, ..cup.clone() }, 9), 9);
    assert_eq!(Load::UNLIMITED.room_for(&cup, 9), 9);
}

#[test]
fn taking_from_strangers_is_stealing() {
    let opened = |is_actor, is_own, is_no_crime| Mode::Loot.for_container(is_actor, is_own, is_no_crime);
    assert_eq!(opened(false, false, false), Mode::Steal);
    for mode in [opened(true, false, false), opened(false, true, false), opened(false, false, true)] {
        assert_eq!(mode, Mode::Loot);
    }
    assert_eq!(Mode::Workbench.for_container(false, false, false), Mode::Workbench);
}

/// A function that a movie calls, with its arguments.
type Call = (&'static str, Vec<Value>);

/// A movie that knows nothing but its lists, and notes what it is told.
#[derive(Clone, Default)]
struct Screen {
    told: Rc<RefCell<Vec<String>>>,
    call: Rc<RefCell<Option<Call>>>,
    answer: Rc<RefCell<Value>>,
}

impl Movie for Screen {
    fn variable(&mut self, _: &str) -> Value {
        Value::Object(MovieObject::new(0))
    }

    fn member(&mut self, _: &MovieObject, name: &str) -> Value {
        match name {
            "playerListArray" => Value::Object(MovieObject::new(1)),
            "containerListArray" => Value::Object(MovieObject::new(2)),
            "length" => Value::Unsigned(1),
            _ => Value::Undefined,
        }
    }

    fn set_member(&mut self, object: &MovieObject, name: &str, value: Value) {
        if object.number() == 0 {
            self.told.borrow_mut().push(format!("{name} = {value:?}"));
        }
    }

    fn create_object(&mut self, _: Option<&str>) -> Value {
        Value::Object(MovieObject::new(3))
    }

    fn create_array(&mut self, _: &[Value]) -> Value {
        Value::Object(MovieObject::new(3))
    }

    fn create_function(&mut self, _: &str) -> Value {
        Value::Undefined
    }

    fn elements(&mut self, _: &MovieObject) -> Vec<Value> {
        Vec::new()
    }

    fn invoke(&mut self, object: &MovieObject, function: &str, arguments: &[Value], _: &mut dyn Calls) -> Value {
        self.told.borrow_mut().push(format!("{} {function} {}", object.number(), arguments.len()));
        Value::Undefined
    }

    fn input(&mut self, _: Input, _: &mut dyn Calls) {}

    fn advance(&mut self, _: f32, game: &mut dyn Calls) {
        if let Some((function, arguments)) = self.call.take() {
            let answer = game.call(self, function, &arguments);
            self.answer.replace(answer);
        }
    }

    fn resize(&mut self, _: [u32; 2]) {}
}

impl Player for Screen {
    fn open(&mut self, _: &str) -> Option<Box<dyn Movie>> {
        Some(Box::new(self.clone()))
    }
}

/// A game in which a container has so many cups, each in a stack of its own, and the player nothing.
#[derive(Default)]
struct Engine {
    messages: Vec<Message>,
    cups: u16,
    world: World,
    log: Vec<String>,
}

impl Surroundings for Engine {
    fn messages(&mut self) -> &mut Vec<Message> {
        &mut self.messages
    }

    fn add_keys(&mut self, _: Context) {}

    fn remove_keys(&mut self, _: Context) -> bool {
        false
    }

    fn has_button_for(&self, _: Name) -> bool {
        true
    }

    fn uses_gamepad(&self) -> bool {
        false
    }

    fn tell(&mut self, _: Change) {}
}

fn look<R>(cups: u16, action: impl FnOnce(&View<'_>) -> R) -> R {
    let (item, cup) = (Item::default(), junk(CUP.0, "Cup", &[]));
    let inside: Vec<_> = (0..cups).map(|stack| thing(Object::Misc(&cup), stack, 1, &item)).collect();
    action(&View {
        own: &[],
        inside: &inside,
        judge: &Plain,
        forms: &Forms::default(),
        known: &KnownForms::default(),
        container: Container::default(),
        companion: None,
        load: Load::UNLIMITED,
        is_in_jail: false,
        is_detected: false,
        can_plant: false,
        can_steal_worn: &|_| false,
        looks_same: &|_, _, _| false,
        is_stolen: &|_, _| true,
        is_tagged: &|_| false,
        one_cap: "Cap",
        at_most: "%s",
        ratings: &Ratings::default(),
        numbers: &Numbers::default(),
    })
}

impl Host for Engine {
    fn look<R>(&self, action: impl FnOnce(&View<'_>) -> R) -> R {
        look(self.cups, action)
    }

    fn trade<R>(&mut self, action: impl FnOnce(&View<'_>, &mut dyn Exchange) -> R) -> R {
        look(self.cups, |view| action(view, &mut self.world))
    }

    fn opening(&self) -> Opening {
        Opening { mode: Mode::Steal, name: Some("Box".into()), waits_for_lid: true }
    }

    fn taking_all(&self) -> TakingAll {
        TakingAll::default()
    }

    fn send(&mut self, message: Message) {
        self.log.push(format!("{} {:?}", &*message.menu, message.kind));
    }

    fn play(&mut self, _: &str) {}

    fn teach(&mut self, _: &'static str) {}

    fn set_shown(&mut self, _: bool) {}

    fn colors(&self) -> crate::objects::color::GameColors {
        Default::default()
    }

    fn set_warning(&mut self, _: bool) {}

    fn show_dropped(&mut self) {}

    fn show_core(&mut self) {}

    fn hide_temporary(&mut self) {}

    fn is_lid_opening(&self) -> bool {
        self.messages.is_empty() && self.log.len() < 2
    }

    fn end(&mut self, ending: Ending) {
        self.log.push(format!("{ending:?}"));
    }

    fn take_changes(&mut self, _: Side) -> Option<Vec<FormId>> {
        None
    }

    fn purse(&self, _: Side) -> Purse {
        Purse::default()
    }

    fn plain_weight(&self, _: FormId) -> f32 {
        1.0
    }

    fn pickpocket_chance(&self, _: Wish<'_>, _: Loot) -> i32 {
        50
    }

    fn can_use(&self, _: Side, _: FormId) -> bool {
        true
    }

    fn check_equip(&self, _: Side, _: &Entry) -> EquipCheck {
        EquipCheck::Possible
    }

    fn toggle(&mut self, _: Side, _: &Entry) {}

    fn show_model(&mut self, _: Side, _: &Entry) {}

    fn inspect(&mut self, _: Side, _: &Entry) {}

    fn inspect_new(&mut self, _: FormId) -> bool {
        false
    }

    fn ask_to_take_all(&mut self) {
        self.log.push("ask".to_owned());
    }
}

/// An open menu for a container with so many cups.
struct Game {
    menus: Menus<Engine>,
    stack: Stack<Engine>,
    engine: Engine,
    screen: Screen,
}

impl Game {
    fn open(cups: u16) -> Self {
        let mut menus = Menus::default();
        menus.add(Name::new("ContainerMenu"), kind());
        let engine = Engine { cups, ..Engine::default() };
        let mut game = Self { menus, stack: Stack::default(), engine, screen: Screen::default() };
        game.send(MessageKind::Show, Payload::None);
        game
    }

    fn send(&mut self, kind: MessageKind, payload: Payload) {
        self.engine.messages.push(Message { menu: Name::new("ContainerMenu"), kind, payload });
        self.stack.process(&self.menus, &mut self.screen, &mut self.engine);
    }

    fn call(&mut self, function: &'static str, arguments: Vec<Value>) -> Value {
        self.screen.call.replace(Some((function, arguments)));
        self.stack.advance(0.1, &self.menus, &mut self.engine);
        self.screen.answer.take()
    }

    fn press(&mut self, button: &str) -> bool {
        let action = Action { name: Name::new(button), value: 0.0, held: 0.1, is_forbidden: false };
        self.stack.act(&action, &self.menus, &mut self.engine)
    }

    fn moves(&self) -> usize {
        self.engine.world.deeds.iter().filter(|deed| matches!(deed, Deed::Move(_))).count()
    }
}

#[test]
fn a_menu_opens_with_its_lists_and_closes_with_an_alarm() {
    let mut game = Game::open(2);
    let told = game.screen.told.take();
    // Each list is emptied, and each of the two cups comes in.
    assert_eq!(told.iter().filter(|told| *told == "2 splice 3").count(), 2);
    assert_eq!(told.iter().filter(|told| told.ends_with("splice 2")).count(), 2);
    assert_eq!(told[0], "0 SetContainerInfo 2");
    assert_eq!(told.last().map(String::as_str), Some("playerHasJunk = Bool(false)"));
    assert_eq!(game.engine.log, ["VignetteMenu Show"]);

    // No button works until the movie has shown how the menu opens.
    assert!(!game.press("Cancel"));
    game.call("onIntroAnimComplete", vec![]);
    assert_eq!(game.call("getItemValue", vec![Value::Integer(0), Value::Bool(true)]), Value::Unsigned(10));
    assert_eq!(game.call("getItemValue", vec![Value::Integer(0), Value::Bool(false)]), Value::Unsigned(0));
    game.call("transferItem", vec![Value::Integer(0), Value::Integer(1), Value::Bool(true)]);
    assert_eq!(game.moves(), 1);
    // As long as the lists are not made anew, nothing is in them.
    game.call("transferItem", vec![Value::Integer(0), Value::Integer(1), Value::Bool(true)]);
    assert_eq!(game.moves(), 1);

    game.engine.log.clear();
    assert!(game.press("Cancel"));
    assert!(!game.press("Accept"));
    game.send(MessageKind::Hide, Payload::None);
    assert_eq!(game.engine.log, ["ContainerMenu Hide", "CloseLid", "RaiseAlarm(10)", "VignetteMenu Hide"]);
}

#[test]
fn the_player_is_asked_before_taking_very_much() {
    for (cups, asks) in [(10, false), (11, true)] {
        let mut game = Game::open(cups);
        game.call("onIntroAnimComplete", vec![]);
        game.engine.log.clear();
        game.call("takeAllItems", vec![]);
        assert_eq!(game.engine.log.iter().any(|line| line == "ask"), asks);
        // All of one kind go at once.
        assert_eq!(game.moves(), usize::from(!asks));
        if asks {
            game.send(MessageKind::Custom, Payload::Bool(false));
            assert_eq!(game.moves(), 0);
            game.send(MessageKind::Custom, Payload::Bool(true));
            assert_eq!(game.moves(), 1);
        }
    }
}

#[test]
fn time_goes_on_until_the_lid_is_open() {
    let mut game = Game::open(1);
    let pauses = |game: &Game| {
        let behavior = game.stack.behavior(Name::new("ContainerMenu")).expect("it is open");
        behavior.features.contains(Features::PAUSES)
    };
    assert!(!pauses(&game));
    game.engine.log.push("the lid is open".to_owned());
    game.send(MessageKind::Update, Payload::None);
    assert!(pauses(&game));
}
