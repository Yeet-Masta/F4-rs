//! The cross with favorites.

use std::{
    collections::BTreeSet,
    ffi::{CString, c_char, c_void},
    sync::Mutex,
};

use f4_forms::{FormId, Forms};
use f4_platform::input::{
    controls::Context,
    layers::{Actions, LayerId, Layers},
};
use f4_ui::{
    Menu,
    cursor::Cursor,
    favorites::{self, Bag, Favorites, Hindrances, PLACES, Place},
    menu::{Action, Reach, Surface},
    menus::favorites::{self as menu, Host},
    movie::{Input, screen::Fit},
    objects::color::GameColors,
    pipboy::{
        data::{Entry, Group, New, Tree, Value},
        items::page::Stack,
    },
};
use f4_world::{Message, Reference, ReferenceKey, References};
use proptest::prelude::*;

use super::{
    border::{
        Address, Changed, WORLD, World, call, check, get, global, heard, instead::nothing, lock, memory, name, rounds,
        say, set, set_colors, with_border,
    },
    ours::{Ours, Told, note, surroundings},
    shown::{differences, read_all},
    theirs::{Theirs, message},
};

const MENU: &str = "FavoritesMenu";
const ROOT: &str = "root1.Menu_mc";

/// Something that the player has, as the Pip-Boy lists it.
#[derive(Clone, Debug)]
struct Thing {
    key: i32,
    text: &'static str,
    count: u32,
    icon: u32,
    is_weapon: bool,
    /// The name of its ammunition, and how much of it there is, as a number or a text.
    ammo: Option<(&'static str, Result<u32, &'static str>)>,
}

fn any_thing() -> impl Strategy<Value = Thing> {
    let text = prop::sample::select(vec!["10mm Pistol", "Stimpak", "Ünïcode", "Nuka-Cola", "$TAKE", ""]);
    let count = prop_oneof![Just(1), 1..40_u32, Just(u32::MAX)];
    let shots = prop_oneof![(0..900_u32).prop_map(Ok), Just(Err("-"))];
    let ammo = prop::option::weighted(0.7, (prop::sample::select(vec!["10mm", ".38"]), shots));
    (-2..12, text, count, 0..60_u32, any::<bool>(), ammo).prop_map(|(key, text, count, icon, is_weapon, ammo)| Thing {
        key,
        text,
        count,
        icon,
        is_weapon,
        ammo,
    })
}

/// Things of which no two have the same place, as the game sees to it.
fn any_things() -> impl Strategy<Value = Vec<Thing>> {
    prop::collection::vec(any_thing(), 0..14).prop_map(|mut things| {
        let mut taken = BTreeSet::new();
        things.retain(|thing| thing.key < 0 || taken.insert(thing.key));
        things
    })
}

impl Thing {
    /// The number for weapons among the pages of the Pip-Boy, and that for ammunition among the kinds of damage.
    const WEAPONS: u32 = 2;
    const AMMUNITION: u32 = 10;

    /// What both trees have of it, besides its card.
    fn members(&self, number: u32) -> Vec<(&'static str, Value)> {
        vec![
            ("favorite", self.key.into()),
            ("formID", number.into()),
            ("text", self.text.into()),
            ("count", self.count.into()),
            ("favIconType", self.icon.into()),
            ("filterFlag", (if self.is_weapon { Self::WEAPONS } else { 8 }).into()),
        ]
    }

    /// The rows of its card: one about something else, and the one for ammunition.
    fn rows(&self) -> Vec<Vec<(&'static str, Value)>> {
        let mut rows = vec![vec![("text", "Weight".into()), ("value", 3.5.into()), ("ValueType", 2.into())]];
        rows.extend(self.ammo.map(|(text, shots)| {
            let (value, kind) = match shots {
                Ok(shots) => (shots.into(), 0),
                Err(text) => (text.into(), 1),
            };
            vec![
                ("damageType", Self::AMMUNITION.into()),
                ("text", text.into()),
                ("value", value),
                ("ValueType", kind.into()),
            ]
        }));
        rows
    }
}

/// The number of the first thing's form. The others follow.
const FIRST_FORM: u32 = 0x1000;

