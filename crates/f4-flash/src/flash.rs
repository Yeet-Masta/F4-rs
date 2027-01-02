//! A movie that runs.

use std::{
    cell::RefCell,
    fmt, mem,
    rc::Rc,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use f4_ui::{
    Calls, Movie, Object, Value,
    movie::{
        Input,
        screen::{Fit, Rect, Stage, View},
    },
};
use ruffle_core::{
    Color, FloatDuration, LoadBehavior, Player, PlayerBuilder, StageScaleMode, TickMode, TimerClock,
    backend::navigator::NullExecutor, host::HostSlot, swf::error::Error as SwfError, tag_utils::SwfMovieData,
};
use url::ParseError;

use crate::{
    clock::Clock,
    errors::{Heard, Message},
    fonts::{Desktop, FoundFont, Imports, Style},
    input::Hands,
    objects::{Answering, Inside, Objects},
    requests::{Asking, Request, Shared, address},
    scaleform::{Program, with_scaleform},
};

/// Why a movie cannot be opened.
#[derive(Debug, thiserror::Error)]
pub enum OpenError {
    /// It has a path that no file can have.
    #[error("the movie has a path that is none")]
    Path(#[from] ParseError),
    /// The file is no movie, or a broken one.
    #[error("this is not a movie that can be read")]
    Contents(#[from] SwfError),
}

/// A Flash movie that runs without a window, in a player of its own. It stays on its thread.
///
/// The game works with it through [`Movie`] and [`Stage`]. What a movie calls while the game sets or reads a value has
/// nobody to answer it, and becomes a [`Message::Error`].
///
/// It gets no files by itself, but asks for them:
///
/// ```no_run
/// # use std::{error::Error, fs};
/// # use f4_flash::{Flash, Wanted};
/// # use f4_ui::{Movie, movie::Nobody};
/// # fn main() -> Result<(), Box<dyn Error>> {
/// let path = "Interface/HUDMenu.swf";
/// let mut movie = Flash::open(path, &fs::read(path)?)?;
/// loop {
///     for request in movie.take_requests() {
///         let contents = match request.wanted() {
///             Wanted::File(path) => fs::read(path).ok(),
///             Wanted::Picture(_) => None,
///         };
///         request.answer(contents);
///     }
///     movie.advance(1.0 / 30.0, &mut Nobody);
/// }
/// # }
/// ```
pub struct Flash {
    player: Arc<Mutex<Player>>,
    /// Goes on with what waits for an answer to a request.
    executor: NullExecutor,
    requests: Rc<RefCell<Vec<Request>>>,
    objects: Rc<RefCell<Objects>>,
    /// Where the player looks for the game.
    game: HostSlot,
    heard: Heard,
    clock: Clock,
    hands: Hands,
    fit: Fit,
    /// How far below the upper edge of the screen it begins.
    top: u32,
    /// Its width and height on the screen.
    size: [u32; 2],
    /// The color of its background, without what [`Stage::set_background_alpha`] does to it.
    background: Color,
    imports: Rc<Imports>,
}

impl fmt::Debug for Flash {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("Flash").field("frame", &self.frame()).finish_non_exhaustive()
    }
}

impl Flash {
    /// Opens a movie. The files that it asks for are beside its `path`, such as `Interface/HUDMenu.swf`.
    ///
    /// Its first frame comes with [`Movie::advance`], also if no time passes, once it has all files that it imports
    /// something from. [`Self::frame`] says whether it is there.
    ///
    /// # Errors
    ///
    /// If this is not a movie, or its path cannot be one.
    pub fn open(path: &str, contents: &[u8]) -> Result<Self, OpenError> {
        Self::open_with(path, contents, &Shared::default())
    }

    /// The same, with fonts and texts.
    ///
    /// # Errors
    ///
    /// As for [`Self::open`].
    pub fn open_with(path: &str, contents: &[u8], shared: &Shared) -> Result<Self, OpenError> {
        /// Until somebody says where the movie is shown.
        const SCREEN: [u32; 2] = [1280, 720];

        let contents = with_scaleform(contents)?;
        let address = address(path)?;
        let movie = SwfMovieData::from_data(&contents, address.to_string(), None, None)?;

        let imports = Rc::new(Imports::new(address, &contents, Rc::clone(&shared.fonts))?);

        let executor = NullExecutor::new();
        let requests = Rc::default();
        let (heard, clock) = (Heard::default(), Clock::default());
        let player = PlayerBuilder::new()
            .with_navigator(Asking::new(Rc::clone(&imports), Rc::clone(&requests), executor.spawner()))
            .with_ui(Desktop::new(Rc::clone(&imports)))
            .with_external_interface(Box::new(Program::new(Rc::clone(&shared.words))))
            .with_log(heard.clone())
            .with_locale(clock.clone())
            .with_viewport_dimensions(SCREEN[0], SCREEN[1], 1.0)
            .with_timer_clock(TimerClock::Ticks)
            .with_tick_mode(TickMode::Scheduling)
            .with_load_behavior(LoadBehavior::Blocking)
            .with_autoplay(true)
            .with_movie(movie)
            .build();
        let game = lock(&player).host_slot();
        let background = lock(&player).background_color().unwrap_or(Color::WHITE);
        let mut flash = Self {
            player,
            executor,
            requests,
            objects: Rc::default(),
            game,
            heard,
            clock,
            hands: Hands::default(),
            fit: Fit::ShowAll,
            top: 0,
            size: SCREEN,
            background,
            imports,
        };
        flash.executor.run();
        Ok(flash)
    }

    /// Sets what scripts see as the time of the day, in UTC and since 1970. From then on it goes on with
    /// [`Movie::advance`]. Without this it is the time of the computer.
    pub fn set_date(&mut self, time: Duration) {
        self.clock.set(time);
    }

    /// The frame that its timeline is at, from 1. Nothing if the first has not run yet.
    pub fn frame(&self) -> Option<u16> {
        lock(&self.player).current_frame().filter(|frame| *frame > 0)
    }

    /// The font that texts of this movie get which ask for a name in a style, if there is one.
    pub fn font(&self, name: &str, style: Style) -> Option<FoundFont> {
        self.imports.font(name, style).map(|(_, font)| font)
    }

    /// What the movie has asked for since this was last called.
    pub fn take_requests(&mut self) -> Vec<Request> {
        mem::take(&mut *self.requests.borrow_mut())
    }

    /// What the movie has said since this was last called: errors of its scripts above all. Only the newest are kept.
    pub fn take_messages(&mut self) -> Vec<Message> {
        self.heard.take()
    }

    /// Does something with the movie, while `game` answers what it calls.
    ///
    /// [`Movie::set_member`] and [`Movie::member`] need this if they make a script call the game, as `ButtonText` of a
    /// button does. Alone they have nobody to answer, and then the call becomes a [`Message::Error`].
    pub fn answering<R>(&mut self, game: &mut dyn Calls, action: impl FnOnce(&mut Self) -> R) -> R {
        let (slot, objects) = (self.game.clone(), Rc::clone(&self.objects));
        slot.lend(&mut Answering { game, objects: &objects }, || action(self))
    }

    /// Lets time pass. Frames run when they are due, and answers to requests arrive.
    fn run(&mut self, seconds: f32) {
        // Ruffle leaves out frames if the computer is slow, but never the only one of a step. With two steps, none is
        // left out at 30 frames of the game for movies with 60.
        const STEPS: u32 = 2;

        self.executor.run();
        if self.frame().is_none() {
            // The first frame does not wait for its time, but for files.
            lock(&self.player).run_frame();
            self.executor.run();
            if self.frame().is_none() {
                return;
            }
        }
        let step = FloatDuration::from_secs(f64::from(seconds) / f64::from(STEPS));
        for _ in 0..STEPS {
            lock(&self.player).tick(step);
            self.executor.run();
        }
        // Many things of the menus arrange themselves only when they are told that they will be drawn.
        lock(&self.player).render_no_draw();
        self.executor.run();
    }

    /// Does something with the objects of the movie.
    fn inside<R>(&self, action: impl FnOnce(&mut Inside<'_, '_>) -> R) -> R {
        lock(&self.player).mutate_with_update_context(|context| action(&mut Inside { context, objects: &self.objects }))
    }
}

impl Movie for Flash {
    fn variable(&mut self, path: &str) -> Value {
        self.inside(|movie| movie.variable(path))
    }

    fn member(&mut self, object: &Object, name: &str) -> Value {
        self.inside(|movie| movie.member(object, name))
    }

    fn set_member(&mut self, object: &Object, name: &str, value: Value) {
        self.inside(|movie| movie.set_member(object, name, value));
    }

    fn create_object(&mut self, class: Option<&str>) -> Value {
        self.inside(|movie| movie.create_object(class))
    }

    fn construct(&mut self, class: &str, arguments: &[Value]) -> Value {
        self.inside(|movie| movie.construct(class, arguments))
    }

    fn create_array(&mut self, values: &[Value]) -> Value {
        self.inside(|movie| movie.create_array(values))
    }

    fn create_function(&mut self, name: &str) -> Value {
        self.inside(|movie| movie.create_function(name))
    }

    fn elements(&mut self, array: &Object) -> Vec<Value> {
        self.inside(|movie| movie.elements(array))
    }

    fn invoke(&mut self, object: &Object, function: &str, arguments: &[Value], game: &mut dyn Calls) -> Value {
        let result = self.inside(|movie| movie.invoke(object, function, arguments, game));
        // What the function has asked for becomes a request now, and not with the next frame.
        self.answering(game, |movie| movie.executor.run());
        result
    }

    fn input(&mut self, input: Input, game: &mut dyn Calls) {
        self.answering(game, |movie| {
            for event in movie.hands.events(input, movie.top) {
                lock(&movie.player).handle_event(event);
            }
            movie.executor.run();
        });
    }

    fn advance(&mut self, seconds: f32, game: &mut dyn Calls) {
        self.objects.borrow_mut().let_go();
        self.clock.advance(seconds);
        self.answering(game, |movie| movie.run(seconds));
    }

    fn resize(&mut self, size: [u32; 2]) {
        self.size = size;
        self.inside(|movie| movie.resize(size));
    }
}

impl Stage for Flash {
    fn set_fit(&mut self, fit: Fit) {
        self.fit = fit;
        lock(&self.player).set_scale_mode(match fit {
            Fit::AsMade => StageScaleMode::NoScale,
            Fit::ShowAll => StageScaleMode::ShowAll,
            Fit::Stretch => StageScaleMode::ExactFit,
            Fit::Fill => StageScaleMode::NoBorder,
        });
    }

    fn set_background_alpha(&mut self, alpha: f32) {
        // Whoever draws wants colors that are multiplied already.
        let alpha = alpha.clamp(0.0, 1.0);
        let part = |color: u8| (f32::from(color) * alpha).round() as u8;
        let Color { r, g, b, .. } = self.background;
        let color = Color { r: part(r), g: part(g), b: part(b), a: part(u8::MAX) };
        lock(&self.player).set_background_color(Some(color));
    }

    fn set_view(&mut self, view: &View) {
        self.top = view.top;
        self.resize(view.size);
    }

    fn visible_frame(&mut self) -> Rect {
        let mut player = lock(&self.player);
        let movie = [player.movie_width(), player.movie_height()].map(|pixels| pixels as f32);
        let size = self.size.map(|pixels| pixels as f32);
        let scales = [size[0] / movie[0], size[1] / movie[1]];
        let [width, height] = match self.fit {
            Fit::AsMade => size,
            Fit::Stretch => movie,
            Fit::ShowAll => size.map(|pixels| pixels / scales[0].min(scales[1])),
            Fit::Fill => size.map(|pixels| pixels / scales[0].max(scales[1])),
        };
        // It is in the middle. Without a scale, it begins at a whole pixel.
        let corner = [(movie[0] - width) / 2.0, (movie[1] - height) / 2.0];
        let [left, top] = if self.fit == Fit::AsMade { corner.map(f32::trunc) } else { corner };
        Rect { left, top, right: left + width, bottom: top + height }
    }
}

/// Only one thread has the player. If it panicked while it had it, the next call may still work.
fn lock(player: &Mutex<Player>) -> MutexGuard<'_, Player> {
    player.lock().unwrap_or_else(PoisonError::into_inner)
}
