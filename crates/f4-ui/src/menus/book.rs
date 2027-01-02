//! Reading: books, notes and letters.
//!
//! [`open`] begins to read something. Then [`BookMenu`] gets its text from its [`Host`], gives it to the movie page by
//! page, and lets its model come closer from where it is. The movie is drawn on the pages of that model. Somebody else
//! has to load and draw it: see [`Host::load_model`].

mod approach;
mod text;

use std::{
    f32::consts::{FRAC_PI_2, PI},
    sync::Arc,
    time::Duration,
};

use f4_core::maths::rotation::{AngleOrder, from_angles};
use f4_forms::FormId;
use f4_platform::input::controls::Context;
use f4_world::{Message, MessageKind, Payload, ReferenceKey};
use glam::{Mat3, Vec3};

use self::approach::Approach;
pub use self::{
    approach::{Approaching, Pose},
    text::{Prepared, prepare},
};
use crate::{
    hud::{message::set_mode, modes::Mode},
    menu::{Action, Depth, Display, Features, Menu, MenuKind, Reach, Reaction, Surface},
    menus::lock::{Bar, BarHost},
    movie::{Input, Object, Value},
    names::{GameMenu, Named, Word},
};

/// The name of the movie, which has to be stretched to the whole picture.
const MOVIE: &str = "Book";
/// The path to what the menu is in the movie.
const ROOT: &str = "root1";

/// Something that the player reads.
#[derive(Clone, Debug, PartialEq)]
pub struct Reading {
    /// Its form.
    pub book: FormId,
    /// The thing itself, if it lies in the world. The player can take it from the menu.
    pub reference: Option<ReferenceKey>,
    /// Whether scripts can tell it from others: it is or was in the world, or it has a number of its own.
    pub is_known_to_scripts: bool,
    /// Whether the player already has it.
    pub is_in_inventory: bool,
    /// What it says. What tags such as `<Alias=Player>` stand for is in there already.
    pub text: Arc<str>,
    /// Where on the page the text begins: [`Book::text_offset`](f4_forms::item::Book::text_offset).
    pub text_offset: [u32; 2],
    /// Where its model is at first, as the Pip-Boy shows it.
    pub start: Pose,
}

/// What the menu needs from the rest of the game.
pub trait Host: BarHost {
    /// Sends a message to a menu.
    fn send(&mut self, message: Message);

    /// Plays a sound of menus.
    fn play(&mut self, sound: &str);

    /// What the player reads, or read last.
    fn reading(&mut self) -> &mut Option<Reading>;

    /// Whether the Pip-Boy is open.
    fn is_pipboy_open(&self) -> bool;

    /// Closes the Pip-Boy to read something, and then opens [`GameMenu::Book`].
    fn lower_pipboy(&mut self);

    /// Opens the Pip-Boy again, if it was [closed](Self::lower_pipboy) to read something.
    fn raise_pipboy(&mut self);

    /// Tells scripts that the player reads this: `BookRead`.
    fn tell_scripts(&mut self, reading: &Reading);

    /// Marks a book as one that the player has read, which gives them what it teaches.
    fn learn(&mut self, book: FormId);

    /// Gives the player what they read, which lies in the world. The HUD says so.
    fn take(&mut self, reference: ReferenceKey);

    /// The two letters of the game's language: `sLanguage`.
    fn language(&self) -> Arc<str>;

    /// Whether the player uses a gamepad.
    fn uses_gamepad(&self) -> bool;

    /// How a book comes closer.
    fn approaching(&self) -> Approaching;

    /// Lets the camera and the player go on with their animations, although the game is paused.
    fn move_player(&mut self);

    /// Loads a picture that is on a page. The movie asks for it as `img://` with this name. Nothing happens if there is no
    /// such file.
    fn load_picture(&mut self, file: &str);

    /// Lets go of all pictures.
    fn forget_pictures(&mut self);

