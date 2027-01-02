//! The view through a scope: the game's `ScopeMenu` and ours get the same messages, and do the same to the game.

use std::{
    ffi::{c_char, c_void},
    sync::{
        Mutex,
        atomic::{AtomicU32, Ordering},
    },
};

use f4_core::{name::Name, random::Random};
use f4_forms::{FormId, Link, camera::Zoom};
use f4_oracle::{game::game, scaleform::Files};
use f4_platform::input::{
    controls::Context,
    layers::{Allowed, Layers},
};
use f4_ui::{
    Depth, Movie, Object, Reaction, Value,
    buttons::Request as BarRequest,
    cursor::Cursor,
    hud::{message::Order, modes::Mode},
    menu::{Action, Behavior, Features, Reach, Surface},
    menus::{
        lock::BarHost,
        scope::{self, Breath, Change, Fade, Host, Request, Settings, Weapon, faded, sight_sound},
    },
    movie::Nobody,
    names::{GameMenu, Named},
    objects::color::GameColors,
    stack::{Change as Told, Surroundings},
};
use f4_world::{Message, MessageKind, Payload};

use super::{
    player::{Raw, Replaced, Running},
    world::{Address, Given, World, call, get, lock, memory, name, set, text, text_at},
};

/// What either menu did, in words of the test.
#[derive(Clone, Debug, PartialEq)]
enum Deed {
    Did(Change),
    Mode(bool),
    Hide,
    Pay,
}

/// What both are asked about.
#[derive(Clone, Debug, Default)]
struct Answers {
    weapon: Option<Weapon>,
    is_third_person: bool,
    is_dead: bool,
    vats_has_camera: bool,
    vats_is_open: bool,
    vats_is_busy: bool,
    points: f32,
}

static ANSWERS: Mutex<Option<Answers>> = Mutex::new(None);
static DEEDS: Mutex<Vec<Deed>> = Mutex::new(Vec::new());
/// The `FadeCallback` of each fade that is not over, with its number in the order in which they were made.
static CALLBACKS: Mutex<Vec<(usize, u32)>> = Mutex::new(Vec::new());

fn answer<R>(read: impl FnOnce(&Answers) -> R) -> R {
    read(lock(&ANSWERS).as_ref().expect("there are answers"))
}

fn note(deed: Deed) {
    lock(&DEEDS).push(deed);
}

extern "win64" fn nothing() -> usize {
    0
}

/// `IMenu::SetMenuCanBeVisible`
extern "win64" fn set_visible(menu: Address, is_visible: bool) {
    set(menu, VISIBLE, is_visible);
}
/// Behind what the game has of a menu.
const VISIBLE: usize = 0x180;

/// `UI::GetMenuOpen`
unsafe extern "win64" fn is_open(_: Address, menu: *const usize) -> bool {
    // SAFETY: the game gives a name.
    assert_eq!(text(unsafe { *menu }), "VATSMenu");
    answer(|answers| answers.vats_is_open)
}

/// `PlayerCamera::QCameraEquals`
extern "win64" fn camera_is(_: Address, state: u32) -> bool {
    assert_eq!(state, 12, "the number for V.A.T.S.");
    answer(|answers| answers.vats_has_camera)
}

extern "win64" fn is_third_person(_: Address) -> bool {
    answer(|answers| answers.is_third_person)
}

extern "win64" fn is_dead(_: Address, _: bool) -> bool {
    answer(|answers| answers.is_dead)
}

/// `SendUIMessage::ShowFaderMenu`
extern "win64" fn fade(
    darkens: bool,
    is_black: bool,
    seconds: f32,
    stays: bool,
    least: f32,
    callback: Address,
    blocks: bool,
    flags: u32,
) {
    assert!(is_black && stays == darkens && least == 0.0 && !blocks && flags == 1);
    // The message holds the callback.
    set(callback, 8, get::<u32>(callback, 8) + 1);
    let mut callbacks = lock(&CALLBACKS);
    let known = callbacks.iter().find(|(other, _)| *other == callback as usize).map(|(_, number)| *number);
    // A state of 1 is for one that has just begun.
    let is_first = get::<u32>(callback, 0x10) == 1;
    let number = match (known, is_first) {
        (Some(number), false) => number,
        (None, false) => VISITS.load(Ordering::Relaxed),
        (_, true) => VISITS.fetch_add(1, Ordering::Relaxed) + 1,
    };
    callbacks.push((callback as usize, number));
    note(Deed::Did(Change::Fade(Fade { darkens, seconds, number })));
}
/// How often the player has raised the weapon.
static VISITS: AtomicU32 = AtomicU32::new(0);

