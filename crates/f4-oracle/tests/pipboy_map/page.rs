//! The same in the movie, from the game's `PipboyMapMenu` and our page, and the same answers to what the movie calls.

use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    ffi::c_void,
    mem,
};

use f4_core::{name::Name, random::Random};
use f4_forms::{FormId, Link, world::World, world_location::WorldLocation};
use f4_oracle::game::Game;
use f4_platform::input::{controls::Context, gamepad::Side};
use f4_ui::{
    Calls, Movie, Object as MovieObject, Value,
    cursor::Cursor,
    menu::{MenuKind, Reach},
    movie::Input,
    pipboy::{
        Pipboy,
        arm::{Effect, Gesture, Wearer},
        data::{Group, Source},
        map::{
            Change, Corners, Guide, Known, Objective, Player, Settings, SettlementValue,
            page::{self, Area, MapPage, Mapmaker},
            source::MapSource,
            travel::{Obstacle, Survival, Traveler},
            way::{Goal, Way},
        },
        menu::{self, Event, Host, Part, Request},
    },
    stack::{self, Surroundings},
};
use f4_world::{Message, MessageKind, ReferenceKey, cell::CellStates, extra::MapMarker};
use glam::Vec2;

use super::{
    original::{call, field, nothing, set_field, with_replaced},
    stage::{Object, Stage, Thing, text_at, zeros},
    tree::{TheirMap, all_replaced, happen},
};

/// A movie that only keeps what it gets, for either side.
#[derive(Debug, Default)]
struct Screen {
    objects: Vec<Kept>,
    log: Vec<String>,
}

#[derive(Debug, Default)]
struct Kept {
    members: BTreeMap<String, Shown>,
    items: Vec<Shown>,
}

/// A value in a movie.
#[derive(Clone, Debug, PartialEq)]
enum Shown {
    Bool(bool),
    Integer(i32),
    Unsigned(u32),
    Number(f64),
    Text(String),
    /// An object, by its number. The first one has the number 1.
    Object(usize),
}

impl Screen {
    const INFO: usize = 1;
    const MAP: usize = 2;
    const LISTS: [&str; 2] = ["WorldMapMarkers", "LocalMapMarkers"];

    /// What the movie has when the map is opened.
    fn new() -> Self {
        let mut screen = Self::default();
        let [info, map] = [screen.create(), screen.create()];
        assert_eq!([info, map], [Self::INFO, Self::MAP]);
        for name in ["World", "Local"] {
            for part in ["MapMarkers", "MapNWCorner", "MapNECorner", "MapSWCorner"] {
                let object = screen.create();
                screen.set(info, &format!("{name}{part}"), Shown::Object(object));
            }
        }
        screen
    }

    fn create(&mut self) -> usize {
        self.objects.push(Kept::default());
        self.objects.len()
    }

    fn get(&self, object: usize) -> &Kept {
        &self.objects[object - 1]
    }

    fn set(&mut self, object: usize, name: &str, value: Shown) {
        self.objects[object - 1].members.insert(name.to_owned(), value);
    }

    fn kept(&self, object: usize, name: &str) -> Option<Shown> {
        self.get(object).members.get(name).cloned()
    }

    fn list(&self, name: &str) -> &[Shown] {
        let Some(Shown::Object(list)) = self.kept(Self::INFO, name) else { panic!("no {name}") };
        &self.get(list).items
    }

    /// The markers of a list by their numbers, and the lines between them. The order of both follows from hashes in the
    /// game.
    fn markers(
        &self,
        name: &str,
        tree: &f4_ui::pipboy::data::Tree,
    ) -> (BTreeMap<String, Vec<String>>, BTreeSet<[String; 2]>) {
        let mut markers = BTreeMap::new();
        let mut lines = BTreeSet::new();
        let place = |marker: &Shown| {
            let Shown::Object(marker) = marker else { panic!("no marker") };
            let Some(Shown::Unsigned(number)) = self.kept(*marker, "arrayIndex") else { panic!("no number") };
            let entry = f4_ui::pipboy::data::Entry::from_number(number);
            let id = |name| {
                tree.member(entry, Name::new(name)).and_then(|id| tree.value(id)).map(|id| format!("{name} {id:?}"))
            };
            // Of several markers of one location, either one can have the line.
            id("LocationFormId").or_else(|| id("LocationMarkerFormId")).unwrap_or_default()
        };
        for item in self.list(name) {
            let Shown::Object(marker) = item else { panic!("no marker") };
            let members = &self.get(*marker).members;
            if let Some(Shown::Object(to)) = members.get("workshopLinkedLocs") {
                for to in &self.get(*to).items {
                    let Shown::Unsigned(to) = to else { panic!("no index") };
                    lines.insert([place(item), self.list(name).get(*to as usize).map(place).unwrap_or_default()]);
                }
            }
            let shown = members.iter().filter(|(name, _)| *name != "workshopLinkedLocs");
            let shown = shown.map(|(name, value)| format!("{name}: {}", value.text())).collect();
            let number = members["arrayIndex"].text();
            assert!(markers.insert(number, shown).is_none(), "a marker is there twice");
        }
        (markers, lines)
    }

    /// All else that the map shows.
    fn rest(&self) -> Vec<String> {
        let mut rest = Vec::new();
        for (name, value) in &self.get(Self::INFO).members {
            match value {
                Shown::Object(_) if Self::LISTS.contains(&&**name) => {}
                Shown::Object(corner) => rest.push(format!("{name} {:?}", self.get(*corner).members)),
                value => rest.push(format!("{name} {}", value.text())),
            }
        }
        rest
    }
}

impl Shown {
    fn text(&self) -> String {
        match self {
            Self::Bool(value) => value.to_string(),
            Self::Integer(value) => value.to_string(),
            Self::Unsigned(value) => value.to_string(),
            Self::Number(value) => value.to_string(),
            Self::Text(value) => format!("{value:?}"),
            Self::Object(_) => "object".into(),
        }
    }
}

impl From<&Value> for Shown {
    fn from(value: &Value) -> Self {
        match value {
            Value::Bool(value) => Self::Bool(*value),
            Value::Integer(value) => Self::Integer(*value),
            Value::Unsigned(value) => Self::Unsigned(*value),
            Value::Number(value) => Self::Number(*value),
            Value::Text(value) => Self::Text(value.to_string()),
            Value::Object(object) => Self::Object(object.number() as usize),
            other => panic!("not shown: {other:?}"),
        }
    }
}

impl From<Shown> for Value {
    fn from(shown: Shown) -> Self {
        match shown {
            Shown::Bool(value) => value.into(),
            Shown::Integer(value) => value.into(),
            Shown::Unsigned(value) => value.into(),
            Shown::Number(value) => value.into(),
            Shown::Text(value) => value.as_str().into(),
            Shown::Object(object) => MovieObject::new(object as u64).into(),
        }
    }
}

