//! Both menus, each with its movie, and everything that one can do to them.

use std::ffi::CString;

use f4_core::{name::Name, random::Random};
use f4_oracle::game::Game;
use f4_ui::{
    Calls, Features, Menu, Movie, Object, Value,
    buttons::MenuBar,
    cursor::Cursor,
    menu::{Action, Behavior, Display, Reach, Reaction},
    menus::vats::{self, Celebration, Host, Push, Stick, Use},
    movie::{Input, Nobody},
    objects::{
        Clip,
        color::{Colored, GameColors, Tint},
    },
};
use f4_world::{Message, MessageKind, Payload};

use super::{
    call,
    choosing::CHOOSING,
    flash::{Raw, Running},
    movies::{FRAME, compare, connect, shown},
    ours::Engine,
    theirs::{self, Answers, CELEBRATED, FUNCTIONS, Theirs},
    world::{World, set_world, world},
    write,
};

pub const ROOT: &str = "root1.MenuInstance";
/// The two pictures for critical hits.
const CELEBRATIONS: [&str; 2] = ["ApplyCriticalInstance", "FourLeafInstance"];

/// Our menu with what it can use.
pub struct Ours {
    pub menu: Box<dyn Menu<Engine>>,
    pub engine: Engine,
    pub behavior: Behavior,
    cursor: Cursor,
    /// The names of other menus that are open.
    pub others: Vec<&'static str>,
}

impl Ours {
    /// Does something with the menu, which can use the movie.
    fn with<R>(
        &mut self,
        movie: &mut dyn Movie,
        action: impl FnOnce(&mut dyn Menu<Engine>, &mut Reach<'_, Engine>) -> R,
    ) -> R {
        let Self { menu, engine, behavior, cursor, others } = self;
        let open: Vec<_> = std::iter::once("VATSMenu").chain(others.iter().copied()).map(Name::new).collect();
        action(&mut **menu, &mut Reach { movie, engine, behavior, cursor, open: &open, functions: &[], added: &[] })
    }
}

impl Calls for Ours {
    fn call(&mut self, movie: &mut dyn Movie, function: &str, arguments: &[Value]) -> Value {
        self.with(movie, |menu, reach| menu.call(function, arguments, reach))
    }
}

/// Both halves of the test.
pub struct Pair<'g> {
    pub ours: Ours,
    our_movie: Running,
    pub theirs: Option<Theirs<'g>>,
    their_movie: Box<Running>,
    /// The menu in the game's movie, as the game has it.
    _their_root: Box<Raw>,
    roots: [Object; 2],
}

impl<'g> Pair<'g> {
    pub fn new(game: &'g Game, round: u32, random: &mut Random, new: World, movies: [Running; 2]) -> Self {
        let [mut our_movie, their_movie] = movies;
        let mut their_movie = Box::new(their_movie);
        super::perks::set(new.perks);
        set_world(new);

        let mut color = || std::array::from_fn(|_| random.below(256) as f32 / 255.0);
        let colors = GameColors { hud: color(), warning: color(), hud_background: color(), ..GameColors::default() };
        set_colors(game, &colors);
        let roots = [&mut our_movie, &mut *their_movie]
            .map(|movie| movie.variable(ROOT).object().expect("the movie has the menu").clone());

        // Other numbers for how long things take, but none that would end the test in the middle.
        let mut settings: vats::Settings = game.settings(0);
        if round % 3 != 0 {
            settings.entering = random.unit() * 0.3;
            settings.leaving = random.unit() * 0.3;
            settings.time_entering = random.unit();
            settings.time_after = if random.below(3) == 0 { -1.0 } else { random.unit() };
            settings.chance_pause = random.unit() * 0.4;
            settings.measure_pause = random.unit() * 0.4;
            settings.search_pause = random.unit() * 0.3;
            settings.stick_patience = random.unit() * 0.3;
            settings.patience = random.unit() * 0.5;
            settings.can_walk = random.below(2) == 0;
            give_settings(&settings);
        }
        let engine = Engine::new(game, settings, colors);
        let kind = vats::kind::<Engine>();
        let mut names = FUNCTIONS.to_vec();
        names.sort_unstable();
        let mut own: Vec<_> = kind.functions.iter().map(|name| &**name).collect();
        own.sort_unstable();
        assert_eq!(own, names);
        let (screen, mouse) = world(|world| (world.screen, world.mouse));
        let mut cursor = Cursor::default();
        cursor.set_bounds([0, 0], screen.map(u32::cast_signed));
        cursor.move_to(mouse);
        let mut ours = Ours {
            menu: (kind.open)(&mut Engine::default()),
            engine,
            behavior: kind.behavior,
            cursor,
            others: Vec::new(),
        };
        ours.behavior.features.set(Features::SHOWS_CURSOR, !world(|world| world.uses_gamepad));

        theirs::show_world();
        theirs::take_burst();
        let root = Box::new(their_movie.raw(&roots[1].clone().into()));
        let address = their_movie.address().expose_provenance();
        let theirs = their_movie.answering(&mut Nobody, |_| Theirs::new(game, address, &root));
        let mut pair = Self { ours, our_movie, theirs: Some(theirs), their_movie, _their_root: root, roots };
        pair.connect(&colors);
        pair
    }

