//! `PipboyMenu`: its pages, and what its movie and the player want of it.
//!
//! What a page shows comes from its [`Part`]s, one for each [`Group`] of the [tree](super::data::Tree). They hand their
//! group to the movie, and answer the functions that are only about it.

mod functions;

use std::{mem, sync::Arc};

use f4_core::{name::Name, random::Random, settings};
use f4_platform::input::{
    controls::Context,
    event::Signal,
    gamepad::{Direction, Side},
};
use f4_world::{Message, MessageKind, Payload};

use self::functions::Owner;
use super::{
    Pipboy,
    arm::{Arm, Gesture, Reason, Wearer},
    data::Group,
    names,
    pages::Page,
    screen::{Disturbance, Event as ScreenEvent},
};
use crate::{
    menu::{Action, Depth, Features, Menu, MenuKind, Reach, Reaction, Surface},
    movie::{Input, Object, Value},
    names::Named,
    stack,
};

settings! {
    /// Settings for the menu.
    pub struct Settings {
        /// How fast a stick moves the mouse on the map, in pixels for each second.
        cursor_speed: f32 = Ini("fGamepadCursorSpeed:Pipboy", 500.0),
        /// How far a stick has to go to change the tab.
        stick_deadzone: f32 = Ini("fPipboyDeadZone:Interface", 0.85),
        /// How fast the model of an item turns by itself.
        model_speed: f32 = Ini("fPipboyItemRotateSpeed", 0.5),
    }
}

/// Where the menu is in its movie.
const ROOT: &str = "root1.Menu_mc";

/// What the menu needs of the game.
pub trait Host: Wearer {
    /// What the game keeps of the Pip-Boy, whether it is open or not. While the arm works, its own state is not there.
    fn pipboy(&mut self) -> &mut Pipboy;

    /// Random numbers.
    fn random(&mut self) -> &mut Random;

    /// Does something outside of the menu.
    fn request(&mut self, request: Request);

    /// The place in the movie that the mouse points to, in pixels, when it is at a place of the window. The screen is a
    /// thing in space and has a thick glass. `None` is beside it.
    fn touch(&self, mouse: [i32; 2]) -> Option<[f32; 2]>;
}

