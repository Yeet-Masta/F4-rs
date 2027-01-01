//! A movie that runs.

use std::{
    ffi::{CString, c_char, c_void},
    mem::{self, offset_of},
    ptr::{self, NonNull},
    slice,
};

use super::{
    Lent, Menu, NotOpened, Request, Scale, Scaleform,
    functions::Functions,
    loader, method, stage,
    value::{Player, Value},
};
use crate::player::{Action, Answers, Call, Controls, Data, Input, Message, Opening, Seen, Shown, Step, Stick};

/// Width and height of the screen in pixels: as large as most menus are, so that places are the same in both.
pub const SCREEN: [u32; 2] = [1280, 720];

/// Seconds from one frame of the game to the next, which [`Movie::play`] lets pass.
pub const FRAME: f32 = 1.0 / 30.0;

/// The state of `Math.random`: eight numbers, what was carried over, and which of the eight is next.
type RandomState = [u32; 10];
const RANDOM_STATE: usize = 0x1_438a_0458;

/// A running movie. Only one runs at a time.
pub struct Movie<'a> {
    player: Player<'a>,
    /// Gives `Math.random` its state back at the end, so that each movie gets the same numbers.
    _random: Lent<RandomState>,
}

/// What Scaleform is told about the memory of a movie, `GFx::MemoryParams`.
#[repr(C)]
struct MemoryParameters {
    flags: u32,
    alignment: u64,
    granularity: u64,
    reserve: u64,
    threshold: u64,
    others: [u64; 3],
    heap_limit_factor: f32,
    unset: [u32; 6],
}

const _: () = assert!(size_of::<MemoryParameters>() == 0x60);

/// The numbers that the game uses for its menus.
const MEMORY: MemoryParameters = MemoryParameters {
    flags: 0,
    alignment: 0x10,
    granularity: 0x2000,
    reserve: 0x2000,
    threshold: u64::MAX,
    others: [0; 3],
    heap_limit_factor: 0.25,
    unset: [u32::MAX; 6],
};

/// The places of functions in the tables of the game's classes.
mod place {
    /// `MovieDef::CreateInstance`
    pub const CREATE: usize = 0xc0 / 8;
    /// `Movie::SetViewScaleMode`
    pub const SET_SCALE: usize = 0x70 / 8;
    /// `Movie::GetSafeRect`
    pub const SAFE_PART: usize = 0x98 / 8;
    /// `Movie::Advance`
    pub const ADVANCE: usize = 0xc0 / 8;
    /// `Movie::HandleEvent`
    pub const HANDLE: usize = 0x118 / 8;
}

/// A `MovieDef` that is used as long as this exists.
struct Definition<'a> {
    scaleform: &'a Scaleform<'a>,
    address: NonNull<c_void>,
}

impl<'a> Definition<'a> {
    fn read(scaleform: &'a Scaleform<'a>, path: &str) -> Option<Self> {
        /// Wait until all of it is read, and run its first frame. This is what the game asks for.
        const OPTIONS: u32 = 0x82;
        type Create = unsafe extern "win64" fn(*mut c_void, *const c_char, u32, u64) -> *mut c_void;

        let path = CString::new(path).expect("paths have no zero byte");
        // SAFETY: the signature of `Loader::CreateMovie`.
        let address = unsafe {
            scaleform.game.function::<Create>(0x1_4204_1120)(loader(scaleform.game), path.as_ptr(), OPTIONS, 0)
        };
        Some(Self { scaleform, address: NonNull::new(address)? })
    }

    /// Starts it, with the first frame done.
    fn start(&self) -> Option<NonNull<c_void>> {
        type Create = unsafe extern "win64" fn(
            *mut c_void,
            *const MemoryParameters,
            bool,
            *const c_void,
            *const c_void,
        ) -> *mut c_void;

        let address = self.address.as_ptr();
        // SAFETY: the signature of `MovieDef::CreateInstance`. The two last may be missing.
        NonNull::new(unsafe {
            method::<Create>(address, place::CREATE)(address, &MEMORY, true, ptr::null(), ptr::null())
        })
    }
}

impl Drop for Definition<'_> {
    fn drop(&mut self) {
        // SAFETY: the signature of `Resource::Release`. Movies that run count as users of their own.
        unsafe {
            self.scaleform.game.function::<unsafe extern "win64" fn(*mut c_void)>(0x1_4212_8e20)(self.address.as_ptr());
        }
    }
}