    /// Gives both movies the functions of the game. In the game's, the test also does what the bar with the buttons does,
    /// which is proven elsewhere.
    fn connect(&mut self, colors: &GameColors) {
        let names = FUNCTIONS.map(str::to_owned);
        let root = self.roots[1].clone();
        for name in CELEBRATIONS {
            let picture = self.their_movie.member(&root, name).object().expect("the movie has both").clone();
            let function = self.their_movie.create_function(CELEBRATED);
            self.their_movie.set_member(&picture, CELEBRATED, function);
        }
        let movie: *mut Running = &raw mut *self.their_movie;
        let theirs = self.theirs.as_ref().expect("it is open");
        let bar = Clip::at(&mut *self.their_movie, &format!("{ROOT}.ButtonHintInstance")).expect("it has a bar");
        let mut bar = Colored::new(&mut *self.their_movie, bar, colors);
        bar.paint(&mut *self.their_movie, Tint::Hud, 1.0, colors);
        MenuBar::new(&mut *self.their_movie, bar, Name::new("VATSMenu"), &mut Answers { theirs, movie });
        connect(&mut self.their_movie, &root, &names, &mut Answers { theirs, movie });
        connect(&mut self.our_movie, &self.roots[0], &names, &mut self.ours);
    }

    fn there<R>(&mut self, action: impl FnOnce(&Theirs<'_>) -> R) -> R {
        let movie: *mut Running = &raw mut *self.their_movie;
        let theirs = self.theirs.as_ref().expect("it is open");
        self.their_movie.answering(&mut Answers { theirs, movie }, |_| action(theirs))
    }

    fn here<R>(&mut self, action: impl FnOnce(&mut dyn Menu<Engine>, &mut Reach<'_, Engine>) -> R) -> R {
        self.ours.with(&mut self.our_movie, action)
    }

    /// Asks both to open, and says whether they do.
    pub fn try_to_show(&mut self) -> bool {
        self.ask_to_show(false)
    }

    fn ask_to_show(&mut self, looks_around: bool) -> bool {
        theirs::set_candidates();
        self.ours.engine.assume_found();
        let message = vats::opening(looks_around);
        let ours = self.here(|menu, reach| menu.receive(&message, reach));
        let theirs = self.there(|theirs| theirs.show(looks_around));
        // The game has 1 for a message that the menu refuses.
        assert_eq!(ours == Reaction::Refused, theirs == 1, "{ours:?} {theirs}");
        theirs == 0
    }

    pub fn show(&mut self, looks_around: bool) {
        assert!(self.ask_to_show(looks_around), "nothing is in the way");
        // The game says at the beginning that nothing is planned.
        theirs::forget_lines(&["plan nothing"]);
    }

    /// Asks both to close, and says whether they do.
    pub fn hide(&mut self) -> bool {
        let message = Message { menu: Name::new("VATSMenu"), kind: MessageKind::Hide, payload: Payload::None };
        let ours = self.here(|menu, reach| menu.receive(&message, reach));
        let theirs = self.there(|theirs| theirs.receive(3, 0));
        assert_eq!(ours == Reaction::Refused, theirs == 1, "{ours:?} {theirs}");
        theirs == 0
    }

    pub fn act(&mut self, name: &str, value: f32, held: f32, is_allowed: bool) {
        let action = Action { name: Name::new(name), value, held, is_forbidden: !is_allowed };
        self.here(|menu, reach| menu.wants(&action) && menu.act(&action, reach));
        let name = CString::new(name).unwrap();
        self.there(|theirs| theirs.act(&name, [value, held], is_allowed));
    }

    pub fn push(&mut self, stick: Stick, position: [f32; 2]) {
        self.ours.engine.pushes.push(Push { stick, position, seconds: FRAME });
        let name = if stick == Stick::Part { c"ChangePart" } else { c"Look" };
        self.there(|theirs| theirs.push(name, position, FRAME));
        // Ours learns of it with the next frame.
        self.advance(FRAME);
    }

    pub fn point(&mut self, place: [i32; 2]) {
        self.ours.cursor.move_to(place);
        let moved = Input::MouseMoved(place.map(|part| part as f32));
        self.here(|menu, reach| menu.point(moved, reach));
        self.there(|theirs| theirs.point(place));
    }

    pub fn press_key(&mut self, code: u32) {
        self.here(|menu, reach| menu.point(Input::Key { code, is_down: true }, reach));
        self.there(|theirs| theirs.press_key(code));
    }

    pub fn call(&mut self, function: &str, arguments: &[Value]) {
        Calls::call(&mut self.ours, &mut self.our_movie, function, arguments);
        let movie: *mut Running = &raw mut *self.their_movie;
        let theirs = self.theirs.as_ref().expect("it is open");
        self.their_movie.answering(&mut Answers { theirs, movie }, |running| {
            Answers { theirs, movie }.call(running, function, arguments);
        });
    }

    pub fn cover(&mut self, is_covered: bool) {
        self.ours.others = if is_covered { vec!["PauseMenu"] } else { Vec::new() };
        let display = Display { is_shown: !is_covered, has_buttons: !is_covered };
        self.here(|menu, reach| menu.redisplay(display, reach));
        self.there(|theirs| theirs.cover(is_covered));
    }

    pub fn use_up(&mut self, used: Use) {
        self.ours.engine.uses.push(used);
        self.there(|theirs| theirs.use_up(used == Use::Thrown));
        self.advance(FRAME);
    }

    pub fn celebrate(&mut self, celebration: Celebration) {
        world(|world| world.celebration = Some(celebration));
        self.there(|theirs| theirs.celebrate(celebration));
    }

    /// Lets time go on in both.
    pub fn advance(&mut self, seconds: f32) {
        self.our_movie.advance(seconds, &mut self.ours);
        self.here(|menu, reach| menu.update(seconds, reach));
        let movie: *mut Running = &raw mut *self.their_movie;
        let theirs = self.theirs.as_ref().expect("it is open");
        self.their_movie.advance(seconds, &mut Answers { theirs, movie });
        self.there(|theirs| {
            theirs.advance(seconds);
            theirs.display();
        });
    }

    pub fn has_plan(&self) -> bool {
        !self.ours.engine.planned().is_empty()
    }

    pub fn state(&self) -> u32 {
        self.theirs.as_ref().map_or(8, Theirs::state)
    }

    /// Whether nothing differs: what happened, what the player may do, and all that one sees. Gives what happened.
    pub fn compare(&mut self, about: &str) -> Vec<String> {
        /// The mouse is shown, unless there is a gamepad, and the menu draws it.
        const CURSOR: u32 = 0x1_0404;
        const WITHOUT_GAMEPAD: u32 = 0x1_0400;

        let mut theirs = same_twice(theirs::take_log());
        // Ours moves the mouse itself, which was somewhere else before.
        let count = theirs.len();
        theirs.retain(|line| line != "center");
        let mouse = world(|world| world.mouse);
        assert_eq!(self.ours.cursor.position() != mouse, theirs.len() != count, "{about}: the place of the mouse");
        self.ours.cursor.move_to(mouse);
        let ours = same_twice(self.ours.engine.take_log());
        let chances = [self.ours.engine.chance.take(), theirs::take_chance()].map(|chance| chance.unwrap_or(-1.0));
        assert!(f4_oracle::numbers::same(chances[0], chances[1]), "{about}: the chances {chances:?}");
        assert_eq!(ours, theirs, "{about}");
        assert_eq!(self.ours.engine.has_burst, theirs::take_burst(), "{about}: the glow");
        self.ours.engine.has_burst = false;
        assert_eq!(self.ours.engine.allows_stimpaks, theirs::allows_stimpaks(), "{about}: stimpaks");
        if let Some(menu) = &self.theirs {
            assert_eq!(self.ours.engine.allowed(), theirs::allowed(), "{about}: what the player may do");
            let cursor = self.ours.behavior.features
                & (Features::SHOWS_CURSOR | Features::CURSOR_WITHOUT_GAMEPAD | Features::DRAWS_CURSOR);
            let number = [Features::SHOWS_CURSOR, Features::CURSOR_WITHOUT_GAMEPAD, Features::DRAWS_CURSOR]
                .into_iter()
                .zip([0x4, 0x400, 0x1_0000])
                .filter(|(feature, _)| cursor.contains(*feature))
                .fold(0, |number, (_, bit)| number | bit);
            // Whoever opens the menu decides about the first bit, which is not the game's menu here.
            let (number, theirs) = (number & WITHOUT_GAMEPAD, menu.flags() & CURSOR & WITHOUT_GAMEPAD);
            assert_eq!(number, theirs, "{about}: the mouse");
            if let Some(focus) = menu.focus() {
                assert_eq!(self.ours.engine.focus, Some(focus), "{about}: the focus");
            }
        }
        let ours_seen = shown(&mut self.our_movie, &self.roots[0]);
        let theirs_seen = shown(&mut self.their_movie, &self.roots[1]);
        compare(&ours_seen, &theirs_seen, about);
        ours
    }

    /// Lets both end what they do, and throws the game's menu away.
    pub fn close(mut self, about: &str) {
        // Only now the game knows what it has to put back at the end. Before, it takes that from memory that nobody has
        // written.
        while self.state() < CHOOSING {
            self.advance(FRAME);
            self.compare(&format!("{about}: beginning"));
        }
        for _ in 0..100 {
            if self.hide() {
                let theirs = self.theirs.take().expect("it was open");
                self.their_movie.answering(&mut Nobody, |_| theirs.close());
                self.compare_end(about);
                return;
            }
            self.advance(FRAME);
            self.compare(&format!("{about}: closing"));
        }
        panic!("{about}: the menu does not close");
    }

    fn compare_end(&mut self, about: &str) {
        let (ours, theirs) = (self.ours.engine.take_log(), theirs::take_log());
        // What the game does last is in another order, and the one does not depend on the other.
        let sorted = |mut log: Vec<String>| {
            log.retain(|line| line != "celebrates false");
            log.sort_unstable();
            log
        };
        assert_eq!(sorted(ours), sorted(theirs), "{about}: the end");
    }
}

/// The same without what was said twice in a row. The game shows costs twice where once is enough.
fn same_twice(mut log: Vec<String>) -> Vec<String> {
    log.dedup_by(|line, before| line == before && line.starts_with("costs"));
    log
}

/// Gives the game these colors, which tells everything that has one.
fn set_colors(game: &Game, colors: &GameColors) {
    let all = [
        colors.hud,
        colors.chosen,
        colors.power_armor,
        colors.warning,
        colors.other_warning,
        colors.chosen_background,
        colors.power_armor_background,
        colors.hud_background,
    ];
    call!(game, 0x1_420f_1f40, fn(usize), (&raw const all).expose_provenance());
}

/// Gives the game the settings that [`Pair::new`] makes up.
fn give_settings(settings: &vats::Settings) {
    for (address, value) in [
        (0x1_4378_2cc8, settings.entering),
        (0x1_4378_2ce0, settings.leaving),
        (0x1_4372_fab0, settings.time_entering),
        (0x1_4372_fac8, settings.time_after),
        (0x1_4378_2d70, settings.chance_pause),
        (0x1_4378_2d88, settings.measure_pause),
        (0x1_4378_2dd0, settings.search_pause),
        (0x1_4378_2e00, settings.stick_patience),
        (0x1_4378_2db8, settings.patience),
    ] {
        write(address, 8, value);
    }
    write(0x1_4378_2da0, 8, settings.can_walk);
}
