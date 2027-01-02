//! Our menus, which run through the real [`Stack`] with a made-up game behind them.

use std::{
    cell::RefCell,
    collections::VecDeque,
    ffi::c_void,
    rc::Rc,
    sync::{Arc, Mutex, MutexGuard},
};

use f4_core::{formulas::difficulty::Difficulty, name::Name, random::Random};
use f4_forms::FormId;
use f4_platform::{
    input::{self, Input as Devices, controls::Context, event::Event, tables::Tables},
    mods::ModFolder,
    settings::{
        SettingsFiles,
        current::{CurrentSettings, Value as Setting},
    },
};
use f4_ui::{
    Calls, Menu, Movie, Object, Reaction, Value,
    buttons::Request as BarRequest,
    hud::{colors::Palette, message::Order},
    menu::{Action, Display, MenuKind, Menus, Reach, Surface},
    menus::{
        credits,
        lock::BarHost,
        main::{self, AddOn, Video},
        mods,
        pause::{self, PagesHost, Question, Request, Text, Topic},
        saves::{self, Character, CharacterKey, Contents, Kind, Pace, Problem, Save},
        settings::{self, Volume},
        terminal::Word,
    },
    movie::{
        Input,
        screen::{Fit, SafeZone, Screen, Stage, View, begin},
    },
    objects::color::{Colored, GameColors},
    stack::{Change, Player, Stack, Surroundings},
};
use f4_world::{Message, MessageKind, Payload};

use super::{
    areas::{self, Areas, Shown},
    border::{self, Hand, TOPICS, all_settings, change_world, say, world},
    player::{Running, original},
};

/// How large the screen is in all tests.
pub const SCREEN: Screen = Screen { size: [1280, 720], drawn: [1.0; 2], letterbox: None };

thread_local! {
    /// What the movie gets in place of the next input.
    static HAND: RefCell<Option<Hand>> = const { RefCell::new(None) };
}

/// A movie that the test can look at while the stack has it.
struct Shared(Rc<RefCell<Running>>);

/// Gives a movie what somebody does with keys and mouse.
pub fn hand_input(movie: *mut c_void, input: Input) {
    let bits = f32::to_bits;
    let content = match input {
        Input::MouseMoved([x, y]) => [1, 0, bits(x), bits(y), 0, 0, 0],
        Input::MouseButton { is_down, .. } => [if is_down { 2 } else { 3 }, 0, bits(640.0), bits(360.0), 0, 0, 0],
        Input::Key { code, is_down } => [if is_down { 5 } else { 6 }, 0, code, 0, 0, 0, 0],
        other => panic!("{other:?} is not used here"),
    };
    let event: [u32; 8] = [content[0], content[1], content[2], content[3], content[4], content[5], content[6], 0];
    // SAFETY: the signature of `Movie::HandleEvent`, which is at this place of the table, for a movie that runs. The event is
    // as large as the largest kind.
    unsafe {
        let table = *movie.cast::<*const usize>();
        original::<unsafe extern "win64" fn(*mut c_void, *const u32) -> u32>(*table.byte_add(0x118))(
            movie,
            event.as_ptr(),
        );
    }
}

/// A movie, with all that it calls written down.
struct Listened<'a>(&'a mut dyn Movie);

/// Who answers a movie, with a note before and after.
struct Listening<'a>(&'a mut dyn Calls);

impl Calls for Listening<'_> {
    fn call(&mut self, movie: &mut dyn Movie, function: &str, arguments: &[Value]) -> Value {
        let movie = &mut Listened(movie);
        if function.starts_with("ButtonBar.") {
            return self.0.call(movie, function, arguments);
        }
        let has_character = WITH_CHARACTER.contains(&function);
        let words: Vec<_> = arguments.iter().filter(|_| !has_character).map(describe).collect();
        say(format!("call {function}({})", words.join(", ")));
        if function == LEFT_OUT {
            return Value::Undefined;
        }
        let answer = self.0.call(movie, function, arguments);
        if !has_character && answer != Value::Undefined {
            say(format!("call {function} gives {}", describe(&answer)));
        }
        answer
    }
}

