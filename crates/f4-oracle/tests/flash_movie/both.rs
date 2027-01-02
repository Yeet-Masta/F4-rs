//! Runs a menu in both players at once, and tells where they differ.

use std::{
    ffi::c_void,
    rc::Rc,
    sync::atomic::{AtomicU64, Ordering},
};

use f4_flash::{Flash, Message, Picture, Pictures, Shared};
use f4_oracle::{
    data,
    game::{self, Game},
    player::{self, Action, Call, Data, Input, Opening, Shown, Step},
    scaleform::{self, FRAME, Files, Menu, Scaleform},
};
use f4_platform::files;
use f4_ui::{Movie, movie::Nobody};

use crate::{compare, talk::Talk};

/// The movies of the game and the one of an add-on that is among its menus.
const ARCHIVES: [&str; 2] = ["Fallout4 - Interface.ba2", "DLCRobot - Main.ba2"];

/// A menu in the game's own player and in ours.
pub struct Both<'a> {
    pub theirs: scaleform::Movie<'a>,
    pub ours: Talk<Flash>,
    files: &'a OurFiles,
    pictures: Pictures,
    /// What the game's player has called and nobody has looked at yet.
    calls: Vec<Call>,
}

/// What our player gets from the game: files, fonts and translations.
pub struct OurFiles {
    files: files::Files,
    shared: Shared,
}

/// Microseconds of the game's clock. It goes on with the frames of a movie, as ours does.
static PASSED: AtomicU64 = AtomicU64::new(0);

extern "win64" fn ticks() -> u64 {
    PASSED.load(Ordering::Relaxed)
}

/// Lets so many seconds pass on the game's clock.
pub fn pass(seconds: f32) {
    PASSED.fetch_add((f64::from(seconds) * 1e6) as u64, Ordering::Relaxed);
}

/// Lets the game's clock go by [`pass`].
fn set_clock(game: &mut Game) {
    /// `Scaleform::Timer::GetTicks`
    const TICKS: usize = 0x1_4212_2970;

    // SAFETY: the signature of the function.
    unsafe { game.replace(TICKS, ticks as *const c_void) };
}

/// Starts the game's own player with a clock, and reads the same files for ours.
pub fn with_scaleform<R>(action: impl FnOnce(&mut Scaleform, &OurFiles) -> R) -> R {
    let ours = OurFiles::open();
    let mut game = game::game();
    set_clock(&mut game);
    game.with_scaleform(Files::open(&ARCHIVES), |scaleform| action(scaleform, &ours))
}

impl OurFiles {
    /// The same archives as the game's player has.
    fn open() -> Self {
        let mut files = files::Files::new(data::folder());
        ARCHIVES.iter().for_each(|archive| files.add_archive(archive).unwrap());
        let (shared, problems) = Shared::read(&files, "en", &[]);
        assert!(problems.is_empty(), "{problems:?}");
        Self { files, shared }
    }

    /// Opens a movie in our player, and waits for its first frame.
    pub fn open_movie(&self, path: &str) -> Flash {
        /// Movies that are imported can import others.
        const MOST_ATTEMPTS: u32 = 10;

        let mut movie = Flash::open_with(path, &self.files.read(path).unwrap(), &self.shared).unwrap();
        for _ in 0..MOST_ATTEMPTS {
            movie.advance(0.0, &mut Nobody);
            if movie.frame().is_some() {
                return movie;
            }
            self.answer(&mut movie, &Pictures::default());
        }
        panic!("{path} does not begin")
    }

    /// Gives a movie the files and pictures that it asks for. Gives whether there were any.
    fn answer(&self, movie: &mut Flash, pictures: &Pictures) -> bool {
        let requests = movie.take_requests();
        let is_asked = !requests.is_empty();
        requests.into_iter().for_each(|request| request.answer_from(&self.files, pictures));
        is_asked
    }
}