fn line(function: &str, arguments: &[Shown]) -> String {
    let arguments: Vec<_> = arguments.iter().map(Shown::text).collect();
    format!("{function} {}", arguments.join(" "))
}

impl Movie for Screen {
    fn variable(&mut self, _: &str) -> Value {
        Value::Undefined
    }
    fn member(&mut self, object: &MovieObject, name: &str) -> Value {
        let object = object.number() as usize;
        if name == "length" {
            return (self.get(object).items.len() as u32).into();
        }
        self.kept(object, name).map_or(Value::Undefined, Value::from)
    }
    fn set_member(&mut self, object: &MovieObject, name: &str, value: Value) {
        self.set(object.number() as usize, name, Shown::from(&value));
    }
    fn create_object(&mut self, _: Option<&str>) -> Value {
        MovieObject::new(self.create() as u64).into()
    }
    fn create_array(&mut self, values: &[Value]) -> Value {
        let array = self.create();
        self.objects[array - 1].items = values.iter().map(Shown::from).collect();
        MovieObject::new(array as u64).into()
    }
    fn create_function(&mut self, _: &str) -> Value {
        Value::Undefined
    }
    fn elements(&mut self, _: &MovieObject) -> Vec<Value> {
        Vec::new()
    }
    fn invoke(&mut self, object: &MovieObject, function: &str, arguments: &[Value], _: &mut dyn Calls) -> Value {
        let arguments: Vec<_> = arguments.iter().map(Shown::from).collect();
        let object = object.number() as usize;
        match function {
            "splice" => self.objects[object - 1].items.clear(),
            "push" => self.objects[object - 1].items.extend(arguments),
            _ => {
                assert_eq!(object, Self::MAP);
                self.log.push(line(function, &arguments));
            }
        }
        Value::Undefined
    }
    fn input(&mut self, _: Input, _: &mut dyn Calls) {}
    fn advance(&mut self, _: f32, _: &mut dyn Calls) {}
    fn resize(&mut self, _: [u32; 2]) {}
}

// The game's side

/// What keeps the player from traveling, one bit for each question that the game asks.
#[derive(Clone, Copy, Debug, Default)]
struct Hindrances(u32);

/// The questions, in the order of [`Traveler`].
#[derive(Clone, Copy, Debug)]
enum Question {
    Mounted,
    Passenger,
    MountTravels,
    Enemies,
    Pursued,
    Wounds,
    Forbidden,
    Overloaded,
    InAir,
    KnockedOut,
    Restrained,
    InScene,
    Kept,
    CanLand,
    Survival,
    AllowsAll,
    /// The actor value that lets one travel with any load.
    AnyLoad,
}

impl Hindrances {
    fn has(self, question: Question) -> bool {
        self.0 >> question as u32 & 1 != 0
    }
}

thread_local! {
    /// The file with the picture of the world that the game has opened.
    static PICTURE: RefCell<String> = RefCell::default();
    static SCREEN: RefCell<Screen> = RefCell::default();
    static HINDRANCES: RefCell<Hindrances> = RefCell::default();
    static MOUNT: RefCell<Object> = const { RefCell::new(0) };
}

fn on_screen<R>(action: impl FnOnce(&mut Screen) -> R) -> R {
    SCREEN.with_borrow_mut(action)
}

mod instead {
    use super::*;

    /// A value of Scaleform. What is managed has the bit for that left out.
    unsafe fn read_value(value: Object) -> Shown {
        // SAFETY: the kind says what is there.
        unsafe {
            match field::<u32>(value, 8) & 0x8f {
                2 => Shown::Bool(field(value, 0x10)),
                3 => Shown::Integer(field(value, 0x10)),
                4 => Shown::Unsigned(field(value, 0x10)),
                5 => Shown::Number(field(value, 0x10)),
                6 => Shown::Text(text_at(field(value, 0x10))),
                8..=10 => Shown::Object(field(value, 0x10)),
                other => panic!("a value of kind {other}"),
            }
        }
    }

    /// Writes an object or a number for the game.
    pub unsafe fn write_value(value: Object, shown: &Shown) {
        thread_local!(static INTERFACE: Object = zeros(0x40));
        // SAFETY: the game has a place for a value.
        unsafe {
            set_field(value, 0, INTERFACE.with(|interface| *interface));
            match *shown {
                Shown::Unsigned(number) => {
                    set_field(value, 8, 4_u32);
                    set_field(value, 0x10, u64::from(number));
                }
                Shown::Object(object) => {
                    // Lists are arrays, and the map is something that is shown.
                    let is_list = on_screen(|screen| {
                        Screen::LISTS.iter().any(|list| screen.kept(Screen::INFO, list) == Some(shown.clone()))
                    });
                    set_field(
                        value,
                        8,
                        if is_list {
                            9_u32
                        } else if object == Screen::MAP {
                            10
                        } else {
                            8
                        },
                    );
                    set_field(value, 0x10, object);
                }
                ref other => panic!("not given to the game: {other:?}"),
            }
        }
    }

