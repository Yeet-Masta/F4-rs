//! Runs a movie in both players at once, and tells where they differ.

use std::{
    ffi::{CStr, CString, c_char, c_void},
    process,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

use f4_oracle::{
    game::{self, Game},
    player::{Call, Data, Input, Message},
    scaleform::{self, Files, Menu, Scaleform},
};

use crate::{
    Movie,
    compare::{self, Difference},
};

/// Time from one frame of the game to the next.
const FRAME: f32 = 1.0 / 30.0;

/// A movie in the game's own player and in Ruffle.
pub struct Both<'a> {
    /// In the game's own player.
    pub game: scaleform::Movie<'a>,
    /// In Ruffle.
    pub ruffle: Movie,
}

/// Starts the game's own player, and gives it what it needs to be compared with another.
pub fn with_scaleform<R>(files: &Arc<Files>, action: impl FnOnce(&mut Scaleform) -> R) -> R {
    let mut game = game::game();
    let_time_pass(&mut game);
    let_write_numbers(&mut game);
    game.with_scaleform(Arc::clone(files), action)
}

/// Microseconds since the first movie was opened. It goes on with the movies, so that `getTimer` gives the same in both
/// players, and as much as in a game that runs.
static CLOCK: AtomicU64 = AtomicU64::new(0);

fn let_time_pass(game: &mut Game) {
    /// `Scaleform::Timer::GetTicks`
    const TICKS: usize = 0x1_4212_2970;

    extern "win64" fn ticks() -> u64 {
        CLOCK.load(Ordering::Relaxed)
    }

    // SAFETY: the signature of the function.
    unsafe { game.replace(TICKS, ticks as *const c_void) };
}

/// Lets the game's player write numbers as text, which HUDFramework needs. It does this with a function of Windows' C
/// library that `f4_oracle` does not have yet.
fn let_write_numbers(game: &mut Game) {
    /// `Scaleform::SFsprintf`
    const PRINT: usize = 0x1_420c_d730;

    /// # Safety
    ///
    /// Only for the game, which gives room for a text and a format that ends with a zero byte.
    unsafe extern "win64" fn print(to: *mut u8, room: usize, format: *const c_char, number: i32) -> usize {
        // SAFETY: the caller vouches for the format.
        let format = unsafe { CStr::from_ptr(format) };
        if format != c"%d" {
            eprintln!("the game writes more than numbers: {format:?}");
            process::abort();
        }
        let text = CString::new(number.to_string()).expect("numbers have no zero byte");
        let bytes = text.as_bytes_with_nul();
        assert!(bytes.len() <= room, "the game gives room for a number");
        // SAFETY: just checked that there is room.
        unsafe { to.copy_from_nonoverlapping(bytes.as_ptr(), bytes.len()) };
        bytes.len() - 1
    }

    // SAFETY: the signature of the function, as far as it is used with a number.
    unsafe { game.replace(PRINT, print as *const c_void) };
}

impl<'a> Both<'a> {
    /// Opens a menu as the game does.
    ///
    /// # Errors
    ///
    /// If either player cannot open it: what the game's has to say, and then what Ruffle has.
    pub fn open_menu(scaleform: &'a mut Scaleform, files: &Arc<Files>, menu: &Menu) -> Result<Self, String> {
        let functions = scaleform.functions(menu);
        let game = scaleform.open_menu(menu).map_err(|error| format!("the game: {:?}", error.messages))?;
        let ruffle = Movie::open_menu(files, menu, functions).map_err(|error| format!("Ruffle: {error}"))?;
        Ok(Self { game, ruffle })
    }

    /// Opens any movie.
    ///
    /// # Errors
    ///
    /// As for [`Self::open_menu`].
    pub fn open(scaleform: &'a mut Scaleform, files: &Arc<Files>, path: &str) -> Result<Self, String> {
        let game = scaleform.open(path).map_err(|error| format!("the game: {:?}", error.messages))?;
        let ruffle = Movie::open(files, path).map_err(|error| format!("Ruffle: {error}"))?;
        Ok(Self { game, ruffle })
    }

    /// Lets so many frames of the game pass.
    pub fn run(&mut self, frames: u32) {
        for _ in 0..frames {
            CLOCK.fetch_add((f64::from(FRAME) * 1e6) as u64, Ordering::Relaxed);
            self.game.advance(FRAME);
            self.ruffle.advance(FRAME);
        }
    }

    /// Somebody does something, and a frame passes.
    pub fn act(&mut self, input: Input) {
        self.game.handle(input);
        self.ruffle.handle(input);
        self.run(1);
    }

    /// The game calls a function of the movie. Gives both results.
    pub fn call(&mut self, path: &str, arguments: &[Data]) -> [Option<Data>; 2] {
        [self.game.call(path, arguments), self.ruffle.call(path, arguments)]
    }

    /// The game sets a variable of the movie.
    pub fn set(&mut self, path: &str, data: &Data) -> [bool; 2] {
        [self.game.set_variable(path, data), self.ruffle.set_variable(path, data)]
    }

    /// The same variable in both.
    pub fn variable(&mut self, path: &str) -> [Option<Data>; 2] {
        [self.game.variable(path), self.ruffle.variable(path)]
    }

    /// How many things the game's player shows, and where Ruffle shows something else.
    ///
    /// # Panics
    ///
    /// If the game's player shows nothing at all.
    pub fn shown(&mut self) -> (usize, Vec<Difference>) {
        let game = self.game.shown().expect("a movie has a stage");
        (game.count(), compare::shown(&game, &self.ruffle.shown()))
    }

    /// The calls to the game since this was last asked, in both players.
    pub fn take_calls(&mut self) -> [Vec<Call>; 2] {
        [self.game.take_calls(), self.ruffle.take_calls()]
    }

    /// What was written down since this was last asked, in both players.
    pub fn take_messages(&mut self) -> [Vec<Message>; 2] {
        [self.game.take_messages(), self.ruffle.take_messages()]
    }

    /// The files that were asked for since this was last asked, in both players, without the fonts: the game's player has
    /// them from its start.
    pub fn take_files(&mut self) -> [Vec<String>; 2] {
        [self.game.take_requests(), self.ruffle.take_requests()].map(|requests| {
            let paths = requests.into_iter().map(|request| request.path.replace('/', "\\"));
            paths.filter(|path| !path.contains("fonts_")).collect()
        })
    }
}