impl<'a> Both<'a> {
    /// Opens a menu as the game does, or gives nothing if the game cannot open it.
    pub fn open(scaleform: &'a mut Scaleform, files: &'a OurFiles, menu: &Menu, opening: &Opening) -> Option<Self> {
        let functions = scaleform.functions(menu).to_vec();
        let mut theirs = scaleform.open_menu_with(menu, opening).ok()?;
        let calls = theirs.take_calls();
        let mut pictures = Pictures::default();
        for player::Picture { name, size } in &opening.pictures {
            let pixels = vec![0; size[0] as usize * size[1] as usize * 4];
            pictures.lend(name, &Rc::new(Picture::new(*size, pixels).unwrap()));
        }
        let ours = Talk::open(files.open_movie(menu.movie), menu, &functions, opening, &calls);
        let mut both = Self { theirs, ours, files, pictures, calls };
        both.settle();
        Some(both)
    }

    /// Takes the calls of the game's player. Ours has to know by then which variables objects can have.
    fn listen(&mut self) {
        let calls = self.theirs.take_calls();
        self.ours.learn(&calls);
        self.calls.extend(calls);
    }

    /// Lets so many frames of the game pass.
    pub fn run(&mut self, frames: u32) {
        for _ in 0..frames {
            pass(FRAME);
            self.theirs.advance(FRAME);
            self.listen();
            self.ours.advance(FRAME);
            self.settle();
        }
    }

    /// Gives our player the files that it waits for. The game's reads them at once, also in the middle of a frame.
    fn settle(&mut self) {
        while self.files.answer(&mut self.ours.movie, &self.pictures) {
            self.ours.advance(0.0);
        }
    }

    /// Does one step of a conversation. Looking is up to the test.
    pub fn step(&mut self, step: &Step) {
        match step {
            Step::Game(action) => self.act(action),
            Step::Answer(answers) => {
                self.theirs.answer(answers);
                self.ours.answer(answers);
            }
            Step::Input(input) => self.handle(*input),
            Step::Frames(frames) => self.run(*frames),
            Step::Look => {}
        }
    }

    fn act(&mut self, action: &Action) {
        self.theirs.act(action);
        self.listen();
        self.ours.act(action);
        self.settle();
    }

    /// Somebody does something.
    pub fn handle(&mut self, input: Input) {
        self.theirs.handle(input);
        self.ours.handle(input);
        self.settle();
    }

    /// The same variable in the game's player and in ours.
    pub fn variable(&mut self, path: &str) -> [Data; 2] {
        [self.theirs.variable(path).unwrap_or_default(), self.ours.variable(path)]
    }

    pub fn set_variable(&mut self, path: &str, data: &Data) {
        assert!(self.theirs.set_variable(path, data), "{path}");
        self.ours.set_variable(path, data);
    }

    /// What the game's player shows, and what ours shows.
    pub fn shown(&mut self) -> [Shown; 2] {
        [self.theirs.shown().expect("a movie has a stage"), self.ours.shown()]
    }

    /// Fails if the players show, call or complain about something else since this was last asked. Gives how many things
    /// are shown.
    pub fn check(&mut self, place: &str) -> usize {
        let [theirs, ours] = self.shown();
        let differences = compare::shown(&theirs, &ours);
        let surprises = differences.iter().filter(|difference| difference.reason().is_none());
        let lines: Vec<_> = surprises.map(ToString::to_string).collect();
        assert!(lines.is_empty(), "{place}:\n{}", lines.join("\n"));
        self.check_calls(place);

        // The game's player has no texts for its errors.
        let is_error = |message: &&player::Message| matches!(message, player::Message::Error(_));
        let their_errors = self.theirs.take_messages().iter().filter(is_error).count();
        let mut our_errors = self.ours.movie.take_messages();
        our_errors.retain(|message| matches!(message, Message::Error(_)));
        assert_eq!(our_errors.len(), their_errors, "{place}: {our_errors:?}");
        theirs.count()
    }

    /// What the game's player has called since this was last asked.
    pub fn take_their_calls(&mut self) -> Vec<Call> {
        std::mem::take(&mut self.calls)
    }

    /// The same as [`Self::check`] for calls alone. Gives how many there were.
    pub fn check_calls(&mut self, place: &str) -> usize {
        self.listen();
        let theirs = self.take_their_calls();
        let ours = self.ours.take_calls();
        let [only_theirs, only_ours] = compare::calls(&theirs, &ours);
        assert!(only_theirs.is_empty() && only_ours.is_empty(), "{place}: {only_theirs:?} {only_ours:?}");
        theirs.len()
    }
}