    pub unsafe extern "win64" fn get_member(_: usize, object: usize, name: *const u8, value: Object, _: bool) -> bool {
        let found = on_screen(|screen| screen.kept(object, &text_at(name)));
        // SAFETY: the game has a place for the value.
        found.inspect(|found| unsafe { write_value(value, found) }).is_some()
    }
    pub unsafe extern "win64" fn set_member(_: usize, object: usize, name: *const u8, value: Object, _: bool) -> bool {
        // SAFETY: the game gives a value.
        let value = unsafe { read_value(value) };
        on_screen(|screen| screen.set(object, &text_at(name), value));
        true
    }
    pub unsafe extern "win64" fn remove_items(_: usize, list: usize, first: u32, count: i32) -> bool {
        assert_eq!((first, count), (0, -1));
        on_screen(|screen| screen.objects[list - 1].items.clear());
        true
    }
    pub unsafe extern "win64" fn push(_: usize, list: usize, value: Object) -> bool {
        // SAFETY: the game gives a value.
        let value = unsafe { read_value(value) };
        on_screen(|screen| screen.objects[list - 1].items.push(value));
        true
    }
    pub unsafe extern "win64" fn count(_: usize, list: usize) -> u32 {
        on_screen(|screen| screen.get(list).items.len() as u32)
    }
    pub unsafe extern "win64" fn item(_: usize, list: usize, index: u32, value: Object) -> bool {
        let found = on_screen(|screen| screen.get(list).items[index as usize].clone());
        // SAFETY: the game has a place for the value.
        unsafe { write_value(value, &found) };
        true
    }
    pub unsafe extern "win64" fn create(_: usize, value: Object, _: usize, _: usize, _: u32) {
        let object = on_screen(Screen::create);
        // SAFETY: the game has a place for the value.
        unsafe { write_value(value, &Shown::Object(object)) };
    }
    pub unsafe extern "win64" fn invoke(
        _: usize,
        object: usize,
        _: usize,
        name: *const u8,
        arguments: Object,
        count: usize,
        _: bool,
    ) -> bool {
        assert_eq!(object, Screen::MAP);
        // SAFETY: the game gives so many values.
        let arguments: Vec<_> = (0..count).map(|index| unsafe { read_value(arguments + index * 0x20) }).collect();
        on_screen(|screen| screen.log.push(line(&text_at(name), &arguments)));
        true
    }
    pub unsafe extern "win64" fn assign(value: Object, other: Object) -> Object {
        // SAFETY: values of Scaleform without a count of who has them.
        unsafe { set_field(value, 0, field::<[u64; 4]>(other, 0)) };
        value
    }
    pub unsafe extern "win64" fn menu_sound(name: *const u8) {
        on_screen(|screen| screen.log.push(format!("sound {}", text_at(name))));
    }
    pub unsafe extern "win64" fn message(text: *const u8, sound: usize, _: bool, _: bool) {
        assert_eq!(sound, 0);
        on_screen(|screen| screen.log.push(format!("message {}", text_at(text))));
    }
    pub unsafe extern "win64" fn put_marker(_: Object, place: *const [f32; 3], space: Object) {
        // SAFETY: the game gives a place, and a world or a cell.
        let (place, id) = unsafe { (*place, field::<u32>(space, 0x14)) };
        assert_eq!(place[2], 0.0);
        on_screen(|screen| screen.log.push(format!("marker {} {} in {id:x}", place[0], place[1])));
    }
    pub unsafe extern "win64" fn remove_marker(_: Object) {
        on_screen(|screen| screen.log.push("no marker".into()));
    }
    pub unsafe extern "win64" fn tell(handle: *const u32, data: Object, chosen: u32, _: u32) {
        // SAFETY: the game gives a handle.
        let handle = unsafe { *handle };
        assert_ne!(data, 0);
        on_screen(|screen| screen.log.push(format!("changed {handle} {chosen}")));
    }
    /// Where the reference is now that somebody belongs to. Markers and doors never move here.
    pub unsafe extern "win64" fn location_now(reference: Object) -> Object {
        LOCATIONS.with_borrow(|all| all.get(&reference).copied().unwrap_or(0))
    }
    thread_local! {
        pub static LOCATIONS: RefCell<BTreeMap<Object, Object>> = RefCell::default();
        /// The ways between two things of the game.
        pub static WAYS: RefCell<BTreeMap<[Object; 2], Object>> = RefCell::default();
    }
    /// `BGSLocation::GetLinkedLocations`. `LocationLinks` keeps the same list, as `places.rs` compares.
    pub unsafe extern "win64" fn links(_: Object, links: Object) {
        type Allocate = unsafe extern "win64" fn(usize, usize, u32, bool) -> Object;
        let all = LINKS.with_borrow(Clone::clone);
        // SAFETY: the game has an array there, which it frees with its own memory manager.
        unsafe {
            let items =
                std::mem::transmute::<usize, Allocate>(0x1_41b0_efd0)(0x1_438c_c980, all.len() * 8 + 8, 0, false);
            for (index, link) in all.iter().enumerate() {
                set_field(items, index * 8, *link);
            }
            set_field(links, 0, items);
            set_field(links, 8, all.len() as u32);
            set_field(links, 0x10, all.len() as u32);
        }
    }
    thread_local! {
        pub static LINKS: RefCell<Vec<[u32; 2]>> = RefCell::default();
    }
    pub unsafe extern "win64" fn pathing_place(_: usize, place: Object, reference: Object) -> Object {
        // SAFETY: the game has room for a `BSPathingLocation`, of which this only uses the start.
        unsafe { set_field(place, 0, reference) };
        place
    }
    pub unsafe extern "win64" fn find_way(
        _: usize,
        from: Object,
        to: Object,
        way: Object,
        _: u32,
        _: f32,
        _: usize,
        _: u32,
    ) -> bool {
        // SAFETY: both are from `pathing_place`, and the way is one that the game made.
        unsafe {
            let ends = [field::<Object>(from, 0), field::<Object>(to, 0)];
            let found = WAYS.with_borrow(|ways| ways.get(&ends).copied());
            found.inspect(|found| set_field(way, 0, field::<[u64; 10]>(*found, 0))).is_some()
        }
    }
    /// `BSShaderManager::GetTexture`.
    pub unsafe extern "win64" fn open_picture(name: *const u8, _: bool, picture: *mut Object) {
        const COUNT: usize = 8;
        PICTURE.set(text_at(name));
        let opened = zeros(0x80);
        // SAFETY: the game has a place for the picture, and counts who holds it.
        unsafe {
            set_field(opened, COUNT, 100_u32);
            *picture = opened;
        }
    }
    pub unsafe extern "win64" fn no_way(way: Object) -> Object {
        // SAFETY: the size of a `TeleportPath`.
        unsafe { set_field(way, 0, [0_u64; 10]) };
        way
    }

    macro_rules! answers {
        ($($name:ident = $question:ident;)*) => {$(
            pub unsafe extern "win64" fn $name(_: usize, _: usize, _: usize, _: usize) -> bool {
                HINDRANCES.with_borrow(|all| all.has(Question::$question))
            }
        )*};
    }
    answers! {
        is_passenger = Passenger;
        is_mounted = Mounted;
        has_enemies = Enemies;
        is_pursued = Pursued;
        loses_health = Wounds;
        is_overloaded = Overloaded;
        is_in_air = InAir;
        is_knocked_out = KnockedOut;
        is_in_scene = InScene;
        can_land = CanLand;
    }
    pub unsafe extern "win64" fn is_allowed(_: usize, _: u32) -> bool {
        HINDRANCES.with_borrow(|all| !all.has(Question::Forbidden))
    }
    pub unsafe extern "win64" fn difficulty() -> u32 {
        HINDRANCES.with_borrow(|all| if all.has(Question::Survival) { 6 } else { 2 })
    }
    /// What the player does with others: rides on the mount.
    pub unsafe extern "win64" fn interaction(_: Object, found: *mut Object) -> bool {
        unsafe extern "win64" fn one() -> u32 {
            1
        }
        thread_local!(static INTERACTION: Object = {
            let (interaction, table) = (zeros(0x40), zeros(0x100));
            // SAFETY: an object with a table of functions.
            unsafe {
                set_field(table, 0x18, one as *const c_void);
                set_field(interaction, 0, table);
                set_field(interaction, 8, 0x1000_u32);
            }
            interaction
        });
        // SAFETY: the game has a place for it.
        unsafe { *found = INTERACTION.with(|interaction| *interaction) };
        true
    }
    pub unsafe extern "win64" fn mount(_: Object, found: *mut Object) -> bool {
        const COUNT: usize = 0x28;
        let mount = MOUNT.with_borrow(|mount| *mount);
        // SAFETY: the game has a place for it, and it counts who holds the mount. It lets it go itself.
        unsafe {
            set_field(mount, COUNT, field::<u32>(mount, COUNT) + 1);
            *found = mount;
        }
        true
    }
    pub unsafe extern "win64" fn place_in_list(_: Object, form: Object) -> i32 {
        // SAFETY: a reference, or nothing.
        if form != 0 && unsafe { field::<u32>(form, 0x14) } % 3 == 0 { 5 } else { -1 }
    }
}

