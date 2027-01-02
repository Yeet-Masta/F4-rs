//! Runs a movie in both players at once, and tells where they differ.

use std::{
    cell::Cell,
    ffi::{CStr, CString, c_char, c_void},
    sync::Arc,
};

use f4_oracle::{
    game::{self, Game},
    player::{Call, Data, Input, Message, Opening, Step},
    scaleform::{self, FRAME, Files, Menu, Scaleform},
};

use crate::{
    Movie, clock,
    compare::{self, Difference},
};

/// A movie in the game's own player and in Ruffle.
pub struct Both<'a> {
    /// In the game's own player.
    pub game: scaleform::Movie<'a>,
    /// In Ruffle.
    pub ruffle: Movie,
}

/// Starts the game's own player, and gives it what it needs to be compared with another.
pub fn with_scaleform<R>(files: &Arc<Files>, action: impl FnOnce(&mut Scaleform) -> R) -> R {
    /// Where the table of `BSScaleformFileOpener` has `OpenFileEx`.
    const OPENER: usize = 0x1_42eb_9728;

    let mut game = game::game();
    let_time_pass(&mut game);
    let opener = game.global::<OpenFile>(OPENER);
    game.with_scaleform(Arc::clone(files), |scaleform| {
        // SAFETY: the place has a function of this signature, which reads the files of tests until this closure ends. It
        // is put back by whoever has put it there. Only one thread at a time has the game.
        let theirs = unsafe { opener.replace(open_short_path) };
        THEIRS.set(Some(theirs));
        action(scaleform)
    })
}

/// `BSScaleformFileOpener::OpenFileEx`
type OpenFile = unsafe extern "win64" fn(*const c_void, *const c_char, *const c_void, i32, i32) -> *mut c_void;

thread_local! {
    /// What opens files for the game's player in tests.
    static THEIRS: Cell<Option<OpenFile>> = const { Cell::new(None) };
}

/// Opens a file after `.` and `..` are taken out of its path. Windows follows them in folders, and tests do not.
///
/// # Safety
///
/// Only for the game, which gives a path that ends with a zero byte.
unsafe extern "win64" fn open_short_path(
    opener: *const c_void,
    path: *const c_char,
    log: *const c_void,
    flags: i32,
    mode: i32,
) -> *mut c_void {
    let theirs = THEIRS.get().expect("it is set before the first file is opened");
    // SAFETY: the caller vouches for the path.
    let path = unsafe { CStr::from_ptr(path) }.to_string_lossy();
    let path = CString::new(short_path(&path)).expect("no zero byte was added");
    // SAFETY: the same as the game gives, but for the path, which ends with a zero byte too and is copied.
    unsafe { theirs(opener, path.as_ptr(), log, flags, mode) }
}

/// A path without `.` and `..`.
fn short_path(path: &str) -> String {
    let mut names = Vec::new();
    for name in path.split(['\\', '/']) {
        match name {
            "." => {}
            ".." => drop(names.pop()),
            _ => names.push(name),
        }
    }
    names.join("\\")
}

/// What `_ftime64` gives.
#[repr(C)]
struct Now {
    /// Since 1970.
    seconds: i64,
    milliseconds: u16,
    /// In minutes, west of London.
    zone: i16,
    is_summer: i16,
}

/// `TIME_ZONE_INFORMATION`, in which every zero stands for the time of London without a summer time.
type Zone = [u32; 43];

fn let_time_pass(game: &mut Game) {
    /// `Scaleform::Timer::GetTicks`
    const TICKS: usize = 0x1_4212_2970;
    /// Where the game has its pointers to these two functions of Windows. `Date` of scripts needs them, and tests of the
    /// game have neither.
    const NOW: usize = 0x1_42c1_7dd8;
    const ZONE: usize = 0x1_42c1_72b8;

    extern "win64" fn ticks() -> u64 {
        clock::passed()
    }

    unsafe extern "win64" fn now(place: *mut Now) {
        let now = clock::now();
        let now =
            Now { seconds: now.div_euclid(1000), milliseconds: now.rem_euclid(1000) as u16, zone: 0, is_summer: 0 };
        // SAFETY: the game gives a place for it.
        unsafe { place.write(now) };
    }

    unsafe extern "win64" fn zone(place: *mut Zone) -> u32 {
        // SAFETY: the game gives a place for it.
        unsafe { place.write([0; 43]) };
        0
    }

    // SAFETY: the signatures of the three functions.
    unsafe {
        game.replace(TICKS, ticks as *const c_void);
        game.global::<unsafe extern "win64" fn(*mut Now)>(NOW).write(now);
        game.global::<unsafe extern "win64" fn(*mut Zone) -> u32>(ZONE).write(zone);
    }
}