/// `SendHUDMessage::PushHudMode` and `SendHUDMessage::PopHudMode`
unsafe extern "win64" fn change_mode<const IS_ON: bool>(mode: *const usize) {
    // SAFETY: the game gives a mode, which is a name.
    assert_eq!(text(unsafe { *mode }), Mode::Scope.text());
    note(Deed::Mode(IS_ON));
}

/// `UIMessageQueue::AddMessage`
unsafe extern "win64" fn send(_: Address, menu: *const usize, kind: u32) {
    // SAFETY: the game gives a name.
    assert_eq!((text(unsafe { *menu }).as_str(), kind), ("ScopeMenu", 3));
    note(Deed::Hide);
}

/// `Actor::GetCurrentWeapon`, which gives the weapon and its changes. Here, every other one has changes.
unsafe extern "win64" fn weapon(_: Address, result: *mut [Address; 2], _: u32) -> *mut [Address; 2] {
    let made = answer(|answers| answers.weapon).map_or([std::ptr::null_mut(); 2], |Weapon { zoom, raising }| {
        let (weapon, changes) = (memory(0x300), memory(0x100));
        set(changes, 8, 1_000_u32);
        let has_changes = zoom.is_none_or(|zoom| zoom.overlay % 2 == 0);
        let (holder, [at_zoom, at_sights]) =
            if has_changes { (changes, [0x90, 0x98]) } else { (weapon, [0x228, 0x230]) };
        if let Some(zoom) = zoom {
            let data = memory(0x40);
            set(data, 0x24, zoom.overlay);
            set(data, 0x38, zoom.image.map_or(0, |image| image.id.0 as usize));
            set(holder, at_zoom, data);
        }
        if let Some(raising) = raising {
            let data = memory(0x30);
            set(data, 0x20, raising);
            set(holder, at_sights, data);
        }
        [weapon, if has_changes { changes } else { std::ptr::null_mut() }]
    });
    // SAFETY: the game has room for both.
    unsafe { result.write(made) };
    result
}

/// `ImageSpaceModifierInstanceForm::Trigger`
extern "win64" fn begin_effect(image: usize, strength: f32, _: usize) -> Address {
    assert_eq!(strength, 1.0);
    note(Deed::Did(Change::BeginEffect(Link::new(FormId(image as u32)))));
    let instance = memory(0x40);
    set(instance, 8, 1_000_u32);
    instance
}

/// `ImageSpaceModifierInstance::Stop`
extern "win64" fn end_effect(_: Address) {
    note(Deed::Did(Change::EndEffect));
}

/// `PlayerCamera::Force1stPerson` and `PlayerCamera::Force3rdPerson`
extern "win64" fn move_camera<const IS_THIRD: bool>(_: Address) {
    note(Deed::Did(if IS_THIRD { Change::ToThirdPerson } else { Change::ToFirstPerson }));
}

/// `TaskQueueInterface::QueueCullPlayerGeometry`
extern "win64" fn hide_player(_: Address, _: bool, is_hidden: bool) {
    note(Deed::Did(Change::ShowPlayer(!is_hidden)));
}

/// `Actor::HeavyBreath`
extern "win64" fn breathe(_: Address, subtype: u32, _: bool) {
    let breath = match subtype {
        0x6a => Breath::In,
        0x6b => Breath::Out,
        other => panic!("the subtype {other:x}"),
    };
    note(Deed::Did(Change::Breathe(breath)));
}

/// `PlayerCharacter::StopCurrentDialogue`
extern "win64" fn stop_talking(_: Address, _: bool) {
    note(Deed::Did(Change::StopTalking));
}