impl<'a> Movie<'a> {
    pub(super) fn open(scaleform: &'a mut Scaleform, path: &str, scale: Scale) -> Result<Self, NotOpened> {
        let mut movie = Self::create(scaleform, path)?;
        movie.begin(scale);
        Ok(movie)
    }

    /// Makes a movie that has its first frame, and nothing of the game yet.
    fn create(scaleform: &'a mut Scaleform, path: &str) -> Result<Self, NotOpened> {
        let scaleform: &'a Scaleform = scaleform;
        let game = scaleform.game;
        {
            let mut stage = stage();
            stage.messages.clear();
            stage.pictures.clear();
            stage.requests.clear();
        }
        // SAFETY: the numbers that the executable has for this, and the game only calculates with them.
        let random = unsafe { Lent::new(game.global::<RandomState>(RANDOM_STATE), *game.global(RANDOM_STATE)) };
        let movie = Definition::read(scaleform, path).and_then(|definition| definition.start());
        let Some(movie) = movie else { return Err(NotOpened { messages: mem::take(&mut stage().messages) }) };
        let player = Player { game, movie: movie.as_ptr(), functions: Functions::new(game) };
        Ok(Self { player, _random: random })
    }

    /// Fits it into the screen, and lets it run what is due at once.
    fn begin(&mut self, scale: Scale) {
        // SAFETY: the signature of `Movie::SetViewScaleMode`.
        unsafe {
            let set: unsafe extern "win64" fn(*mut c_void, Scale) = method(self.player.movie, place::SET_SCALE);
            set(self.player.movie, scale);
        }
        self.advance(0.0);
    }

    /// Does what the game does in `BSScaleformManager::LoadMovie` and `SWFToCodeFunctionHandler::RegisterCodeObject`.
    pub(super) fn open_menu(scaleform: &'a mut Scaleform, menu: &Menu, opening: &Opening) -> Result<Self, NotOpened> {
        let names = scaleform.functions(menu);
        let mut movie = Self::create(scaleform, menu.movie)?;
        stage().pictures.clone_from(&opening.pictures);
        for answers in &opening.answers {
            movie.answer(answers);
        }
        if let Some(extender) = &opening.extender {
            movie.extend(extender);
        }
        movie.begin(menu.scale);
        let Some(object) = menu.object.and_then(|path| movie.player.variable(path)) else {
            movie.fit_to_screen();
            return Ok(movie);
        };
        if let Some(functions) = object.member("BGSCodeObj").filter(Value::is_object) {
            for name in names {
                functions.set_member(name, &movie.player.value(&Data::GameFunction(name.clone())));
            }
            object.call("onCodeObjCreate", &[]);
        }
        let controls = match opening.controls {
            Controls::MouseAndKeyboard => 0.0,
            Controls::Gamepad => 1.0,
        };
        object.call("SetPlatform", &[controls.into(), Data::Bool(false)]);
        movie.fit_to_screen();
        let [left, top, ..] = movie.safe_part().map(|edge| f64::from(edge).into());
        object.call("SetSafeRect", &[left, top]);
        drop(object);
        movie.check_answers();
        Ok(movie)
    }

