//! Which menus are open, and what they do to the rest of the game.
//!
//! In every frame, [`Stack::process`] hands out messages, which open and close menus, and [`Stack::advance`] lets the
//! movies go on. Before the picture is drawn, [`Stack::let_go`] takes menus out of memory that nobody needs any more.
//!
//! A menu that is in memory is not always open: some [stay](Features::STAYS) to be quick when they open again.

pub mod idle;
mod links;
mod open;
#[cfg(test)]
pub(crate) mod testing;

use std::{collections::HashMap, fmt, mem, sync::LazyLock};

use f4_core::name::Name;
use f4_platform::input::controls::Context;
use f4_world::{Message, MessageKind, Payload, message::Toggled};

use self::open::covering;
use crate::{
    cursor::Cursor,
    menu::{Action, Behavior, Depth, Display, Features, Menu, MenuKind, Menus, Reach, Reaction},
    movie::{Input, Movie, Object},
};

/// Names that the stack itself looks for.
pub(crate) mod names {
    use super::{LazyLock, Name};

    /// Stands for whatever menu is on top.
    pub static TOP: LazyLock<Name> = LazyLock::new(|| Name::new("TopMenu"));
    /// The menu that stops the game.
    pub static PAUSE: LazyLock<Name> = LazyLock::new(|| Name::new("PauseMenu"));
    /// The picture of the mouse.
    pub static CURSOR: LazyLock<Name> = LazyLock::new(|| Name::new("CursorMenu"));
    /// What belongs to messages that close everything.
    pub const CLOSING_ALL: &str = "ClosingAllMenus";
    /// Menus that stay when everything closes.
    pub const LASTING: [&str; 5] = ["HUDMenu", "PowerArmorHUDMenu", "DebugTextMenu", "CursorMenu", "ButtonBarMenu"];
}

/// What the stack needs of the game.
pub trait Surroundings {
    /// The messages for menus that nobody has handed out yet.
    fn messages(&mut self) -> &mut Vec<Message>;

    /// Lets keys mean what they do in this context, before all others.
    fn add_keys(&mut self, context: Context);

    /// Takes away what the last [`Self::add_keys`] for this context did. Says whether there was one.
    fn remove_keys(&mut self, context: Context) -> bool;

    /// Whether any button means this action at the moment.
    fn has_button_for(&self, action: Name) -> bool;

    /// Whether the player uses a gamepad now.
    fn uses_gamepad(&self) -> bool;

    /// Learns what is different now.
    fn tell(&mut self, change: Change);
}

/// Something that open menus did to the game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// A menu opened or closed.
    Toggled(Toggled),
    /// There is one menu more or less that stops time.
    Pausing {
        /// Which one.
        menu: Name,
        /// Whether it stops time now.
        is_pausing: bool,
    },
    /// Time stands still from now on, or goes on again.
    Paused {
        /// The menu that made the difference.
        menu: Name,
        /// Whether time stands still.
        is_paused: bool,
    },
    /// The world is blurred from now on, or is not any more.
    Blurred(bool),
}

/// Opens movies.
pub trait Player {
    /// Opens the movie in a file, which is named without folder and ending.
    fn open(&mut self, file: &str) -> Option<Box<dyn Movie>>;
}

/// The menus that are in memory, and the order of those that are open.
pub struct Stack<E> {
    /// The mouse.
    pub cursor: Cursor,
    /// Whether any menu is drawn. The console can turn it off.
    pub is_visible: bool,
    /// How many parts of the HUD show items of a container now. They count like a menu with [`Features::SHOWS_ITEMS`].
    pub item_lists: u32,
    menus: HashMap<Name, Loaded<E>>,
    /// The menus that are open, the lowest first.
    open: Vec<Name>,
    /// Menus that closed and have to leave the memory.
    closed: Vec<Name>,
    /// What waits for the next round.
    waiting: Vec<Item>,
    is_closing_all: bool,
}

/// Something that menus get.
#[derive(Clone, Debug)]
enum Item {
    Message(Message),
    Input(Input),
}

/// A menu that is in memory.
struct Loaded<E> {
    menu: Box<dyn Menu<E>>,
    movie: Box<dyn Movie>,
    /// What the menu is in the movie.
    root: Option<Object>,
    behavior: Behavior,
    is_open: bool,
    /// Whether a menu above [hides](Features::HIDES_OTHERS) it.
    is_covered: bool,
    /// Whether it is the highest one that can show what the buttons do.
    has_top_buttons: bool,
    /// Whether its movie has gone on since it is in memory. Before, there is nothing to draw.
    has_begun: bool,
    /// What it was told last about how one sees it.
    display: Display,
}