/// `ActorValueOwner::ModActorValue`
extern "win64" fn pay(_: Address, kind: u32, _: Address, amount: f32) {
    assert_eq!((kind, amount), (2, -7.0));
    note(Deed::Pay);
}

extern "win64" fn points(_: Address, _: Address) -> f32 {
    answer(|answers| answers.points)
}

/// `CombatFormulas::CalcScopeSteadyActionPointDrain`
extern "win64" fn price(_: Address, _: f32) -> f32 {
    -7.0
}

extern "win64" fn part_of<const PLACE: usize>(object: Address) -> Address {
    get(object, PLACE)
}

/// Our game.
struct Engine {
    answers: Answers,
    settings: Settings,
    messages: Vec<Message>,
    layers: Layers,
    is_steady: bool,
    /// What the game keeps in variables: see [`Theirs::switches`].
    looks_through: bool,
    simplifies: bool,
    deeds: Vec<Deed>,
}

impl Surroundings for Engine {
    fn messages(&mut self) -> &mut Vec<Message> {
        &mut self.messages
    }

    fn add_keys(&mut self, _: Context) {}

    fn remove_keys(&mut self, _: Context) -> bool {
        true
    }

    fn has_button_for(&self, _: Name) -> bool {
        false
    }

    fn uses_gamepad(&self) -> bool {
        false
    }

    fn tell(&mut self, _: Told) {}
}

impl BarHost for Engine {
    fn colors(&self) -> GameColors {
        GameColors::default()
    }

    fn ask_bar(&mut self, _: BarRequest) {}
}

impl Host for Engine {
    fn scope(&self) -> &Settings {
        &self.settings
    }

    fn weapon(&self) -> Option<Weapon> {
        self.answers.weapon
    }

    fn is_third_person(&self) -> bool {
        self.answers.is_third_person
    }

    fn is_dead(&self) -> bool {
        self.answers.is_dead
    }

    fn vats_is_busy(&self) -> bool {
        self.answers.vats_is_busy
    }

    fn vats_has_camera(&self) -> bool {
        self.answers.vats_has_camera
    }

    fn layers(&mut self) -> &mut Layers {
        &mut self.layers
    }

    fn is_steady(&mut self) -> &mut bool {
        &mut self.is_steady
    }

    fn pay_for_steadiness(&mut self) -> f32 {
        self.deeds.push(Deed::Pay);
        self.answers.points
    }

    fn change(&mut self, change: Change) {
        match change {
            Change::LooksThrough(is_so) => self.looks_through = is_so,
            Change::SimplifyFarThings(is_so) => self.simplifies = is_so,
            _ => self.deeds.push(Deed::Did(change)),
        }
    }
}

impl Engine {
    fn new() -> Self {
        Self {
            answers: Answers::default(),
            settings: Settings::default(),
            messages: Vec::new(),
            layers: Layers::default(),
            is_steady: false,
            looks_through: false,
            simplifies: true,
            deeds: Vec::new(),
        }
    }

    fn take_deeds(&mut self) -> Vec<Deed> {
        // Messages have a list of their own, and in the game their order among the other deeds does not matter.
        let messages = std::mem::take(&mut self.messages);
        let of_message = |message: &Message| match &message.payload {
            Payload::Hud(Order::SetMode { mode, is_on }) if *mode == Mode::Scope.name() => Deed::Mode(*is_on),
            _ => {
                assert_eq!((message.menu, message.kind), (GameMenu::Scope.name(), MessageKind::Hide));
                Deed::Hide
            }
        };
        let deeds = std::mem::take(&mut self.deeds);
        deeds.into_iter().chain(messages.iter().map(of_message)).collect()
    }
}

/// Deeds in an order that can be compared: messages come last, as ours are in a list of their own.
fn in_order(deeds: Vec<Deed>) -> Vec<Deed> {
    let is_message = |deed: &Deed| matches!(deed, Deed::Mode(_) | Deed::Hide);
    let (messages, others): (Vec<_>, Vec<_>) = deeds.into_iter().partition(is_message);
    others.into_iter().chain(messages).collect()
}