fn page_replaced() -> Vec<(usize, *const c_void)> {
    let mut all = all_replaced();
    all.extend([
        (0x1_420a_8060, instead::get_member as *const c_void),
        (0x1_420d_05e0, instead::set_member as *const c_void),
        (0x1_420c_74f0, instead::remove_items as *const c_void),
        (0x1_420c_2970, instead::push as *const c_void),
        (0x1_420a_1e60, instead::count as *const c_void),
        (0x1_420a_5b50, instead::item as *const c_void),
        (0x1_420f_f480, instead::create as *const c_void),
        (0x1_420f_f050, instead::create as *const c_void),
        (0x1_420b_1d20, instead::invoke as *const c_void),
        (0x1_420b_9c80, nothing as *const c_void),
        (0x1_40a0_1aa0, instead::assign as *const c_void),
        (0x1_412b_e320, instead::menu_sound as *const c_void),
        (0x1_40ae_1e90, instead::message as *const c_void),
        (0x1_40ea_7220, instead::put_marker as *const c_void),
        (0x1_40ea_7250, instead::remove_marker as *const c_void),
        (0x1_40e9_6e20, instead::tell as *const c_void),
        (0x1_4040_eff0, instead::location_now as *const c_void),
        (0x1_4038_18a0, instead::links as *const c_void),
        (0x1_4076_8620, instead::pathing_place as *const c_void),
        (0x1_4076_ab60, instead::find_way as *const c_void),
        (0x1_4077_ff40, instead::no_way as *const c_void),
        (0x1_4078_0030, nothing as *const c_void),
        (0x1_4077_9cf0, nothing as *const c_void),
        (0x1_4077_9db0, nothing as *const c_void),
        (0x1_4248_91c0, nothing as *const c_void),
        (0x1_40e0_fe20, instead::is_passenger as *const c_void),
        (0x1_4002_4370, instead::is_mounted as *const c_void),
        (0x1_40f0_e900, instead::has_enemies as *const c_void),
        (0x1_40f0_6c10, instead::is_pursued as *const c_void),
        (0x1_40c6_bec0, instead::loses_health as *const c_void),
        (0x1_41b2_0d70, instead::is_allowed as *const c_void),
        (0x1_40d8_7240, instead::is_overloaded as *const c_void),
        (0x1_40d7_2930, instead::is_in_air as *const c_void),
        (0x1_40d8_9d90, instead::is_knocked_out as *const c_void),
        (0x1_4081_1870, instead::is_in_scene as *const c_void),
        (0x1_403f_74a0, instead::interaction as *const c_void),
        (0x1_40f1_c960, instead::mount as *const c_void),
        (0x1_40eb_aa70, instead::can_land as *const c_void),
        (0x1_40eb_06b0, instead::difficulty as *const c_void),
        // What the menu does for each page.
        (0x1_40b9_60f0, nothing as *const c_void),
        (0x1_40f4_2fe0, nothing as *const c_void),
        (0x1_40c0_64b0, nothing as *const c_void),
        (0x1_427d_61f0, instead::open_picture as *const c_void),
        // Names of pictures, and who shows them.
        (0x1_4211_4570, nothing as *const c_void),
        (0x1_4211_4450, nothing as *const c_void),
        (0x1_41b4_1ed0, nothing as *const c_void),
        (0x1_40d3_cbc0, nothing as *const c_void),
        (0x1_404b_07c0, instead::place_in_list as *const c_void),
    ]);
    all
}

/// The game's `PipboyMapMenu`.
struct TheirPage<'a> {
    game: &'a Game,
    page: Object,
}

impl<'a> TheirPage<'a> {
    const QUEST: usize = 0x50;
    const PLACE: usize = 0x54;
    /// Where the page is in the menu.
    const IN_MENU: usize = 0x1c0;

    fn new(game: &'a Game) -> Self {
        let page = zeros(0x300) + Self::IN_MENU;
        let info = zeros(0x20);
        // SAFETY: a value with the object of the movie, and the fields of the page.
        unsafe {
            instead::write_value(info, &Shown::Object(Screen::INFO));
            set_field(page, 8, info);
            set_field(page, 0x58, u32::MAX);
        }
        let map = zeros(0x20);
        // SAFETY: as above.
        unsafe { instead::write_value(map, &Shown::Object(Screen::MAP)) };
        call!(game, 0x1_40b8_5d60, (usize, usize), page, map);
        Self { game, page }
    }

    /// Has the menu turn to the page. `checks_travel` is what it finds out when it opens.
    fn enter(&self, checks_travel: Option<bool>) {
        const MAP: u32 = 3;
        const CHECKS_TRAVEL: usize = 0x25c;
        let menu = self.page - Self::IN_MENU;
        if let Some(checks_travel) = checks_travel {
            // SAFETY: a field of the menu.
            unsafe { set_field(menu, CHECKS_TRAVEL, checks_travel) };
        }
        call!(self.game, 0x1_40b9_5ca0, (usize, u32), menu, MAP);
    }

    /// Does what `PipboyMenu::Call` does for a function of the movie.
    fn call(&self, function: &str, arguments: &[Shown]) -> Option<bool> {
        let (game, page) = (self.game, self.page);
        let number = match arguments.first() {
            Some(Shown::Unsigned(number)) => *number,
            _ => 0,
        };
        match function {
            // SAFETY: fields of the page.
            "ShowQuestOnMap" => unsafe { set_field(page, Self::QUEST, number) },
            // SAFETY: as above.
            "ShowWorkshopOnMap" => unsafe { set_field(page, Self::PLACE, number) },
            "FastTravel" => {
                if call!(game, 0x1_40b8_5e40, (usize, u32) -> bool, page, number) {
                    on_screen(|screen| screen.log.push("travels".into()));
                }
            }
            "HasSetPlayerMarkerRequest" => call!(game, 0x1_40b8_5f30, (usize), page),
            "SetPlayerMarker" => {
                let [Shown::Number(x), Shown::Number(y)] = arguments else { panic!("two numbers") };
                call!(game, 0x1_40b8_8120, (usize, f32, f32), page, *x as f32, *y as f32);
            }
            "ClearPlayerMarker" => call!(game, 0x1_40b8_8100, (usize), page),
            "CenterMarkerRequest" => {
                call!(game, 0x1_40b8_7be0, (usize, bool), page, arguments == [Shown::Bool(true)]);
            }
            "CheckHardcoreModeFastTravel" => {
                return Some(call!(game, 0x1_40b9_69b0, (u32) -> bool, number));
            }
            "RefreshMapMarkers" => call!(game, 0x1_40b9_4e10, (usize, u32), page, number),
            other => panic!("not called: {other}"),
        }
        None
    }
}

