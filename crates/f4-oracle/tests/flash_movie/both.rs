//! Runs a menu in both players at once, and tells where they differ.

use std::{
    ffi::c_void,
    io::Write,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

use f4_flash::{Flash, Message, Wanted};
use f4_oracle::{
    game::{self, Game},
    player::{self, Action, Call, Data, Input, Opening, Picture, Shown, Step},
    scaleform::{self, FRAME, Files, Menu, Scaleform},
};
use f4_ui::{Movie, movie::Nobody, translate::Translations};
use flate2::{Compression, Crc, write::ZlibEncoder};

use crate::{
    compare::{self, Difference},
    talk::Talk,
};

/// Whether our player has the game's fonts and translations. `2-flash-files` brings them. Until then texts have no width,
/// texts that begin with `$` stay, and differences that come from this are left out.
pub const HAS_FONTS: bool = option_env!("F4_SCRATCH").is_some();

/// The movies of the game and the one of an add-on that is among its menus.
pub const ARCHIVES: [&str; 2] = ["Fallout4 - Interface.ba2", "DLCRobot - Main.ba2"];

/// A menu in the game's own player and in ours.
pub struct Both<'a> {
    pub theirs: scaleform::Movie<'a>,
    pub ours: Talk<Flash>,
    files: Arc<Files>,
    pictures: Vec<Picture>,
    words: Translations,
    /// What the game's player has called and nobody has looked at yet.
    calls: Vec<Call>,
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
pub fn set_clock(game: &mut Game) {
    /// `Scaleform::Timer::GetTicks`
    const TICKS: usize = 0x1_4212_2970;

    // SAFETY: the signature of the function.
    unsafe { game.replace(TICKS, ticks as *const c_void) };
}

/// Starts the game's own player with a clock.
pub fn with_scaleform<R>(files: &Arc<Files>, action: impl FnOnce(&mut Scaleform) -> R) -> R {
    let mut game = game::game();
    set_clock(&mut game);
    game.with_scaleform(Arc::clone(files), action)
}

/// Opens a movie in our player, and waits for its first frame.
pub fn open(files: &Files, path: &str) -> Flash {
    /// Movies that are imported can import others.
    const MOST_ATTEMPTS: u32 = 10;

    let contents = files.read(path).unwrap_or_else(|| panic!("{path} is not there"));
    let mut movie = Flash::open(path, &contents).unwrap();
    for _ in 0..MOST_ATTEMPTS {
        movie.advance(0.0, &mut Nobody);
        if movie.frame().is_some() {
            return movie;
        }
        give_files(files, &[], &mut movie);
    }
    panic!("{path} does not begin")
}

/// Gives a movie the files and pictures that it asks for. Gives whether there were any.
fn give_files(files: &Files, pictures: &[Picture], movie: &mut Flash) -> bool {
    let requests = movie.take_requests();
    let is_asked = !requests.is_empty();
    for request in requests {
        let contents = match request.wanted() {
            Wanted::File(path) => files.read(path),
            Wanted::Picture(name) => {
                pictures.iter().find(|picture| picture.name == *name).map(|picture| blank(picture.size))
            }
        };
        request.answer(contents);
    }
    is_asked
}

/// A black picture, as a `.png`.
fn blank([width, height]: [u32; 2]) -> Vec<u8> {
    /// Eight bits for a shade of gray, without anything special.
    const GRAY: [u8; 5] = [8, 0, 0, 0, 0];

    // Each line begins with the number of its filter.
    let pixels = vec![0; (width as usize + 1) * height as usize];
    let mut packed = ZlibEncoder::new(Vec::new(), Compression::fast());
    packed.write_all(&pixels).unwrap();
    let size = [width.to_be_bytes(), height.to_be_bytes()].concat();
    let mut file = b"\x89PNG\r\n\x1a\n".to_vec();
    for (kind, content) in
        [(b"IHDR", [&size[..], &GRAY].concat()), (b"IDAT", packed.finish().unwrap()), (b"IEND", Vec::new())]
    {
        let named = [&kind[..], &content].concat();
        let mut sum = Crc::new();
        sum.update(&named);
        file.extend((content.len() as u32).to_be_bytes());
        file.extend(named);
        file.extend(sum.sum().to_be_bytes());
    }
    file
}

impl<'a> Both<'a> {
    /// Opens a menu as the game does, or gives nothing if the game cannot open it.
    pub fn open(scaleform: &'a mut Scaleform, files: &Arc<Files>, menu: &Menu, opening: &Opening) -> Option<Self> {
        let functions = scaleform.functions(menu).to_vec();
        let mut theirs = scaleform.open_menu_with(menu, opening).ok()?;
        let calls = theirs.take_calls();
        let mut words = Translations::default();
        words.add(&files.read(&f4_ui::translate::path("en")).unwrap());
        let ours = Talk::open(open(files, menu.movie), menu, &functions, opening, &calls);
        let mut both =
            Self { theirs, ours, files: Arc::clone(files), pictures: opening.pictures.clone(), words, calls };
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
        while give_files(&self.files, &self.pictures, &mut self.ours.movie) {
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
        let mut ours = self.ours.shown();
        if !HAS_FONTS {
            translate(&mut ours, &self.words);
        }
        [self.theirs.shown().expect("a movie has a stage"), ours]
    }

    /// Fails if the players show, call or complain about something else since this was last asked. Gives how many things
    /// are shown.
    pub fn check(&mut self, place: &str) -> usize {
        let [theirs, ours] = self.shown();
        let differences = compare::shown(&theirs, &ours);
        if std::env::var_os("ALL").is_some() {
            for d in &differences {
                println!("DIFF {d}");
            }
        }
        let surprises: Vec<_> = differences.iter().filter(|difference| !is_known(difference)).collect();
        let lines: Vec<_> = surprises.iter().map(ToString::to_string).collect();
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

/// Whether the reason for a difference is known.
fn is_known(difference: &Difference) -> bool {
    difference.reason().is_some() || (!HAS_FONTS && matches!(difference.what, "x" | "y" | "scaleX" | "scaleY"))
}

fn translate(shown: &mut Shown, words: &Translations) {
    if let Some(text) = &mut shown.text {
        *text = words.translate(text).into_owned();
    }
    shown.children.iter_mut().for_each(|child| translate(child, words));
}