/// The frames of everything in a movie, but for the bar with buttons: only ours has taken it over here. Bars are
/// compared in `scaleform`.
fn frames(movie: &mut Running, object: &Object, found: &mut Vec<(String, u32)>) {
    let (name, frame) = (movie.member(object, "name").text(), movie.member(object, "currentFrame").unsigned());
    let name = if name.starts_with("instance") { String::new() } else { name.to_string() };
    if name == "ButtonHintInstance" {
        return;
    }
    found.push((name, frame));
    for index in 0..movie.member(object, "numChildren").unsigned() {
        if let Value::Object(child) = movie.invoke(object, "getChildAt", &[index.into()], &mut Nobody) {
            frames(movie, &child, found);
        }
    }
}

/// Lets a movie go on, and reads it.
fn frames_after_a_frame(movie: &mut Running) -> Vec<(String, u32)> {
    movie.advance(0.03, &mut Nobody);
    let root = movie.variable("root1").object().unwrap().clone();
    let mut found = Vec::new();
    frames(movie, &root, &mut found);
    found
}

/// The game's menu, with the player whom it changes.
struct Theirs {
    menu: Address,
    player: Address,
}

impl Theirs {
    const SIMPLIFIES: usize = 0x1_438c_4e46;

    fn new(movie: &mut Running, player: Address) -> Self {
        let menu = memory(0x200);
        let root = movie.variable("root1.ScopeMenuInstance");
        assert!(root.object().is_some(), "the movie has the menu");
        let raw: Raw = movie.raw(&root);
        set(menu, 0x20, raw);
        // So many users that it is never let go.
        set(menu, 0x8, 1_000_u32);
        set(player, 0xe01, 0_u8);
        // SAFETY: a `bool` in the image, which is on when the game begins.
        unsafe { (Self::SIMPLIFIES as *mut bool).write(true) };
        VISITS.store(0, Ordering::Relaxed);
        lock(&CALLBACKS).clear();
        lock(&DEEDS).clear();
        Self { menu, player }
    }

    /// Gives a key to the menu, and says whether that was for it.
    fn press(&self, action: &Action) -> bool {
        let (event, table, word) = (memory(0x80), memory(0x20), memory(0x10));
        set(table, 0x10, part_of::<0x60> as *const c_void);
        set(event, 0, table);
        set(word, 0, name(&action.name));
        set(event, 0x60, word);
        set(event, 0x38, [action.value, action.held]);
        call!(0x1_40bb_77b0, (Address, Address), self.menu.wrapping_byte_add(0x10), event);
        get::<u32>(event, 0x24) == 2
    }

    /// Does what `ScopeMenu::~ScopeMenu` does to the game.
    fn close(&self) {
        if get::<usize>(self.menu, 0xf0) != 0 {
            end_effect(self.menu);
        }
        set(self.player, 0xe01, get::<u8>(self.player, 0xe01) & !8);
    }

    fn give(&self, kind: u32, request: Option<Request>) -> Reaction {
        let (message, table) = (memory(0x20), memory(0x20));
        set(table, 0x10, part_of::<0x18> as *const c_void);
        set(message, 0, table);
        set(message, 0x8, name("ScopeMenu"));
        set(message, 0x10, kind);
        if let Some(request) = request {
            let data = memory(0x30);
            set(data, 0x28, number(request));
            set(message, 0x18, data);
        }
        match call!(0x1_40bb_7290, (Address, Address) -> u32, self.menu, message) {
            0 => Reaction::Handled,
            1 => Reaction::Refused,
            2 => Reaction::PassOn,
            other => panic!("the answer {other}"),
        }
    }

    /// Whether one sees it, whether the weapon is steady, whether the player looks through the scope, and whether meshes
    /// far away are simple.
    fn switches(&self) -> [bool; 4] {
        let player: u8 = get(self.player, 0xe01);
        // SAFETY: a `bool` in the image.
        let simplifies = unsafe { *(Self::SIMPLIFIES as *const bool) };
        [get(self.menu, VISIBLE), player & 8 != 0, player & 4 != 0, simplifies]
    }
}

/// The game's number for a request, a `ScopeReason`.
fn number(request: Request) -> u32 {
    match request {
        Request::Enter => 0,
        Request::Leave => 1,
        Request::ShowAtOnce => 2,
        Request::HideAtOnce => 3,
    }
}