// Our side

struct Engine {
    stage: Stage,
    pipboy: Pipboy,
    random: Random,
    messages: Vec<Message>,
    cells: CellStates,
    hindrances: Hindrances,
    log: Vec<String>,
}

impl Surroundings for Engine {
    fn messages(&mut self) -> &mut Vec<Message> {
        &mut self.messages
    }
    fn add_keys(&mut self, _: Context) {}
    fn remove_keys(&mut self, _: Context) -> bool {
        false
    }
    fn has_button_for(&self, _: Name) -> bool {
        true
    }
    fn uses_gamepad(&self) -> bool {
        true
    }
    fn tell(&mut self, _: stack::Change) {}
}

impl Wearer for Engine {
    fn play(&mut self, _: Gesture) -> bool {
        true
    }
    fn apply(&mut self, _: Effect) {}
    fn may_use_pipboy(&self) -> bool {
        true
    }
    fn is_in_power_armor(&self) -> bool {
        false
    }
    fn is_light_on(&self) -> bool {
        false
    }
    fn has_gamepad(&self) -> bool {
        true
    }
    fn is_open(&self, _: Name) -> bool {
        false
    }
    fn may_save(&self) -> bool {
        true
    }
    fn is_camera_near(&self) -> bool {
        true
    }
    fn now(&self) -> u64 {
        0
    }
}

impl Host for Engine {
    fn pipboy(&mut self) -> &mut Pipboy {
        &mut self.pipboy
    }
    fn random(&mut self) -> &mut Random {
        &mut self.random
    }
    fn request(&mut self, request: Request) {
        let Request::MenuSound(sound) = request else { panic!("{request:?}") };
        self.log.push(format!("sound {sound}"));
    }
    fn touch(&self, _: [i32; 2]) -> Option<[f32; 2]> {
        None
    }
}

impl Guide for Engine {
    fn known(&self) -> Known<'_> {
        self.stage.known()
    }
    fn player(&self) -> Player {
        self.stage.player()
    }
    fn goes_on(&self) -> bool {
        self.stage.goes_on()
    }
    fn changes(&self) -> &[Change] {
        self.stage.changes()
    }
    fn map_world(&self) -> Option<Link<World>> {
        self.stage.map_world()
    }
    fn travel_markers(&self) -> &[ReferenceKey] {
        self.stage.travel_markers()
    }
    fn contents_around(&self) -> Vec<&[ReferenceKey]> {
        self.stage.contents_around()
    }
    fn record(&self, reference: ReferenceKey) -> Option<&f4_forms::placed::PlacedObject> {
        self.stage.record(reference)
    }
    fn has_keyword(&self, reference: ReferenceKey, keyword: Link<f4_forms::keyword::Keyword>) -> bool {
        self.stage.has_keyword(reference, keyword)
    }
    fn settlement_value(&self, workbench: ReferenceKey, value: SettlementValue) -> f32 {
        self.stage.settlement_value(workbench, value)
    }
    fn base_population(&self, workbench: ReferenceKey) -> f32 {
        self.stage.base_population(workbench)
    }
    fn objectives(&self) -> Vec<Objective> {
        self.stage.objectives()
    }
    fn own_marker(&self) -> Option<Goal> {
        self.stage.own_marker()
    }
    fn power_armor(&self) -> Option<Goal> {
        self.stage.power_armor()
    }
    fn way_out(&self, to: Link<World>) -> Option<Way> {
        self.stage.way_out(to)
    }
    fn way_between(&self, from: ReferenceKey, to: ReferenceKey) -> Option<Way> {
        self.stage.way_between(from, to)
    }
    fn local_corners(&self) -> Option<Corners> {
        self.stage.local_corners()
    }
}

/// The markers that one may always travel to. The game's list has the same ones.
fn always_allowed() -> &'static [FormId] {
    static ALLOWED: std::sync::LazyLock<Vec<FormId>> =
        std::sync::LazyLock::new(|| (0x2000_1000..0x2000_2000).filter(|id| id % 3 == 0).map(FormId).collect());
    &ALLOWED
}

impl Traveler for Engine {
    fn cells(&self) -> &CellStates {
        &self.cells
    }
    fn is_on_mount(&self) -> bool {
        self.hindrances.has(Question::Mounted)
    }
    fn is_passenger(&self) -> bool {
        self.hindrances.has(Question::Passenger)
    }
    fn can_mount_travel(&self) -> bool {
        self.hindrances.has(Question::MountTravels)
    }
    fn has_enemies_near(&self) -> bool {
        self.hindrances.has(Question::Enemies)
    }
    fn is_pursued(&self) -> bool {
        self.hindrances.has(Question::Pursued)
    }
    fn loses_health(&self) -> bool {
        self.hindrances.has(Question::Wounds)
    }
    fn is_allowed(&self) -> bool {
        !self.hindrances.has(Question::Forbidden)
    }
    fn is_overloaded(&self) -> bool {
        self.hindrances.has(Question::Overloaded) && !self.hindrances.has(Question::AnyLoad)
    }
    fn is_in_air(&self) -> bool {
        self.hindrances.has(Question::InAir)
    }
    fn is_helpless(&self) -> bool {
        use Question::{InScene, Kept, KnockedOut, Restrained};
        [KnockedOut, Restrained, InScene, Kept].into_iter().any(|question| self.hindrances.has(question))
    }
    fn can_land_at(&self, _: ReferenceKey) -> bool {
        self.hindrances.has(Question::CanLand)
    }
    fn survival(&self) -> Option<Survival<'_>> {
        let survival = Survival { allows_all: self.hindrances.has(Question::AllowsAll), allowed: always_allowed() };
        self.hindrances.has(Question::Survival).then_some(survival)
    }
}