impl Movie for Listened<'_> {
    fn variable(&mut self, path: &str) -> Value {
        self.0.variable(path)
    }
    fn member(&mut self, object: &Object, name: &str) -> Value {
        self.0.member(object, name)
    }
    fn set_member(&mut self, object: &Object, name: &str, value: Value) {
        self.0.set_member(object, name, value);
    }
    fn create_object(&mut self, class: Option<&str>) -> Value {
        self.0.create_object(class)
    }
    fn construct(&mut self, class: &str, arguments: &[Value]) -> Value {
        self.0.construct(class, arguments)
    }
    fn create_array(&mut self, values: &[Value]) -> Value {
        self.0.create_array(values)
    }
    fn create_function(&mut self, name: &str) -> Value {
        self.0.create_function(name)
    }
    fn elements(&mut self, array: &Object) -> Vec<Value> {
        self.0.elements(array)
    }
    fn invoke(&mut self, object: &Object, function: &str, arguments: &[Value], game: &mut dyn Calls) -> Value {
        self.0.invoke(object, function, arguments, &mut Listening(game))
    }
    fn input(&mut self, input: Input, game: &mut dyn Calls) {
        self.0.input(input, &mut Listening(game));
    }
    fn advance(&mut self, seconds: f32, game: &mut dyn Calls) {
        self.0.advance(seconds, &mut Listening(game));
    }
    fn resize(&mut self, size: [u32; 2]) {
        self.0.resize(size);
    }
}

impl Movie for Shared {
    fn variable(&mut self, path: &str) -> Value {
        self.0.borrow_mut().variable(path)
    }
    fn member(&mut self, object: &Object, name: &str) -> Value {
        self.0.borrow_mut().member(object, name)
    }
    fn set_member(&mut self, object: &Object, name: &str, value: Value) {
        self.0.borrow_mut().set_member(object, name, value);
    }
    fn create_object(&mut self, class: Option<&str>) -> Value {
        self.0.borrow_mut().create_object(class)
    }
    fn construct(&mut self, class: &str, arguments: &[Value]) -> Value {
        self.0.borrow_mut().construct(class, arguments)
    }
    fn create_array(&mut self, values: &[Value]) -> Value {
        self.0.borrow_mut().create_array(values)
    }
    fn create_function(&mut self, name: &str) -> Value {
        self.0.borrow_mut().create_function(name)
    }
    fn elements(&mut self, array: &Object) -> Vec<Value> {
        self.0.borrow_mut().elements(array)
    }
    fn invoke(&mut self, object: &Object, function: &str, arguments: &[Value], game: &mut dyn Calls) -> Value {
        self.0.borrow_mut().invoke(object, function, arguments, &mut Listening(game))
    }
    fn input(&mut self, input: Input, game: &mut dyn Calls) {
        let mut movie = self.0.borrow_mut();
        if let Some(hand) = HAND.take() {
            return hand.act(&mut movie, &mut Listening(game));
        }
        let address = movie.address();
        movie.answering(&mut Listening(game), |_| hand_input(address, input));
    }
    fn advance(&mut self, seconds: f32, game: &mut dyn Calls) {
        self.0.borrow_mut().advance(seconds, &mut Listening(game));
    }
    fn resize(&mut self, size: [u32; 2]) {
        self.0.borrow_mut().resize(size);
    }
}

/// Opens movies as the game does, and keeps the last one for the test.
#[derive(Default)]
struct Opened(Option<Rc<RefCell<Running>>>);

impl Player for Opened {
    fn open(&mut self, file: &str) -> Option<Box<dyn Movie>> {
        let mut movie = Running::open(&format!("Interface/{file}.swf"));
        begin(&mut movie, Fit::ShowAll, 0.0, &mut f4_ui::movie::Nobody);
        movie.set_view(&view());
        let movie = Rc::new(RefCell::new(movie));
        self.0 = Some(Rc::clone(&movie));
        Some(Box::new(Shared(movie)))
    }
}