fn any_answers(random: &mut Random) -> Answers {
    let mut one_in = |count| random.below(count) == 0;
    let (is_third_person, is_dead, vats_has_camera) = (one_in(2), one_in(8), one_in(8));
    let (vats_is_open, vats_is_busy, has_zoom) = (one_in(8), one_in(4), !one_in(4));
    let (has_image, has_weapon, has_raising) = (!one_in(3), !one_in(5), one_in(2));
    let image = has_image.then(|| Link::new(FormId(0x100 + random.below(5))));
    let zoom = has_zoom.then(|| Zoom { overlay: random.below(20), image, ..Zoom::default() });
    let raising = has_raising.then(|| random.unit() * 0.7);
    Answers {
        weapon: has_weapon.then_some(Weapon { zoom, raising }),
        is_third_person,
        is_dead,
        vats_has_camera,
        vats_is_open,
        vats_is_busy,
        points: random.signed_unit() * 50.0 + 30.0,
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn both_menus_look_through_the_scope() {
    let mut game = game();
    // SAFETY: the signatures, as far as arguments are looked at.
    let _replaced = unsafe {
        Replaced::new(
            &mut game,
            [
                (0x1_4210_f6c0, set_visible as *const c_void),
                (0x1_4204_2160, is_open as *const c_void),
                (0x1_4124_e7f0, camera_is as *const c_void),
                (0x1_412b_9410, fade as *const c_void),
                (0x1_40ae_1ff0, change_mode::<true> as *const c_void),
                (0x1_40ae_2030, change_mode::<false> as *const c_void),
                (0x1_4204_cb90, send as *const c_void),
                (0x1_40df_fd00, weapon as *const c_void),
                (0x1_4039_6840, begin_effect as *const c_void),
                (0x1_4039_6340, end_effect as *const c_void),
                // The same effect is stopped before it begins again, whoever began it.
                (0x1_4039_6c50, nothing as *const c_void),
                (0x1_4124_a230, move_camera::<false> as *const c_void),
                (0x1_4124_a520, move_camera::<true> as *const c_void),
                (0x1_40d5_e030, hide_player as *const c_void),
                (0x1_40d9_4090, breathe as *const c_void),
                // Nobody has a gamepad.
                (0x1_41b2_bf40, nothing as *const c_void),
                // `GameMenuBase::AdvanceMovie`, and which value is paid with.
                (0x1_4210_eed0, nothing as *const c_void),
                (0x1_40df_7770, nothing as *const c_void),
                (0x1_4066_1be0, price as *const c_void),
            ],
        )
    };
    let mut world = World::new(Given::default());
    let (player, table, values) = (world.player, get::<Address>(world.player, 0), memory(0x40));
    set(table, 0x308, stop_talking as *const c_void);
    set(table, 0x470, is_third_person as *const c_void);
    set(table, 0x600, is_dead as *const c_void);
    set(values, 0x8, points as *const c_void);
    set(values, 0x30, pay as *const c_void);
    set(player, 0x58, values);
    let vats = memory(0x80);
    world.set_global(0x1_458e_2a30, vats as u64);

    let files = Files::open(&["Fallout4 - Interface.ba2"]);
    let counts = game.with_scaleform(files, |_| {
        let mut random = Random::new(12);
        let mut counts = [0; 4];
        for round in 0..150 {
            compare(round, &mut random, player, vats, &mut counts);
        }
        counts
    });
    // So often one of both was seen, steady, looked through, and refused to close.
    assert!(counts.iter().all(|count| *count > 30), "{counts:?}");
}

/// Lets both do the same for a while, from opening to closing.
fn compare(round: u32, random: &mut Random, player: Address, vats: Address, counts: &mut [u32; 4]) {
    let [mut our_movie, mut their_movie] = [(); 2].map(|()| Running::open(r"Interface\ScopeMenu.swf"));
    let theirs = Theirs::new(&mut their_movie, player);

    let kind = scope::kind::<Engine>();
    let mut behavior: Behavior = kind.behavior;
    let mut engine = Engine::new();
    let mut ours = (kind.open)(&mut engine);

    let first = if random.below(5) == 0 { Request::ShowAtOnce } else { Request::Enter };
    for step in 0..40 {
        let answers = any_answers(random);
        *lock(&ANSWERS) = Some(answers.clone());
        set(vats, 0x40, u32::from(answers.vats_is_busy));
        engine.answers = answers.clone();
        let open: &[Name] = if answers.vats_is_open { &[GameMenu::Vats.name()] } else { &[] };
        let cursor = &mut Cursor::default();
        let reach = &mut Reach {
            movie: &mut our_movie,
            engine: &mut engine,
            behavior: &mut behavior,
            cursor,
            open,
            functions: &[],
            added: &[],
        };

        let choice = if step == 0 { 100 } else { random.below(12) };
        let mut is_over = false;
        let what = match choice {
            100 => {
                let message = first.message(MessageKind::Show);
                assert_eq!(ours.receive(&message, reach), theirs.give(1, Some(first)));
                format!("show {first:?}")
            }
            0..2 => {
                let request = [Request::Enter, Request::Leave][random.below(2) as usize];
                let message = request.message(MessageKind::Update);
                assert_eq!(ours.receive(&message, reach), theirs.give(0, Some(request)));
                format!("update {request:?}")
            }
            2..7 => {
                // Mostly the first fade is over first.
                let mut callbacks = lock(&CALLBACKS);
                if callbacks.is_empty() {
                    continue;
                }
                let index = if random.below(4) == 0 { random.below(callbacks.len() as u32) as usize } else { 0 };
                let (callback, number) = callbacks.remove(index);
                drop(callbacks);
                // `FadeCallback::OnFadeComplete`
                call!(0x1_40bb_8190, (Address), callback as Address);
                ours.receive(&faded(number), reach);
                format!("the fade {number} is over")
            }
            7..9 => {
                let (value, held) = ([0.0, 1.0][random.below(2) as usize], [0.0, 0.3][random.below(2) as usize]);
                let name = Name::new(["Steady", "Jump"][usize::from(random.below(5) == 0)]);
                let action = Action { name, value, held, is_forbidden: false };
                assert_eq!(ours.act(&action, reach), theirs.press(&action));
                format!("{action:?}")
            }
            9..11 => {
                ours.update(0.03, reach);
                // `ScopeMenu::AdvanceMovie`
                call!(0x1_40bb_76f0, (Address, f32, u64), theirs.menu, 0.03, 0);
                "a frame".into()
            }
            _ => {
                let request = (random.below(4) == 0).then_some(Request::HideAtOnce);
                let message = match request {
                    Some(request) => request.message(MessageKind::Hide),
                    None => Message { menu: GameMenu::Scope.name(), kind: MessageKind::Hide, payload: Payload::None },
                };
                let reaction = theirs.give(3, request);
                assert_eq!(ours.receive(&message, reach), reaction);
                counts[3] += u32::from(reaction == Reaction::Refused);
                is_over = reaction != Reaction::Refused;
                if is_over {
                    theirs.close();
                }
                format!("hide {request:?}")
            }
        };

        let deeds = engine.take_deeds();
        let where_it_is = format!("round {round}, step {step}: {what}, {answers:?}");
        assert_eq!(in_order(deeds), in_order(std::mem::take(&mut *lock(&DEEDS))), "{where_it_is}");
        let switches = [!behavior.is_hidden, engine.is_steady, engine.looks_through, engine.simplifies];
        assert_eq!(switches, theirs.switches(), "{where_it_is}");
        for (count, is) in counts.iter_mut().zip(switches).take(3) {
            *count += u32::from(is);
        }
        let [ours, theirs] = [&mut our_movie, &mut their_movie].map(frames_after_a_frame);
        assert_eq!(ours, theirs, "{where_it_is}");
        if is_over {
            assert_eq!(engine.layers.held().count(), 0);
            return;
        }
        let allowed = engine.layers.held().next().expect("there is a layer").1.allowed;
        assert_ne!(allowed, Allowed::ALL);
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_end_of_an_old_fade_says_nothing() {
    let files = Files::open(&["Fallout4 - Interface.ba2"]);
    game().with_scaleform(files, |_| {
        let mut movie = Running::open(r"Interface\ScopeMenu.swf");
        let (kind, mut engine) = (scope::kind::<Engine>(), Engine::new());
        let mut behavior = kind.behavior;
        let [mut old, mut new] = [(); 2].map(|()| (kind.open)(&mut engine));
        let cursor = &mut Cursor::default();
        let (movie, engine, behavior) = (&mut movie, &mut engine, &mut behavior);
        let reach = &mut Reach { movie, engine, behavior, cursor, open: &[], functions: &[], added: &[] };
        let [first, second] = [&mut old, &mut new].map(|menu| {
            menu.receive(&Request::Enter.message(MessageKind::Update), reach);
            match reach.engine.take_deeds()[..] {
                [Deed::Did(Change::Fade(Fade { darkens: true, number, .. }))] => number,
                ref other => panic!("{other:?}"),
            }
        });
        new.receive(&faded(first), reach);
        assert!(reach.behavior.is_hidden && reach.engine.take_deeds().is_empty());
        new.receive(&faded(second), reach);
        assert!(!reach.behavior.is_hidden);
    });
}

/// Texts, and what is allowed or not: which bits, whether, and who says so.
type Asked = (Vec<String>, Vec<(u32, bool, u32)>);
/// What `ScopeMenu::ScopeMenu` asked for: file, root, button bar, and the layer for the input.
static ASKED: Mutex<Asked> = Mutex::new((Vec::new(), Vec::new()));

unsafe extern "win64" fn load_movie(
    _: Address,
    _: Address,
    _: Address,
    file: *const c_char,
    root: *const c_char,
) -> bool {
    lock(&ASKED).0.extend([file, root].map(text_at));
    true
}

unsafe extern "win64" fn hold(place: *mut Address, _: Address) {
    // SAFETY: the game gives the place.
    unsafe { place.write(memory(0xb0)) };
}

unsafe extern "win64" fn add_bar(menu: Address, _: Address, path: *const c_char, color: u32) {
    assert_eq!(color, 2, "the color of the HUD");
    lock(&ASKED).0.push(text_at(path));
    // `SetUpButtonBar` says so itself.
    set(menu, 0x58, get::<u32>(menu, 0x58) | 0x4_0000);
}

unsafe extern "win64" fn add_layer(_: Address, place: *mut Address, text: *const c_char) -> *mut Address {
    lock(&ASKED).0.push(text_at(text));
    // SAFETY: the game gives the place.
    unsafe { place.write(memory(0x10)) };
    place
}

/// `BSInputEnableManager::EnableUserEvent` and `BSInputEnableManager::EnableOtherEvent`
extern "win64" fn allow(_: Address, _: u32, bits: u32, is_allowed: bool, sender: u32) {
    lock(&ASKED).1.push((bits, is_allowed, sender));
}

#[test]
#[ignore = "needs the game's executable"]
fn the_menu_behaves_the_same() {
    let mut game = game();
    // SAFETY: the signatures, as far as arguments are looked at.
    let _replaced = unsafe {
        Replaced::new(
            &mut game,
            [
                (0x1_4210_f6c0, set_visible as *const c_void),
                (0x1_4211_0ad0, load_movie as *const c_void),
                (0x1_40b0_6da0, hold as *const c_void),
                (0x1_40b3_26d0, add_bar as *const c_void),
                (0x1_41b2_0a70, add_layer as *const c_void),
                (0x1_41b2_1ea0, allow as *const c_void),
                (0x1_41b2_1fc0, allow as *const c_void),
                // `Interface3D::Renderer::Create`: nothing is drawn.
                (0x1_40ae_59b0, nothing as *const c_void),
                (0x1_41ca_40a0, nothing as *const c_void),
                (0x1_41ca_4100, nothing as *const c_void),
                (0x1_41b2_0890, nothing as *const c_void),
            ],
        )
    };
    let mut world = World::new(Given::default());
    // All menus take their first model from the `FlatScreenModel`.
    world.set_global(0x1_45a6_00f0, memory(0x1000) as u64);
    *lock(&ASKED) = Default::default();
    let menu = memory(0x200);
    set(menu, VISIBLE, true);
    call!(0x1_40bb_6df0, (Address, Address) -> Address, menu, memory(0x20));

    let kind = scope::kind::<Engine>();
    let (texts, allowed) = std::mem::take(&mut *lock(&ASKED));
    let layer = "Scope Menu Input Layer";
    assert_eq!(texts, [&*kind.movie, "_root.ScopeMenuInstance", "ButtonHintInstance", layer]);
    assert_eq!(allowed, [(0x120, false, 2), (0x20, false, 2)]);
    // Shown under the menu that stops the game, drawn on a model, and with buttons.
    assert_eq!(get::<u32>(menu, 0x58) & 0x24_8000, 0x24_8000);
    assert_eq!(kind.behavior.features, Features::SHOWN_UNDER_PAUSE | Features::HAS_BUTTONS);
    assert_eq!((get::<u8>(menu, 0x64), kind.behavior.depth), (3, Depth::Scope));
    assert_eq!((get::<u32>(menu, 0x68), kind.behavior.keys), (17, Some(Context::Scope)));
    assert_eq!(kind.behavior.surface, Surface::Model(Name::new(&text(get(menu, 0x48)))));
    assert_eq!(kind.behavior.is_hidden, !get::<bool>(menu, VISIBLE));
    let _: Settings = game.settings(0);
}

/// The default object whose sound was played.
static PLAYED: Mutex<usize> = Mutex::new(0);

extern "win64" fn play(sound: usize, _: bool) {
    *lock(&PLAYED) = sound;
}

#[test]
#[ignore = "needs the game's executable"]
fn weapons_sound_the_same() {
    /// Where the default objects for these sounds begin, and how large each is.
    const FIRST: usize = 0x1_459d_d990;
    const SIZE: usize = 0x38;
    /// The names of the game's default objects, in their order in memory.
    const OBJECTS: [&str; 20] = [
        "DefaultIn",
        "DefaultOut",
        "WeaponAIn",
        "WeaponAOut",
        "WeaponBIn",
        "WeaponBOut",
        "WeaponCIn",
        "WeaponCOut",
        "WeaponDIn",
        "WeaponDOut",
        "WeaponEIn",
        "WeaponEOut",
        "WeaponFIn",
        "WeaponFOut",
        "WeaponAKeyword",
        "WeaponBKeyword",
        "WeaponCKeyword",
        "WeaponDKeyword",
        "WeaponEKeyword",
        "WeaponFKeyword",
    ];
    static KEYWORDS: Mutex<Vec<usize>> = Mutex::new(Vec::new());
    extern "win64" fn has_keyword(_: Address, keyword: usize, _: usize) -> bool {
        lock(&KEYWORDS).contains(&keyword)
    }

    let mut game = game();
    // SAFETY: the signature of `UIUtils::PlayMenuSound`.
    let _replaced = unsafe { Replaced::new(&mut game, [(0x1_412b_e3f0, play as *const c_void)]) };
    let mut world = World::new(Given::default());
    for index in 0..OBJECTS.len() {
        // Each object gets a form with a number of its own, which begins with 1.
        world.set_global(FIRST + index * SIZE + 0x20, index as u64 + 1);
    }
    let (weapon, table) = (memory(0x200), memory(0x20));
    set(table, 0x8, has_keyword as *const c_void);
    set(weapon, 0x158, table);
    for bits in 0..64_usize {
        let has = |index: usize| bits >> index & 1 != 0;
        *lock(&KEYWORDS) = (0..6).filter(|index| has(*index)).map(|index| 15 + index).collect();
        for (reason, is_raised) in [(0_u32, true), (1, false)] {
            // `ScopeMenu::PlayIronSightsSound`
            call!(0x1_40bb_7aa0, (Address, u32), weapon, reason);
            let ours = sight_sound(is_raised, |keyword| {
                let index = OBJECTS.iter().position(|object| keyword == format!("IronSightsSound{object}")).unwrap();
                has(index - 14)
            });
            assert_eq!(ours, format!("IronSightsSound{}", OBJECTS[*lock(&PLAYED) - 1]), "{bits:b} {is_raised}");
        }
    }
}
