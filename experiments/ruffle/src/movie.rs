//! A movie that runs in Ruffle.

use std::{
    cell::RefCell,
    rc::Rc,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use chrono::{DateTime, FixedOffset};
use f4_oracle::{
    player::{Action, Answers, Call, Controls, Data, Input, Message, Opening, Shown, Target},
    scaleform::{Files, Menu, Request, SCREEN, Scale},
};
use ruffle_core::{
    FloatDuration, LoadBehavior, Player, PlayerBuilder, PlayerEvent, StageScaleMode, TickMode, TimerClock,
    backend::{locale::DeterministicLocaleBackend, navigator::NullExecutor},
    events::{MouseButton, MouseWheelDelta},
    external::Value,
    tag_utils::SwfMovieData,
};

use crate::{
    additions::with_questions,
    files::{Archives, address},
    fonts::give_fonts,
    game::Game,
    keys::key,
    texts::Texts,
    values::{self, encoded, optional, shown},
};

/// A running movie, which is asked the same as `f4_oracle::scaleform::Movie`.
pub struct Movie {
    player: Arc<Mutex<Player>>,
    /// Runs what Ruffle does while it waits for files.
    executor: NullExecutor,
    game: Game,
    requests: Rc<RefCell<Vec<Request>>>,
}

impl Movie {
    /// Opens a movie by its path in the archives, and shows all of it.
    ///
    /// # Errors
    ///
    /// If there is no such file, or it is not a movie.
    pub fn open(files: &Arc<Files>, path: &str) -> Result<Self, String> {
        Self::begin(files, path, Scale::ShowAll, &Opening::default())
    }

    /// Makes a movie that has its first frame, and nothing of the game but the answers and pictures that it may ask for.
    fn begin(files: &Arc<Files>, path: &str, scale: Scale, opening: &Opening) -> Result<Self, String> {
        /// Imported files can import from others.
        const MOST_ATTEMPTS: u32 = 10;

        let contents = files.read(path).ok_or_else(|| format!("{path} is not there"))?;
        let contents = with_questions(&contents).map_err(|error| error.to_string())?;
        let url = address(path);
        let data =
            SwfMovieData::from_data(&contents, url.to_string(), None, None).map_err(|error| error.to_string())?;

        let executor = NullExecutor::new();
        let requests = Rc::new(RefCell::new(vec![Request { path: path.to_owned(), is_found: true }]));
        let game = Game { texts: Rc::new(Texts::read(files)), ..Game::default() };
        opening.answers.iter().for_each(|answers| game.answer(answers));
        let archives = Archives::new(Arc::clone(files), url, opening.pictures.clone(), Rc::clone(&requests), &executor);
        let scale = match scale {
            Scale::None => StageScaleMode::NoScale,
            Scale::ShowAll => StageScaleMode::ShowAll,
            Scale::ExactFit => StageScaleMode::ExactFit,
            Scale::NoBorder => StageScaleMode::NoBorder,
        };
        let listen = tracing::subscriber::set_default(game.heard.clone());
        let player = PlayerBuilder::new()
            .with_log(game.heard.clone())
            .with_navigator(archives)
            .with_external_interface(Box::new(game.clone()))
            .with_locale(DeterministicLocaleBackend::new(date()))
            .with_timer_clock(TimerClock::Ticks)
            .with_tick_mode(TickMode::Scheduling)
            .with_load_behavior(LoadBehavior::Blocking)
            .with_scale_mode(scale, false)
            .with_viewport_dimensions(SCREEN[0], SCREEN[1], 1.0)
            .with_autoplay(true)
            .with_movie(data)
            .build();
        give_fonts(&mut lock(&player), files);
        drop(listen);
        let mut movie = Self { player, executor, game, requests };
        // The first frame comes when all files are there from which the movie imports something.
        for _ in 0..MOST_ATTEMPTS {
            movie.with_player(Player::run_frame);
            if movie.game.is_asked.get() {
                movie.with_player(Player::render_no_draw);
                return Ok(movie);
            }
        }
        Err(format!("{path} does not begin: {:?}", movie.take_messages()))
    }

    /// Opens the movie of a menu and does with it what the game does before the menu is there. `functions` are the names
    /// of those that the game offers to it.
    ///
    /// # Errors
    ///
    /// As for [`Self::open`].
    ///
    /// # Panics
    ///
    /// If an answer of the game could not be given, as for [`Self::act`].
    pub fn open_menu(files: &Arc<Files>, menu: &Menu, functions: &[String], opening: &Opening) -> Result<Self, String> {
        /// The defaults of `fSafeZoneXWide` and `fSafeZoneYWide`.
        const SAFE_EDGE: [Data; 2] = [Data::Number(64.0), Data::Number(36.0)];

        let mut movie = Self::begin(files, menu.movie, menu.scale, opening)?;
        if let Some(extender) = &opening.extender {
            movie.extend(extender);
        }
        let Some(object) = menu.object.filter(|object| movie.variable(object).is_some()) else { return Ok(movie) };
        let code = format!("{object}.BGSCodeObj");
        if matches!(movie.variable(&code), Some(Data::Object(_))) {
            let variables = functions.iter().map(|name| (name.clone(), Data::GameFunction(name.clone()))).collect();
            movie.act(&Action::Set { object: Target::movie(&code), variables });
            movie.call(&format!("{object}.onCodeObjCreate"), &[]);
        }
        let controls = match opening.controls {
            Controls::MouseAndKeyboard => 0.0,
            Controls::Gamepad => 1.0,
        };
        movie.call(&format!("{object}.SetPlatform"), &[controls.into(), false.into()]);
        movie.call(&format!("{object}.SetSafeRect"), &SAFE_EDGE);
        Ok(movie)
    }

    /// Puts an object named `f4se` at the root, and tells the movie of it, as the script extender F4SE does.
    ///
    /// # Panics
    ///
    /// If the root cannot take it.
    pub fn extend(&mut self, extender: &Data) {
        if let Some(failure) = as_text(&self.ask("extend", [encoded(extender)])) {
            panic!("the object of the script extender has no place: {failure}");
        }
        self.check_answers();
    }

    /// Lets Ruffle do something, and listens to it.
    fn with_player<R>(&mut self, action: impl FnOnce(&mut Player) -> R) -> R {
        let _listen = tracing::subscriber::set_default(self.game.heard.clone());
        let result = action(&mut lock(&self.player));
        self.executor.run();
        result
    }

    /// Asks `Questions.as`.
    fn ask<const N: usize>(&mut self, question: &str, arguments: [Value; N]) -> Value {
        let answer = self.with_player(|player| player.call_internal_interface(question, arguments));
        self.check_answers();
        answer
    }

    /// Ends the test if an answer could not be given as it was wanted.
    fn check_answers(&self) {
        let failures = self.game.failures.take();
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    /// Lets so many seconds pass.
    pub fn advance(&mut self, seconds: f32) {
        // Ruffle skips frames if the computer is slow, but never the only one of a tick. No menu has more than 60 frames
        // in a second.
        const TICKS: u32 = 2;
        for _ in 0..TICKS {
            let time = FloatDuration::from_secs(f64::from(seconds) / f64::from(TICKS));
            self.with_player(|player| player.tick(time));
        }
        // Many things of the menus arrange themselves only when they are told that they will be drawn.
        self.with_player(Player::render_no_draw);
        self.check_answers();
    }

    /// Everything that the movie shows, from its stage.
    pub fn shown(&mut self) -> Shown {
        shown(&self.ask("shown", []))
    }

    /// A variable by its path, such as `root1.Menu_mc.visible`. Gives nothing if there is none.
    pub fn variable(&mut self, path: &str) -> Option<Data> {
        optional(&self.ask("variable", [text(path)]))
    }

    /// Sets a variable by its path. Returns whether there is an object that has it now.
    pub fn set_variable(&mut self, path: &str, data: &Data) -> bool {
        path.rsplit_once('.').is_some_and(|(object, name)| {
            self.ask("set", [text(object), text(name), encoded(data)]) == Value::Bool(true)
        })
    }

    /// Calls a function of the movie by its path. Gives nothing if there is none, or if it ended with an error.
    pub fn call(&mut self, path: &str, arguments: &[Data]) -> Option<Data> {
        let (object, name) = path.rsplit_once('.')?;
        let arguments = Value::List(arguments.iter().map(encoded).collect());
        optional(&self.ask("call", [text(object), text(name), arguments]))
    }

    /// What a function of the game answers from now on. Without this it does nothing and gives [`Data::Nothing`].
    pub fn answer(&mut self, answers: &Answers) {
        self.game.answer(answers);
    }

    /// Lets the game do something with objects of the movie.
    ///
    /// # Panics
    ///
    /// If the object or the function is not there, or the object cannot have such a variable.
    pub fn act(&mut self, action: &Action) {
        if let Some(failure) = as_text(&self.ask("act", [values::action(action)])) {
            panic!("{failure}, for {action:?}");
        }
    }

    /// Which functions of the game the movie called since this was last asked.
    pub fn take_calls(&mut self) -> Vec<Call> {
        self.game.calls.take()
    }

    /// What Ruffle had to say since this was last asked: errors of scripts, what they `trace`, and what it lacks.
    pub fn take_messages(&mut self) -> Vec<Message> {
        self.game.heard.take()
    }

    /// The files that were asked for since this was last asked, with the movie itself.
    pub fn take_requests(&mut self) -> Vec<Request> {
        self.requests.take()
    }

    /// Tells the movie what somebody does.
    pub fn handle(&mut self, input: Input) {
        let button = MouseButton::Left;
        let place = |x: f32, y: f32| (f64::from(x), f64::from(y));
        let event = match input {
            Input::MouseMove { x, y } => {
                let (x, y) = place(x, y);
                PlayerEvent::MouseMove { x, y }
            }
            Input::MouseDown { x, y } => {
                let (x, y) = place(x, y);
                PlayerEvent::MouseDown { x, y, button, index: None }
            }
            Input::MouseUp { x, y } => {
                let (x, y) = place(x, y);
                PlayerEvent::MouseUp { x, y, button }
            }
            Input::MouseWheel { lines, .. } => {
                PlayerEvent::MouseWheel { delta: MouseWheelDelta::Lines(f64::from(lines)) }
            }
            Input::KeyDown(number) => PlayerEvent::KeyDown { key: key(number) },
            Input::KeyUp(number) => PlayerEvent::KeyUp { key: key(number) },
            Input::Letter(codepoint) => PlayerEvent::TextInput { codepoint },
            // Flash knows no sticks, and no menu of the game listens to them.
            Input::Stick { .. } => return,
        };
        self.with_player(|player| player.handle_event(event));
    }
}

/// The time for all movies, in seconds since 1970. It is always the same, as random numbers begin with it. They never
/// change if that is the year 1970.
pub const TODAY: u32 = 1_000_000_000;

fn date() -> DateTime<FixedOffset> {
    DateTime::from_timestamp(TODAY.into(), 0).expect("the year 2001 is no problem").fixed_offset()
}

fn lock(player: &Mutex<Player>) -> MutexGuard<'_, Player> {
    player.lock().unwrap_or_else(PoisonError::into_inner)
}

fn as_text(value: &Value) -> Option<&str> {
    match value {
        Value::String(text) => Some(text),
        _ => None,
    }
}

fn text(text: &str) -> Value {
    Value::String(text.to_owned())
}