    /// Loads the model of the book and puts it into the scene for menus, with the lights for books. It says whether the
    /// model is there: while other things are being loaded, the menu asks again.
    ///
    /// The model is [`Book::menu_model`](f4_forms::item::Book::menu_model) with its materials, or else
    /// `Note01/Note01.nif`. The movie is drawn on its part `Base Page1`. Its animation begins with the event `Open`, and
    /// the sounds that its animations have are sounds of menus.
    fn load_model(&mut self, book: FormId) -> bool;

    /// Moves the model.
    fn place_model(&mut self, pose: Pose);

    /// Hides the model, or shows it again.
    fn show_model(&mut self, is_shown: bool);

    /// Lets the model go, with its lights.
    fn forget_model(&mut self);

    /// What is at a point of the screen, so many units in front of the camera for menus. The point is given in shares of
    /// the screen's width and height.
    fn point_in_space(&self, point: [f32; 2], distance: f32) -> Vec3;

    /// Whether a page turns now: the variable `bPageFlipping` of the model's animation.
    fn is_turning(&self) -> bool;

    /// Lets the model turn a page, with the event `PageForward` or `PageBack`.
    fn turn(&mut self, turn: Turn);
}

/// Which way a page turns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    /// To the next page.
    Next,
    /// To the one before.
    Previous,
}

/// Begins to read something. The Pip-Boy goes down for that.
pub fn open(mut reading: Reading, host: &mut impl Host) {
    /// Where the model is at first if the player does not read from the Pip-Boy.
    const START: Vec3 = Vec3::new(-23.0, 501.0, 60.0);

    let (book, is_known) = (reading.book, reading.is_known_to_scripts);
    if host.is_pipboy_open() {
        host.lower_pipboy();
    } else {
        reading.start.place = START;
        host.send(message(GameMenu::Book, MessageKind::Show));
    }
    if is_known {
        host.tell_scripts(&reading);
    }
    *host.reading() = Some(reading);
    host.learn(book);
}

/// Hides the model of the book that the player reads, or shows it again.
pub fn show_model(is_shown: bool) -> Message {
    Message { payload: Payload::Bool(is_shown), ..message(GameMenu::Book, MessageKind::Custom) }
}

fn message(menu: GameMenu, kind: MessageKind) -> Message {
    Message { menu: menu.name(), kind, payload: Payload::None }
}

/// The game's half of `BookMenu`.
///
/// A [`Custom`](MessageKind::Custom) message with a number says which button was clicked in the bar above all menus.
#[derive(Debug, Default)]
pub struct BookMenu {
    /// The menu in the movie.
    root: Option<Object>,
    bar: Bar,
    /// What is read, once its model is there. Until then, the menu does nothing.
    reading: Option<Reading>,
    /// Whether the movie has the text.
    has_text: bool,
    approach: Approach,
    /// How long the menu is open.
    now: Duration,
}

/// How the menu is registered.
pub fn kind<E: Host>() -> MenuKind<E> {
    let features = Features::PAUSES
        | Features::NAVIGATES
        | Features::FREEZES_WORLD
        | Features::IS_UPDATED
        | Features::SHOWN_UNDER_PAUSE
        | Features::BLURS_WORLD
        | Features::HAS_BUTTONS
        | Features::WALKING_IS_DIRECTION;
    let functions = [SHOW_BUTTONS];
    let mut kind = MenuKind::new(MOVIE, ROOT, Depth::Terminal, features, functions, |_| Box::new(BookMenu::default()));
    kind.behavior.keys = Some(Context::Book);
    kind.behavior.surface = Surface::Model(GameMenu::Book.name());
    kind
}

/// What both sides call the function that says which buttons one sees.
const SHOW_BUTTONS: &str = "SetButtonVisibility";