fn view() -> View {
    SCREEN.view(&SafeZone::default())
}

/// A value in words that are the same for both sides. Numbers of any kind look the same.
pub fn describe(value: &Value) -> String {
    match value {
        Value::Undefined => "undefined".into(),
        Value::Null => "null".into(),
        Value::Bool(truth) => truth.to_string(),
        Value::Integer(number) => f64::from(*number).to_string(),
        Value::Unsigned(number) => f64::from(*number).to_string(),
        Value::Number(number) => number.to_string(),
        Value::Text(text) => format!("{text:?}"),
        Value::Object(_) => "object".into(),
    }
}

/// Functions with the number of a character, which each side makes in its own way.
pub const WITH_CHARACTER: [&str; 2] = ["GetCurrentCharacter", "SetCurrentCharacter"];
/// The list of keys has tests of its own, and is empty here.
pub const LEFT_OUT: &str = "RequestInputMappings";

/// A menu that the game tells where the safe part of the screen is, and that the test can look at.
struct Placed<M>(Arc<Mutex<M>>);

impl<M> Placed<M> {
    fn menu(&self) -> MutexGuard<'_, M> {
        self.0.lock().expect("nobody panicked with it")
    }
}

impl<E, M: Menu<E>> Menu<E> for Placed<M> {
    fn call(&mut self, function: &str, arguments: &[Value], reach: &mut Reach<'_, E>) -> Value {
        self.menu().call(function, arguments, reach)
    }
    fn receive(&mut self, message: &Message, reach: &mut Reach<'_, E>) -> Reaction {
        let mut menu = self.menu();
        if message.kind == MessageKind::Show
            && let Value::Object(root) = reach.movie.variable(pause::ROOT)
        {
            // What the game does for every menu that it opens.
            let safe = view().safe;
            reach.invoke(&mut *menu, &root, "SetSafeRect", &[safe.left.into(), safe.top.into()]);
        }
        menu.receive(message, reach)
    }
    fn point(&mut self, input: Input, reach: &mut Reach<'_, E>) -> Reaction {
        self.menu().point(input, reach)
    }
    fn wants(&self, action: &Action) -> bool {
        self.menu().wants(action)
    }
    fn act(&mut self, action: &Action, reach: &mut Reach<'_, E>) -> bool {
        self.menu().act(action, reach)
    }
    fn goes_on(&self, engine: &E) -> bool {
        self.menu().goes_on(engine)
    }
    fn update(&mut self, seconds: f32, reach: &mut Reach<'_, E>) {
        self.menu().update(seconds, reach);
    }
    fn redisplay(&mut self, display: Display, reach: &mut Reach<'_, E>) {
        self.menu().redisplay(display, reach);
    }
}

/// The rest of the game.
pub struct Engine {
    messages: Vec<Message>,
    pub settings: CurrentSettings,
    devices: Devices,
    events: Arc<[Event]>,
    pub questions: VecDeque<Question>,
    mods: ModFolder,
    /// What the page with mods asked last.
    pub about_mods: Option<mods::Question>,
    random: Random,
}

impl Engine {
    fn new() -> Self {
        let tables = Tables::default();
        let devices = Devices::new(&tables, None, input::Settings::default()).expect("the tables of the original");
        let mut settings = CurrentSettings::new(SettingsFiles::default());
        for (source, name) in all_settings() {
            // All begin as the game has them now.
            let value = border::setting(name);
            settings.declare(source, name, value.clone());
            // A number that comes as a default is rounded as in a file, and one that is set is not.
            settings.set(name, value).expect("it was declared");
        }
        let random = Random::new(1);
        let folder = world(|world| world.mods.clone());
        let mods = ModFolder {
            game: folder.join("game"),
            chosen: folder.join("player"),
            manifests: "Mods".into(),
            language: "en".into(),
        };
        let questions = VecDeque::new();
        Self { messages: Vec::new(), settings, devices, events: [].into(), questions, mods, about_mods: None, random }
    }
}

