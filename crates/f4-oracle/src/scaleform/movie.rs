//! A movie that runs.

use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    ffi::{CString, c_char, c_void},
    mem,
    ptr::{self, NonNull},
};

use super::{
    Lent, Menu, NotOpened, Request, Scale, Scaleform, loader, method, stage,
    value::{Player, Raw, Value},
};
use crate::player::{Call, Data, Input, Message, Shown};

/// Width and height of the screen in pixels: as large as most menus are, so that places are the same in both.
pub const SCREEN: [u32; 2] = [1280, 720];

/// The state of `Math.random`: eight numbers, what was carried over, and which of the eight is next.
type RandomState = [u32; 10];
const RANDOM_STATE: usize = 0x1_438a_0458;

/// A running movie. Only one runs at a time.
pub struct Movie<'a> {
    player: Player<'a>,
    /// The functions of the game that it can call.
    functions: NonNull<Functions<'a>>,
    /// The object that the game talks to.
    menu: Option<Value<'a>>,
    /// Gives `Math.random` its state back at the end, so that each movie gets the same numbers.
    _random: Lent<RandomState>,
}

/// A `GFx::FunctionHandler`, which stands for the game behind a movie.
#[repr(C)]
struct Functions<'a> {
    table: *const FunctionsTable,
    /// How many functions of scripts use it, and one more.
    users: Cell<u32>,
    player: Player<'a>,
    /// The numbers of functions are places in this list.
    names: RefCell<Vec<String>>,
    calls: RefCell<Vec<Call>>,
    answers: RefCell<BTreeMap<String, Data>>,
}

#[repr(C)]
struct FunctionsTable {
    destroy: extern "win64" fn(),
    call: unsafe extern "win64" fn(&Functions, &Parameters),
}

/// `FunctionHandler::Params`
#[repr(C)]
struct Parameters {
    result: *mut Raw,
    movie: *mut c_void,
    this: *const Raw,
    arguments_with_this: *const Raw,
    arguments: *const Raw,
    count: u32,
    /// The number that the function was made with.
    function: usize,
}

static FUNCTIONS: FunctionsTable = FunctionsTable { destroy: nothing, call: note_call };

extern "win64" fn nothing() {}