impl<E> Loaded<E> {
    fn has(&self, features: Features) -> bool {
        self.behavior.features.contains(features)
    }

    fn display_now(&self) -> Display {
        let is_shown = self.is_open && !self.is_covered && !self.behavior.is_hidden;
        Display { is_shown, has_buttons: is_shown && self.has_top_buttons }
    }
}

impl<E> Default for Stack<E> {
    fn default() -> Self {
        Self {
            cursor: Cursor::default(),
            is_visible: true,
            item_lists: 0,
            menus: HashMap::new(),
            open: Vec::new(),
            closed: Vec::new(),
            waiting: Vec::new(),
            is_closing_all: false,
        }
    }
}

impl<E> fmt::Debug for Stack<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Stack").field("open", &self.open).field("closed", &self.closed).finish_non_exhaustive()
    }
}

/// What is in reach of the stack while it works.
struct Desk<'a, E> {
    menus: &'a Menus<E>,
    engine: &'a mut E,
}

impl<E: Surroundings> Stack<E> {
    /// Hands out all messages, and what the mouse and keys do to movies.
    ///
    /// Menus send new messages while they work. These are handed out at once, but not for ever: what is left after
    /// [`Self::MOST_ROUNDS`] is forgotten, as in the original.
    pub fn process(&mut self, menus: &Menus<E>, player: &mut dyn Player, engine: &mut E) {
        self.sort();
        menus.each_frame(engine);

        let mut desk = Desk { menus, engine };
        let mut items = self.take_waiting(desk.engine);
        for _ in 0..Self::MOST_ROUNDS {
            if items.is_empty() {
                break;
            }
            for item in items {
                match item {
                    Item::Message(message) => self.hand_out(message, &mut desk, player),
                    Item::Input(input) => self.hand_input(input, &mut desk),
                }
            }
            items = self.take_waiting(desk.engine);
        }
        self.is_closing_all = false;
        self.update_top(&mut desk);
    }

    /// How often menus can answer messages with new ones in a frame.
    pub const MOST_ROUNDS: usize = 16;

    /// Lets the movies of all open menus go on.
    pub fn advance(&mut self, seconds: f32, menus: &Menus<E>, engine: &mut E) {
        let game_is_stopped = self.is_open(*names::PAUSE);
        let mut desk = Desk { menus, engine };
        for name in self.open.clone() {
            let goes_on = self.menus.get(&name).is_some_and(|loaded| {
                let runs_anyway = loaded.behavior.depth >= Depth::Pause || loaded.has(Features::RUNS_UNDER_PAUSE);
                loaded.is_open && (!game_is_stopped || runs_anyway) && loaded.menu.goes_on(desk.engine)
            });
            if !goes_on {
                continue;
            }
            self.with(name, &mut desk, |menu, reach| {
                menu.update(seconds, reach);
                reach.with_movie(menu, |movie, answers| movie.advance(seconds, answers));
            });
            if let Some(loaded) = self.menus.get_mut(&name) {
                loaded.has_begun = true;
            }
        }
    }

    /// Takes menus out of memory that closed and do not stay.
    ///
    /// This comes before the picture is drawn, so a menu that closes and opens in the same frame is still as it was.
    pub fn let_go(&mut self, menus: &Menus<E>, engine: &mut E) {
        let mut desk = Desk { menus, engine };
        for name in mem::take(&mut self.closed) {
            self.unload(name, &mut desk);
        }
    }

    /// Gives something that the player does to the open menus, from the highest to the lowest, until one takes it. Says
    /// whether one did. What no menu takes is for the game.
    pub fn act(&mut self, action: &Action, menus: &Menus<E>, engine: &mut E) -> bool {
        let mut desk = Desk { menus, engine };
        for name in self.open.clone().into_iter().rev() {
            let root = self.menus.get(&name).and_then(|loaded| loaded.root.clone());
            let is_taken = self.with(name, &mut desk, |menu, reach| links::act(menu, root.as_ref(), action, reach));
            if is_taken == Some(true) || self.has(name, Features::IS_MODAL) {
                return true;
            }
        }
        false
    }