impl Mapmaker for Engine {
    fn note(&mut self, change: Change) {
        let Change::Marker { marker, chosen } = change else { panic!("{change:?}") };
        let handle = self.stage.object(marker).handle;
        self.log.push(format!("changed {handle} {:?}", chosen.map(|chosen| self.stage.object(chosen).handle)));
    }
    fn explain(&mut self, obstacle: Obstacle) {
        self.log.push(format!("message {}", obstacle.setting()));
    }
    fn put_marker(&mut self, place: Vec2, area: Area) {
        let id = match area {
            Area::World(world) => world.id.0,
            Area::Room(cell) => cell.id.0,
        };
        self.log.push(format!("marker {} {} in {id:x}", place.x, place.y));
    }
    fn remove_marker(&mut self) {
        self.log.push("no marker".into());
    }
    fn prepare_pictures(&mut self, world: &str) {
        self.log.push(format!("pictures {world}"));
    }
    fn real_seconds(&self) -> f32 {
        0.125
    }
}

fn with_reach<R>(movie: &mut Screen, engine: &mut Engine, work: impl FnOnce(&mut Reach<'_, Engine>) -> R) -> R {
    let kind: MenuKind<Engine> = menu::kind(menu::Settings::default(), Vec::new);
    let (mut behavior, cursor) = (kind.behavior, &mut Cursor::default());
    work(&mut Reach { movie, engine, behavior: &mut behavior, cursor, open: &[], functions: &[], added: &[] })
}

/// Changes what keeps the player from traveling. Most of it is not there most of the time.
fn change_hindrances(game: &Game, stage: &Stage, random: &mut Random) -> Hindrances {
    const ALL: u32 = Question::AnyLoad as u32 + 1;
    const LIFE: usize = 0x43c;
    const TRAVEL: usize = 0xdfe;
    let hindrances = Hindrances((0..ALL).filter(|_| random.below(6) == 0).fold(0, |all, bit| all | 1 << bit));
    HINDRANCES.set(hindrances);
    let player = stage.player.object;
    // SAFETY: fields of the player and variables of the game, for what it does not ask with a function.
    unsafe {
        set_field(player, LIFE, u32::from(hindrances.has(Question::Restrained)) << 3);
        set_field(player, TRAVEL, u8::from(hindrances.has(Question::Kept)) << 1);
        // The actor value for traveling with any load is the population here, and that of the player counts.
        set_field(player, 0x1b4, f32::from(u8::from(hindrances.has(Question::AnyLoad))));
        *game.global::<usize>(0x1_459d_d940) = *game.global::<usize>(0x1_459d_c670);
        let [global, list] = [zeros(0x40), zeros(0x40)];
        set_field(global, 0x30, if hindrances.has(Question::AllowsAll) { 0.0_f32 } else { 1.0 });
        *game.global::<usize>(0x1_459d_c910) = global;
        *game.global::<usize>(0x1_459d_c8d8) = list;
        // Who carries the player has the keyword for raiders, or none.
        let mount = stage.things[0].object;
        *game.global::<usize>(0x1_458d_f158) = *game.global::<usize>(0x1_459d_d7f0);
        set_field(mount, 0x1a0, u32::from(hindrances.has(Question::MountTravels)));
        MOUNT.set(mount);
    }
    hindrances
}

/// The text of each setting that says why one cannot travel. The game has the texts themselves.
fn obstacle_text(game: &Game, setting: &str) -> String {
    const TEXTS: [(&str, usize); 9] = [
        ("sNoFastTravelDefault", 0x1_4372_ef88),
        ("sNoFastTravelCell", 0x1_4372_efb8),
        ("sNoFastTravelScriptBlock", 0x1_4372_efd0),
        ("sNoFastTravelOverencumbered", 0x1_4372_efe8),
        ("sNoFastTravelInAir", 0x1_4372_f018),
        ("sNoFastTravelHostileActorsNear", 0x1_4373_1f58),
        ("sFastTravelNoTravelHealthDamage", 0x1_4373_1f70),
        ("sNoFastTravelAlarm", 0x1_4373_1f88),
        ("sNoFastTravelVertibirdExterior", 0x1_4373_1fa0),
    ];
    let (_, address) = TEXTS.iter().find(|(name, _)| *name == setting).expect("a setting of the game");
    // SAFETY: a setting of the game has its text there.
    text_at(unsafe { *game.global::<*const u8>(address + 8) })
}

/// Adds ways between the markers of locations. Most lead past places that the map
/// shows, in the same worlds as where they begin.
fn add_ways(stage: &mut Stage, random: &mut Random) {
    instead::WAYS.with_borrow_mut(BTreeMap::clear);
    stage.ways.clear();
    let known = stage.known();
    let marker_of = |location: Link<WorldLocation>| known.references.key(known.forms.get(location)?.data.marker?.id);
    let locations = known.forms.locations.iter().map(|location| Link::new(location.id));
    let markers: Vec<_> = locations.filter_map(marker_of).map(|marker| stage.object(marker)).collect();
    let is_at_place = |thing: &&Thing| {
        let location = known.atlas.location_of(thing.key, known.references, known.forms);
        let marker = location.and_then(marker_of).filter(|marker| stage.travel_markers().contains(marker));
        marker.is_some_and(|marker| {
            let flags = known.references.extra.map_markers.get(marker).map_or(0, |marker| marker.flags);
            flags & MapMarker::IS_VISIBLE != 0 && flags & MapMarker::IS_HIDDEN == 0
        })
    };
    let near: Vec<_> = stage.things.iter().filter(is_at_place).copied().collect();
    let mut ways = Vec::new();
    // The outermost world around something.
    let world_of = |thing: &Thing| {
        let world = known.forms.get(known.references.get(thing.key)?.cell?)?.data.world;
        std::iter::successors(world, |world| known.forms.get(*world)?.data.parent).last()
    };
    for from in &markers {
        let near: Vec<_> = near.iter().filter(|thing| world_of(thing) == world_of(from)).copied().collect();
        for to in &markers {
            let (way, path) = if near.is_empty() || random.below(4) == 0 {
                stage.any_way(random)
            } else {
                stage.way_through(&near, 3, random)
            };
            if let Some(way) = way {
                ways.push(((from.key, to.key), way));
                instead::WAYS.with_borrow_mut(|ways| ways.insert([from.object, to.object], path));
            }
        }
    }
    stage.ways.extend(ways);
    let known = stage.known();
    let locations = stage.things.iter().filter_map(|thing| {
        let location = known.atlas.location_of(thing.key, known.references, known.forms)?;
        Some((thing.object, stage.location_object(location)))
    });
    instead::LOCATIONS.set(locations.collect());
    instead::LINKS.set(stage.linked_locations());
}

fn random_call(tree: &f4_ui::pipboy::data::Tree, random: &mut Random) -> (&'static str, Vec<Shown>) {
    let map = tree.group(Group::Map);
    let world = tree.member(map, Name::new("World")).unwrap();
    let places = tree.items(tree.member(world, Name::new("Locations")).unwrap());
    let place = match random.below(8) {
        _ if places.is_empty() => 0,
        0 => 7,
        _ => places[random.below(places.len() as u32) as usize].number(),
    };
    let marker = match tree.member(f4_ui::pipboy::data::Entry::from_number(place), Name::new("LocationMarkerFormId")) {
        Some(id) => match tree.value(id) {
            Some(f4_ui::pipboy::data::Value::Unsigned(id)) => *id,
            _ => 0,
        },
        None => 1,
    };
    let place = Shown::Unsigned(place);
    match random.below(10) {
        0 => ("ShowQuestOnMap", vec![Shown::Unsigned(0x2000_9000 + random.below(6))]),
        1 => ("ShowWorkshopOnMap", vec![Shown::Unsigned(marker)]),
        2 | 3 => ("FastTravel", vec![place]),
        4 => ("HasSetPlayerMarkerRequest", vec![]),
        5 => {
            let mut number = || Shown::Number(f64::from(random.below(90_000)) - 45_000.5);
            ("SetPlayerMarker", vec![number(), number()])
        }
        6 => ("ClearPlayerMarker", vec![]),
        7 => ("CenterMarkerRequest", vec![Shown::Bool(random.below(2) == 0)]),
        8 => {
            ("CheckHardcoreModeFastTravel", vec![if random.below(6) == 0 { Shown::Unsigned(u32::MAX) } else { place }])
        }
        _ => ("RefreshMapMarkers", vec![place]),
    }
}

/// The quests and the kind of whatever `SetCenterMarker` chose, as the game takes the first of several by a hash.
fn same_center(ours: &str, theirs: &str, tree: &f4_ui::pipboy::data::Tree) -> bool {
    let quests = |line: &str| {
        let number = line.strip_prefix("SetCenterMarker ")?.parse().ok()?;
        let marker = f4_ui::pipboy::data::Entry::from_number(number);
        let quests = tree.member(marker, Name::new("QuestId"))?;
        Some(tree.items(quests).iter().map(|quest| format!("{:?}", tree.value(*quest))).collect::<BTreeSet<_>>())
    };
    ours == theirs || quests(ours).zip(quests(theirs)).is_some_and(|(ours, theirs)| !ours.is_disjoint(&theirs))
}

/// The same line with the text of a setting in place of its name.
fn in_words(game: &Game, line: String) -> String {
    match line.strip_prefix("message ") {
        Some(setting) => format!("message {}", obstacle_text(game, setting)),
        None => line,
    }
}

/// What the comparison came across.
#[derive(Debug, Default)]
struct Seen {
    markers: usize,
    lines: usize,
    without_lines: usize,
    /// How often the player was told at their first look why they cannot travel.
    told: usize,
    calls: BTreeMap<String, usize>,
}

/// The game's page and ours, which show the same things in movies of the same kind.
struct Both<'a> {
    game: &'a Game,
    their_tree: TheirMap<'a>,
    theirs: TheirPage<'a>,
    source: MapSource,
    ours: MapPage,
    movie: Screen,
    engine: Engine,
}