/// Writes down a call from the movie, and gives it the answer that the test wants.
///
/// # Safety
///
/// Only for the game.
unsafe extern "win64" fn note_call(functions: &Functions, parameters: &Parameters) {
    let arguments = match parameters.count {
        0 => &[],
        // SAFETY: the game gives so many arguments.
        count => unsafe { std::slice::from_raw_parts(parameters.arguments, count as usize) },
    };
    // The game owns the arguments, so that they are not released here.
    let data = |raw: &Raw| mem::ManuallyDrop::new(functions.player.own(*raw)).data();
    let arguments = arguments.iter().map(data).collect();
    let name = functions.names.borrow()[parameters.function].clone();
    if let Some(answer) = functions.answers.borrow().get(&name) {
        // SAFETY: the game gives a place for the result, which has none yet.
        unsafe { parameters.result.write(functions.player.value(answer).into_raw()) };
    }
    functions.calls.borrow_mut().push(Call { name, arguments });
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
        let scaleform: &'a Scaleform = scaleform;
        let game = scaleform.game;
        {
            let mut stage = stage();
            stage.messages.clear();
            stage.requests.clear();
        }
        // SAFETY: the numbers that the executable has for this, and the game only calculates with them.
        let random = unsafe { Lent::new(game.global::<RandomState>(RANDOM_STATE), *game.global(RANDOM_STATE)) };
        let movie = Definition::read(scaleform, path).and_then(|definition| definition.start());
        let Some(movie) = movie else { return Err(NotOpened { messages: mem::take(&mut stage().messages) }) };
        let player = Player { game, movie: movie.as_ptr() };
        let functions = Box::leak(Box::new(Functions {
            table: &FUNCTIONS,
            users: Cell::new(1),
            player,
            names: RefCell::default(),
            calls: RefCell::default(),
            answers: RefCell::default(),
        }));
        let mut movie = Self { player, functions: functions.into(), menu: None, _random: random };
        // SAFETY: the signature of `Movie::SetViewScaleMode`.
        unsafe {
            let set: unsafe extern "win64" fn(*mut c_void, Scale) = method(player.movie, place::SET_SCALE);
            set(player.movie, scale);
        }
        movie.advance(0.0);
        Ok(movie)
    }

    /// Does what the game does in `BSScaleformManager::LoadMovie` and `SWFToCodeFunctionHandler::RegisterCodeObject`.
    pub(super) fn open_menu(scaleform: &'a mut Scaleform, menu: &Menu) -> Result<Self, NotOpened> {
        let names = scaleform.functions(menu);
        let mut movie = Self::open(scaleform, menu.movie, menu.scale)?;
        if let Some(object) = menu.object.and_then(|path| movie.player.variable(path)) {
            if let Some(functions) = object.member("BGSCodeObj") {
                for name in names {
                    movie.offer_to(&functions, name);
                }
                object.call("onCodeObjCreate", &[]);
            }
            /// The other numbers are those of gamepads.
            const MOUSE_AND_KEYBOARD: Data = Data::Number(0.0);
            object.call("SetPlatform", &[MOUSE_AND_KEYBOARD, Data::Bool(false)]);
            movie.menu = Some(object);
        }
        movie.fit_to_screen();
        if let Some(object) = &movie.menu {
            let [left, top, ..] = movie.safe_part().map(|edge| f64::from(edge).into());
            object.call("SetSafeRect", &[left, top]);
        }
        Ok(movie)
    }

    fn functions(&self) -> &Functions<'a> {
        // SAFETY: it is there until the movie is dropped. The game changes only the number of users, which is a cell.
        unsafe { self.functions.as_ref() }
    }

    /// Gives an object of the script a function that calls the game.
    fn offer_to(&self, object: &Value, name: &str) {
        let mut names = self.functions().names.borrow_mut();
        let number = names.len();
        names.push(name.to_owned());
        // SAFETY: `Functions` has the functions of a handler, and is freed after the movie.
        let function = unsafe { self.player.function(self.functions.as_ptr().cast(), number) };
        object.set_member(name, &function);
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
    pub fn advance(&mut self, seconds: f32) {
        /// How many frames the movie may do at once if it is behind, as in the game.
        const MOST_FRAMES: u32 = 2;
        // SAFETY: the signature of `Movie::Advance`. The last argument asks for what would be drawn.
        unsafe {
            let advance: unsafe extern "win64" fn(*mut c_void, f32, u32, bool) -> f32 =
                method(self.player.movie, place::ADVANCE);
            advance(self.player.movie, seconds, MOST_FRAMES, true);
        }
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
    pub fn call(&mut self, path: &str, arguments: &[Data]) -> Option<Data> {
        let (object, name) = path.rsplit_once('.')?;
        Some(self.player.variable(object)?.call(name, arguments)?.data())
    }

    /// What a function of the game answers from now on, by its name. Without this it gives [`Data::Nothing`].
    pub fn answer(&mut self, function: &str, answer: Data) {
        self.functions().answers.borrow_mut().insert(function.to_owned(), answer);
    }

    /// Which functions of the game the movie called since this was last asked.
    pub fn take_calls(&mut self) -> Vec<Call> {
        self.functions().calls.take()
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
        self.menu = None;
        // SAFETY: the signature of `Movie::Release`. Nothing uses the movie after this.
        unsafe { self.player.game.function::<unsafe extern "win64" fn(*mut c_void)>(0x1_4210_7210)(self.player.movie) };
        // If a function of a script is still there, it has to stay.
        if self.functions().users.get() == 1 {
            // SAFETY: it comes from a box, and nobody else uses it.
            drop(unsafe { Box::from_raw(self.functions.as_ptr()) });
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

#[repr(C)]
union EventContent {
    mouse: MouseEvent,
    key: KeyEvent,
    letter: LetterEvent,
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
        }
    }
}