    /// Takes a movement of the mouse, or a key, for the movie on top. It gets it in its turn among the messages.
    pub fn input(&mut self, input: Input, engine: &mut E) {
        self.collect(engine);
        self.waiting.push(Item::Input(input));
    }

    /// Closes all menus but the HUD, the mouse, and what the buttons do.
    pub fn close_all(&mut self, menus: &Menus<E>, engine: &mut E) {
        self.is_closing_all = true;
        for name in menus.names().filter(|name| !names::LASTING.iter().any(|lasting| *name == Name::new(lasting))) {
            if self.is_open(name) || self.is_about_to_open(name, engine) {
                let payload = Payload::Text(names::CLOSING_ALL.into());
                engine.messages().push(Message { menu: name, kind: MessageKind::Hide, payload });
            }
        }
    }

    /// Says whether a menu stops time, if it is in memory.
    pub fn set_pausing(&mut self, name: Name, is_pausing: bool, menus: &Menus<E>, engine: &mut E) {
        self.with(name, &mut Desk { menus, engine }, |_, reach| {
            reach.behavior.features.set(Features::PAUSES, is_pausing);
        });
    }

    fn take_waiting(&mut self, engine: &mut E) -> Vec<Item> {
        self.collect(engine);
        mem::take(&mut self.waiting)
    }

    /// Takes over what the game and the mouse have for menus, so that what comes now is behind it.
    fn collect(&mut self, engine: &mut E) {
        self.waiting.extend(engine.messages().drain(..).map(Item::Message));
        self.waiting.extend(self.cursor.take_movements().map(Item::Input));
    }

    fn hand_out(&mut self, mut message: Message, desk: &mut Desk<E>, player: &mut dyn Player) {
        let name = if message.menu == *names::TOP { self.top(Depth::Cursor) } else { Some(message.menu) };
        let name = name.filter(|name| self.menus.contains_key(name));
        match (message.kind, name) {
            // Nothing opens by being on top.
            (MessageKind::Show, _) if self.is_open(message.menu) => {
                message.kind = MessageKind::ShowAgain;
                self.receive(message.menu, &message, desk);
            }
            (MessageKind::Show, _) => self.show(&message, desk, player),
            (_, None) => {}
            (MessageKind::Hide | MessageKind::ForceHide, Some(name)) => self.hide(name, &message, desk),
            (
                MessageKind::ShowAgain
                | MessageKind::Update
                | MessageKind::InventoryUpdate
                | MessageKind::InputDeviceChanged
                | MessageKind::Custom,
                Some(name),
            ) => self.pass_down(name, &message, desk),
        }
    }

    fn show(&mut self, message: &Message, desk: &mut Desk<E>, player: &mut dyn Player) {
        let name = message.menu;
        if !self.menus.contains_key(&name) && !self.load(name, desk, player) {
            return;
        }
        if self.receive(name, message, desk) == Some(Reaction::Refused) {
            if !self.has(name, Features::STAYS) {
                self.unload(name, desk);
            }
            return;
        }

        let was_paused = self.is_paused();
        let was_blurred = self.blurs_world();
        let Some(Behavior { features, keys, .. }) = self.add(name) else { return };
        self.cover(desk);

        if features.contains(Features::PAUSES) {
            desk.engine.tell(Change::Pausing { menu: name, is_pausing: true });
        }
        self.tell_blurred(was_blurred, desk.engine);
        if features.contains(Features::NAVIGATES) {
            desk.engine.add_keys(Context::Menu);
            desk.engine.add_keys(Context::Sticks);
        }
        if let Some(keys) = keys {
            desk.engine.add_keys(keys);
        }
        self.refresh_cursor(desk.engine);
        desk.engine.tell(Change::Toggled(Toggled { menu: name, is_open: true }));
        self.tell_paused(was_paused, name, desk.engine);
        self.closed.retain(|closed| *closed != name);
    }