impl<'a> Both<'a> {
    fn new(game: &'a Game, random: &mut Random) -> Self {
        let mut stage = Stage::new(game, random);
        let their_tree = TheirMap::new(game, &stage);
        add_ways(&mut stage, random);
        on_screen(|screen| *screen = Screen::new());
        let mut both = Self {
            game,
            their_tree,
            theirs: TheirPage::new(game),
            source: MapSource::new(Settings::default()),
            ours: MapPage::new(page::Settings::default()),
            movie: Screen::new(),
            engine: Engine {
                stage,
                pipboy: Pipboy::default(),
                random: Random::new(1),
                messages: Vec::new(),
                cells: CellStates::default(),
                hindrances: Hindrances::default(),
                log: Vec::new(),
            },
        };
        // The cells of the game stay as the last round left them.
        both.forbid_travel(1, random);
        both.source.fill(&mut both.engine.pipboy.tree, &both.engine.stage, false);
        assert_eq!(both.call("RegisterMap", &[MovieObject::new(Screen::MAP as u64).into()]), Value::Undefined);
        assert_eq!(mem::take(&mut both.movie.log), ["onMapTexturesLoaded "]);
        both
    }

    fn call(&mut self, function: &str, arguments: &[Value]) -> Value {
        with_reach(&mut self.movie, &mut self.engine, |reach| self.ours.call(function, arguments, reach))
    }

    /// Lets the player travel away from one of so many cells or not, as scripts can.
    fn forbid_travel(&mut self, one_of: u32, random: &mut Random) {
        let Engine { stage, cells, .. } = &mut self.engine;
        let all = &stage.records.forms.cells;
        for cell in all.iter() {
            if random.below(one_of) > 0 {
                continue;
            }
            let is_forbidden = random.below(3) == 0;
            call!(self.game, 0x1_403b_5740, (Object, bool), stage.records.object(cell.id.0), is_forbidden);
            cells.get_or_add(cell).set_travel(!is_forbidden);
        }
    }

    /// Lets something happen, and compares what the movies show after it. This gives what happened.
    fn step(&mut self, random: &mut Random, seen: &mut Seen) -> String {
        self.forbid_travel(10, random);
        let Self { game, their_tree, engine, movie, .. } = self;
        engine.stage.changes = happen(game, &mut engine.stage, random);
        engine.hindrances = change_hindrances(game, &engine.stage, random);
        their_tree.follow(&engine.stage);
        self.source.update(&mut engine.pipboy.tree, &engine.stage);

        let tab = random.below(2);
        movie.set(Screen::INFO, "CurrentTab", Shown::Unsigned(tab));
        on_screen(|screen| screen.set(Screen::INFO, "CurrentTab", Shown::Unsigned(tab)));
        let info = MovieObject::new(Screen::INFO as u64);
        with_reach(movie, engine, |reach| self.ours.show(&info, reach));
        call!(game, 0x1_40b8_6000, (usize), self.theirs.page);

        let what = format!("tab {tab}, after {:?}", engine.stage.changes);
        let tree = &engine.pipboy.tree;
        their_tree.compare(tree, tree.group(Group::Map), their_tree.object(), &what);
        let list = Screen::LISTS[tab as usize];
        let (our_markers, our_lines) = movie.markers(list, tree);
        let (their_markers, their_lines) = on_screen(|screen| screen.markers(list, tree));
        assert_eq!(our_markers, their_markers, "{what}");
        seen.markers += our_markers.len();
        // The game leads a line to the next marker that it shows if the one at a door is not shown.
        if engine.stage.has_hidden_doors(tree) {
            seen.without_lines += 1;
        } else {
            assert_eq!(our_lines, their_lines, "{what}");
            seen.lines += our_lines.len();
        }
        assert_eq!(movie.rest(), on_screen(|screen| screen.rest()), "{what}");
        what
    }