/// Our tree of the Pip-Boy.
fn our_tree(things: &[Thing]) -> Tree {
    fn fill(tree: &mut Tree, object: Entry, members: Vec<(&'static str, Value)>) {
        for (name, value) in members {
            tree.insert(object, f4_core::name::Name::new(name), value);
        }
    }
    let named = f4_core::name::Name::new;
    let mut tree = Tree::default();
    let group = tree.group(Group::Inventory);
    let lines = tree.insert(group, named("43"), New::List);
    let order = tree.insert(group, named("sortedIDS"), New::List);
    for (number, thing) in (FIRST_FORM..).zip(things) {
        let line = tree.push(lines, New::Object);
        fill(&mut tree, line, thing.members(number));
        let stacks = tree.insert(line, named("StackID"), New::List);
        tree.push(stacks, 0_u32);
        let card = tree.insert(line, named("itemCardInfoList"), New::List);
        for members in thing.rows() {
            let row = tree.push(card, New::Object);
            fill(&mut tree, row, members);
        }
        tree.push(order, line.number());
    }
    tree
}

/// The game's tree of the Pip-Boy, made by its own functions.
struct TheirTree {
    /// The `PipboyDataManager`, which the game finds.
    manager: Address,
    _global: Changed<Address>,
}

impl TheirTree {
    fn new() -> Self {
        const GLOBAL: usize = 0x1_458d_0af0;
        let manager = memory(0x1000);
        call!(0x1_40c0_5b80, (Address) -> Address, manager);
        Self { manager, _global: Changed::new(GLOBAL, manager) }
    }

    /// Adds a value, a list or an object to an object.
    fn insert(object: Address, member: &str, new: New) -> Address {
        let member = name(member);
        let create = |function, value: *const c_void| call!(function, (Address, *const usize, *const c_void) -> Address, object, &member, value);
        match new {
            New::Value(Value::Integer(value)) => create(0x1_40c1_54b0, (&raw const value).cast()),
            New::Value(Value::Unsigned(value)) => create(0x1_40c1_5550, (&raw const value).cast()),
            New::Value(Value::Number(value)) => create(0x1_40c1_55f0, (&raw const value).cast()),
            New::Value(Value::Text(value)) => {
                let text = CString::new(&*value).unwrap();
                let mut made = 0_usize;
                call!(0x1_41b4_2740, (*mut usize, *const c_char) -> Address, &mut made, text.as_ptr());
                create(0x1_40c1_56a0, (&raw const made).cast())
            }
            New::List => create(0x1_40c0_6960, std::ptr::null()),
            New::Object => create(0x1_40c0_69e0, std::ptr::null()),
            New::Value(Value::Bool(_)) => unimplemented!("nothing here is true or false"),
        }
    }

    fn push_object(list: Address) -> Address {
        call!(0x1_40c1_52f0, (Address) -> Address, list)
    }

    /// Gives the Pip-Boy these things, in the place of those before.
    fn fill(&self, things: &[Thing]) {
        const ROOT: usize = 8;
        /// The list with all lines.
        const LINES: usize = 0x4a8;
        static LISTS: Mutex<u32> = Mutex::new(0);

        // Each list has another name, as nothing else of the group is of interest.
        let number = {
            let mut lists = lock(&LISTS);
            *lists += 1;
            *lists
        };
        let list = Self::insert(self.manager + ROOT, &format!("Things{number}"), New::List);
        let mut lines = Vec::new();
        for (number, thing) in (FIRST_FORM..).zip(things) {
            let line = Self::push_object(list);
            for (member, value) in thing.members(number) {
                Self::insert(line, member, value.into());
            }
            let card = Self::insert(line, "itemCardInfoList", New::List);
            for members in thing.rows() {
                let row = Self::push_object(card);
                for (member, value) in members {
                    Self::insert(row, member, value.into());
                }
            }
            lines.push(line);
        }
        set(self.manager, LINES + 0x10, lines.len() as u32);
        set(self.manager, LINES, lines.leak().as_ptr());
    }
}

/// What the player has now, for [`instead::use_at`].
static THINGS: Mutex<Vec<Thing>> = Mutex::new(Vec::new());
/// Which actions the game's layer allows, if there is one.
static ALLOWED: Mutex<Option<u32>> = Mutex::new(None);

mod instead {
    use super::*;

    /// `FavoritesManager::UseQuickkeyItem`, which has tests of its own.
    pub extern "win64" fn use_at(_: Address, place: u32) -> bool {
        let used = lock(&THINGS).iter().position(|thing| thing.key == place.cast_signed());
        if let Some(index) = used {
            say(format!("use {:x}", FIRST_FORM as usize + index));
        }
        used.is_some()
    }

    /// `BSInputEnableManager::AllocateNewLayer`
    pub extern "win64" fn new_layer(_: Address, layer: *mut Address, name: *const c_char) -> *mut Address {
        say(format!("layer {}", super::super::border::text_at(name)));
        *lock(&ALLOWED) = Some(!0);
        // SAFETY: the game gives a place for the address of a layer. Somebody else uses it too, so that it is not freed.
        unsafe { layer.write(memory(0x10)) };
        layer
    }

    /// `BSInputEnableManager::EnableUserEvent`
    pub extern "win64" fn allow(_: Address, _: u32, actions: u32, is_allowed: bool, _: u32) {
        let mut allowed = lock(&ALLOWED);
        let before = allowed.expect("there is a layer");
        *allowed = Some(if is_allowed { before | actions } else { before & !actions });
    }

    /// `BSInputEnableLayer::DecRef`
    pub extern "win64" fn release(_: Address) -> u32 {
        *lock(&ALLOWED) = None;
        1
    }

    /// Makes what all groups of the Pip-Boy have in common, as what they read from the game is not there.
    pub extern "win64" fn make_group(group: usize, throttle: usize, value: usize) -> usize {
        call!(0x1_40c0_5010, (usize, usize, usize) -> usize, group, throttle, value)
    }
}

/// The key of somebody in the world. Another number is somebody else.
fn somebody(number: u32) -> ReferenceKey {
    let mut references = References::default();
    let keys: Vec<_> = (0..=number).map(|id| references.add(Reference::object(FormId(id + 1))).unwrap()).collect();
    keys[number as usize]
}

/// Our game, as far as the cross asks it.
struct Engine {
    messages: Vec<Message>,
    things: Vec<Thing>,
    tree: Tree,
    favorites: Favorites,
    layers: Layers,
    forms: Forms,
    player: ReferenceKey,
    hindrances: Hindrances,
    colors: GameColors,
}

impl Engine {
    fn new(things: &[Thing]) -> Self {
        let player = somebody(0);
        let mut favorites = Favorites::default();
        favorites.load_shots(&[7]);
        Self {
            messages: Vec::new(),
            things: things.to_vec(),
            tree: our_tree(things),
            favorites,
            layers: Layers::default(),
            forms: Forms::default(),
            player,
            hindrances: Hindrances::empty(),
            colors: GameColors::default(),
        }
    }

    fn thing(&self, object: FormId) -> &Thing {
        &self.things[(object.0 - FIRST_FORM) as usize]
    }
}
surroundings!(Engine);

impl Bag for Engine {
    fn tree(&self) -> &Tree {
        &self.tree
    }
    fn keys(&self, object: FormId) -> Vec<Option<i8>> {
        vec![i8::try_from(self.thing(object).key).ok()]
    }
    fn set_key(&mut self, _: Stack, _: Option<i8>) {
        unreachable!("the cross does not change keys");
    }
}

impl favorites::Host for Engine {
    fn forms(&self) -> &Forms {
        &self.forms
    }
    fn hindrances(&self) -> Hindrances {
        self.hindrances
    }
    fn weapon(&self) -> Option<Stack> {
        None
    }
    fn shots(&self) -> u32 {
        0
    }
    fn is_stimpak(&self, _: FormId) -> bool {
        false
    }
    fn heal_player(&mut self) {}
    fn load_next_weapon(&mut self, _: u32) {}
    fn toggle(&mut self, stack: Stack) -> bool {
        assert_ne!(self.favorites, Favorites::default(), "using a thing can change keys, so they have to be there");
        say(format!("use {:x}", stack.object.0));
        true
    }
    fn refresh_player(&mut self) {}
    fn keep_model(&mut self, _: Place, _: Option<Stack>) {}
    fn play(&mut self, sound: &str) {
        say(format!("sound {sound}"));
    }
    fn send(&mut self, message: Message) {
        note(&message);
    }
}

impl Host for Engine {
    fn favorites(&mut self) -> &mut Favorites {
        &mut self.favorites
    }
    fn layers(&mut self) -> &mut Layers {
        &mut self.layers
    }
    fn uses_gamepad(&self) -> bool {
        lock(&WORLD).uses_gamepad
    }
    fn player(&self) -> ReferenceKey {
        self.player
    }
    fn colors(&self) -> GameColors {
        self.colors
    }
}

/// Something that happens to both.
#[derive(Clone, Debug)]
enum Step {
    /// The player does something, which begins, goes on or ends.
    Act(&'static str, f32, f32),
    Input(Input),
    /// They have other things now.
    Things(Vec<Thing>),
    /// Somebody else has other things now, and nobody says that the player has these.
    Others(Vec<Thing>),
    /// The player chooses other colors.
    Recolor(GameColors),
    Wait(u32),
}

fn any_colors() -> impl Strategy<Value = GameColors> {
    let colors = prop::array::uniform8(prop::array::uniform3(0.0..=1.0_f32));
    colors.prop_map(|[hud, chosen, power_armor, warning, other_warning, behind, behind_chosen, behind_armor]| {
        GameColors {
            hud,
            chosen,
            power_armor,
            warning,
            other_warning,
            hud_background: behind,
            chosen_background: behind_chosen,
            power_armor_background: behind_armor,
        }
    })
}

fn any_step() -> impl Strategy<Value = Step> {
    let actions = ["Cancel", "Accept", "Activate", "PrimaryAttack", "Quickkeys", "QuickkeyUp", "QuickkeyLeft", "Jump"];
    let place = (300..980_u16, 100..620_u16).prop_map(|(x, y)| [x.into(), y.into()]);
    let button = any::<bool>().prop_map(|is_down| Input::MouseButton { button: 0, is_down });
    // Arrows, enter and others.
    let code = prop::sample::select(vec![13, 27, 37, 38, 39, 40, 49, 65]);
    let key = (code, any::<bool>()).prop_map(|(code, is_down)| Input::Key { code, is_down });
    prop_oneof![
        3 => (prop::sample::select(actions.to_vec()), prop::sample::select(vec![(1.0, 0.0), (1.0, 0.4), (0.0, 0.4)]))
            .prop_map(|(action, (value, held))| Step::Act(action, value, held)),
        6 => place.prop_map(|place| Step::Input(Input::MouseMoved(place))),
        4 => button.prop_map(Step::Input),
        6 => key.prop_map(Step::Input),
        2 => any_things().prop_map(Step::Things),
        1 => any_things().prop_map(Step::Others),
        1 => any_colors().prop_map(Step::Recolor),
        1 => (1..20_u32).prop_map(Step::Wait),
    ]
}

/// The number by which the game finds the player.
const PLAYER_NUMBER: u32 = 0x1234;

fn with_cross(action: impl FnOnce(&TheirTree)) {
    /// Where the game has the number of the player, and what knows their favorites.
    const NUMBER: usize = 0x1_45aa_4390;
    const MANAGER: usize = 0x1_45a5_fc90;
    /// The constructors of all groups of the Pip-Boy.
    const GROUPS: [usize; 11] = [
        0x1_40c4_05b0,
        0x1_40c3_f890,
        0x1_40c3_3450,
        0x1_40c0_b7d0,
        0x1_40c3_50a0,
        0x1_40c4_7d90,
        0x1_40c1_db40,
        0x1_40c2_3490,
        0x1_40c4_b8a0,
        0x1_40c3_ae40,
        0x1_40c4_4370,
    ];
    let mut functions = [(0, nothing as *const c_void); GROUPS.len() + 5];
    for (function, group) in functions.iter_mut().zip(GROUPS) {
        *function = (group, instead::make_group as *const c_void);
    }
    functions[GROUPS.len()..].copy_from_slice(&[
        (0x1_4126_fcb0, instead::use_at as *const c_void),
        (0x1_41b2_0a70, instead::new_layer as *const c_void),
        (0x1_41b2_1ea0, instead::allow as *const c_void),
        (0x1_41b2_2460, instead::release as *const c_void),
        // `BSTEventSource<PipboyValueChangedEvent>::Notify`
        (0x1_40c0_56c0, nothing as *const c_void),
    ]);
    with_border(functions, || {
        let _number = Changed::new(NUMBER, PLAYER_NUMBER);
        let _manager = Changed::new(MANAGER, memory(0x400));
        let _layers = Changed::new(global::LAYERS, memory(0x100));
        action(&TheirTree::new());
    });
}

/// Both sides, with the same things.
struct Both {
    ours: Ours<Engine>,
    theirs: Theirs,
}

impl Both {
    fn open(tree: &TheirTree, things: &[Thing], colors: GameColors, place: Option<u32>) -> Self {
        const CONSTRUCTOR: usize = 0x1_4127_1790;
        /// Where data of a message have a number.
        const NUMBER: usize = 0x28;

        set_colors(&colors);
        *lock(&THINGS) = things.to_vec();
        tree.fill(things);
        let theirs = Theirs::made_by(CONSTRUCTOR, ROOT);
        let data = place.map_or(0, |place| {
            let data = memory(0x30);
            set(data, NUMBER, place);
            data
        });
        assert_eq!(theirs.receive(message::SHOW, MENU, data), 0);
        let their_log = heard();

        let mut show = favorites::open(place.and_then(Place::new));
        if place.is_none() {
            show.payload = f4_world::Payload::None;
        }
        let ours = Ours::open(menu::kind::<Engine>(), Fit::ShowAll, show, Engine { colors, ..Engine::new(things) });
        let our_log = heard();
        assert_eq!(our_log, their_log.into_iter().filter(|line| !line.starts_with("layer")).collect::<Vec<_>>());
        Self { ours, theirs }
    }

    /// Lets something happen to both, and says what each side wanted then.
    fn step(&mut self, tree: &TheirTree, step: &Step) -> [Vec<String>; 2] {
        let Self { ours, theirs } = self;
        let mut is_taken = [false; 2];
        let mut frames = 1;
        match step {
            Step::Act(action, value, held) => is_taken[1] = theirs.act(action, *value, *held),
            Step::Input(input) => assert_eq!(theirs.input(*input), 0),
            Step::Things(things) => {
                *lock(&THINGS) = things.clone();
                tree.fill(things);
                theirs.receive(message::THINGS, MENU, things_of(PLAYER_NUMBER));
            }
            Step::Others(things) => {
                *lock(&THINGS) = things.clone();
                tree.fill(things);
                theirs.receive(message::THINGS, MENU, things_of(PLAYER_NUMBER + 1));
            }
            Step::Recolor(colors) => set_colors(colors),
            Step::Wait(more) => frames = *more,
        }
        (0..frames).for_each(|_| theirs.advance(FRAME));
        let their_log = heard();

        match step {
            Step::Act(action, value, held) => is_taken[0] = ours.act(action, *value, *held),
            Step::Input(input) => ours.input(*input),
            Step::Things(things) => {
                ours.engine.things.clone_from(things);
                ours.engine.tree = our_tree(things);
                ours.engine.messages.push(menu::things_changed(ours.engine.player));
            }
            Step::Others(things) => {
                ours.engine.things.clone_from(things);
                ours.engine.tree = our_tree(things);
                ours.engine.messages.push(menu::things_changed(somebody(1)));
            }
            Step::Recolor(colors) => ours.engine.colors = *colors,
            Step::Wait(_) => {}
        }
        (0..frames).for_each(|_| ours.frame(FRAME));
        let our_log = heard();
        assert_eq!(is_taken[0], is_taken[1], "who takes {step:?}");
        [our_log, their_log]
    }
}

const FRAME: f32 = 1.0 / 30.0;

/// The data of a message that somebody has other things now.
fn things_of(owner: u32) -> Address {
    let data = memory(0x20);
    set(data, 0x18, owner);
    data
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_cross_shows_and_does_the_same() {
    with_cross(|tree| {
        let place = prop::option::of(0..13_u32);
        // The movie has other buttons for a gamepad.
        let cases = (any::<bool>(), any_things(), any_colors(), place, prop::collection::vec(any_step(), 1..30));
        check(rounds(30), &cases, |(uses_gamepad, things, colors, place, steps)| {
            *lock(&WORLD) = World { open: Vec::new(), uses_gamepad };
            let mut both = Both::open(tree, &things, colors, place);
            let layer: LayerId = both.ours.engine.layers.held().last().expect("the cross has a layer").0;
            let allowed = both.ours.engine.layers.allowed_by(layer).actions;
            prop_assert_eq!(Some(allowed), lock(&ALLOWED).map(Actions::from_bits_retain));
            for step in &steps {
                let [ours, theirs] = both.step(tree, step);
                prop_assert_eq!(ours, theirs, "{:?}", step);
                let ours = read_all(&mut both.ours.movie.borrow_mut());
                let different = differences(&ours, &read_all(&mut both.theirs.movie));
                prop_assert!(different.is_empty(), "after {step:?}: {different:?}");
            }
            let Both { ours, theirs } = both;
            theirs.receive(message::HIDE, MENU, 0);
            theirs.close();
            let their_log = heard();
            ours.close();
            prop_assert_eq!(heard(), their_log);
            prop_assert_eq!(*lock(&ALLOWED), None);
            Ok(())
        });
    });
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_cross_is_the_same_kind_of_menu() {
    with_cross(|tree| {
        for uses_gamepad in [false, true] {
            *lock(&WORLD) = World { open: Vec::new(), uses_gamepad };
            let both = Both::open(tree, &[], GameColors::default(), None);
            let (mut ours, theirs) = (both.ours.behavior(), both.theirs.behavior());
            // Ours decides some of it when it opens.
            let mut menu = menu::FavoritesMenu::default();
            let mut reach = Reach {
                movie: &mut Told,
                engine: &mut Engine::new(&[]),
                behavior: &mut ours,
                cursor: &mut Cursor::default(),
                open: &[],
                functions: &[],
                added: &[],
            };
            menu.receive(&favorites::open(None), &mut reach);
            heard();
            assert!(matches!(ours.surface, Surface::Model(_)));
            assert_eq!(ours.keys, Some(Context::Menu));
            assert_eq!(f4_ui::menu::Behavior { surface: theirs.surface, ..ours }, theirs);
            for action in ["PrimaryAttack", "SecondaryAttack", "Cancel", "Jump"] {
                let forbidden =
                    Action { name: f4_core::name::Name::new(action), value: 1.0, held: 0.0, is_forbidden: true };
                assert_eq!(f4_ui::Menu::<Engine>::wants(&menu, &forbidden), both.theirs.wants_forbidden(action));
            }
            both.theirs.close();
        }
    });
}

#[test]
#[ignore = "needs the game's executable and files"]
fn keys_mean_the_same() {
    /// `FavoritesManager::GetQuickkeyIndexFromString`, and `HandleEvent` for a button.
    const PLACE: usize = 0x1_4127_1480;
    const TAKE: usize = 0x1_4126_f930;
    extern "win64" fn open(menu: Address, number: u32, place: u32) {
        assert_eq!(number, 1, "the number for opening");
        say(format!("{} Show Unsigned({place})", super::border::name_at(menu)));
    }
    with_border([(0x1_4204_f590, open as *const c_void), (0x1_4126_fcb0, instead::use_at as *const c_void)], || {
        let all: Vec<_> = (0..14).map(|number| format!("Quickkey{number}")).collect();
        let others = ["QuickkeyUp", "QuickkeyDown", "QuickkeyLeft", "QuickkeyRight", "Quickkeys"];
        // Only the last place has something, so that the others make the sound for nothing.
        *lock(&THINGS) = vec![Thing { key: 11, text: "", count: 1, icon: 0, is_weapon: false, ammo: None }];
        let things = lock(&THINGS).clone();
        for action in all.iter().map(String::as_str).chain(others) {
            let place = call!(PLACE, (Address, *const usize) -> u32, 0, &name(action));
            let wish = favorites::Wish::of(f4_core::name::Name::new(action));
            let used = if let Some(favorites::Wish::Use(place)) = wish { place.number() } else { PLACES };
            assert_eq!(used, place as usize, "{action}");
            if wish.is_none() {
                // The manager does not want it.
                continue;
            }
            for (value, held) in [(1.0, 0.0), (0.0, 0.5)] {
                let event = memory(0x40);
                set(event, 0, 0x1_42d1_e238_usize);
                set(event, 0x28, name(action));
                set(event, 0x38, [value, held]);
                // The part of the manager that hears of buttons has the rest in front of it.
                call!(TAKE, (Address, Address), memory(0x400) + 0x10, event);
                let theirs = (get::<u32>(event, 0x24) == 2, heard());
                let mut engine = Engine::new(&things);
                let action = Action { name: f4_core::name::Name::new(action), value, held, is_forbidden: false };
                let is_taken = Favorites::default().act(&action, &mut engine);
                assert_eq!((is_taken, heard()), theirs, "{action:?}");
            }
        }
    });
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_same_keeps_the_player_from_favorites() {
    /// `FavoritesManager::ShouldHandleEvent`, which has a part of the manager as its first argument.
    const WANTS: usize = 0x1_4126_f6c0;
    const PART: usize = 0x10;
    /// Whether the manager knows that the HUD lists what is in a container.
    const LISTS: usize = 0x2b0;
    /// How many menus that stop time are open, for what has all menus.
    const MENUS: usize = 0x1e0;
    /// Where somebody has whether they live, and the bits for it.
    const LIFE: usize = 0x130;
    const LIFE_SHIFT: u32 = 17;
    static HINDRANCES: Mutex<Hindrances> = Mutex::new(Hindrances::empty());

    extern "win64" fn is_allowed(_: Address, feature: u32) -> bool {
        assert_eq!(feature, f4_platform::input::layers::Features::FAVORITES.bits());
        !lock(&HINDRANCES).contains(Hindrances::SWITCHED_OFF)
    }
    extern "win64" fn can_change_view(_: Address) -> bool {
        !lock(&HINDRANCES).contains(Hindrances::FIXED_VIEW)
    }
    extern "win64" fn has_camera(_: Address, state: u32) -> bool {
        assert_eq!(state, 12, "the camera for talking");
        lock(&HINDRANCES).contains(Hindrances::DIALOGUE)
    }
    /// Copies the list of what is in a container, which is empty here.
    extern "win64" fn copy_list(to: *mut [u8; 0xb8], _: Address) {
        // SAFETY: the game gives a place for a copy of this size.
        unsafe { to.write([0; 0xb8]) };
    }
    extern "win64" fn is_building() -> bool {
        lock(&HINDRANCES).contains(Hindrances::WORKSHOP)
    }
    with_border(
        [
            (0x1_41b2_0d70, is_allowed as *const c_void),
            (0x1_40f4_2a90, can_change_view as *const c_void),
            (0x1_4124_e7f0, has_camera as *const c_void),
            (0x1_401e_f270, is_building as *const c_void),
            (0x1_40a8_f960, copy_list as *const c_void),
        ],
        || {
            let (menus, player) = (memory(0x400), memory(0x1000));
            let _globals = [Changed::new(global::MENUS, menus), Changed::new(global::PLAYER, player)];
            let manager = memory(0x400);
            let mut engine = Engine::new(&[]);
            for bits in 0..=Hindrances::all().bits() {
                let hindrances = Hindrances::from_bits_truncate(bits);
                *lock(&HINDRANCES) = hindrances;
                *lock(&WORLD) = World {
                    open: if hindrances.contains(Hindrances::IS_OPEN) { vec![MENU.to_owned()] } else { Vec::new() },
                    uses_gamepad: false,
                };
                set(menus, MENUS, u32::from(hindrances.contains(Hindrances::PAUSE)));
                set(manager, LISTS, hindrances.contains(Hindrances::CONTAINER));
                engine.hindrances = hindrances;
                // 1 is for somebody who dies, 2 for the dead, and others live.
                let lives = if hindrances.contains(Hindrances::DEATH) { [1, 2] } else { [0, 3] };
                for (life, action) in lives.into_iter().zip(["Quickkey3", "QuickkeyUp"]) {
                    set(player, LIFE, life << LIFE_SHIFT);
                    let event = memory(0x40);
                    set(event, 0, 0x1_42d1_e238_usize);
                    set(event, 0x28, name(action));
                    let theirs = call!(WANTS, (Address, Address) -> bool, manager + PART, event);
                    let action =
                        Action { name: f4_core::name::Name::new(action), value: 1.0, held: 0.0, is_forbidden: false };
                    assert_eq!(Favorites::default().act(&action, &mut engine), theirs, "{hindrances:?}");
                }
            }
        },
    );
}