pub fn kind_name(kind: MessageKind) -> &'static str {
    match kind {
        MessageKind::Update => "update",
        MessageKind::Show => "show",
        MessageKind::Hide => "hide",
        MessageKind::Custom => "custom",
        other => panic!("nobody sends {other:?}"),
    }
}

impl PagesHost for Engine {
    fn send(&mut self, message: Message) {
        let Message { menu, kind, payload } = &message;
        match payload {
            _ if *kind == MessageKind::InputDeviceChanged => {}
            Payload::Hud(Order::SetMode { mode, is_on }) => say(format!("hud {mode} {is_on}")),
            Payload::None => say(format!("{menu} {}", kind_name(*kind))),
            Payload::Text(text) => say(format!("{menu} {} {text} false", kind_name(*kind))),
            Payload::Bool(is_so) => say(format!("{menu} {}  {is_so}", kind_name(*kind))),
            Payload::Named(name, value) => {
                say(format!("{menu} {} {name} {}", kind_name(*kind), **value == Payload::Bool(true)));
            }
            other => panic!("{other:?}"),
        }
        self.messages.push(message);
    }
    fn play_file(&mut self, file: &str, quieter: u32) {
        say(format!("sound {file} {quieter}"));
    }
    fn ask(&mut self, question: Question) {
        let text = match question.text() {
            Text::Setting(word) => word.default,
            Text::Translated(text) => text,
        };
        say(format!("ask {text} {:?}", question.buttons()));
        self.questions.push_back(question);
    }
    fn set_keys(&mut self, context: Context, is_added: bool) {
        say(format!("keys {context:?} {is_added}"));
    }
    fn screen(&self) -> [u32; 2] {
        SCREEN.size
    }
    fn update(&self) -> i32 {
        0
    }
    fn has_data(&self) -> bool {
        world(|world| world.has_data)
    }
    fn has_mods(&self) -> bool {
        world(|world| world.has_mods)
    }
    fn input(&mut self) -> &mut Devices {
        &mut self.devices
    }
    fn events(&self) -> Arc<[Event]> {
        Arc::clone(&self.events)
    }
    fn save_keys(&mut self) {
        say("save keys");
    }
    fn load(&mut self, save: &Save) {
        say(format!("load {}", save.file));
    }
    fn manages_mods(&self) -> bool {
        world(|world| world.shows_mods)
    }
}

impl mods::Host for Engine {
    fn mod_folder(&self) -> &ModFolder {
        &self.mods
    }
    fn ask_about_mods(&mut self, question: mods::Question) {
        // Ours adds names to the texts of the game.
        let text = question.text.lines().next().unwrap_or_default();
        let text = if text.starts_with("$$") { &text[1..] } else { text };
        say(format!("ask {text} {:?}", question.about.buttons()));
        self.about_mods = Some(question);
    }
    fn release_plugin(&mut self, _: &str) {}
}

impl BarHost for Engine {
    fn colors(&self) -> GameColors {
        let byte = |name| match self.settings.get(name) {
            Some(Setting::Integer(number)) => *number,
            other => panic!("{other:?}"),
        };
        let palette = Palette {
            chosen_red: byte("iHUDColorR:Interface"),
            chosen_green: byte("iHUDColorG:Interface"),
            chosen_blue: byte("iHUDColorB:Interface"),
            ..Palette::default()
        };
        palette.colors(false)
    }
    fn ask_bar(&mut self, _: BarRequest) {}
}

pub fn difficulty(number: u32) -> Difficulty {
    use Difficulty::{Easy, Hard, Normal, Survival, TrueSurvival, VeryEasy, VeryHard};
    [VeryEasy, Easy, Normal, Hard, VeryHard, Survival, TrueSurvival][number as usize]
}