impl BookMenu {
    fn open<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        self.root = reach.movie.variable(ROOT).object().cloned();
        if let Some(root) = self.root.clone() {
            self.bar = Bar::open(GameMenu::Book.text(), &root, self, reach);
        }
        reach.engine.send(set_mode(Mode::Book, true).into());
        reach.engine.send(message(GameMenu::Vignette, MessageKind::Show));
    }

    fn close<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        reach.engine.forget_pictures();
        reach.engine.forget_model();
        reach.engine.send(set_mode(Mode::Book, false).into());
        reach.engine.raise_pipboy();
        reach.engine.send(message(GameMenu::Vignette, MessageKind::Hide));
        self.bar.close(reach);
    }

    /// Loads the model if that was not possible before. It says whether the menu can work.
    fn load<E: Host>(&mut self, reach: &mut Reach<'_, E>) -> bool {
        if self.reading.is_none()
            && let Some(reading) = reach.engine.reading().clone()
            && reach.engine.load_model(reading.book)
        {
            reach.engine.place_model(reading.start);
            let offset = reading.text_offset.map(|offset| Value::Number(offset.into()));
            self.tell(reach, "SetTextOffset", &offset);
            self.reading = Some(reading);
        }
        self.reading.is_some()
    }

    /// Calls a function of the movie.
    fn tell<E: Host>(&mut self, reach: &mut Reach<'_, E>, function: &str, arguments: &[Value]) -> Value {
        let Some(root) = self.root.clone() else { return Value::Undefined };
        reach.invoke(self, &root, function, arguments)
    }

    fn show_text<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        /// What the movie takes for a button that stays as it is.
        const AS_BEFORE: i32 = -1;
        /// Whether one page is shown at a time. The movie could show two, which the game never wants.
        const IS_SINGLE: bool = true;

        let (Some(root), Some(reading)) = (&self.root, &self.reading) else { return };
        let language = reach.engine.language();
        reach.movie.set_member(root, "language", language.into());
        let can_be_taken = !reading.is_in_inventory;
        let prepared = prepare(&reading.text);
        self.tell(reach, SHOW_BUTTONS, &[AS_BEFORE, can_be_taken.into(), AS_BEFORE].map(Value::from));
        for picture in &prepared.pictures {
            reach.engine.load_picture(picture);
        }
        self.tell(reach, "SetBookText", &[prepared.text.into(), IS_SINGLE.into()]);
        self.has_text = true;
    }

    /// Turns a page, if there is one and none turns yet.
    fn turn<E: Host>(&mut self, turn: Turn, reach: &mut Reach<'_, E>) {
        if reach.engine.is_turning() {
            return;
        }
        let pages = match turn {
            Turn::Next => 1.0,
            Turn::Previous => -1.0,
        };
        if self.tell(reach, "TurnPage", &[Value::Number(pages)]).is_true() {
            reach.engine.turn(turn);
            reach.engine.play("ITMNotePageTurn");
        }
    }

    /// Lets the model come closer.
    fn move_model<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        let Some(reading) = &self.reading else { return };
        let engine = &mut *reach.engine;
        let rules = engine.approaching();
        let end = || Pose {
            place: engine.point_in_space([rules.place_x, rules.place_y], rules.distance),
            turn: Pose::facing_the_reader(),
            scale: 1.0,
        };
        if let Some(pose) = self.approach.next(reading.start, end, self.now, &rules) {
            engine.place_model(pose);
        }
    }

    fn take<E: Host>(&mut self, reach: &mut Reach<'_, E>) -> bool {
        let Some(reference) = self.reading.as_ref().and_then(|reading| reading.reference) else { return false };
        reach.engine.take(reference);
        reach.engine.send(message(GameMenu::Book, MessageKind::Hide));
        true
    }
}

