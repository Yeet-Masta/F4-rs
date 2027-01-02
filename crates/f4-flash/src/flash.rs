//! A movie that runs.

use std::{
    cell::RefCell,
    error::Error,
    fmt, mem,
    rc::Rc,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use ruffle_core::{
    FloatDuration, LoadBehavior, Player, PlayerBuilder, TickMode, TimerClock, backend::navigator::NullExecutor,
    swf::error::Error as SwfError, tag_utils::SwfMovieData,
};
use url::ParseError;

use crate::{
    draw::{Canvas, Drawn, Sheet},
    fonts::{Desktop, FoundFont, Imports, Style},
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
    /// The graphics card cannot draw it.
    #[error("the graphics card cannot draw movies")]
    Canvas(#[source] Box<dyn Error>),
}

/// A Flash movie that runs without a window, in a player of its own. It stays on its thread.
///
/// It gets no files by itself, but asks for them:
///
/// ```no_run
/// # use std::{error::Error, fs};
/// # use f4_flash::{Flash, Wanted};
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
///     movie.advance(1.0 / 30.0);
/// }
/// # }
/// ```
pub struct Flash {
    player: Arc<Mutex<Player>>,
    /// Goes on with what waits for an answer to a request.
    executor: NullExecutor,
    requests: Rc<RefCell<Vec<Request>>>,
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
    /// Its first frame comes with [`Self::advance`], once it has all files that it imports something from.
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
        Self::begin(path, contents, shared, None)
    }

    /// The same for a movie that one sees. Its [picture](Self::look) has this size in pixels.
    ///
    /// # Errors
    ///
    /// As for [`Self::open`], or if it cannot be drawn.
    pub fn open_on(
        canvas: &Canvas,
        size: [u32; 2],
        path: &str,
        contents: &[u8],
        shared: &Shared,
    ) -> Result<Self, OpenError> {
        let sheet = Sheet::new(canvas, size).map_err(OpenError::Canvas)?;
        Self::begin(path, contents, shared, Some((sheet, size)))
    }

    fn begin(
        path: &str,
        contents: &[u8],
        shared: &Shared,
        sheet: Option<(Sheet, [u32; 2])>,
    ) -> Result<Self, OpenError> {
        let contents = with_scaleform(contents)?;
        let address = address(path)?;
        let movie = SwfMovieData::from_data(&contents, address.to_string(), None, None)?;

        let imports = Rc::new(Imports::new(address, &contents, Rc::clone(&shared.fonts))?);

        let executor = NullExecutor::new();
        let requests = Rc::default();
        let mut builder = PlayerBuilder::new();
        if let Some((sheet, [width, height])) = sheet {
            builder = builder.with_renderer(sheet).with_viewport_dimensions(width, height, 1.0);
        }
        let player = builder
            .with_navigator(Asking::new(Rc::clone(&imports), Rc::clone(&requests), executor.spawner()))
            .with_ui(Desktop::new(Rc::clone(&imports)))
            .with_external_interface(Box::new(Program::new(Rc::clone(&shared.words))))
            .with_timer_clock(TimerClock::Ticks)
            .with_tick_mode(TickMode::Scheduling)
            .with_load_behavior(LoadBehavior::Blocking)
            .with_autoplay(true)
            .with_movie(movie)
            .build();
        // What the movie leaves free shows the world behind it.
        lock(&player).set_window_mode("transparent");
        let mut flash = Self { player, executor, requests, imports };
        flash.executor.run();
        Ok(flash)
    }

    /// Lets so many seconds pass. Frames run when they are due, and answers to requests arrive.
    pub fn advance(&mut self, seconds: f32) {
        // Ruffle leaves out frames if the computer is slow, but never the only one of a step. With two steps, none is
        // left out at 30 frames of the game for movies with 60.
        const STEPS: u32 = 2;

        self.executor.run();
        let step = FloatDuration::from_secs(f64::from(seconds) / f64::from(STEPS));
        for _ in 0..STEPS {
            lock(&self.player).tick(step);
        }
        // Many things of the menus arrange themselves only when they are told that they will be drawn. If one sees the movie,
        // this also takes down what it shows.
        lock(&self.player).render();
        self.executor.run();
    }

    /// What it looks like now, if it was opened [for that](Self::open_on).
    ///
    /// This draws only what has changed since the last time. So whoever does not show the movie need not ask.
    pub fn look(&mut self) -> Option<Drawn> {
        Sheet::of(lock(&self.player).renderer_mut()).map(Sheet::look)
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
}

/// Only one thread has the player. If it panicked while it had it, the next call may still work.
fn lock(player: &Mutex<Player>) -> MutexGuard<'_, Player> {
    player.lock().unwrap_or_else(PoisonError::into_inner)
}