impl settings::Host for Engine {
    fn settings(&mut self) -> &mut CurrentSettings {
        &mut self.settings
    }
    fn save_settings(&mut self) {
        say("save settings");
    }
    fn uses_gamepad(&self) -> bool {
        world(|world| world.uses_gamepad)
    }
    fn difficulty(&self) -> Difficulty {
        difficulty(world(|world| world.difficulty))
    }
    fn set_difficulty(&mut self, difficulty: Difficulty) {
        say(format!("difficulty {}", difficulty as u32));
        change_world(|world| world.difficulty = difficulty as u32);
    }
    fn volume(&self) -> f32 {
        f4_audio::loudness::slider_of_volume(world(|world| world.volume))
    }
    fn volumes(&self) -> Vec<Volume> {
        let slider = f4_audio::loudness::slider_of_volume;
        let all = world(|world| if world.has_data { world.volumes.clone() } else { Vec::new() });
        let all = all.into_iter().map(|(number, name, now, usual)| Volume {
            category: FormId(number),
            name: name.into(),
            slider: slider(now),
            usual: slider(f32::from(usual) * (1.0 / 65535.0)),
        });
        all.collect()
    }
    fn set_volume(&mut self, category: Option<FormId>, slider: f32) {
        let volume = f4_audio::loudness::volume_of_slider(slider);
        say(format!("volume {} {}", category.map_or(0, |category| category.0), volume.to_bits()));
        change_world(|world| match category {
            None => world.volume = volume,
            Some(category) => {
                world.volumes.iter_mut().filter(|one| one.0 == category.0).for_each(|one| one.2 = volume);
            }
        });
    }
}

fn save_of(save: &border::Save) -> Save {
    Save {
        file: (&*save.file).into(),
        character: CharacterKey(save.character.into()),
        kind: [Kind::Usual, Kind::Quick, Kind::Exit][usize::from(save.kind)],
        is_modded: save.is_modded,
    }
}

impl saves::Host for Engine {
    fn has_saves(&self) -> bool {
        world(|world| !world.saves.is_empty())
    }
    fn characters(&self) -> Vec<Character> {
        let all = world(border::World::characters);
        let all =
            all.into_iter().map(|(number, name)| Character { key: CharacterKey(number.into()), name: name.into() });
        all.collect()
    }
    fn played(&self) -> CharacterKey {
        CharacterKey(world(|world| world.played).into())
    }
    fn saves_of(&mut self, character: CharacterKey) -> Vec<Save> {
        world(|world| world.saves_of(character.0 as u32)).iter().map(save_of).collect()
    }
    fn read(&mut self, save: &Save) -> Contents {
        world(|world| {
            let save = world.saves.iter().find(|one| *one.file == *save.file).expect("a save that is there");
            Contents {
                place: save.place.into(),
                play_time: save.play_time.into(),
                name: save.name.into(),
                level: save.level,
                experience: save.experience[0],
                needed_experience: save.experience[1],
                problem: [None, Some(Problem::Corrupt), Some(Problem::Obsolete)][usize::from(save.problem)],
            }
        })
    }
    fn show_picture(&mut self, save: Option<&Save>) {
        if let Some(save) = save {
            say(format!("picture {}", save.file));
        }
    }
    fn delete(&mut self, save: &Save) {
        say(format!("delete {}", save.file));
        change_world(|world| world.saves.retain(|one| *one.file != *save.file));
    }
    fn word(&self, word: Word) -> Arc<str> {
        word.default.into()
    }
    fn pace(&self) -> Pace {
        Pace::default()
    }
}

