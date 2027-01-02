//! The bar that says what the buttons do: the game's own `ButtonBarMenu` with the bar of a container, and ours.

use std::{
    ffi::{CStr, CString, c_char, c_void},
    ptr, slice,
    sync::Mutex,
};

use f4_core::name::Name;
use f4_oracle::{
    game::{Game, game},
    scaleform::Files,
};
use f4_ui::{
    Calls, Menu, Movie, Object, Value,
    buttons::{self, Button, ButtonBar, Host, Icons, MenuBar, Request, SaveMessage, State},
    cursor::Cursor,
    menu::{Depth, Features, Reach, Reaction},
    movie::{
        self, Nobody,
        screen::{Fit, SafeZone, Screen, Stage, begin},
    },
    objects::{Clip, color::Colored, color::GameColors, push},
};
use f4_world::{Message, MessageKind, Payload};
use proptest::prelude::*;

use super::{
    EXISTS, GameScreen, INTERFACE, REFRESH_PLATFORM, Target, WANTED, all_shown, any_colors, check, differences, exists,
    nothing, number_of,
    player::{Block, Raw, Replaced, Running, original},
    read_all, set_colors, with_scaleform,
};

const BAR: &str = "Interface/ButtonBarMenu.swf";
/// A menu whose buttons are shown in the other movie.
const MENU: &str = "Interface/ContainerMenu.swf";
const OF_MENU: &str = "root1.FilterHolder_mc.Menu_mc";