/// What the menu wants of the game.
#[derive(Clone, Debug, PartialEq)]
pub enum Request {
    /// Plays a sound of the Pip-Boy, by the name of its record.
    Sound(Arc<str>),
    /// Plays a sound of menus, by the name of its record.
    MenuSound(&'static str),
    /// Disturbs the picture on the screen.
    Disturb(Disturbance),
    /// Takes effects off the screen that would be in front of the Pip-Boy.
    StopEffects,
    /// Tells scripts of tutorials where the player is.
    Tutorial(&'static str),
    /// The menu opened or closed. While it is open, the HUD shows only what belongs to the Pip-Boy, and the camera does
    /// not begin to move by itself.
    Open(bool),
    /// Turns the model of the chosen item by so much.
    TurnModel(f32),
    /// Shows the model of the chosen item, or not.
    ShowModel(bool),
    /// While the player turns the arm, the keys for the Pip-Boy's menu do nothing else.
    KeepKeys(bool),
}

/// Shows one [`Group`] in the movie.
pub trait Part<E> {
    /// Which one.
    fn group(&self) -> Group;

    /// Hands the group to the movie, by changing members of `info`, which the movie reads.
    fn show(&mut self, info: &Object, reach: &mut Reach<'_, E>);

    /// Answers a function of the movie that is about this group. The arguments are as many and of the kinds that it has
    /// to have.
    ///
    /// The movie has to wait for this answer, so what it is asked meanwhile reaches nobody.
    fn call(&mut self, _function: &str, _arguments: &[Value], _reach: &mut Reach<'_, E>) -> Value {
        Value::Undefined
    }

    /// Learns what happens to its page.
    fn hear(&mut self, _event: Event, _reach: &mut Reach<'_, E>) {}
}

/// What happens to a page.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// The movie is ready. All parts hear this, whatever page is open.
    Opened,
    /// The player came to the page.
    Entered,
    /// The player goes to another page.
    Left,
    /// The page has another tab.
    Tab(u32),
    /// The player has more, less or other things.
    ItemsChanged,
    /// The player moves a stick on the map.
    Stick(Side, [f32; 2]),
    /// The menu closes. All parts hear this.
    Closed,
}

/// The menu.
pub struct PipboyMenu<E> {
    settings: Settings,
    parts: Vec<Box<dyn Part<E>>>,
    /// The object with all that the movie shows. The movie makes it.
    info: Option<Object>,
    /// Whether a question or the list of favorites is in front of the page.
    has_question: bool,
    has_cursor: bool,
    /// Whether the stick that changes tabs has not been back in its middle yet.
    is_stick_held: bool,
    /// Whether the player can do nothing here, as the arm moves or another menu is in front.
    is_blocked: bool,
    /// Whether a terminal draws in the place of the menu.
    has_terminal: bool,
    /// Whether the model of the chosen item is not to be seen.
    hides_model: bool,
    /// How fast the mouse was before.
    cursor_speed: Option<f32>,
}

/// Describes the menu. `parts` makes those that show its groups.
pub fn kind<E: Host + 'static>(
    settings: Settings,
    parts: impl Fn() -> Vec<Box<dyn Part<E>>> + Send + Sync + 'static,
) -> MenuKind<E> {
    let features = Features::PAUSES
        | Features::IS_UPDATED
        | Features::SHOWS_ITEMS
        | Features::SHOWN_UNDER_PAUSE
        | Features::NAVIGATES
        | Features::HAS_BUTTONS;
    let names = functions::ALL.iter().map(|function| function.name);
    let mut kind = MenuKind::new("PipboyMenu", ROOT, Depth::Pipboy, features, names, move |engine: &mut E| {
        // What changed while nobody looked is shown anyway.
        let _ = engine.pipboy().tree.take_changes();
        Box::new(PipboyMenu::new(settings, parts()))
    });
    kind.behavior.keys = Some(Context::VirtualController);
    kind.behavior.surface = Surface::Model(*names::PIPBOY);
    kind
}

impl<E: Host> PipboyMenu<E> {
    /// A menu whose movie is not ready yet.
    pub fn new(settings: Settings, parts: Vec<Box<dyn Part<E>>>) -> Self {
        Self {
            settings,
            parts,
            info: None,
            has_question: false,
            has_cursor: false,
            is_stick_held: false,
            is_blocked: false,
            has_terminal: false,
            hides_model: false,
            cursor_speed: None,
        }
    }

    /// Takes a movement of a stick, and says whether that was for the menu.
    pub fn stick(&mut self, signal: &Signal, seconds: f32, reach: &mut Reach<'_, E>) -> bool {
        let Signal::Stick { side, position, before, now } = *signal else { return false };
        if self.is_blocked {
            return false;
        }
        let page = reach.engine.pipboy().pages.page;
        if side == Side::Right && page == Page::Inventory && reach.engine.has_gamepad() {
            self.ask(Group::Inventory, "ExamineItem", &[(-1).into()], reach);
        }
        if reach.engine.pipboy().arm.is_turning() {
            if side == Side::Right {
                with_arm(reach.engine, |arm, engine| arm.follow_stick(position, seconds, engine));
            }
            return true;
        }
        if page == Page::Map {
            self.tell(Group::Map, Event::Stick(side, position), reach);
        } else if side == Side::Left {
            self.change_tab(position[0], reach);
        }
        if side == Side::Left {
            self.is_stick_held &= position[0].abs() >= self.settings.stick_deadzone;
        } else if before.is_none()
            && let Some(direction) = now
        {
            let number: u32 = match direction {
                Direction::Up => 1,
                Direction::Right => 2,
                Direction::Down => 3,
                Direction::Left => 4,
            };
            self.invoke("onRightThumbstickInput", &[number.into()], reach);
        }
        true
    }

    /// Goes one tab to the side, once for each time that the stick leaves its middle.
    fn change_tab(&mut self, right: f32, reach: &mut Reach<'_, E>) {
        if !self.is_stick_held && right.abs() > self.settings.stick_deadzone {
            self.invoke(if right >= 0.0 { "gotoNextTab" } else { "gotoPrevTab" }, &[], reach);
            self.is_stick_held = true;
        }
    }

    /// Does what a function of the movie is for, if that is not up to a part alone.
    fn work(&mut self, function: &str, arguments: &[Value], reach: &mut Reach<'_, E>) {
        let argument = arguments.first().unwrap_or(&Value::Undefined);
        match function {
            "PlaySound" => reach.engine.request(Request::Sound(argument.text())),
            "PlaySmallTransition" => {
                self.disturb(ScreenEvent::Detail, reach);
                reach.engine.request(Request::MenuSound("UIMenuPopUpGeneric"));
            }
            "PopulatePipboyInfoObj" => self.begin(argument, reach),
            "onNewPage" => self.turn_page(argument.unsigned(), reach),
            "onNewTab" => self.show_tab(argument.unsigned(), reach),
            "toggleMovementToDirectional" => {
                reach.behavior.features.set(Features::WALKING_IS_DIRECTION, argument.is_true());
            }
            "ShowPerksMenu" => {
                with_arm(reach.engine, |arm, engine| arm.lower(Reason::Perks, engine));
                self.ask(Group::Stats, "StopPerkSound", &[], reach);
                reach.engine.request(Request::MenuSound("UIMenuOK"));
            }
            "onPerksTabOpen" => reach.engine.add_keys(Context::LevelUpPerks),
            "onPerksTabClose" => {
                reach.engine.remove_keys(Context::LevelUpPerks);
            }
            "onSwitchBetweenWorldLocalMap" => {
                self.disturb(ScreenEvent::OtherMap, reach);
                let shows_world = reach.engine.pipboy().pages.tab(Page::Map) == 1;
                self.show_map(shows_world, reach);
                self.show_all(reach);
            }
            "onModalOpen" => self.set_question(argument.is_true(), reach),
            "onShowHotKeys" => {
                let is_shown = argument.is_true();
                self.set_question(is_shown, reach);
                let (sound, event) = if is_shown {
                    ("UIPipBoyFavoriteMenuUp", "OnEnterPipBoyFavorites")
                } else {
                    ("UIPipBoyFavoriteMenuDown", "OnExitPipBoyFavorites")
                };
                reach.engine.request(Request::Sound(sound.into()));
                reach.engine.request(Request::Tutorial(event));
            }
            _ => {}
        }
    }

    /// Lets a part answer, and does what follows from that for the whole menu.
    fn answer(&mut self, group: Group, function: &str, arguments: &[Value], reach: &mut Reach<'_, E>) -> Value {
        if function == "PlayPerkSound" && reach.engine.pipboy().arm.lowered().is_some() {
            return Value::Undefined;
        }
        let answer = self.ask(group, function, arguments, reach);
        match function {
            "onComponentViewToggle" => self.disturb(ScreenEvent::Detail, reach),
            "ShowQuestOnMap" | "ShowWorkshopOnMap" => {
                self.show_map(true, reach);
                self.invoke("TryToSetPage", &[(Page::Map as u32).into()], reach);
            }
            "SetPlayerMarker" | "ClearPlayerMarker" => self.show_all(reach),
            "CheckHardcoreModeFastTravel" => return answer,
            _ => {}
        }
        Value::Undefined
    }

    /// Takes the object that the movie made for what it shows, and fills it for the first time.
    fn begin(&mut self, info: &Value, reach: &mut Reach<'_, E>) {
        self.info = info.object().cloned();
        self.write_place(reach);
        self.disturb(ScreenEvent::Opened, reach);
        for part in &mut self.parts {
            part.hear(Event::Opened, reach);
        }
        self.enter(reach);
        self.show_all(reach);
    }

    fn turn_page(&mut self, number: u32, reach: &mut Reach<'_, E>) {
        let Some(page) = usize::try_from(number).ok().and_then(|number| Page::ALL.get(number).copied()) else { return };
        let old = reach.engine.pipboy().pages.page;
        if page == old {
            return;
        }
        self.leave(old, reach);
        let is_further = (old as u32) < number;
        let sound = if is_further { "UIPipBoyRotaryVerticalDown" } else { "UIPipBoyRotaryVerticalUp" };
        reach.engine.request(Request::Sound(sound.into()));
        self.disturb(ScreenEvent::Page, reach);
        reach.engine.pipboy().pages.page = page;
        self.write_place(reach);
        self.enter(reach);
        self.show_all(reach);
    }

    fn show_tab(&mut self, tab: u32, reach: &mut Reach<'_, E>) {
        let pages = reach.engine.pipboy().pages;
        let (gesture, sound) = if pages.tab(pages.page) < tab {
            (Gesture::NextTab, "UIPipBoyRotaryHorizontalRight")
        } else {
            (Gesture::PreviousTab, "UIPipBoyRotaryHorizontalLeft")
        };
        reach.engine.play(gesture);
        reach.engine.request(Request::Sound(sound.into()));
        self.disturb(ScreenEvent::Tab, reach);
        reach.engine.pipboy().pages.set_tab(pages.page, tab);
        self.write("CurrentTab", tab, reach);
        for group in pages.page.groups() {
            self.tell(*group, Event::Tab(tab), reach);
        }
        self.tell_arrival(reach);
        self.show_all(reach);
    }

    /// Chooses one of the two maps.
    fn show_map(&self, is_world: bool, reach: &mut Reach<'_, E>) {
        let tab = u32::from(!is_world);
        reach.engine.pipboy().pages.set_tab(Page::Map, tab);
        self.write("CurrentTab", tab, reach);
    }

    fn leave(&mut self, page: Page, reach: &mut Reach<'_, E>) {
        reach.engine.request(Request::Tutorial(page.left()));
        for group in page.groups() {
            self.tell(*group, Event::Left, reach);
        }
        if page == Page::Stats {
            reach.engine.remove_keys(Context::LevelUpPerks);
        }
    }

    fn enter(&mut self, reach: &mut Reach<'_, E>) {
        self.tell_arrival(reach);
        let page = reach.engine.pipboy().pages.page;
        // The radio turns its knob by itself, when it goes on.
        if page != Page::Radio {
            reach.engine.play(page.gesture());
        }
        for group in page.groups() {
            self.tell(*group, Event::Entered, reach);
        }
    }

    fn tell_arrival(&self, reach: &mut Reach<'_, E>) {
        if let Some(event) = reach.engine.pipboy().pages.entered() {
            reach.engine.request(Request::Tutorial(event));
        }
    }

    /// Hands all groups to the movie.
    fn show_all(&mut self, reach: &mut Reach<'_, E>) {
        if let Some(info) = &self.info {
            for part in &mut self.parts {
                part.show(info, reach);
            }
        }
        self.refresh_cursor(reach);
        self.invoke("InvalidateData", &[], reach);
    }

    /// Hands the groups to the movie that one sees and that are different.
    fn show_changes(&mut self, reach: &mut Reach<'_, E>) {
        let Pipboy { tree, pages, .. } = reach.engine.pipboy();
        let changes: Vec<_> = tree.take_changes().collect();
        let (groups, is_available) = (pages.page.groups(), tree.is_available());
        let Some(info) = self.info.clone().filter(|_| is_available) else { return };
        for group in changes.into_iter().filter(|group| *group == Group::PlayerInfo || groups.contains(group)) {
            if let Some(part) = self.part(group) {
                part.show(&info, reach);
                self.invoke("InvalidateData", &[], reach);
            }
        }
    }

    fn set_question(&mut self, is_shown: bool, reach: &mut Reach<'_, E>) {
        self.has_question = is_shown;
        self.refresh_cursor(reach);
        self.disturb(ScreenEvent::Detail, reach);
    }

    /// Shows the mouse, which a gamepad only has on the map.
    fn refresh_cursor(&mut self, reach: &mut Reach<'_, E>) {
        let uses_gamepad = reach.engine.uses_gamepad();
        let is_on_map = reach.engine.pipboy().pages.page == Page::Map && !self.has_question;
        let has_cursor = is_on_map || !uses_gamepad;
        if mem::replace(&mut self.has_cursor, has_cursor) == has_cursor {
            return;
        }
        if uses_gamepad && has_cursor {
            reach.engine.add_keys(Context::LeftStickCursor);
        } else if uses_gamepad {
            reach.engine.remove_keys(Context::LeftStickCursor);
        }
        reach.behavior.features.set(Features::SHOWS_CURSOR, has_cursor);
        let cursor = *stack::names::CURSOR;
        let kind = match (has_cursor, reach.is_open(cursor)) {
            (true, false) => MessageKind::Show,
            (true, true) => MessageKind::Update,
            (false, _) => MessageKind::Hide,
        };
        reach.engine.messages().push(Message { menu: cursor, kind, payload: Payload::None });
        if uses_gamepad && has_cursor {
            reach.cursor.center();
        }
    }

    /// Hides the menu until the arm is up, and behind a program on a holotape. Nothing is in front of a program or a
    /// terminal either.
    fn refresh_visibility(&mut self, reach: &mut Reach<'_, E>) {
        let has_program = reach.is_open(*names::PROGRAM);
        reach.behavior.is_hidden = has_program || !reach.engine.pipboy().arm.is_active();
        let hides_model = has_program || self.has_terminal;
        if mem::replace(&mut self.hides_model, hides_model) != hides_model {
            reach.engine.request(Request::ShowModel(!hides_model));
        }
    }

    fn change_device(&self, reach: &mut Reach<'_, E>) {
        let uses_gamepad = reach.engine.uses_gamepad();
        reach.behavior.features.set(Features::DRAWS_CURSOR, uses_gamepad);
        if !uses_gamepad {
            reach.engine.remove_keys(Context::LeftStickCursor);
        } else if reach.engine.pipboy().pages.page == Page::Map {
            reach.engine.add_keys(Context::LeftStickCursor);
        }
    }

    /// Opens the menu. With `with_holotapes`, it is at the page where they are, as the player comes back from one.
    fn open(&mut self, with_holotapes: bool, reach: &mut Reach<'_, E>) {
        /// The tab for things of no other kind.
        const HOLOTAPES: u32 = 3;

        if self.cursor_speed.is_none() {
            let speed = &mut reach.cursor.settings.gamepad_speed;
            self.cursor_speed = Some(mem::replace(speed, self.settings.cursor_speed));
            reach.behavior.features.set(Features::DRAWS_CURSOR, reach.engine.uses_gamepad());
            reach.engine.request(Request::Open(true));
        }
        reach.engine.request(Request::StopEffects);
        if with_holotapes {
            let pages = &mut reach.engine.pipboy().pages;
            pages.page = Page::Inventory;
            pages.set_tab(Page::Inventory, HOLOTAPES);
            self.write_place(reach);
            self.enter(reach);
            self.show_all(reach);
        }
        self.refresh_visibility(reach);
    }

    /// Gives back what the menu took.
    fn close(&mut self, reach: &mut Reach<'_, E>) {
        for part in &mut self.parts {
            part.hear(Event::Closed, reach);
        }
        if let Some(speed) = self.cursor_speed.take() {
            reach.cursor.settings.gamepad_speed = speed;
            reach.engine.request(Request::Open(false));
        }
        if reach.engine.pipboy().arm.cancel_turning() {
            reach.engine.request(Request::KeepKeys(false));
        }
        if mem::take(&mut self.has_cursor) {
            reach.engine.remove_keys(Context::LeftStickCursor);
        }
        reach.engine.remove_keys(Context::LevelUpPerks);
        let message = Message { menu: *names::PERKS, kind: MessageKind::Hide, payload: Payload::Bool(true) };
        reach.engine.messages().push(message);
    }

    /// Turns the arm while the key is held, or holds it closer.
    fn select(&mut self, action: &Action, reach: &mut Reach<'_, E>) {
        match (action.is_new(), reach.engine.has_gamepad()) {
            (true, false) => {
                reach.engine.pipboy().arm.start_turning();
                reach.engine.request(Request::KeepKeys(true));
            }
            (true, true) => {}
            // A gamepad has this on the stick that it also turns things with.
            (false, true) => {
                self.invoke("ProcessUserEvent", &["L3".into(), false.into()], reach);
            }
            (false, false) => {
                let was_turning = reach.engine.pipboy().arm.is_turning();
                with_arm(reach.engine, Arm::stop_turning);
                if was_turning {
                    reach.engine.request(Request::KeepKeys(false));
                }
            }
        }
    }

    fn disturb(&self, event: ScreenEvent, reach: &mut Reach<'_, E>) {
        let roll = reach.engine.random().integer_between(0, 100);
        let (disturbance, is_heard) = reach.engine.pipboy().screen.disturbance(event, roll);
        if let Some(disturbance) = disturbance {
            reach.engine.request(Request::Disturb(disturbance));
        }
        if is_heard {
            reach.engine.request(Request::Sound("UIPipBoyScreenBurstStatic".into()));
        }
    }

    /// Tells the movie which page and tab are shown.
    fn write_place(&self, reach: &mut Reach<'_, E>) {
        let pages = reach.engine.pipboy().pages;
        self.write("CurrentPage", pages.page as u32, reach);
        self.write("CurrentTab", pages.tab(pages.page), reach);
    }

    fn write(&self, name: &str, value: u32, reach: &mut Reach<'_, E>) {
        if let Some(info) = &self.info {
            reach.movie.set_member(info, name, value.into());
        }
    }

    fn part(&mut self, group: Group) -> Option<&mut Box<dyn Part<E>>> {
        self.parts.iter_mut().find(|part| part.group() == group)
    }

    fn ask(&mut self, group: Group, function: &str, arguments: &[Value], reach: &mut Reach<'_, E>) -> Value {
        self.part(group).map_or(Value::Undefined, |part| part.call(function, arguments, reach))
    }

    fn tell(&mut self, group: Group, event: Event, reach: &mut Reach<'_, E>) {
        if let Some(part) = self.part(group) {
            part.hear(event, reach);
        }
    }

    /// Calls a function of the menu in the movie.
    fn invoke(&mut self, function: &str, arguments: &[Value], reach: &mut Reach<'_, E>) {
        if let Value::Object(root) = reach.movie.variable(ROOT) {
            reach.invoke(self, &root, function, arguments);
        }
    }
}

impl<E: Host> Menu<E> for PipboyMenu<E> {
    fn call(&mut self, function: &str, arguments: &[Value], reach: &mut Reach<'_, E>) -> Value {
        match functions::find(function, arguments) {
            Some(Owner::Menu) => {
                self.work(function, arguments, reach);
                Value::Undefined
            }
            Some(Owner::Part(group)) => self.answer(group, function, arguments, reach),
            None => Value::Undefined,
        }
    }

    fn receive(&mut self, message: &Message, reach: &mut Reach<'_, E>) -> Reaction {
        match (message.kind, &message.payload) {
            (MessageKind::Show, payload) => {
                self.open(*payload == Payload::Bool(true), reach);
                return Reaction::Handled;
            }
            // The arm is down.
            (MessageKind::ForceHide, _) | (MessageKind::Hide, Payload::Bool(true)) => {
                self.close(reach);
                return Reaction::Handled;
            }
            (MessageKind::Hide, Payload::Text(text)) if text.eq_ignore_ascii_case(stack::names::CLOSING_ALL.text()) => {
                self.close(reach);
                with_arm(reach.engine, |arm, engine| arm.close(true, engine));
                return Reaction::Handled;
            }
            (MessageKind::Hide, _) => {
                with_arm(reach.engine, |arm, engine| arm.close(false, engine));
                return Reaction::Refused;
            }
            (MessageKind::Update, Payload::None) => self.refresh_visibility(reach),
            (MessageKind::Update, Payload::Text(text)) if text.eq_ignore_ascii_case(names::OPENING) => {
                let gesture = reach.engine.pipboy().pages.page.gesture();
                reach.engine.play(gesture);
            }
            // A terminal draws in the place of the menu.
            (MessageKind::Update, Payload::Named(name, value)) if name.eq_ignore_ascii_case(names::TERMINAL_DRAWS) => {
                self.has_terminal = **value == Payload::Bool(true);
                reach.behavior.surface =
                    if self.has_terminal { Surface::Screen } else { Surface::Model(*names::PIPBOY) };
                self.refresh_visibility(reach);
            }
            (MessageKind::InventoryUpdate, _) => self.tell(Group::Inventory, Event::ItemsChanged, reach),
            (MessageKind::InputDeviceChanged, _) => {
                self.change_device(reach);
                self.refresh_cursor(reach);
            }
            (MessageKind::Update | MessageKind::ShowAgain | MessageKind::Custom, _) => {}
        }
        Reaction::PassOn
    }

    fn point(&mut self, input: Input, reach: &mut Reach<'_, E>) -> Reaction {
        if self.is_blocked || reach.engine.pipboy().arm.is_turning() {
            return Reaction::Refused;
        }
        let is_mouse = matches!(input, Input::MouseMoved(_) | Input::MouseButton { .. } | Input::Wheel(_));
        if !is_mouse || reach.engine.uses_gamepad() {
            return Reaction::Handled;
        }
        match (reach.engine.touch(reach.cursor.position()), input) {
            (Some(place), Input::MouseMoved(_)) => {
                reach.with_movie(self, |movie, answers| movie.input(Input::MouseMoved(place), answers));
                Reaction::Refused
            }
            // The movie has to know that a button is up again, wherever that is.
            (Some(_), _) | (None, Input::MouseButton { is_down: false, .. }) => Reaction::Handled,
            (None, _) => Reaction::Refused,
        }
    }

    fn wants(&self, action: &Action) -> bool {
        !self.is_blocked && !action.is_forbidden && (action.is_new() || action.is_released())
    }

    fn act(&mut self, action: &Action, reach: &mut Reach<'_, E>) -> bool {
        let is = |names: &[&str]| names.iter().any(|name| action.name.eq_ignore_ascii_case(name));
        if is(&["Select"]) {
            self.select(action, reach);
        } else if is(&["Cancel", "Pipboy"]) && action.is_released() {
            let message = Message { menu: *names::PIPBOY, kind: MessageKind::Hide, payload: Payload::None };
            reach.engine.messages().push(message);
        } else if !is(&["ZoomIn", "ZoomOut"]) {
            // The wheel of the mouse would do something else in the game, and so would all keys while the arm is turned.
            return reach.engine.pipboy().arm.is_turning();
        }
        true
    }

    fn update(&mut self, seconds: f32, reach: &mut Reach<'_, E>) {
        let is_covered = names::IN_FRONT.iter().any(|name| reach.is_open(Name::new(name)));
        self.is_blocked = is_covered || reach.engine.pipboy().arm.is_busy();
        self.refresh_visibility(reach);
        reach.engine.request(Request::TurnModel(self.settings.model_speed * seconds));
        self.show_changes(reach);
    }
}

/// Lets the arm work, which needs the rest of the game for that.
fn with_arm<E: Host>(engine: &mut E, work: impl FnOnce(&mut Arm, &mut E)) {
    let mut arm = mem::take(&mut engine.pipboy().arm);
    work(&mut arm, engine);
    engine.pipboy().arm = arm;
}