    /// Closes the menu `name`, unless it refuses. The message can name it, or whatever is on top.
    fn hide(&mut self, name: Name, message: &Message, desk: &mut Desk<E>) {
        let was_paused = self.is_paused();
        let was_blurred = self.blurs_world();
        if self.receive(name, message, desk) == Some(Reaction::Refused) {
            return;
        }

        let behavior = self.remove(name);
        if let Some(Behavior { features, keys, .. }) = behavior {
            self.cover(desk);
            if features.contains(Features::PAUSES) {
                desk.engine.tell(Change::Pausing { menu: message.menu, is_pausing: false });
            }
            self.tell_blurred(was_blurred, desk.engine);
            if let Some(keys) = keys {
                desk.engine.remove_keys(keys);
            }
            if features.contains(Features::NAVIGATES) {
                desk.engine.remove_keys(Context::Menu);
                desk.engine.remove_keys(Context::Sticks);
            }
        }
        let leaves_memory = message.kind == MessageKind::ForceHide || !self.has(name, Features::STAYS);
        if leaves_memory && !self.closed.contains(&message.menu) {
            self.closed.push(message.menu);
        }
        self.refresh_cursor(desk.engine);
        if behavior.is_some() {
            desk.engine.tell(Change::Toggled(Toggled { menu: message.menu, is_open: false }));
            self.tell_paused(was_paused, message.menu, desk.engine);
        }
    }

    /// Hands a message to a menu, and then to those below it until one takes it. Some messages are for all of them.
    fn pass_down(&mut self, name: Name, message: &Message, desk: &mut Desk<E>) {
        let is_for_all = matches!(message.kind, MessageKind::InventoryUpdate | MessageKind::InputDeviceChanged);
        for name in self.downwards(name) {
            let reaction = self.receive(name, message, desk);
            let goes_on = reaction == Some(Reaction::PassOn) && !self.has(name, Features::IS_MODAL);
            if !is_for_all && !goes_on {
                break;
            }
        }
    }

    /// Hands the mouse and keys to the movie on top, and then to those below it until one takes it.
    fn hand_input(&mut self, input: Input, desk: &mut Desk<E>) {
        let Some(top) = self.top(Depth::Cursor) else { return };
        for name in self.downwards(top) {
            let reaction = self.with(name, desk, |menu, reach| {
                let reaction = menu.point(input, reach);
                if reaction != Reaction::Refused {
                    reach.with_movie(menu, |movie, answers| movie.input(input, answers));
                }
                reaction
            });
            if reaction != Some(Reaction::PassOn) || self.has(name, Features::IS_MODAL) {
                break;
            }
        }
    }

    /// Tells the highest menus that a frame has passed.
    fn update_top(&mut self, desk: &mut Desk<E>) {
        let Some(top) = self.top(Depth::Loading) else { return };
        let message = Message { menu: *names::TOP, kind: MessageKind::Update, payload: Payload::None };
        for name in self.downwards(top) {
            let is_taken =
                self.has(name, Features::IS_UPDATED) && self.receive(name, &message, desk) != Some(Reaction::PassOn);
            if is_taken || self.has(name, Features::IS_MODAL) {
                break;
            }
        }
    }

    /// Brings a menu into memory, and says whether that was possible.
    fn load(&mut self, name: Name, desk: &mut Desk<E>, player: &mut dyn Player) -> bool {
        let Some(kind) = desk.menus.get(name) else { return false };
        let Some(mut movie) = player.open(&kind.movie) else { return false };

        let mut behavior = kind.behavior;
        let uses_gamepad = desk.engine.uses_gamepad();
        if behavior.features.contains(Features::CURSOR_WITHOUT_GAMEPAD) {
            behavior.features.set(Features::SHOWS_CURSOR, !uses_gamepad);
        }
        let root = links::root(&mut *movie, &kind.root);
        let loaded = Loaded {
            menu: (kind.open)(desk.engine),
            movie,
            root: root.clone(),
            behavior,
            is_open: false,
            is_covered: false,
            has_top_buttons: false,
            has_begun: false,
            display: Display::default(),
        };
        self.menus.insert(name, loaded);
        self.with(name, desk, |menu, reach| {
            links::add_functions(reach);
            if let Some(root) = root {
                links::connect(menu, &root, reach);
                links::tell_platform(menu, &root, uses_gamepad, reach);
            }
        });
        true
    }

    fn unload(&mut self, name: Name, desk: &mut Desk<E>) {
        if let Some(root) = self.menus.get(&name).and_then(|loaded| loaded.root.clone()) {
            self.with(name, desk, |menu, reach| links::disconnect(menu, &root, reach));
        }
        self.menus.remove(&name);
    }

    fn receive(&mut self, name: Name, message: &Message, desk: &mut Desk<E>) -> Option<Reaction> {
        let reaction = self.with(name, desk, |menu, reach| menu.receive(message, reach));
        if message.kind == MessageKind::InputDeviceChanged {
            self.change_device(name, desk);
        }
        reaction
    }