    fn functions(&self) -> &Functions<'a> {
        // SAFETY: they are there until the movie is dropped. The game changes only the number of users, which is a cell.
        unsafe { self.player.functions.as_ref() }
    }

    /// Ends the test if an answer could not be given as it was wanted.
    fn check_answers(&self) {
        let failures = self.functions().take_failures();
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    /// Puts an object named `f4se` at the root of the movie, and tells the movie about it, as the script extender F4SE
    /// does when a menu is opened: the root and what is directly in it can have a function `onF4SEObjCreated`, and
    /// there is an event `F4SE::Initialized`.
    ///
    /// # Panics
    ///
    /// If the movie has no root that can take the object.
    pub fn extend(&mut self, extender: &Data) {
        const CREATED: &str = "onF4SEObjCreated";

        let root = self.player.variable("root").expect("movies have a root");
        let extender = self.player.value(extender);
        assert!(root.set_member("f4se", &extender), "the root has no place for it");
        let tell = |shown: &Value<'a>| {
            shown.call_with(CREATED, slice::from_ref(&extender));
        };
        tell(&root);
        for child in root.children() {
            tell(&child);
        }
        let event = Data::New {
            class: "flash.events.Event".to_owned(),
            arguments: vec!["F4SE::Initialized".into(), true.into(), false.into()],
        };
        root.call("dispatchEvent", &[event]);
        self.check_answers();
    }

    /// Lets the game tell the movie how large the screen is, and which part of it can be seen on every television.
    fn fit_to_screen(&self) {
        const WIDTH: usize = 0x1_4654_1f68;
        const HEIGHT: usize = 0x1_4654_1f6c;
        type Fit = unsafe extern "win64" fn(*const c_void, *mut c_void, f32, f32);

        let game = self.player.game;
        // SAFETY: two numbers of the game's state of graphics, and the signature of `BSScaleformManager::InitMovieViewport`,
        // which does not use the first argument.
        unsafe {
            let _width = Lent::new(game.global::<u32>(WIDTH), SCREEN[0]);
            let _height = Lent::new(game.global::<u32>(HEIGHT), SCREEN[1]);
            game.function::<Fit>(0x1_4211_1210)(ptr::null(), self.player.movie, 1.0, 1.0);
        }
    }

    /// The left, top, right and bottom edge of the part of the screen that is surely seen.
    fn safe_part(&self) -> [f32; 4] {
        let mut edges = [0.0; 4];
        // SAFETY: the signature of `Movie::GetSafeRect`.
        unsafe {
            let find: unsafe extern "win64" fn(*mut c_void, *mut [f32; 4]) =
                method(self.player.movie, place::SAFE_PART);
            find(self.player.movie, &mut edges);
        }
        edges
    }

    /// Lets so many seconds pass.
    ///
    /// # Panics
    ///
    /// If an answer of the game could not be given, as for [`Self::act`].
    pub fn advance(&mut self, seconds: f32) {
        /// How many frames the movie may do at once if it is behind, as in the game.
        const MOST_FRAMES: u32 = 2;
        // SAFETY: the signature of `Movie::Advance`. The last argument asks for what would be drawn.
        unsafe {
            let advance: unsafe extern "win64" fn(*mut c_void, f32, u32, bool) -> f32 =
                method(self.player.movie, place::ADVANCE);
            advance(self.player.movie, seconds, MOST_FRAMES, true);
        }
        self.check_answers();
    }

    /// Everything that the movie shows, from its stage. The movie itself is there as `root1`, and scripts can put more
    /// beside it.
    pub fn shown(&self) -> Option<Shown> {
        self.player.variable("root1.stage")?.shown()
    }

    /// A variable by its path, such as `root1.Menu_mc.visible`. Gives nothing if there is none.
    pub fn variable(&self, path: &str) -> Option<Data> {
        Some(self.player.variable(path)?.data())
    }

    /// Sets a variable by its path, as the game does to fill its menus. Returns whether there is an object that has it now.
    pub fn set_variable(&mut self, path: &str, data: &Data) -> bool {
        path.rsplit_once('.').is_some_and(|(object, name)| {
            let object = self.player.variable(object);
            object.is_some_and(|object| object.set_member(name, &self.player.value(data)))
        })
    }

    /// Calls a function of the movie by its path, such as `root1.Menu_mc.SetPlatform`. Gives nothing if there is none, or
    /// if it ended with an error.
    ///
    /// # Panics
    ///
    /// If an answer of the game could not be given, as for [`Self::act`].
    pub fn call(&mut self, path: &str, arguments: &[Data]) -> Option<Data> {
        let (object, name) = path.rsplit_once('.')?;
        let result = self.player.variable(object)?.call(name, arguments).map(|result| result.data());
        self.check_answers();
        result
    }

    /// What a function of the game answers from now on. Without this it does nothing and gives [`Data::Nothing`].
    pub fn answer(&mut self, answers: &Answers) {
        self.functions().answer(answers);
    }

    /// Lets the game do something with objects of the movie.
    ///
    /// # Panics
    ///
    /// If the object or the function is not there, or the object cannot have such a variable. The game would go on, but
    /// a test that asks for it is wrong.
    pub fn act(&mut self, action: &Action) {
        if let Err(failure) = self.functions().perform(self.player, &[], action) {
            panic!("{failure}, for {action:?}");
        }
        self.check_answers();
    }

    /// Does these things one after the other, and gives what was seen at each [`Step::Look`].
    ///
    /// # Panics
    ///
    /// If something that they name is not there, as for [`Self::act`].
    pub fn play(&mut self, steps: &[Step]) -> Vec<Seen> {
        let mut seen = Vec::new();
        for step in steps {
            match step {
                Step::Game(action) => self.act(action),
                Step::Answer(answers) => self.answer(answers),
                Step::Input(input) => self.handle(*input),
                Step::Frames(frames) => (0..*frames).for_each(|_| self.advance(FRAME)),
                Step::Look => {
                    seen.push(Seen { shown: self.shown(), calls: self.take_calls(), messages: self.take_messages() });
                }
            }
        }
        seen
    }

    /// Which functions of the game the movie called since this was last asked.
    pub fn take_calls(&mut self) -> Vec<Call> {
        self.functions().take_calls()
    }

    /// What Scaleform had to say since this was last asked: errors of scripts, and what they write with `trace`.
    pub fn take_messages(&mut self) -> Vec<Message> {
        mem::take(&mut stage().messages)
    }

    /// The files that were asked for since this was last asked, with the movie itself.
    pub fn take_requests(&mut self) -> Vec<Request> {
        mem::take(&mut stage().requests)
    }

    /// Tells the movie what somebody does. It looks at it with the next frame.
    pub fn handle(&mut self, input: Input) {
        let event = Event::from(input);
        // SAFETY: the signature of `Movie::HandleEvent`. `Event` has room for each kind.
        unsafe {
            let handle: unsafe extern "win64" fn(*mut c_void, *const Event) -> u32 =
                method(self.player.movie, place::HANDLE);
            handle(self.player.movie, &event);
        }
    }
}