impl<'a> Both<'a> {
    /// Opens a menu as the game does.
    ///
    /// # Errors
    ///
    /// If either player cannot open it: what the game's has to say, and then what Ruffle has.
    pub fn open_menu(scaleform: &'a mut Scaleform, files: &Arc<Files>, menu: &Menu) -> Result<Self, String> {
        Self::open_menu_with(scaleform, files, menu, &Opening::default())
    }

    /// The same, with a game that answers what the movie calls in the meantime, with a gamepad, or with a script
    /// extender.
    ///
    /// # Errors
    ///
    /// As for [`Self::open_menu`].
    pub fn open_menu_with(
        scaleform: &'a mut Scaleform,
        files: &Arc<Files>,
        menu: &Menu,
        opening: &Opening,
    ) -> Result<Self, String> {
        clock::begin_movie();
        let functions = scaleform.functions(menu);
        let game =
            scaleform.open_menu_with(menu, opening).map_err(|error| format!("the game: {:?}", error.messages))?;
        let ruffle =
            Movie::open_menu(files, menu, functions, opening, None).map_err(|error| format!("Ruffle: {error}"))?;
        Ok(Self { game, ruffle })
    }

    /// Opens any movie.
    ///
    /// # Errors
    ///
    /// As for [`Self::open_menu`].
    pub fn open(scaleform: &'a mut Scaleform, files: &Arc<Files>, path: &str) -> Result<Self, String> {
        clock::begin_movie();
        let game = scaleform.open(path).map_err(|error| format!("the game: {:?}", error.messages))?;
        let ruffle = Movie::open(files, path).map_err(|error| format!("Ruffle: {error}"))?;
        Ok(Self { game, ruffle })
    }

    /// Lets so many frames of the game pass.
    pub fn run(&mut self, frames: u32) {
        self.run_frames_of(FRAME, frames);
    }

    /// The same with frames that are as long as a movie wants: the game's player calls a timer once in each at most, and
    /// Ruffle as often as it is due.
    pub fn run_frames_of(&mut self, seconds: f32, frames: u32) {
        for _ in 0..frames {
            clock::advance(seconds);
            self.game.advance(seconds);
            self.ruffle.advance(seconds);
        }
    }

    /// Does one step of a conversation. A [`Step::Look`] does nothing here, as looking is up to the test.
    pub fn step(&mut self, step: &Step) {
        match step {
            Step::Game(action) => self.game.act(action),
            Step::Answer(answers) => self.game.answer(answers),
            Step::Input(input) => self.game.handle(*input),
            // Both have one clock, which goes on with the frames.
            Step::Frames(frames) => return self.run(*frames),
            Step::Look => {}
        }
        self.ruffle.step(step);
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

    /// The same for files that were there. Ruffle also asks for what a movie wants no longer when its turn comes.
    pub fn take_found_files(&mut self) -> [Vec<String>; 2] {
        let [mut game, mut ruffle] = [self.game.take_requests(), self.ruffle.take_requests()];
        [&mut game, &mut ruffle].map(|requests| {
            requests.retain(|request| request.is_found && !request.path.contains("fonts_"));
            requests.iter().map(|request| request.path.replace('/', "\\")).collect()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ways_back_are_taken_out_of_paths() {
        for (path, short) in [
            (r"Interface\HUDMenu.swf", r"Interface\HUDMenu.swf"),
            (r"Interface\../MCM/Settings/a.ini", r"MCM\Settings\a.ini"),
            (r"Interface\.\DEF_CONF\a.xml", r"Interface\DEF_CONF\a.xml"),
        ] {
            assert_eq!(short_path(path), short);
        }
    }
}