    /// Tells a movie whether there is a gamepad now, and shows the mouse if there is none.
    fn change_device(&mut self, name: Name, desk: &mut Desk<E>) {
        let uses_gamepad = desk.engine.uses_gamepad();
        if let Some(root) = self.menus.get(&name).and_then(|loaded| loaded.root.clone()) {
            self.with(name, desk, |menu, reach| links::tell_platform(menu, &root, uses_gamepad, reach));
        }
        if !self.has(name, Features::CURSOR_WITHOUT_GAMEPAD) {
            return;
        }
        if let Some(loaded) = self.menus.get_mut(&name) {
            loaded.behavior.features.set(Features::SHOWS_CURSOR, !uses_gamepad);
        }
        let kind = match (uses_gamepad, self.is_open(*names::CURSOR)) {
            (true, _) => MessageKind::Hide,
            (false, true) => MessageKind::Update,
            (false, false) => MessageKind::Show,
        };
        desk.engine.messages().push(Message { menu: *names::CURSOR, kind, payload: Payload::None });
    }

    /// Lets a menu work that is in memory. Afterwards, the game learns what is different.
    fn with<R>(
        &mut self,
        name: Name,
        desk: &mut Desk<E>,
        work: impl FnOnce(&mut dyn Menu<E>, &mut Reach<'_, E>) -> R,
    ) -> Option<R> {
        let was_paused = self.is_paused();
        let loaded = self.menus.get_mut(&name)?;
        let before = loaded.behavior;
        let result = work(
            &mut *loaded.menu,
            &mut Reach {
                movie: &mut *loaded.movie,
                engine: desk.engine,
                behavior: &mut loaded.behavior,
                cursor: &mut self.cursor,
                open: &self.open,
                functions: desk.menus.get(name).map_or(&[], |kind: &MenuKind<E>| &kind.functions),
                added: desk.menus.added_functions(),
            },
        );

        let is_pausing = loaded.has(Features::PAUSES);
        if loaded.is_open && is_pausing != before.features.contains(Features::PAUSES) {
            desk.engine.tell(Change::Pausing { menu: name, is_pausing });
            self.tell_paused(was_paused, name, desk.engine);
        }
        self.redisplay(name, desk);
        Some(result)
    }

    /// Finds out which menus hide others, and which one shows what the buttons do, after a menu opened or closed.
    fn cover(&mut self, desk: &mut Desk<E>) {
        let behaviors: Vec<_> = self.open.iter().filter_map(|name| self.menus.get(name)).collect();
        let behaviors: Vec<_> = behaviors.into_iter().map(|loaded| loaded.behavior).collect();
        let covering = covering(&behaviors);
        let pause_covers = covering.hiding.is_some_and(|place| self.open.get(place) == Some(&*names::PAUSE));
        for (place, name) in self.open.iter().enumerate() {
            let Some(loaded) = self.menus.get_mut(name) else { continue };
            loaded.has_top_buttons = covering.buttons == Some(place);
            loaded.is_covered = covering.hiding.is_some_and(|hiding| place < hiding)
                && !(pause_covers && loaded.has(Features::SHOWN_UNDER_PAUSE));
        }
        for name in self.open.clone() {
            self.redisplay(name, desk);
        }
    }

    /// Tells a menu if one sees more or less of it than it knows.
    fn redisplay(&mut self, name: Name, desk: &mut Desk<E>) {
        let Some(loaded) = self.menus.get_mut(&name) else { return };
        let display = loaded.display_now();
        if mem::replace(&mut loaded.display, display) != display {
            self.with(name, desk, |menu, reach| menu.redisplay(display, reach));
        }
    }

    /// Opens, changes or closes the menu that shows the mouse, as the menu on top wants it.
    fn refresh_cursor(&mut self, engine: &mut E) {
        let cursor = *names::CURSOR;
        let mut menus = self.open.iter().rev().filter_map(|name| self.menus.get(name));
        let top = menus
            .find(|menu| menu.behavior.depth < Depth::Cursor && !menu.has(Features::LEAVES_CURSOR))
            .map(|menu| menu.behavior)
            .filter(|behavior| behavior.features.contains(Features::SHOWS_CURSOR));

        let is_open = self.is_open(cursor);
        let (kind, payload) = match top {
            Some(top) => {
                let kind = if is_open { MessageKind::Update } else { MessageKind::Show };
                (kind, crate::cursor::place(&top))
            }
            None if is_open || self.is_about_to_open(cursor, engine) => (MessageKind::Hide, Payload::None),
            None => return,
        };
        engine.messages().push(Message { menu: cursor, kind, payload });
    }

    /// Whether a message waits that opens a menu.
    fn is_about_to_open(&self, name: Name, engine: &mut E) -> bool {
        let opens = |message: &Message| message.menu == name && message.kind == MessageKind::Show;
        self.waiting.iter().any(|item| matches!(item, Item::Message(message) if opens(message)))
            || engine.messages().iter().any(opens)
    }

    fn tell_paused(&self, was_paused: bool, menu: Name, engine: &mut E) {
        let is_paused = self.is_paused();
        if is_paused != was_paused {
            engine.tell(Change::Paused { menu, is_paused });
        }
    }

    fn tell_blurred(&self, was_blurred: bool, engine: &mut E) {
        let is_blurred = self.blurs_world();
        if is_blurred != was_blurred {
            engine.tell(Change::Blurred(is_blurred));
        }
    }
}

#[cfg(test)]
mod tests {
    use f4_core::name::Name;
    use f4_platform::input::controls::Context;
    use f4_world::{Message, MessageKind, Payload};