impl Drop for Movie<'_> {
    fn drop(&mut self) {
        self.functions().forget();
        // SAFETY: the signature of `Movie::Release`. Nothing uses the movie after this, and nothing but its scripts its
        // functions.
        unsafe {
            self.player.game.function::<unsafe extern "win64" fn(*mut c_void)>(0x1_4210_7210)(self.player.movie);
            Functions::release(self.player.functions);
        }
    }
}

/// A `GFx::Event` of any kind that [`Input`] has.
#[repr(C)]
struct Event {
    kind: u32,
    modifiers: u8,
    content: EventContent,
}

const _: () = assert!(offset_of!(Event, content) == 8 && size_of::<Event>() == 0x1c);

#[repr(C)]
union EventContent {
    mouse: MouseEvent,
    key: KeyEvent,
    letter: LetterEvent,
    stick: StickEvent,
}

#[derive(Clone, Copy)]
#[repr(C)]
struct MouseEvent {
    x: f32,
    y: f32,
    lines: f32,
    button: u32,
    mouse: u32,
}

#[derive(Clone, Copy)]
#[repr(C)]
struct KeyEvent {
    key: u32,
    ascii: u8,
    letter: u32,
    keyboard: u8,
}

#[derive(Clone, Copy)]
#[repr(C)]
struct LetterEvent {
    letter: u32,
    keyboard: u8,
}

#[derive(Clone, Copy)]
#[repr(C)]
struct StickEvent {
    stick: u32,
    gamepad: u8,
    x: f32,
    y: f32,
}

impl From<Input> for Event {
    fn from(input: Input) -> Self {
        let mouse = |kind, x, y, lines| {
            let mouse = MouseEvent { x, y, lines, button: 0, mouse: 0 };
            Self { kind, modifiers: 0, content: EventContent { mouse } }
        };
        let key = |kind, key| {
            let key = KeyEvent { key, ascii: 0, letter: 0, keyboard: 0 };
            Self { kind, modifiers: 0, content: EventContent { key } }
        };
        match input {
            Input::MouseMove { x, y } => mouse(1, x, y, 0.0),
            Input::MouseDown { x, y } => mouse(2, x, y, 0.0),
            Input::MouseUp { x, y } => mouse(3, x, y, 0.0),
            Input::MouseWheel { x, y, lines } => mouse(4, x, y, lines.into()),
            Input::KeyDown(number) => key(5, number),
            Input::KeyUp(number) => key(6, number),
            Input::Letter(letter) => {
                let letter = LetterEvent { letter: letter.into(), keyboard: 0 };
                Self { kind: 29, modifiers: 0, content: EventContent { letter } }
            }
            Input::Stick { stick, x, y } => {
                let stick = match stick {
                    Stick::Left => 0xff1b,
                    Stick::Right => 0xff1a,
                };
                let stick = StickEvent { stick, gamepad: 0, x, y };
                Self { kind: 18, modifiers: 0, content: EventContent { stick } }
            }
        }
    }
}