/// A button as the script of a menu makes it.
#[derive(Clone, Debug)]
struct Hint {
    text: &'static str,
    /// Key, button of a PlayStation and button of an Xbox.
    icons: [&'static str; 3],
    second_icons: Option<[&'static str; 3]>,
    justification: u32,
    /// Disabled, second one disabled, visible, flashing.
    flags: [bool; 4],
}

const FLAGS: [&str; 4] = ["ButtonDisabled", "SecondaryButtonDisabled", "ButtonVisible", "ButtonFlashing"];

fn any_hint() -> impl Strategy<Value = Hint> {
    let text = prop::sample::select(vec!["TAKE", "$STORE", "Ünïcode", "", "EXIT"]);
    let icons = || prop::sample::select(vec![["E", "PSN_A", "Xenon_A"], ["Tab", "PSN_B", "Xenon_B"], ["R", "", "_X"]]);
    let visible = any::<[bool; 3]>().prop_flat_map(|[disabled, second_disabled, flashing]| {
        prop::bool::weighted(0.8).prop_map(move |is_visible| [disabled, second_disabled, is_visible, flashing])
    });
    (text, icons(), prop::option::weighted(0.4, icons()), 0..3_u32, visible).prop_map(
        |(text, icons, second_icons, justification, flags)| Hint { text, icons, second_icons, justification, flags },
    )
}

/// What happens to the bars.
#[derive(Clone, Debug)]
enum Step {
    /// The movie of the menu says what its buttons do.
    Set(Vec<Hint>),
    /// The menu is on top now, or not any more.
    OnTop(bool),
    /// The movie of the menu changes a button.
    Text(usize, &'static str),
    Flag(usize, usize, bool),
    /// Somebody clicks one that is shown.
    Click(usize),
    /// What is said about saving.
    Say(Option<&'static str>),
    /// The workshop opens or closes.
    Workshop(bool),
    Recolor(GameColors),
}

fn any_step() -> impl Strategy<Value = Step> {
    let text = prop::sample::select(vec!["ALL", "", "$CANCEL"]);
    prop_oneof![
        3 => prop::collection::vec(any_hint(), 0..5).prop_map(Step::Set),
        3 => prop::bool::weighted(0.7).prop_map(Step::OnTop),
        2 => (0..5_usize, text).prop_map(|(index, text)| Step::Text(index, text)),
        3 => (0..5_usize, 0..4_usize, any::<bool>()).prop_map(|(index, flag, is)| Step::Flag(index, flag, is)),
        3 => (0..5_usize).prop_map(Step::Click),
        1 => prop::option::of(prop::sample::select(vec!["Saving...", "$LOADING"])).prop_map(Step::Say),
        1 => any::<bool>().prop_map(Step::Workshop),
        1 => any_colors().prop_map(Step::Recolor),
    ]
}

/// The movie of a menu, and what the test knows about it.
struct Source {
    movie: Running,
    hints: Vec<Object>,
    /// What each hint calls when it is different, before the game puts its own function there.
    announcers: Vec<Value>,
}

impl Source {
    fn new() -> Self {
        Self { movie: super::open(MENU), hints: Vec::new(), announcers: Vec::new() }
    }

    /// Does what the script of a menu does.
    fn set(&mut self, hints: &[Hint], game: &mut dyn Calls) {
        const LIST: &str = "Vector.<Shared.AS3.BSButtonHintData>";

        let movie = &mut self.movie;
        let list = movie.create_object(Some(LIST)).object().unwrap().clone();
        self.hints.clear();
        self.announcers.clear();
        for (index, hint) in hints.iter().enumerate() {
            let chosen = movie.create_function(&format!("chosen {index}"));
            let [key, play_station, xbox] = hint.icons.map(Value::from);
            let arguments = [hint.text.into(), key, play_station, xbox, hint.justification.into(), chosen.clone()];
            let button = movie.construct("Shared.AS3.BSButtonHintData", &arguments).object().unwrap().clone();
            if let Some(icons) = hint.second_icons {
                let [key, play_station, xbox] = icons.map(Value::from);
                movie.invoke(&button, "SetSecondaryButtons", &[key, play_station, xbox], game);
            }
            for (name, is) in FLAGS.into_iter().zip(hint.flags) {
                movie.set_member(&button, name, is.into());
            }
            push(movie, &list, button.clone().into());
            self.announcers.push(movie.member(&button, "onAnnounceDataChange"));
            self.hints.push(button);
        }
        let bar = self.bar();
        self.movie.invoke(&bar, "SetButtonHintData", &[list.into()], game);
    }

    /// For each hint, whether the game listens to it.
    fn heard(&mut self) -> Vec<bool> {
        let Self { movie, hints, announcers } = self;
        let now = hints.iter().map(|hint| movie.member(hint, "onAnnounceDataChange"));
        now.zip(announcers).map(|(now, before)| now != *before).collect()
    }

    fn bar(&mut self) -> Object {
        self.movie.variable(&format!("{OF_MENU}.ButtonHintBar_mc")).object().unwrap().clone()
    }

    fn change(&mut self, index: usize, name: &str, value: Value, game: &mut dyn Calls) {
        if let Some(hint) = self.hints.get(index).cloned() {
            // What the movie calls while a value is set is for the game as well.
            self.movie.answering(game, |movie| movie.set_member(&hint, name, value));
        }
    }
}

/// Clicks one of the buttons that a bar shows.
fn click(movie: &mut Running, index: usize, game: &mut dyn Calls) {
    let mut buttons = all_shown(movie);
    buttons.retain(|thing| &*movie.invoke(thing, "toString", &[], &mut Nobody).text() == "[object BSButtonHint]");
    if let Some(button) = buttons.get(index) {
        let event = movie.construct("flash.events.MouseEvent", &["click".into(), true.into()]);
        movie.invoke(button, "dispatchEvent", &[event], game);
    }
}

/// The functions of the menu's movie that were called: those that buttons are for.
#[derive(Default)]
struct Chosen(Vec<String>);

impl Calls for Chosen {
    fn call(&mut self, _: &mut dyn Movie, function: &str, _: &[Value]) -> Value {
        self.0.push(function.to_owned());
        Value::Undefined
    }
}

/// Our two bars, with a game that only passes on what they want.
struct Ours {
    source: Source,
    menu: MenuBar,
    bar: ButtonBar,
    movie: Running,
    engine: Engine,
    chosen: Chosen,
}

#[derive(Default)]
struct Engine {
    requests: Vec<Request>,
    clicks: Vec<usize>,
    message: Option<Option<SaveMessage>>,
    is_workshop_open: bool,
    sounds: Vec<String>,
    colors: GameColors,
}

impl Host for Engine {
    fn take_requests(&mut self) -> Vec<Request> {
        std::mem::take(&mut self.requests)
    }

    fn click(&mut self, menu: Name, index: usize) {
        assert_eq!(menu, Name::new("ContainerMenu"));
        self.clicks.push(index);
    }

    fn take_save_message(&mut self) -> Option<Option<SaveMessage>> {
        self.message.take()
    }

    fn is_workshop_open(&self) -> bool {
        self.is_workshop_open
    }

    fn play_sound(&mut self, sound: Name) {
        self.sounds.push(sound.to_string());
    }

    fn colors(&self) -> &GameColors {
        &self.colors
    }
}

/// What stands between the menu's movie and the game.
struct OfMenu<'a> {
    menu: &'a mut MenuBar,
    requests: &'a mut Vec<Request>,
    chosen: &'a mut Chosen,
}

impl Calls for OfMenu<'_> {
    fn call(&mut self, movie: &mut dyn Movie, function: &str, arguments: &[Value]) -> Value {
        match self.menu.call(movie, function, arguments) {
            Some(request) => self.requests.push(request),
            None if function.starts_with("chosen") => return self.chosen.call(movie, function, arguments),
            None => {}
        }
        Value::Undefined
    }
}

/// What stands between the movie of the bar and the game.
struct OfBar<'a>(&'a mut ButtonBar, &'a mut Engine);

/// Lets the bar work, without other menus.
fn with_reach<R>(movie: &mut dyn Movie, engine: &mut Engine, work: impl FnOnce(&mut Reach<'_, Engine>) -> R) -> R {
    let mut behavior = buttons::kind::<Engine>().behavior;
    let cursor = &mut Cursor::default();
    work(&mut Reach { movie, engine, behavior: &mut behavior, cursor, open: &[], functions: &[], added: &[] })
}

impl Calls for OfBar<'_> {
    fn call(&mut self, movie: &mut dyn Movie, function: &str, arguments: &[Value]) -> Value {
        with_reach(movie, self.1, |reach| self.0.call(function, arguments, reach))
    }
}

impl Ours {
    fn new(colors: GameColors) -> Self {
        let mut source = Source::new();
        let object = source.bar();
        let clip = Clip::new(&mut source.movie, object);
        let mut colored = Colored::new(&mut source.movie, clip, &colors);
        colored.paint(&mut source.movie, f4_ui::objects::color::Tint::Chosen, 1.0, &colors);
        let menu = MenuBar::new(&mut source.movie, colored, Name::new("ContainerMenu"), &mut Nobody);

        let mut movie = Running::open(BAR);
        begin(&mut movie, Fit::Stretch, 0.0, &mut Nobody);
        movie.set_view(&SCREEN.view(&SafeZone::default()));
        let mut bar = ButtonBar::default();
        let mut engine = Engine { colors, ..Engine::default() };
        let opened = with_reach(&mut movie, &mut engine, |reach| bar.receive(&buttons::opening(), reach));
        assert_eq!(opened, Reaction::Handled);
        Self { source, menu, bar, movie, engine, chosen: Chosen::default() }
    }

    fn step(&mut self, step: &Step) {
        let Self { source, menu, bar, movie, engine, chosen } = self;
        match step {
            Step::Set(hints) => source.set(hints, &mut OfMenu { menu, requests: &mut engine.requests, chosen }),
            Step::OnTop(is_on_top) => engine.requests.extend(menu.set_on_top(&mut source.movie, *is_on_top)),
            Step::Text(index, text) => {
                let mut game = OfMenu { menu, requests: &mut engine.requests, chosen };
                source.change(*index, "ButtonText", (*text).into(), &mut game);
            }
            Step::Flag(index, flag, is) => {
                let mut game = OfMenu { menu, requests: &mut engine.requests, chosen };
                source.change(*index, FLAGS[*flag], (*is).into(), &mut game);
            }
            Step::Click(index) => {
                click(movie, *index, &mut OfBar(bar, engine));
                for index in engine.clicks.drain(..) {
                    menu.click(&mut source.movie, index, chosen);
                }
            }
            Step::Say(text) => {
                let message = text.map(|text| SaveMessage { text: text.into(), sound: Some(Name::new("Sound")) });
                engine.message = Some(message);
            }
            Step::Workshop(is_open) => engine.is_workshop_open = *is_open,
            Step::Recolor(colors) => {
                engine.colors = *colors;
                menu.colored.recolor(&mut source.movie, colors);
            }
        }
        with_reach(movie, engine, |reach| bar.update(0.0, reach));
        movie.advance(1.0 / 30.0, &mut OfBar(bar, engine));
    }
}

/// Whether the workshop is open, for the game.
static IS_WORKSHOP_OPEN: Mutex<bool> = Mutex::new(false);
static SOUNDS: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Stands for `UI::IsMenuVisible`.
extern "win64" fn is_menu_visible() -> bool {
    *IS_WORKSHOP_OPEN.lock().unwrap()
}

/// Stands for `UIMessageQueue::HasMessage`.
extern "win64" fn has_message() -> bool {
    false
}

/// Stands for `UIUtils::PlayMenuSound`.
///
/// # Safety
///
/// Only for the game, which gives a name that ends with a zero byte.
unsafe extern "win64" fn play_sound(name: *const c_char) {
    // SAFETY: the game vouches for the name.
    SOUNDS.lock().unwrap().push(unsafe { CStr::from_ptr(name) }.to_str().unwrap().to_owned());
}

/// The game's two bars.
struct Theirs {
    /// It goes before the movie that it is for.
    bar: Target,
    source: Source,
    menu: Box<Block<0x140>>,
    movie: Running,
    chosen: Chosen,
}

impl Theirs {
    fn new() -> Self {
        *WANTED.lock().unwrap() = (Vec::new(), Some(BAR.to_owned()));
        let mut menu = Block::<0x140>::zeroed();
        // SAFETY: the signature of `ButtonBarMenu::ButtonBarMenu`, which loads the movie.
        let movie = unsafe {
            original::<unsafe extern "win64" fn(*mut c_void)>(0x1_40b0_5a80)(menu.address());
            Running::of_game(menu.read(0x40))
        };

        let mut source = Source::new();
        let parent = source.movie.variable(OF_MENU);
        let parent = source.movie.raw(&parent);
        let mut bar = Block::zeroed();
        // SAFETY: the signatures of `ButtonHintBar::ButtonHintBar` and `CreateAndSetFiltersToHUD`.
        unsafe {
            original::<unsafe extern "win64" fn(*mut c_void, *const Raw, *const c_char)>(0x1_40a0_1430)(
                bar.address(),
                &parent,
                c"ButtonHintBar_mc".as_ptr(),
            );
            original::<unsafe extern "win64" fn(*mut c_void, u32, f32)>(0x1_420f_1d90)(
                bar.address(),
                number_of(f4_ui::objects::color::Tint::Chosen),
                1.0,
            );
        }
        Self { source, bar: Target(bar), menu, movie, chosen: Chosen::default() }
    }

    fn step(&mut self, step: &Step) {
        let Self { source, bar, menu, movie, chosen } = self;
        match step {
            Step::Set(hints) => source.set(hints, chosen),
            // SAFETY: the signature of `ButtonHintBar::SetIsTopButtonBar`.
            Step::OnTop(is_on_top) => unsafe {
                original::<unsafe extern "win64" fn(*mut c_void, bool)>(0x1_40a0_1510)(bar.0.address(), *is_on_top);
            },
            Step::Text(index, text) => source.change(*index, "ButtonText", (*text).into(), chosen),
            Step::Flag(index, flag, is) => source.change(*index, FLAGS[*flag], (*is).into(), chosen),
            Step::Click(index) => {
                // The game tells the other movie at once.
                source.movie.answering(chosen, |_| click(movie, *index, &mut Nobody));
            }
            Step::Say(text) => {
                let text = text.map(|text| CString::new(text).unwrap());
                // SAFETY: the signatures of the constructors of `BSFixedStringCS` and `BSFixedString`, for the place where
                // the menu keeps the message that it was told.
                unsafe {
                    type Make = unsafe extern "win64" fn(*mut c_void, *const c_char);
                    if let Some(text) = &text {
                        original::<Make>(0x1_41b4_2740)(menu.address().byte_add(0x108), text.as_ptr());
                        original::<Make>(MAKE_TEXT)(menu.address().byte_add(0x110), c"Sound".as_ptr());
                    }
                }
                menu.write(0x118, text.is_some());
                menu.write(0x120, true);
            }
            Step::Workshop(is_open) => *IS_WORKSHOP_OPEN.lock().unwrap() = *is_open,
            Step::Recolor(colors) => set_colors(colors),
        }
        // SAFETY: the signature of `ButtonBarMenu::AdvanceMovie`.
        unsafe {
            original::<unsafe extern "win64" fn(*mut c_void, f32, u64)>(0x1_40b0_6080)(menu.address(), 1.0 / 30.0, 0);
        }
    }
}

impl Theirs {
    /// Whether the menu shows the mouse, and takes it when it moves.
    fn uses_mouse(&mut self) -> bool {
        /// What moves a mouse, an `InputEvent`.
        #[repr(C)]
        struct Event {
            table: usize,
            device: u32,
            number: u32,
            kind: u32,
            unused: [u32; 5],
        }

        let event = Event { table: 0, device: 1, number: 0, kind: 1, unused: [0; 5] };
        // SAFETY: the flags of the menu, and the signature of `ButtonBarMenu::ShouldHandleEvent`, which has a part of the
        // menu as its first argument.
        let (shows, takes) = unsafe {
            let menu = self.menu.address().byte_add(0x10);
            let takes = original::<unsafe extern "win64" fn(*mut c_void, *const Event) -> bool>(0x1_40b0_5ff0);
            (self.menu.read::<u32>(0x58) & 4 != 0, takes(menu, &event))
        };
        assert_eq!(shows, takes);
        shows
    }
}

impl Drop for Theirs {
    fn drop(&mut self) {
        // SAFETY: the destructor of `ButtonBarMenu`. That of the bar comes with the target.
        unsafe { original::<unsafe extern "win64" fn(*mut c_void)>(0x1_40b0_5c90)(self.menu.address()) };
    }
}

/// `BSFixedString::BSFixedString(const char*)`
const MAKE_TEXT: usize = 0x1_41b4_1d40;

const SCREEN: Screen = Screen { size: [1280, 720], drawn: [1.0; 2], letterbox: None };

/// Lets the game have its bar without the rest of it.
fn with_bars(action: impl FnOnce()) {
    let mut game: std::sync::MutexGuard<'_, Game> = game();
    let _: SafeZone = game.settings(0);
    // SAFETY: the signatures of the functions, without arguments that we do not look at.
    let _replaced = unsafe {
        Replaced::new(
            &mut game,
            [
                (EXISTS, exists as *const c_void),
                (REFRESH_PLATFORM, nothing as *const c_void),
                (0x1_4204_2070, is_menu_visible as *const c_void),
                (0x1_4204_cc90, has_message as *const c_void),
                (0x1_412b_e320, play_sound as *const c_void),
            ],
        )
    };
    let _screen = GameScreen::new(&SCREEN);
    /// Where the game has the address of its `FlatScreenModel`, from which menus take a name when they are made.
    const MODEL: usize = 0x1_45a6_00f0;
    let model = Box::leak(Box::new([0_u64; 0x200]));
    // SAFETY: the address of an object that is not there otherwise.
    unsafe { *game.global::<*mut u64>(MODEL) = model.as_mut_ptr() };
    game.with_scaleform(Files::open(&[INTERFACE]), |_| {
        // SAFETY: as in `with_scaleform`.
        unsafe { original::<unsafe extern "win64" fn()>(0x1_41b1_b4f0)() };
        action();
    });
    // SAFETY: as above.
    unsafe { *game.global::<*mut u64>(MODEL) = ptr::null_mut() };
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_bar_shows_the_same_buttons() {
    with_bars(|| {
        check(40, &(any_colors(), prop::collection::vec(any_step(), 1..25)), |(colors, steps)| {
            set_colors(&colors);
            *IS_WORKSHOP_OPEN.lock().unwrap() = false;
            SOUNDS.lock().unwrap().clear();
            let (mut ours, mut theirs) = (Ours::new(colors), Theirs::new());
            for step in &steps {
                ours.step(step);
                theirs.step(step);
                let different = differences(&read_all(&mut ours.movie), &read_all(&mut theirs.movie));
                prop_assert!(different.is_empty(), "the bar after {step:?}: {different:?}");
                prop_assert_eq!(&ours.chosen.0, &theirs.chosen.0);
                prop_assert_eq!(&ours.engine.sounds, &*SOUNDS.lock().unwrap());
                prop_assert_eq!(ours.bar.is_used(), theirs.uses_mouse());
                prop_assert_eq!(ours.source.heard(), theirs.source.heard());
            }
            let different = differences(&read_all(&mut ours.source.movie), &read_all(&mut theirs.source.movie));
            prop_assert!(different.is_empty(), "the menu in the end: {different:?}");
            Ok(())
        });
    });
}

#[test]
#[ignore = "needs the game's executable and files"]
fn one_button_is_changed_the_same() {
    with_scaleform(|| {
        check(200, &(any_hint(), any_hint()), |(before, after)| {
            let [mut ours, mut theirs] = [(); 2].map(|()| Source::new());
            for source in [&mut ours, &mut theirs] {
                source.set(slice::from_ref(&before), &mut Nobody);
            }
            let [key, play_station, xbox] = after.icons.map(Into::into);
            let state = State {
                text: after.text.into(),
                is_disabled: after.flags[0],
                is_second_disabled: before.flags[1],
                is_visible: after.flags[2],
                is_flashing: before.flags[3],
            };
            let hint = ours.hints[0].clone();
            let read = Button::read(&mut ours.movie, &hint);
            prop_assert_eq!(&*read.state.text, before.text);
            prop_assert_eq!(read.second_icons.is_some(), before.second_icons.is_some());
            state.write(&mut ours.movie, &hint);
            Icons { key, play_station, xbox }.write(&mut ours.movie, &hint, &mut Nobody);

            type WithText = unsafe extern "win64" fn(*mut c_void, *const *const c_void);
            type WithBool = unsafe extern "win64" fn(*mut c_void, bool);
            let value = theirs.hints[0].clone().into();
            let value = theirs.movie.raw(&value);
            let mut button = Block::<0x98>::zeroed();
            let mut names = [ptr::null::<c_void>(); 4];
            let texts = [after.text, after.icons[0], after.icons[1], after.icons[2]];
            // SAFETY: the signatures of `BSFixedStringCS::BSFixedStringCS`, and of `ButtonHintData`: its constructor,
            // `SetButtonText`, `SetButtonDisabled`, `SetButtonVisible` and `SetButtonIcons`.
            unsafe {
                for (name, text) in names.iter_mut().zip(texts) {
                    let text = CString::new(text).unwrap();
                    original::<unsafe extern "win64" fn(*mut *const c_void, *const c_char)>(0x1_41b4_2740)(
                        name,
                        text.as_ptr(),
                    );
                }
                let address = button.address();
                original::<unsafe extern "win64" fn(*mut c_void, *const Raw)>(0x1_40b0_4e20)(address, &value);
                original::<WithText>(0x1_40b0_5080)(address, &names[0]);
                original::<WithBool>(0x1_40b0_50d0)(address, after.flags[0]);
                original::<WithBool>(0x1_40b0_5110)(address, after.flags[2]);
                type WithIcons = unsafe extern "win64" fn(
                    *mut c_void,
                    *const *const c_void,
                    *const *const c_void,
                    *const *const c_void,
                );
                original::<WithIcons>(0x1_40b0_5150)(address, &names[1], &names[2], &names[3]);
            }
            let their_hint = theirs.hints[0].clone();
            let ours = Button::read(&mut ours.movie, &hint);
            prop_assert_eq!(&ours, &Button::read(&mut theirs.movie, &their_hint));
            prop_assert_eq!(&*ours.icons.key, after.icons[0]);
            Ok(())
        });
    });
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_bar_takes_the_same_messages() {
    /// A `UIMessage`.
    #[repr(C)]
    struct Original {
        table: usize,
        menu: usize,
        kind: u32,
        unused: [u32; 3],
    }

    with_bars(|| {
        let (mut ours, mut theirs) = (Ours::new(GameColors::default()), Theirs::new());
        for (number, kind) in [
            (0, MessageKind::Update),
            (1, MessageKind::Show),
            (2, MessageKind::ShowAgain),
            (3, MessageKind::Hide),
            (4, MessageKind::ForceHide),
        ] {
            let message = Original { table: 0, menu: 0, kind: number, unused: [0; 3] };
            // SAFETY: the signature of `ButtonBarMenu::ProcessMessage`.
            let theirs = unsafe {
                original::<unsafe extern "win64" fn(*mut c_void, *const Original) -> u32>(0x1_40b0_6030)(
                    theirs.menu.address(),
                    &message,
                )
            };
            let message = Message { menu: Name::new("ButtonBarMenu"), kind, payload: Payload::None };
            let Ours { bar, movie, engine, .. } = &mut ours;
            let ours = match with_reach(movie, engine, |reach| bar.receive(&message, reach)) {
                Reaction::Handled => 0,
                Reaction::Refused => 1,
                Reaction::PassOn => 2,
            };
            assert_eq!(ours, theirs, "{kind:?}");
        }
    });
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_bar_is_the_same_kind_of_menu() {
    /// Bits of `IMenu::uiMenuFlags`, and what they are here. These are all that a feature stands for but `STAYS`.
    const FEATURES: [(u32, Features); 8] = [
        (0x1, Features::PAUSES),
        (0x4, Features::SHOWS_CURSOR),
        (0x8, Features::NAVIGATES),
        (0x20, Features::FREEZES_WORLD),
        (0x80, Features::BLOCKS_PAUSE_MENU),
        (0x800, Features::ALLOWS_SAVING),
        (0x2000, Features::SHOWS_ITEMS),
        (0x40_0000, Features::BLURS_WORLD),
    ];
    /// The number of [`Depth::ButtonBar`].
    const DEPTH: u8 = 0x10;

    with_bars(|| {
        let theirs = Theirs::new();
        let ours = buttons::kind::<Engine>();
        // SAFETY: the flags of the menu, and how far up it is.
        let (flags, depth) = unsafe { (theirs.menu.read::<u32>(0x58), theirs.menu.read::<u8>(0x64)) };
        let features = FEATURES.iter().filter(|(bit, _)| flags & bit != 0).map(|(_, feature)| *feature);
        assert_eq!(ours.behavior.features, features.collect());
        assert_eq!((ours.behavior.depth, depth), (Depth::ButtonBar, DEPTH));
        // The game finds the movie by this name, and there is no other in `WANTED`.
        assert_eq!(movie::screen::files(&ours.movie)[0], BAR);
    });
}
