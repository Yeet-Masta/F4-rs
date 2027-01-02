//! A movie that runs.

use std::{
    cell::RefCell,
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
    requests::{Asking, Request, address},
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
        let contents = with_scaleform(contents)?;
        let address = address(path)?;
        let movie = SwfMovieData::from_data(&contents, address.to_string(), None, None)?;

        let executor = NullExecutor::new();
        let requests = Rc::default();
        let player = PlayerBuilder::new()
            .with_navigator(Asking::new(address, Rc::clone(&requests), executor.spawner()))
            .with_external_interface(Box::new(Program::default()))
            .with_timer_clock(TimerClock::Ticks)
            .with_tick_mode(TickMode::Scheduling)
            .with_load_behavior(LoadBehavior::Blocking)
            .with_autoplay(true)
            .with_movie(movie)
            .build();
        let mut flash = Self { player, executor, requests };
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
            self.executor.run();
        }
        // Many things of the menus arrange themselves only when they are told that they will be drawn.
        lock(&self.player).render_no_draw();
    }

    /// The frame that its timeline is at, from 1. Nothing if the first has not run yet.
    pub fn frame(&self) -> Option<u16> {
        lock(&self.player).current_frame().filter(|frame| *frame > 0)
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
