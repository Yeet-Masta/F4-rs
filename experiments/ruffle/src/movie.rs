//! A movie that runs in Ruffle.

use std::{
    any::Any,
    cell::{Cell, RefCell},
    rc::Rc,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use f4_oracle::{
    player::{Action, Answers, Call, Controls, Data, Input, Message, Opening, Shown, Step, Target},
    scaleform::{FRAME, Files, Menu, Request, SCREEN, Scale},
};
use ruffle_core::{
    FloatDuration, LoadBehavior, Player, PlayerBuilder, PlayerEvent, StageScaleMode, TickMode, TimerClock,
    backend::navigator::NullExecutor,
    events::{MouseButton, MouseWheelDelta},
    external::Value,
    swf::Color,
    tag_utils::SwfMovieData,
};
use ruffle_render_wgpu::{
    backend::WgpuRenderBackend,
    target::TextureTarget,
    wgpu::{Backends, PowerPreference},
};

use crate::{
    additions::with_questions,
    clock::{self, Clock},
    files::{Archives, address},
    fonts::give_fonts,
    game::Game,
    keys::key,
    texts::Texts,
    values::{self, encoded, optional, shown},
};

/// What a movie can be drawn on without a window.
pub type Canvas = WgpuRenderBackend<TextureTarget>;

/// Makes a canvas as large as the screen of the tests, with the first graphics device that Vulkan finds.
///
/// # Errors
///
/// If there is none that can do what Ruffle needs.
pub fn canvas() -> Result<Canvas, String> {
    Canvas::for_offscreen((SCREEN[0], SCREEN[1]), Backends::VULKAN, PowerPreference::None)
        .map_err(|error| error.to_string())
}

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
        Self::begin(files, path, Scale::ShowAll, &Opening::default(), None)
    }

    /// Makes a movie that has its first frame, and nothing of the game but the answers and pictures that it may ask for.
    fn begin(
        files: &Arc<Files>,
        path: &str,
        scale: Scale,
        opening: &Opening,
        canvas: Option<Canvas>,
    ) -> Result<Self, String> {
        /// Imported files can import from others.
        const MOST_ATTEMPTS: u32 = 10;

        let contents = files.read(path).ok_or_else(|| format!("{path} is not there"))?;
        let contents = with_questions(&contents).map_err(|error| error.to_string())?;
        let url = address(path);
        let data =
            SwfMovieData::from_data(&contents, url.to_string(), None, None).map_err(|error| error.to_string())?;

        let executor = NullExecutor::new();
        let requests = Rc::new(RefCell::new(vec![Request { path: path.to_owned(), is_found: true }]));
        let extender = opening.extender.clone().map(Rc::new);
        let game = Game { texts: Rc::new(Texts::read(files)), extender, ..Game::default() };
        opening.answers.iter().for_each(|answers| game.answer(answers));
        let archives = Archives::new(Arc::clone(files), url, opening.pictures.clone(), Rc::clone(&requests), &executor);
        let scale = match scale {
            Scale::None => StageScaleMode::NoScale,
            Scale::ShowAll => StageScaleMode::ShowAll,
            Scale::ExactFit => StageScaleMode::ExactFit,
            Scale::NoBorder => StageScaleMode::NoBorder,
        };
        let is_started = Rc::new(Cell::new(false));
        let listen = tracing::subscriber::set_default(game.heard.clone());
        let mut builder = PlayerBuilder::new();
        if let Some(canvas) = canvas {
            builder = builder.with_renderer(canvas);
        }
        let player = builder
            .with_log(game.heard.clone())
            .with_navigator(archives)
            .with_external_interface(Box::new(game.clone()))
            .with_locale(Clock { is_started: Rc::clone(&is_started) })
            .with_timer_clock(TimerClock::Ticks)
            .with_tick_mode(TickMode::Scheduling)
            .with_load_behavior(LoadBehavior::Blocking)
            .with_scale_mode(scale, false)
            .with_viewport_dimensions(SCREEN[0], SCREEN[1], 1.0)
            .with_autoplay(true)
            .with_movie(data)
            .build();
        is_started.set(true);
        give_fonts(&mut lock(&player), files);
        drop(listen);
        let mut movie = Self { player, executor, game, requests };
        // The first frame comes when all files are there from which the movie imports something.
        for _ in 0..MOST_ATTEMPTS {
            movie.with_player(Player::run_frame);
            if movie.game.is_asked.get() {
                movie.with_player(Player::render_no_draw);
                movie.check_answers();
                return Ok(movie);
            }
        }
        Err(format!("{path} does not begin: {:?}", movie.take_messages()))
    }

    /// Opens the movie of a menu and does with it what the game does before the menu is there. `functions` are the names
    /// of those that the game offers to it. It can only be drawn if there is a canvas.
    ///
    /// # Errors
    ///
    /// As for [`Self::open`].
    ///
    /// # Panics
    ///
    /// If an answer of the game could not be given, as for [`Self::act`].
    pub fn open_menu(
        files: &Arc<Files>,
        menu: &Menu,
        functions: &[String],
        opening: &Opening,
        canvas: Option<Canvas>,
    ) -> Result<Self, String> {
        /// The defaults of `fSafeZoneXWide` and `fSafeZoneYWide`.
        const SAFE_EDGE: [Data; 2] = [Data::Number(64.0), Data::Number(36.0)];

        let mut movie = Self::begin(files, menu.movie, menu.scale, opening, canvas)?;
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

    /// Draws the movie as it is now, in front of one color. Gives red, green, blue and alpha of each pixel of the
    /// [`SCREEN`], or nothing if there is no canvas.
    pub fn picture(&mut self, background: Color) -> Option<Vec<u8>> {
        self.with_player(|player| {
            player.set_background_color(Some(background));
            player.render();
            <dyn Any>::downcast_ref::<Canvas>(player.renderer())?.capture_frame().map(|image| image.into_raw())
        })
    }

    /// Does one step of a script.
    pub fn step(&mut self, step: &Step) {
        match step {
            Step::Game(action) => self.act(action),
            Step::Answer(answers) => self.answer(answers),
            Step::Input(input) => self.handle(*input),
            Step::Frames(frames) => {
                for _ in 0..*frames {
                    clock::advance(FRAME);
                    self.advance(FRAME);
                }
            }
            Step::Look => {}
        }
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