impl pause::Host for Engine {
    fn open(&mut self) {
        say("pause true");
    }
    fn close(&mut self) {
        say("pause false");
    }
    fn play(&mut self, sound: &str) {
        say(format!("sound {sound}"));
    }
    fn show_first_help(&mut self) {
        say("help");
    }
    fn can_save(&self) -> bool {
        world(|world| world.can_save)
    }
    fn can_load(&self) -> bool {
        world(|world| world.can_load)
    }
    fn request(&mut self, request: Request) {
        say(match request {
            Request::SaveOver(save) => format!("save over {}", save.file),
            other => format!("request {other:?}"),
        });
    }
    fn close_workshop(&mut self) {
        say("close workshop");
    }
    fn has_left_survival(&self) -> bool {
        world(|world| world.has_left_survival)
    }
    fn leave_survival(&mut self) {
        say("left survival");
        change_world(|world| world.has_left_survival = true);
    }
    fn refresh_armor(&mut self) {
        say("armor");
    }
    fn refresh_light(&mut self) {
        say("light");
    }
    fn fade_in(&mut self, seconds: f32) {
        say(format!("fade {seconds}"));
    }
    fn help(&self) -> Vec<Topic> {
        TOPICS.map(|[title, text]| Topic { title: title.into(), text: text.into() }).into()
    }
}

impl main::Host for Engine {
    fn open(&mut self) {
        say("background true");
    }
    fn close(&mut self) {
        say("background false");
    }
    fn has_begun(&self) -> bool {
        world(|world| world.has_begun)
    }
    fn begin(&mut self) {
        change_world(|world| world.has_begun = true);
    }
    fn is_leaving(&self) -> bool {
        world(|world| world.is_leaving)
    }
    fn random(&mut self) -> &mut Random {
        &mut self.random
    }
    fn play_video(&mut self, video: Video) {
        // Which video the program begins with is up to dice that differ.
        let file = if video.is_repeated { &*video.file } else { "intro" };
        say(format!("video {file}"));
        change_world(|world| world.is_video_running = true);
    }
    fn stop_video(&mut self) {
        say("stop video");
        change_world(|world| world.is_video_running = false);
    }
    fn is_video_running(&self) -> bool {
        world(|world| world.is_video_running)
    }
    fn play_music(&mut self, file: &str, quieter: u32) {
        say(if quieter == 2000 { "other music".into() } else { format!("music {file} {quieter}") });
        change_world(|world| world.is_music_playing = true);
    }
    fn stop_music(&mut self, fade: u32) {
        say(format!("stop music {fade}"));
        change_world(|world| world.is_music_playing = false);
    }
    fn is_music_playing(&self) -> bool {
        world(|world| world.is_music_playing)
    }
    fn resume_sounds(&mut self, fade: u32) {
        say(format!("resume sounds {fade}"));
    }
    fn prepare_world(&mut self) {
        say("prepare world");
    }
    fn begin_game(&mut self) -> bool {
        say("new game");
        self.send(Message { menu: Name::new("HUDMenu"), kind: MessageKind::Show, payload: Payload::None });
        true
    }
    fn add_ons(&self) -> Vec<AddOn> {
        let all = world(|world| world.add_ons);
        let add_on =
            |(name, [is_there, is_loaded]): (&&str, [bool; 2])| AddOn { plugin: (*name).into(), is_there, is_loaded };
        ADD_ONS.iter().zip(all).map(add_on).collect()
    }
    fn start_again(&mut self) {
        say("start again");
        change_world(|world| world.is_leaving = true);
    }
    fn quit(&mut self) {
        say("quit");
        change_world(|world| world.is_leaving = true);
    }
}

/// The plugins of official add-ons.
pub const ADD_ONS: [&str; 7] = [
    "DLCRobot.esm",
    "DLCworkshop01.esm",
    "DLCCoast.esm",
    "DLCworkshop02.esm",
    "DLCworkshop03.esm",
    "DLCNukaWorld.esm",
    "DLCUltraHighResolution.esm",
];

impl credits::Host for Engine {
    fn send(&mut self, message: Message) {
        PagesHost::send(self, message);
    }
    fn pace(&self) -> credits::Pace {
        credits::Pace::default()
    }
    fn text(&self) -> Vec<u8> {
        super::credits::text()
    }
}