    /// Calls any function as the movie does, and compares all that comes of it.
    fn call_any(&mut self, random: &mut Random, what: &str, seen: &mut Seen) {
        let (function, arguments) = random_call(&self.engine.pipboy.tree, random);
        let what = format!("{what}, {function} {arguments:?}, {:?}", self.engine.hindrances);
        let their_answer = self.theirs.call(function, &arguments);
        let values: Vec<_> = arguments.iter().cloned().map(Value::from).collect();
        assert_eq!(self.call(function, &values), their_answer.map_or(Value::Undefined, Value::from), "{what}");

        let number = || match arguments[..] {
            [Shown::Unsigned(number)] => number,
            _ => panic!("a number"),
        };
        let mut ours = mem::take(&mut self.movie.log);
        ours.extend(self.engine.log.drain(..).map(|line| in_words(self.game, line)));
        if let Some(message) = self.engine.messages.pop() {
            assert_eq!((&*message.menu, message.kind), ("PipboyMenu", MessageKind::Hide));
            let to = self.engine.pipboy.arm.destination.take().expect("a place to go to");
            assert_eq!(Some(self.engine.stage.object(to).handle), self.their_tree.handle_of(number()), "{what}");
            ours.push("travels".into());
        }
        let mut theirs = on_screen(|screen| mem::take(&mut screen.log));
        if function == "RefreshMapMarkers" {
            // The game hands the number of the chosen marker on, and looks it up later.
            let chosen = self.their_tree.handle_of(number()).filter(|handle| *handle != 0);
            for line in &mut theirs {
                let (marker, _) = line.rsplit_once(' ').expect("two numbers");
                *line = format!("{marker} {chosen:?}");
            }
        }
        ours.sort();
        theirs.sort();
        let did = ours.last().and_then(|line| line.split(' ').next()).unwrap_or_default();
        *seen.calls.entry(format!("{function} {did}")).or_default() += 1;
        assert_eq!(ours.len(), theirs.len(), "{what}: {ours:?}, in the game {theirs:?}");
        for (ours, theirs) in ours.iter().zip(&theirs) {
            assert!(same_center(ours, theirs, &self.engine.pipboy.tree), "{what}: {ours}, in the game {theirs}");
        }
    }

    /// Opens the page and looks at it twice. This compares which picture of the world it wants, and what the player is
    /// told.
    fn open(&mut self, seen: &mut Seen) {
        PICTURE.take();
        // SAFETY: the picture of the local map, which there is not yet.
        unsafe { *self.game.global::<usize>(LOCAL_MAP_PICTURE) = 0 };
        call!(self.game, 0x1_40b8_78f0, (usize), self.theirs.page);
        with_reach(&mut self.movie, &mut self.engine, |reach| self.ours.hear(Event::Opened, reach));
        assert_eq!(mem::take(&mut self.engine.log), [format!("pictures {}", PICTURE.take())]);

        let known = self.engine.stage.known();
        let cell = known.references.get(self.engine.stage.player().key).and_then(|player| player.cell);
        let is_in_room = cell.and_then(|cell| known.forms.get(cell)).is_some_and(|cell| cell.data.is_room());
        let checks_travel = !is_in_room && !self.engine.hindrances.has(Question::Survival);
        for checks_travel in [Some(checks_travel), None] {
            self.theirs.enter(checks_travel);
            with_reach(&mut self.movie, &mut self.engine, |reach| self.ours.hear(Event::Entered, reach));
            let ours: Vec<_> = self.engine.log.drain(..).map(|line| in_words(self.game, line)).collect();
            assert_eq!(ours, on_screen(|screen| mem::take(&mut screen.log)), "{:?}", self.engine.hindrances);
            seen.told += ours.len();
        }
    }

    /// Moves the map with a stick, and compares what the movies hear.
    fn push_stick(&mut self, side: Side, way: [f32; 2]) -> Vec<String> {
        let function: usize = match side {
            Side::Left => 0x1_40b8_8260,
            Side::Right => 0x1_40b8_83b0,
        };
        // SAFETY: how long the last frame of the game was.
        unsafe { *self.game.global::<f32>(REAL_SECONDS) = 0.125 };
        call!(self.game, function, (usize, f32, f32), self.theirs.page, way[0], way[1]);
        with_reach(&mut self.movie, &mut self.engine, |reach| self.ours.hear(Event::Stick(side, way), reach));
        let log = mem::take(&mut self.movie.log);
        assert_eq!(log, on_screen(|screen| mem::take(&mut screen.log)), "{side:?} {way:?}");
        log
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_movie_shows_and_does_the_same() {
    let rounds = std::env::var("F4_MAP_ROUNDS").map_or(150, |rounds| rounds.parse().unwrap());
    let mut seen = Seen::default();
    with_replaced(&page_replaced(), |game| {
        for round in 0..rounds {
            let mut random = Random::new(5000 + round);
            let mut both = Both::new(game, &mut random);
            for step in 0..25 {
                let what = format!("round {round}, step {step}, {}", both.step(&mut random, &mut seen));
                for _ in 0..4 {
                    both.call_any(&mut random, &what, &mut seen);
                }
                both.open(&mut seen);
                let way = [0; 2].map(|_| random.below(200) as f32 / 100.0 - 1.0);
                for side in [Side::Left, Side::Right] {
                    assert_eq!(both.push_stick(side, way).len(), 1);
                }
            }
            // Once the movie lets its map go, that hears nothing any more.
            call!(game, 0x1_40b8_5e00, (usize), both.theirs.page);
            both.call("UnregisterMap", &[]);
            assert!(both.push_stick(Side::Left, [1.0; 2]).is_empty());
        }
    });
    println!("{seen:#?}");
    assert!(seen.markers > 3000 && seen.lines > 100 && seen.told > 100);
    // Each function did each thing that it can do.
    let all = [
        "CenterMarkerRequest SetCenterMarker",
        "CenterMarkerRequest sound",
        "CheckHardcoreModeFastTravel ",
        "ClearPlayerMarker no",
        "FastTravel ",
        "FastTravel message",
        "FastTravel travels",
        "HasSetPlayerMarkerRequest HasSetPlayerMarker",
        "RefreshMapMarkers changed",
        "SetPlayerMarker marker",
    ];
    for what in all {
        assert!(seen.calls.get(what).is_some_and(|count| *count > 5), "{what} hardly happened");
    }
}

/// `nsPipboy::LocalMap::LocalMapTexture`.
const LOCAL_MAP_PICTURE: usize = 0x1_45a6_7ec0;
/// `BSTimer::fRealTimeDelta` of the game's own timer.
const REAL_SECONDS: usize = 0x1_45b5_b6d4;