impl<E: Host> Menu<E> for BookMenu {
    fn call(&mut self, function: &str, arguments: &[Value], reach: &mut Reach<'_, E>) -> Value {
        if function != SHOW_BUTTONS {
            self.bar.call(function, arguments, reach);
        } else if let [previous, take, next] = arguments {
            let shown = [previous, take, next].map(|value| Value::Integer(value.integer()));
            self.tell(reach, SHOW_BUTTONS, &shown);
        }
        Value::Undefined
    }

    fn receive(&mut self, message: &Message, reach: &mut Reach<'_, E>) -> Reaction {
        match message.kind {
            MessageKind::Hide | MessageKind::ForceHide => {
                self.close(reach);
                return Reaction::Handled;
            }
            MessageKind::Show => self.open(reach),
            _ => {}
        }
        if !self.load(reach) {
            return Reaction::Handled;
        }
        match (message.kind, &message.payload) {
            (MessageKind::Update, _) => {
                if !self.has_text {
                    self.show_text(reach);
                }
                if message.menu == Word::TopMenu.name() {
                    reach.engine.move_player();
                }
                self.move_model(reach);
            }
            (MessageKind::Custom, Payload::Unsigned(index)) => {
                Bar::click(*index, self, |menu: &mut Self| &mut menu.bar, reach);
            }
            (MessageKind::Custom, Payload::Bool(is_shown)) => reach.engine.show_model(*is_shown),
            (MessageKind::Show, _) => {}
            _ => return Reaction::PassOn,
        }
        Reaction::Handled
    }

    fn point(&mut self, input: Input, reach: &mut Reach<'_, E>) -> Reaction {
        /// The numbers that Flash has for the keys with arrows.
        const LEFT: u32 = 37;
        const UP: u32 = 38;
        const RIGHT: u32 = 39;
        const DOWN: u32 = 40;
        /// The same for the one that makes letters large. It is for the menu below.
        const SHIFT: u32 = 16;

        if !self.load(reach) {
            return Reaction::Refused;
        }
        let turn = match input {
            Input::Key { code: LEFT | UP, is_down: true } => Turn::Previous,
            Input::Key { code: RIGHT | DOWN, is_down: true } => Turn::Next,
            Input::Key { code: SHIFT, is_down: false } => return Reaction::PassOn,
            _ => return Reaction::Handled,
        };
        self.turn(turn, reach);
        Reaction::Refused
    }

    fn wants(&self, action: &Action) -> bool {
        self.reading.is_some() && !action.is_forbidden && (action.is_new() || action.is_released())
    }

    fn act(&mut self, action: &Action, reach: &mut Reach<'_, E>) -> bool {
        if !action.is_released() {
            return false;
        }
        let is_turning = reach.engine.is_turning();
        let turns = [("NextPage", Turn::Next), ("PrevPage", Turn::Previous)];
        let turn = turns.into_iter().find(|(name, _)| action.name.eq_ignore_ascii_case(name)).map(|(_, turn)| turn);
        if let Some(turn) = turn.filter(|_| reach.engine.uses_gamepad()) {
            self.turn(turn, reach);
            return true;
        }
        if is_turning {
            return false;
        }
        if action.name.eq_ignore_ascii_case("Cancel") {
            reach.engine.send(message(GameMenu::Book, MessageKind::Hide));
            return true;
        }
        (action.name.eq_ignore_ascii_case("Accept") || action.name.eq_ignore_ascii_case("Activate")) && self.take(reach)
    }

    fn update(&mut self, seconds: f32, _reach: &mut Reach<'_, E>) {
        self.now = self.now.saturating_add(Duration::try_from_secs_f32(seconds).unwrap_or_default());
    }

    fn redisplay(&mut self, display: Display, reach: &mut Reach<'_, E>) {
        self.bar.set_on_top(display.has_buttons, reach);
    }
}

impl Pose {
    /// How a book is turned when somebody reads it.
    fn facing_the_reader() -> Mat3 {
        from_angles(AngleOrder::Xyz, Vec3::new(FRAC_PI_2, PI, 0.0))
    }
}