    use super::{
        Stack,
        testing::{Engine, Scripts},
    };
    use crate::{
        cursor::CursorMenu,
        menu::{Action, Depth, Features, Menu, MenuKind, Menus, Reach, Reaction, Surface},
        movie::{Input, Value},
    };

    /// Refuses to close while there are locks, and acts when a key goes up.
    struct Plain;

    impl Menu<Engine> for Plain {
        fn call(&mut self, _: &str, _: &[Value], _: &mut Reach<'_, Engine>) -> Value {
            Value::Undefined
        }

        fn receive(&mut self, message: &Message, reach: &mut Reach<'_, Engine>) -> Reaction {
            let refuses = message.kind == MessageKind::Hide && !reach.engine.locks.is_empty();
            if refuses { Reaction::Refused } else { Reaction::Handled }
        }

        fn act(&mut self, action: &Action, _: &mut Reach<'_, Engine>) -> bool {
            action.is_released()
        }
    }

    fn kind(file: &'static str, depth: Depth, features: Features) -> MenuKind<Engine> {
        MenuKind::new(file, "root.Menu_mc", depth, features, ["pick"], |_| Box::new(Plain))
    }

    fn message(menu: &str, kind: MessageKind) -> Message {
        Message { menu: Name::new(menu), kind, payload: Payload::None }
    }

    struct Game {
        stack: Stack<Engine>,
        menus: Menus<Engine>,
        engine: Engine,
        scripts: Scripts,
    }

    impl Game {
        fn new() -> Self {
            let mut menus = Menus::default();
            menus.add(Name::new("CursorMenu"), CursorMenu::kind());
            menus.add(Name::new("HUDMenu"), kind("HUD", Depth::Hud, Features::ALLOWS_SAVING));
            let pause = Features::PAUSES | Features::CURSOR_WITHOUT_GAMEPAD | Features::NAVIGATES;
            menus.add(Name::new("PauseMenu"), kind("Pause", Depth::Pause, pause | Features::HIDES_OTHERS));
            menus.add(Name::new("NoMovie"), kind("Missing", Depth::Standard, Features::empty()));
            Self { stack: Stack::default(), menus, engine: Engine::default(), scripts: Scripts::default() }
        }

        fn frame(&mut self, messages: impl IntoIterator<Item = Message>) {
            self.engine.messages.extend(messages);
            self.stack.process(&self.menus, &mut self.scripts, &mut self.engine);
            self.stack.advance(0.1, &self.menus, &mut self.engine);
            self.stack.let_go(&self.menus, &mut self.engine);
        }

        fn open(&self) -> Vec<&str> {
            self.stack.open().iter().map(|name| &**name).collect()
        }
    }