impl Surroundings for Engine {
    fn messages(&mut self) -> &mut Vec<Message> {
        &mut self.messages
    }
    fn add_keys(&mut self, context: Context) {
        if context == Context::Pause {
            say("keys Pause true");
        }
    }
    fn remove_keys(&mut self, context: Context) -> bool {
        if context == Context::Pause {
            say("keys Pause false");
        }
        true
    }
    fn has_button_for(&self, _: Name) -> bool {
        false
    }
    fn uses_gamepad(&self) -> bool {
        world(|world| world.uses_gamepad)
    }
    fn tell(&mut self, _: Change) {}
}

/// A menu of ours that is open.
pub struct Ours {
    name: Name,
    menus: Menus<Engine>,
    stack: Stack<Engine>,
    player: Opened,
    /// What of the menu is colored now.
    colored: Box<dyn Fn() -> Vec<Colored>>,
    pub engine: Engine,
}

impl Ours {
    /// Opens a menu with this message.
    pub fn open<M: Menu<Engine> + Shown>(kind: MenuKind<Engine>, message: Message) -> Self {
        let name = message.menu;
        let mut menus = Menus::default();
        let menu = Arc::new(Mutex::new(M::default()));
        let shown = Arc::clone(&menu);
        menus.add(name, MenuKind { open: Box::new(move |_| Box::new(Placed(Arc::clone(&menu)))), ..kind });
        let mut ours = Self {
            name,
            menus,
            stack: Stack::default(),
            player: Opened::default(),
            colored: Box::new(move || shown.lock().expect("nobody panicked with it").colored()),
            engine: Engine::new(),
        };
        ours.engine.messages.push(message);
        ours.process();
        ours
    }

    /// Hands out messages.
    pub fn process(&mut self) {
        self.stack.process(&self.menus, &mut self.player, &mut self.engine);
    }

    /// Lets so many seconds pass.
    pub fn advance(&mut self, seconds: f32) {
        self.stack.advance(seconds, &self.menus, &mut self.engine);
        self.stack.let_go(&self.menus, &mut self.engine);
    }

    /// Whether it is drawn.
    pub fn is_shown(&self) -> bool {
        self.stack.drawn_on(Surface::Screen, true).any(|name| name == self.name)
    }

    pub fn is_open(&self) -> bool {
        self.stack.is_open(self.name)
    }

    pub fn tell(&mut self, kind: MessageKind, payload: Payload) {
        self.send(Message { menu: self.name, kind, payload });
    }

    pub fn send(&mut self, message: Message) {
        self.engine.messages.push(message);
        self.process();
    }

    pub fn input(&mut self, input: Input) {
        self.stack.input(input, &mut self.engine);
        self.process();
    }

    /// Lets somebody do something in the movie itself.
    pub fn hand(&mut self, hand: &Hand) {
        HAND.set(Some(hand.clone()));
        self.input(Input::Key { code: 0, is_down: true });
        HAND.take();
    }

    pub fn act(&mut self, name: &str, value: f32, held: f32) {
        let action = Action { name: Name::new(name), value, held, is_forbidden: false };
        self.stack.act(&action, &self.menus, &mut self.engine);
    }

    /// The player answers the question that came last, if there is one.
    pub fn answer(&mut self, button: u32) {
        if let Some(question) = self.engine.about_mods.take() {
            self.engine.messages.push(question.about.answered(button));
        } else if let Some(question) = self.engine.questions.pop_back() {
            let message = question.answered(button);
            if message.menu == self.name {
                self.engine.messages.push(message);
            }
        }
        self.process();
    }

    /// What the menu gives to the renderer.
    pub fn areas(&self) -> Areas {
        let colored = (self.colored)();
        self.with_movie(|movie| areas::of_ours(&colored, movie, view()))
    }

    /// The movie, which is there as long as the menu is.
    pub fn with_movie<R>(&self, look: impl FnOnce(&mut Running) -> R) -> R {
        look(&mut self.player.0.as_ref().expect("the menu has opened").borrow_mut())
    }
}