    #[test]
    fn a_menu_that_pauses_brings_the_mouse_and_takes_it_away() {
        let mut game = Game::new();
        game.frame([message("HUDMenu", MessageKind::Show)]);
        assert!(!game.stack.is_paused() && game.stack.allows_saving());

        game.frame([message("PauseMenu", MessageKind::Show)]);
        assert_eq!(game.open(), ["HUDMenu", "PauseMenu", "CursorMenu"]);
        assert!(game.stack.is_paused() && !game.stack.allows_saving());
        assert_eq!(game.engine.keys, [Context::Menu, Context::Sticks, Context::Cursor]);
        let drawn: Vec<_> = game.stack.drawn_on(Surface::Screen, true).collect();
        assert_eq!(drawn, ["PauseMenu", "CursorMenu"].map(Name::new));

        game.frame([message("PauseMenu", MessageKind::Hide)]);
        assert_eq!(game.open(), ["HUDMenu"]);
        assert!(game.engine.keys.is_empty() && !game.stack.is_loaded(Name::new("PauseMenu")));
    }

    #[test]
    fn a_menu_without_a_movie_does_not_open() {
        let mut game = Game::new();
        game.frame([message("NoMovie", MessageKind::Show), message("Unknown", MessageKind::Show)]);
        assert!(game.open().is_empty() && game.engine.changes.is_empty());
    }

    #[test]
    fn the_mouse_reaches_the_menu_below_its_picture() {
        let mut game = Game::new();
        game.frame([message("PauseMenu", MessageKind::Show)]);
        game.stack.cursor.set_bounds([0, 0], [1920, 1080]);
        let click = Input::MouseButton { button: 0, is_down: true };
        game.stack.input(click, &mut game.engine);
        game.scripts.log.borrow_mut().got.clear();
        game.frame([]);

        // Each comes to the picture of the mouse first, and then to the menu.
        let moved = format!("{:?}", Input::MouseMoved([960.0, 540.0]));
        let click = format!("{click:?}");
        assert_eq!(game.scripts.log.borrow().got, [&*moved, &*moved, &*click, &*click]);
    }

    #[test]
    fn a_movie_is_asked_before_its_menu_what_a_key_does() {
        let mut game = Game::new();
        game.frame([message("HUDMenu", MessageKind::Show)]);
        game.scripts.log.borrow_mut().got.clear();
        let press = Action { name: Name::new("Accept"), value: 1.0, held: 0.0, is_forbidden: false };
        let actions = [press, Action { held: 0.5, ..press }, Action { value: 0.0, held: 0.5, ..press }];
        let taken = actions.map(|action| game.stack.act(&action, &game.menus, &mut game.engine));
        assert_eq!(taken, [false, false, true]);
        let asked = [true, false]
            .map(|is_down| format!("ProcessUserEvent {:?}", [Value::Text("Accept".into()), Value::Bool(is_down)]));
        assert_eq!(game.scripts.log.borrow().got, asked);

        let forbidden = Action { is_forbidden: true, value: 0.0, ..press };
        assert!(!game.stack.act(&forbidden, &game.menus, &mut game.engine));
    }

    #[test]
    fn a_movie_gets_its_functions_first_and_loses_them_last() {
        let mut game = Game::new();
        game.engine.uses_gamepad = true;
        game.frame([message("PauseMenu", MessageKind::Show), message("PauseMenu", MessageKind::Hide)]);
        let platform = format!("SetPlatform {:?}", [Value::Unsigned(1), Value::Bool(false)]);
        let steps = ["onCodeObjCreate []", &*platform, "onCodeObjDestruction []"];
        assert_eq!(game.scripts.log.borrow().got, steps);
        // There is a gamepad, so nobody wants the mouse.
        assert!(game.open().is_empty());
    }

    #[test]
    fn a_menu_can_refuse_to_close() {
        let mut game = Game::new();
        game.engine.locks.push(1);
        game.frame([message("HUDMenu", MessageKind::Show), message("HUDMenu", MessageKind::Hide)]);
        assert_eq!(game.open(), ["HUDMenu"]);
        game.frame([message("HUDMenu", MessageKind::ForceHide)]);
        assert!(game.open().is_empty());
    }

    #[test]
    fn closing_everything_leaves_the_hud() {
        let mut game = Game::new();
        game.frame([message("HUDMenu", MessageKind::Show), message("PauseMenu", MessageKind::Show)]);
        game.stack.close_all(&game.menus, &mut game.engine);
        assert!(game.stack.is_closing_all());
        game.frame([]);
        assert!(!game.stack.is_closing_all());
        assert_eq!(game.open(), ["HUDMenu"]);
    }
}
