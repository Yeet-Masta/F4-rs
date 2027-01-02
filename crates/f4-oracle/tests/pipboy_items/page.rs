//! What the movie gets, and what happens when it calls the page.

use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::{CStr, c_char, c_void},
    mem,
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
};

use f4_core::{name::Name, random::Random};
use f4_forms::{FormId, FormType, Forms, item::Holotape};
use f4_gameplay::inventory::{Marks, Stack as Pile};
use f4_oracle::game::Game;
use f4_platform::input::controls::Context;
use f4_ui::{
    cursor::Cursor,
    items::{
        Judge, Thing,
        card::{Numbers, Ratings},
    },
    menu::Reach,
    movie::{Movie, Object, Value},
    pipboy::{
        Pipboy,
        arm::{Effect, Gesture, Wearer},
        data::{Source, Value as Entry},
        items::{
            Change, Stock, TABS,
            line::Line,
            page::{Deed, Hands, ItemPage, Model, Stack, Warning},
            source::Items,
        },
        menu::{self, Event, Host, Part, Request},
        pages::Page,
    },
    stack::{self, Surroundings},
};
use f4_world::Message;

use super::{
    Address, call,
    loaded::Loaded,
    locked,
    player::{HAS_LOADED_THINGS, IS_IN_POWER_ARMOR},
    read, rounds,
    stage::{Belongings, INTERFACE, PLAYS_HOLOTAPE, Shelf, Theirs, made_up, rules, some_object, with_stage},
    values::{Raw, Store, THEIRS},
    write, zeros,
};

/// The holotape in the list of those that count.
static LISTED: Mutex<Option<FormId>> = Mutex::new(None);
/// What the game did.
static DEEDS: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// Whether the player can use something now, and whether a book teaches them anything.
static CAN_USE: AtomicBool = AtomicBool::new(false);
static LEARNS: AtomicBool = AtomicBool::new(false);

/// Where the player has the holotape that is in the Pip-Boy.
const HOLOTAPE: usize = 0xa40;

fn note(deed: impl Into<String>) {
    locked(&DEEDS).push(deed.into());
}

/// # Safety
///
/// There has to be text of the game.
unsafe fn words(text: *const c_char) -> String {
    // SAFETY: the caller vouches for it.
    unsafe { CStr::from_ptr(text) }.to_str().unwrap().to_owned()
}

fn id_of(form: Address) -> FormId {
    FormId(read(form, 0x14))
}

/// The form of a thing of the player, by the number that the game has for it.
fn form_of(handle: &u32) -> FormId {
    type Ask = unsafe extern "win64" fn(Address, &u32) -> Address;
    // SAFETY: `BGSInventoryInterface::GetObject` has this signature, and the game has its interface there.
    let form = unsafe {
        let interface = *(INTERFACE as *const Address);
        mem::transmute::<usize, Ask>(0x1_401a_3740)(interface, handle)
    };
    id_of(form)
}

/// The functions of the game that do something outside of the page.
mod outside {
    use super::*;

    pub extern "win64" fn nothing() -> usize {
        0
    }
    pub extern "win64" fn something() -> usize {
        1
    }
    pub extern "win64" fn act(_: Address, action: u32, _: u32) -> bool {
        const PRESS: u32 = 0x84;
        assert_eq!(action, PRESS);
        note("press");
        true
    }
    pub unsafe extern "win64" fn play_sound(name: *const c_char) {
        // SAFETY: sounds have names.
        note(format!("sound {}", unsafe { words(name) }));
    }
    pub extern "win64" fn toggle(
        _: Address,
        _: Address,
        handle: &u32,
        stack: u32,
        slot: Address,
        shows: bool,
        locks: bool,
    ) -> bool {
        assert_eq!((slot, shows, locks), (0, true, false));
        note(format!("toggle {} {stack}", form_of(handle)));
        CAN_USE.load(Relaxed)
    }
    pub extern "win64" fn pause(_: Address, _: Address) {
        note("pause holotape");
    }
    pub extern "win64" fn holotape_sound(_: Address, _: Address) {
        note("sound of holotape");
    }
    pub extern "win64" fn stop(_: Address, _: Address) {
        note("stop holotape");
    }
    pub extern "win64" fn load_holotape(_: Address, tape: Address, hides: bool) {
        note(format!("load {} {}", id_of(tape), !hides));
    }
    pub extern "win64" fn open_book(_: Address, _: Address, _: Address, book: Address) {
        note(format!("read {}", id_of(book)));
    }
    /// The place, rotation and size of the model.
    pub extern "win64" fn model_place() -> Address {
        static PLACE: [u64; 8] = [0; 8];
        PLACE.as_ptr() as Address
    }
    pub extern "win64" fn learn(book: Address, _: Address) -> bool {
        note(format!("learn {}", id_of(book)));
        LEARNS.load(Relaxed)
    }
    pub extern "win64" fn remove(_: Address, _: Address, data: Address) {
        /// Where the description of what is removed has the form, and how many.
        const FORM: usize = 0x20;
        note(format!("use up {} {}", id_of(read(data, FORM)), read::<u32>(data, FORM + 8)));
    }
    /// The function of the player that drops things.
    pub extern "win64" fn drop_things(
        _: Address,
        result: Address,
        instance: &[Address; 2],
        stacks: Address,
        count: u32,
        _: Address,
        _: Address,
    ) -> Address {
        const INLINE: u32 = 1 << 31;
        let items = if read::<u32>(stacks, 0) & INLINE != 0 { stacks + 8 } else { read(stacks, 8) };
        let places: Vec<u32> = (0..read::<u32>(stacks, 0x18) as usize).map(|place| read(items, place * 4)).collect();
        note(format!("drop {} {places:?} {count}", id_of(instance[0])));
        write(result, 0, 0_u32);
        result
    }
    pub extern "win64" fn set_key(_: Address, handle: &u32, stacks: Address, key: i32) {
        let items: Address = read(stacks, 0);
        let places: Vec<u32> = (0..read::<u32>(stacks, 0x10) as usize).map(|place| read(items, place * 4)).collect();
        note(format!("favorite {} {places:?} {key}", form_of(handle)));
    }
    pub extern "win64" fn load_favorite(_: Address, key: u32) {
        note(format!("load favorite {key}"));
    }
    pub extern "win64" fn tag(_: Address, component: Address) {
        note(format!("tag {}", id_of(component)));
    }
    pub extern "win64" fn show_model(_: Address, _: Address) {
        note("show model");
    }
    pub extern "win64" fn hide_model(_: Address, _: Address) {
        note("hide model");
    }
    pub extern "win64" fn load_model(_: Address, form: Address, _: Address, count: u32) {
        note(format!("model {} {count}", id_of(form)));
    }
    pub unsafe extern "win64" fn warn(text: *const c_char) {
        // SAFETY: messages are text.
        note(format!("warn {}", unsafe { words(text) }));
    }
    pub extern "win64" fn inspect(_: Address, handle: &u32, stack: u32) {
        note(format!("inspect {} {stack}", form_of(handle)));
    }
    /// `BGSListForm::GetItemIndex`.
    pub extern "win64" fn place_in_list(_: Address, form: Address) -> i32 {
        if *locked(&LISTED) == Some(id_of(form)) { 0 } else { -1 }
    }
    pub extern "win64" fn count() {
        note("count holotape game");
    }
    pub extern "win64" fn redraw(_: Address, _: Address, _: bool) {
        note("redraw");
    }

    /// The object and list of a movie that a value is, which the game gives and keeps.
    fn list(list: u64) -> Object {
        Object::new(list)
    }
    pub extern "win64" fn set_size(_: Address, array: u64, size: u32) -> bool {
        let mut theirs = locked(&THEIRS);
        let count = theirs.elements(&list(array)).len() as u32;
        let more = vec![Value::Undefined; size.checked_sub(count).unwrap() as usize];
        let arguments = [&[count.into(), 0_u32.into()][..], &more].concat();
        theirs.invoke(&list(array), "splice", &arguments, &mut f4_ui::movie::Nobody);
        true
    }
    pub extern "win64" fn set_element(_: Address, array: u64, place: u32, value: &Raw) -> bool {
        /// Where a `GFx::Value` has its kind and its content.
        const KIND: usize = 8;
        const CONTENT: usize = 0x10;
        let value = std::ptr::from_ref(value) as Address;
        let item = match read::<u32>(value, KIND) & 0x8f {
            3 => Value::Integer(read(value, CONTENT)),
            8 => Value::Object(Object::new(read(value, CONTENT))),
            kind => panic!("a value of kind {kind}"),
        };
        let arguments = [place.into(), 1_u32.into(), item];
        locked(&THEIRS).invoke(&list(array), "splice", &arguments, &mut f4_ui::movie::Nobody);
        true
    }
}

/// The functions that are replaced for the page.
pub fn replacements() -> Vec<(usize, *const c_void)> {
    use outside::*;
    vec![
        (0x1_40f4_2fe0, act as *const c_void),
        (0x1_412b_e2b0, play_sound as *const c_void),
        (0x1_40e1_c750, toggle as *const c_void),
        // `PlayerCharacter`: `PauseHolotape`, `PlayHoloTapeSound` and `StopHolotape`.
        (0x1_40eb_9b50, pause as *const c_void),
        (0x1_40eb_9d90, holotape_sound as *const c_void),
        (0x1_40eb_9cd0, stop as *const c_void),
        (0x1_40c1_f0f0, load_holotape as *const c_void),
        (0x1_4125_8680, open_book as *const c_void),
        // `Inventory3DManager`: `GetModelTranslate`, `GetModelRotation`, `GetModelScale` and `StoreModelXRotation`.
        (0x1_4128_b480, model_place as *const c_void),
        (0x1_4128_b4f0, model_place as *const c_void),
        (0x1_4128_b5e0, model_place as *const c_void),
        (0x1_4128_be80, nothing as *const c_void),
        // … `EnableRendering`, `DisableRendering` and `LoadInventoryItem`.
        (0x1_4128_b670, show_model as *const c_void),
        (0x1_4128_b720, hide_model as *const c_void),
        (0x1_4128_a920, load_model as *const c_void),
        (0x1_4204_b550, nothing as *const c_void),
        (0x1_4033_6eb0, learn as *const c_void),
        // `PlayerCharacter::ScopedInventoryChangeMessageContext`.
        (0x1_40ec_2130, nothing as *const c_void),
        (0x1_40ec_2180, nothing as *const c_void),
        // `FavoritesManager`: `SetQuickkeyItem`, `QueueBufferedGeometry` and `ToggleComponentFavorite`.
        (0x1_4127_0000, set_key as *const c_void),
        (0x1_4127_0140, load_favorite as *const c_void),
        (0x1_4127_04b0, tag as *const c_void),
        (0x1_40ae_1e90, warn as *const c_void),
        (0x1_40b1_9a90, inspect as *const c_void),
        // `AIProcess`: whether there is anything to draw anew, `Set3DUpdateFlag` and `Update3dModel`.
        (0x1_40e7_49a0, something as *const c_void),
        (0x1_40e7_4920, nothing as *const c_void),
        (0x1_40e3_c9c0, redraw as *const c_void),
        // `MiscStatManager::SetStat` and `SendStatUpdateEvent`.
        (0x1_404b_07c0, place_in_list as *const c_void),
        (0x1_401e_14d0, count as *const c_void),
        (0x1_401e_13e0, nothing as *const c_void),
        // `ObjectInterface::SetArraySize` and `SetElement`.
        (0x1_420c_e690, set_size as *const c_void),
        (0x1_420c_fb60, set_element as *const c_void),
    ]
}

/// The game of the port, as the page sees it.
struct Ours<'a> {
    pipboy: Pipboy,
    shelf: Shelf<'a>,
    random: Random,
    messages: Vec<Message>,
    deeds: Vec<String>,
    tape: Option<FormId>,
    /// What the game says if something cannot be dropped: a thing for a quest, and a key.
    warnings: [String; 2],
    /// Other forms than those of the owner.
    made_up: Option<Forms>,
}

impl Ours<'_> {
    fn note(&mut self, deed: impl Into<String>) {
        self.deeds.push(deed.into());
    }
}

impl Surroundings for Ours<'_> {
    fn messages(&mut self) -> &mut Vec<Message> {
        &mut self.messages
    }
    fn add_keys(&mut self, _: Context) {}
    fn remove_keys(&mut self, _: Context) -> bool {
        false
    }
    fn has_button_for(&self, _: Name) -> bool {
        false
    }
    fn uses_gamepad(&self) -> bool {
        false
    }
    fn tell(&mut self, _: stack::Change) {}
}

impl Wearer for Ours<'_> {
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
        false
    }
    fn is_open(&self, _: Name) -> bool {
        true
    }
    fn may_save(&self) -> bool {
        false
    }
    fn is_camera_near(&self) -> bool {
        true
    }
    fn now(&self) -> u64 {
        0
    }
}

impl Host for Ours<'_> {
    fn pipboy(&mut self) -> &mut Pipboy {
        &mut self.pipboy
    }
    fn random(&mut self) -> &mut Random {
        &mut self.random
    }
    fn request(&mut self, request: Request) {
        let Request::Sound(sound) = request else { panic!("the page only makes sounds") };
        self.note(format!("sound {sound}"));
    }
    fn touch(&self, _: [i32; 2]) -> Option<[f32; 2]> {
        None
    }
}

impl Stock for Ours<'_> {
    fn forms(&self) -> &Forms {
        self.made_up.as_ref().unwrap_or(self.shelf.forms)
    }
    fn judge(&self) -> &dyn Judge {
        self.shelf.judge()
    }
    fn things(&self) -> Vec<Thing<'_>> {
        self.shelf.things()
    }
    fn changes(&self) -> &[Change] {
        &[]
    }
    fn looks_same(&self, one: &Thing<'_>, other: &Thing<'_>) -> bool {
        self.shelf.looks_same(one, other)
    }
    fn is_tagged(&self, object: FormId) -> bool {
        self.shelf.is_tagged(object)
    }
    fn unhurt_health(&self) -> f32 {
        self.shelf.unhurt_health()
    }
    fn is_in_jail(&self) -> bool {
        false
    }
    fn is_survival(&self) -> bool {
        false
    }
    fn plays_holotape(&self) -> bool {
        false
    }
}

impl Hands for Ours<'_> {
    fn toggle(&mut self, Stack { object, place }: Stack) -> bool {
        self.note(format!("toggle {object} {place}"));
        CAN_USE.load(Relaxed)
    }
    fn learn(&mut self, book: FormId) -> bool {
        self.note(format!("learn {book}"));
        LEARNS.load(Relaxed)
    }
    fn holotape(&self) -> Option<FormId> {
        self.tape
    }
    fn is_holotape_on(&self) -> bool {
        PLAYS_HOLOTAPE.load(Relaxed)
    }
    fn perform(&mut self, deed: Deed) {
        let text = match deed {
            Deed::Press => "press".into(),
            Deed::Drop { object, stacks, count } => format!("drop {object} {stacks:?} {count}"),
            Deed::Warn(Warning::QuestNeedsIt) => format!("warn {}", self.warnings[0]),
            Deed::Warn(Warning::Key) => format!("warn {}", self.warnings[1]),
            Deed::Inspect(Stack { object, place }) => format!("inspect {object} {place}"),
            Deed::Read(Stack { object, .. }) => format!("read {object}"),
            Deed::UseUp(object) => format!("use up {object} 1"),
            Deed::SetFavorite { object, stacks, key } => {
                format!("favorite {object} {stacks:?} {}", key.map_or(-2, i32::from))
            }
            Deed::LoadFavorite(key) => format!("load favorite {key}"),
            Deed::Tag(component) => format!("tag {}", component.id),
            Deed::PauseHolotape => "pause holotape".into(),
            Deed::EjectHolotape => {
                self.note("sound of holotape");
                "stop holotape".into()
            }
            Deed::InsertHolotape(tape) => {
                self.tape = Some(tape);
                return;
            }
            Deed::CountHolotapeGame => "count holotape game".into(),
            Deed::Model(Model::Shown) => "show model".into(),
            Deed::Model(Model::Hidden) => "hide model".into(),
            Deed::Model(Model::Of(Stack { object, .. }, count)) => {
                self.note("show model");
                format!("model {object} {count}")
            }
            Deed::Model(Model::Gone) => "no model".into(),
            Deed::RefreshPlayer => "redraw".into(),
        };
        self.note(text);
    }
}

/// What the movie has for the page: the object with all lists, a list for a card, one for the figure, and the page.
#[derive(Clone, Debug)]
struct Screen {
    info: Object,
    card: Object,
    figure: Object,
    page: Object,
}

impl Screen {
    fn new(movie: &mut Store) -> Self {
        let object = |value: Value| value.object().unwrap().clone();
        let info = object(movie.create_object(None));
        for list in ["InvItems", "FavoritesList", "InvComponents", "InvSelectedItems"] {
            // Something is in all of them from before.
            let list_before = movie.create_array(&["old".into(), 7.into()]);
            movie.set_member(&info, list, list_before);
        }
        let [card, figure] = [(), ()].map(|()| object(movie.create_array(&["old".into()])));
        Self { info, card, figure, page: object(movie.create_object(None)) }
    }
}

/// A `GFx::Value` for an object of the movie, which is never freed.
fn raw(object: &Object, is_list: bool) -> Address {
    const OWNED: u32 = 0x40;
    let some = Raw::object();
    let interface: Address = read(std::ptr::from_ref(&some) as Address, 0);
    let value = zeros(0x20);
    write(value, 0, interface);
    write(value, 8, OWNED | if is_list { 9_u32 } else { 8 });
    write(value, 0x10, object.number());
    value
}

/// What the movie asks for.
#[derive(Clone, Copy, Debug)]
enum Step {
    Show,
    Choose(i32),
    Use(i32),
    Model(i32),
    Key(i32, u32),
    Drop(i32, u32),
    Sort,
    Inspect(i32),
    View(bool),
    Tag(u32),
    Tab(u32),
    Leave,
    Changed,
}

impl Step {
    fn some(random: &mut Random, count: i32, forms: &Forms) -> Self {
        let mut some = |count: u32| random.below(count);
        let place = some(count.max(1) as u32) as i32;
        // The original does not look whether there is such a line for all that follows from a button.
        let any = [place, -1, count, count + 7][some(4).min(some(4)) as usize];
        match some(16) {
            0 => Self::Show,
            // The original would look for the line that was chosen last without asking whether there is one.
            1 | 2 => Self::Choose([place.min(count - 1), -1][usize::from(some(3) == 0)]),
            3..6 if count > 0 => Self::Use(place),
            6 => Self::Model(any),
            7 | 8 => Self::Key(any, [0, 3, 7, 11][some(4) as usize]),
            9 | 10 if count > 0 => Self::Drop(place, 1 + some(12)),
            11 => Self::Sort,
            12 if count > 0 => Self::Inspect([place, -1][some(2) as usize]),
            13 => Self::View(some(2) == 0),
            14 => {
                let components: Vec<_> = forms.components.iter().map(|form| form.id.0).collect();
                Self::Tag(if some(4) == 0 { 0xf } else { components[some(components.len() as u32) as usize] })
            }
            15 => match some(6) {
                0 => Self::Leave,
                1 => Self::Changed,
                tab => Self::Tab([tab, some(TABS.len() as u32)][some(2) as usize]),
            },
            _ => Self::Show,
        }
    }

    /// The same for a line where it means something else: the key that is a favorite already, and all ammunition but one.
    fn at_the_edge(self, here: &Here<'_>, forms: &Forms) -> Self {
        let tree = &here.engine.pipboy.tree;
        let number = |line: &Line<'_>, name: &str| match tree.value(tree.member(line.entry, Name::new(name))?)? {
            Entry::Unsigned(number) => Some(*number),
            Entry::Integer(number) => u32::try_from(*number).ok(),
            _ => None,
        };
        let places = || (0..).zip(Line::all(tree));
        let other = match self {
            Self::Key(..) => places().find_map(|(place, line)| Some(Self::Key(place, number(&line, "favorite")?))),
            Self::Drop(..) => places()
                .filter(|(_, line)| forms.ammo.get(line.object()).is_some())
                .find_map(|(place, line)| Some(Self::Drop(place, number(&line, "count")? - 1))),
            _ => None,
        };
        other.unwrap_or(self)
    }

    fn name(self) -> &'static str {
        match self {
            Self::Show => "show",
            Self::Choose(_) => "choose",
            Self::Use(_) => "use",
            Self::Model(_) => "model",
            Self::Key(..) => "key",
            Self::Drop(..) => "drop",
            Self::Sort => "sort",
            Self::Inspect(_) => "inspect",
            Self::View(_) => "view",
            Self::Tag(_) => "tag",
            Self::Tab(_) => "tab",
            Self::Leave => "leave",
            Self::Changed => "changed",
        }
    }
}

/// Where the game has the tab that is shown.
const TAB: usize = 0x1_45a6_809c;

/// The game's page.
struct There<'a> {
    game: &'a Game,
    /// The `PipboyInventoryMenu`.
    page: Address,
    screen: Screen,
    /// The card, the figure and the page as `GFx::Value`.
    values: [Address; 3],
}

impl<'a> There<'a> {
    fn new(game: &'a Game) -> Self {
        /// Where the game has how each tab is sorted.
        const SORTING: usize = 0x1_45a6_8080;
        let screen = {
            let mut movie = locked(&THEIRS);
            *movie = Store::new();
            Screen::new(&mut movie)
        };
        let page = zeros(0x18);
        write(page, 8, raw(&screen.info, false));
        write(page, 0x10, raw(&screen.page, false));
        let values = [raw(&screen.card, true), raw(&screen.figure, true), raw(&screen.page, false)];
        call!(game, 0x1_40b8_eb00, fn());
        // SAFETY: the game has seven numbers there.
        unsafe { *game.global::<[u32; 7]>(SORTING) = [0; 7] };
        Self { game, page, screen, values }
    }

    /// The movie is ready.
    fn open(&self) {
        call!(self.game, 0x1_40b8_e890, fn(Address), self.page);
        call!(self.game, 0x1_40b8_e9e0, fn(Address), self.page);
        self.show();
    }

    fn show(&self) {
        call!(self.game, 0x1_40b8_d5c0, fn(Address), self.page);
    }

    fn step(&self, step: Step) {
        let (game, page) = (self.game, self.page);
        match step {
            Step::Show => {}
            Step::Choose(place) => {
                let [card, figure, list] = self.values;
                call!(
                    game,
                    0x1_40b8_e200,
                    fn(Address, i32, Address, Address, Address),
                    page,
                    place,
                    card,
                    figure,
                    list
                );
            }
            Step::Use(place) => call!(game, 0x1_40b8_e470, fn(Address, i32), page, place),
            Step::Model(place) => call!(game, 0x1_40b8_e390, fn(Address, i32), page, place),
            Step::Key(place, key) => call!(game, 0x1_40b8_ef30, fn(Address, i32, u32), page, place, key),
            Step::Drop(place, count) => call!(game, 0x1_40b8_e5e0, fn(Address, i32, u32), page, place, count),
            Step::Sort => {
                let value = zeros(0x20);
                (0..4).for_each(|part| write(value, part * 8, read::<u64>(self.values[2], part * 8)));
                call!(game, 0x1_40b8_eb40, fn(Address, Address), page, value);
            }
            Step::Inspect(place) => {
                call!(game, 0x1_40b8_e4b0, fn(Address, i32) -> bool, page, place);
            }
            Step::View(true) | Step::Leave => call!(game, 0x1_40b8_e950, fn(Address), page),
            Step::View(false) => call!(game, 0x1_40b8_e980, fn(Address), page),
            Step::Tag(component) => call!(game, 0x1_40b8_f140, fn(u32), component),
            Step::Tab(tab) => call!(game, 0x1_40b8_e920, fn(Address, u32), page, tab),
            Step::Changed => call!(game, 0x1_40b8_eed0, fn(Address), page),
        }
        self.show();
    }
}

/// Our page, with its movie.
struct Here<'a> {
    page: ItemPage,
    movie: Store,
    screen: Screen,
    engine: Ours<'a>,
}

/// Lets the page work, without other menus.
fn with_reach<'a>(movie: &mut Store, engine: &mut Ours<'a>, work: impl FnOnce(&mut Reach<'_, Ours<'a>>)) {
    let mut behavior = menu::kind::<Nobody>(menu::Settings::default(), Vec::new).behavior;
    let cursor = &mut Cursor::default();
    work(&mut Reach { movie, engine, behavior: &mut behavior, cursor, open: &[], functions: &[], added: &[] });
}

/// A game that is not there, as the description of a menu needs one that lasts.
type Nobody = Ours<'static>;

impl Here<'_> {
    fn show(&mut self) {
        let Self { page, movie, screen, engine } = self;
        with_reach(movie, engine, |reach| page.show(&screen.info, reach));
    }

    fn step(&mut self, step: Step) {
        let Self { page, movie, screen, engine } = self;
        if let Step::Tab(tab) = step {
            engine.pipboy.pages.set_tab(Page::Inventory, tab);
        }
        let held = engine.pipboy.arm.holotape();
        let Screen { card, figure, page: list, .. } = screen.clone();
        with_reach(movie, engine, |reach| {
            let mut call = |function: &str, arguments: &[Value]| {
                assert_eq!(page.call(function, arguments, reach), Value::Undefined);
            };
            match step {
                Step::Show => {}
                Step::Choose(place) => {
                    call("onInvItemSelection", &[place.into(), card.into(), figure.into(), list.into()]);
                }
                Step::Use(place) => call("SelectItem", &[place.into()]),
                Step::Model(place) => call("updateItem3D", &[place.into()]),
                Step::Key(place, key) => call("SetQuickkey", &[place.into(), key.into()]),
                Step::Drop(place, count) => call("ItemDrop", &[place.into(), count.into()]),
                Step::Sort => call("SortItemList", &[list.into()]),
                Step::Inspect(place) => call("ExamineItem", &[place.into()]),
                Step::View(is_on) => call("onComponentViewToggle", &[is_on.into()]),
                Step::Tag(component) => call("ToggleComponentFavorite", &[component.into()]),
                Step::Tab(tab) => page.hear(Event::Tab(tab), reach),
                Step::Leave => page.hear(Event::Left, reach),
                Step::Changed => page.hear(Event::ItemsChanged, reach),
            }
        });
        // The arm of the port does by itself what the game has a function for.
        if let Some(tape) = engine.pipboy.arm.holotape() {
            assert_eq!(held, None);
            let text = format!("load {tape} {}", engine.pipboy.arm.is_busy());
            let is_later = |deed: &String| deed == "press" || deed == "count holotape game";
            let place = engine.deeds.iter().position(is_later).unwrap();
            engine.deeds.insert(place, text);
            engine.pipboy.arm = Default::default();
        }
        self.show();
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_page_does_the_same() {
    with_stage(|loaded, game, player| {
        let mut seen: BTreeMap<String, u32> = BTreeMap::new();
        for seed in 0..rounds(40) {
            visit(seed, loaded, game, player, &mut seen);
        }
        game.settings::<Ratings>(0);
        game.settings::<Numbers>(0);
        println!("{seen:?}");
        let wanted = [
            "use",
            "drop",
            "warn",
            "read",
            "toggle",
            "press",
            "pause holotape",
            "stop holotape",
            "load",
            "favorite",
            "inspect",
            "tag",
            "model",
            "show model",
            "hide model",
            "redraw",
            "sort",
            "tab",
            "choose",
        ];
        for what in wanted {
            assert!(seen.contains_key(what), "{what} never came up: {seen:?}");
        }
    });
}

/// Opens both pages for the same things.
fn open<'a>(belongings: &'a Belongings, loaded: &'a Loaded, game: &'a Game, player: Address) -> (There<'a>, Here<'a>) {
    /// The texts about things that cannot be dropped.
    const WARNINGS: [usize; 2] = [0x1_4372_e750, 0x1_4373_1900];

    write(player, HOLOTAPE, 0_usize);
    let table: Address = read(player, 0);
    write(table, 0x368, outside::remove as *const () as usize);
    write(table, 0x758, outside::drop_things as *const () as usize);
    Theirs::new(game).fill();
    let there = There::new(game);

    let forms = &loaded.forms;
    let shelf = Shelf::new(forms, &belongings.both, vec![]);
    let mut pipboy = Pipboy::default();
    Items::new(rules(game, 0), forms).fill(&mut pipboy.tree, &shelf, true);
    let mut movie = Store::new();
    let screen = Screen::new(&mut movie);
    let engine = Ours {
        pipboy,
        shelf,
        random: Random::new(1),
        messages: vec![],
        deeds: vec![],
        tape: None,
        // SAFETY: the game has pointers to text there.
        warnings: WARNINGS.map(|text| unsafe { words(*game.global::<*const c_char>(text)) }),
        made_up: None,
    };
    let mut here = Here { page: ItemPage::default(), movie, screen, engine };
    there.open();
    here.show();
    locked(&DEEDS).clear();
    (there, here)
}

/// The forms of all lines in the order in which the player sees them.
fn lines(here: &Here<'_>) -> Vec<FormId> {
    Line::all(&here.engine.pipboy.tree).map(|line| line.object()).collect()
}

/// A book that teaches a spell is used up, and some holotapes are counted for an achievement. The owner has no such
/// book, and the list of those holotapes is not among the forms that are read here, so both are made up.
#[test]
#[ignore = "needs the game's executable and files"]
fn books_that_teach_are_used_up() {
    /// Where the game has the list of holotapes that count, and where a book has its flags.
    const LIST: usize = 0x1_459d_a5f0;
    const FLAGS: usize = 0x170;
    const TEACHES_SPELL: u8 = 1 << 2;

    with_stage(|loaded, game, player| {
        let forms = &loaded.forms;
        let of_main_plugin = |id: &FormId| id.0 < 0x100_0000;
        let has_name = |title: &Option<String>| title.as_ref().is_some_and(|title| !title.is_empty());
        let books = forms.books.iter().filter(|form| form.flags & 4 == 0 && has_name(&form.data.item.title));
        let book = books.map(|form| form.id).find(of_main_plugin).unwrap();
        let tapes = forms.holotapes.iter().filter(|form| form.flags & 4 == 0 && has_name(&form.data.title));
        let tapes: Vec<_> = tapes.map(|form| form.id).filter(of_main_plugin).take(2).collect();
        let mut belongings = Belongings::new(game);
        for object in [book, tapes[0], tapes[1]] {
            belongings.stacks.push((object, Pile::new(1, Default::default())));
        }
        belongings.hand_over(player, loaded, game);

        let flags = read::<u8>(loaded.address(book), FLAGS);
        write(loaded.address(book), FLAGS, flags | TEACHES_SPELL);
        // SAFETY: the game has a pointer there.
        unsafe { *game.global::<Address>(LIST) = loaded.address(tapes[0]) };
        *locked(&LISTED) = Some(tapes[0]);
        CAN_USE.store(true, Relaxed);
        PLAYS_HOLOTAPE.store(false, Relaxed);
        let mut all = Vec::new();
        for learns in [true, false] {
            LEARNS.store(learns, Relaxed);
            let (there, mut here) = open(&belongings, loaded, game, player);
            here.engine.made_up = Some(made_up(
                "FutureRetroHolotapes_DO",
                &[(Holotape::TAG, tapes[0])],
                &[(Holotape::TAG, tapes[1])],
                book,
            ));
            for place in 0..3 {
                there.step(Step::Use(place));
                here.step(Step::Use(place));
                let deeds = mem::take(&mut *locked(&DEEDS));
                assert_eq!(mem::take(&mut here.engine.deeds), deeds, "{:?}", lines(&here));
                all.extend(deeds);
            }
        }
        write(loaded.address(book), FLAGS, flags);
        // SAFETY: as above.
        unsafe { *game.global::<Address>(LIST) = 0 };
        let count = |what: &str| all.iter().filter(|deed| deed.starts_with(what)).count();
        assert_eq!(["learn", "use up", "count", "press"].map(count), [2, 1, 2, 5], "{all:?}");
    });
}

fn visit(seed: u32, loaded: &Loaded, game: &Game, player: Address, seen: &mut BTreeMap<String, u32>) {
    const STEPS: usize = 40;

    let forms = &loaded.forms;
    let random = &mut Random::new(seed + 100);
    let mut belongings = Belongings::new(game);
    for _ in 0..random.below(50) {
        let object = some_object(random, loaded, &belongings);
        belongings.add(object, random, forms);
    }
    let tapes: Vec<_> = forms.holotapes.iter().map(|form| form.id).collect();
    for kind in
        [&tapes, &forms.keys.iter().map(|form| form.id).collect(), &forms.books.iter().map(|form| form.id).collect()]
    {
        for _ in 0..3 {
            let object = kind[random.below(kind.len() as u32) as usize];
            belongings.stacks.push((object, Pile::new(1, Default::default())));
        }
    }
    // The game counts components wrong if there are several lines of the same junk.
    let mut junk = BTreeSet::new();
    belongings.stacks.retain(|(object, _)| forms.misc_items.get(*object).is_none() || junk.insert(*object));
    // Nothing else would say which of two lines comes first, if both look the same to who sorts them.
    // Stacks that are alike become one, and no two sums of these numbers are the same.
    let mut next = BTreeMap::new();
    for (object, stack) in &mut belongings.stacks {
        let count = next.entry(*object).or_insert(1);
        stack.count = *count;
        *count *= 2;
        stack.marks.remove(Marks::IS_TEMPORARY);
    }
    belongings.hand_over(player, loaded, game);
    let has_loaded_things = random.below(3) == 0;
    HAS_LOADED_THINGS.store(has_loaded_things, Relaxed);
    write(player, 0xd80, usize::from(has_loaded_things));
    let (there, mut here) = open(&belongings, loaded, game, player);
    let count = lines(&here).len() as i32;

    let mut steps = vec![Step::Show];
    for _ in 0..STEPS {
        let step = Step::some(random, count, forms);
        let step = if random.below(2) == 0 { step.at_the_edge(&here, forms) } else { step };
        CAN_USE.store(random.below(4) > 0, Relaxed);
        LEARNS.store(random.below(2) == 0, Relaxed);
        PLAYS_HOLOTAPE.store(random.below(2) == 0, Relaxed);
        IS_IN_POWER_ARMOR.store(random.below(3) == 0, Relaxed);
        // SAFETY: the game has a number there.
        assert_eq!(unsafe { *game.global::<u32>(TAB) }, here.engine.pipboy.pages.tab(Page::Inventory));
        there.step(step);
        here.step(step);
        steps.push(step);
        let about = format!("player {seed}: {:?}", &steps[steps.len().saturating_sub(4)..]);

        let (ours, deeds) = (mem::take(&mut here.engine.deeds), mem::take(&mut *locked(&DEEDS)));
        assert_eq!(ours, deeds, "{about}");
        for deed in &deeds {
            let name = deed.split(' ').take_while(|word| word.chars().all(|letter| letter.is_ascii_lowercase()));
            *seen.entry(name.collect::<Vec<_>>().join(" ")).or_default() += 1;
        }
        *seen.entry(step.name().into()).or_default() += 1;

        let mut movie = locked(&THEIRS);
        assert_eq!(here.movie.log, movie.log, "{about}");
        here.movie.log.clear();
        movie.log.clear();
        for (ours, theirs) in [
            (&here.screen.info, &there.screen.info),
            (&here.screen.card, &there.screen.card),
            (&here.screen.figure, &there.screen.figure),
            (&here.screen.page, &there.screen.page),
        ] {
            let (ours, theirs) = (here.movie.object(ours.number()), movie.object(theirs.number()));
            if ours != theirs {
                let (ours, theirs) = (format!("{ours:#?}"), format!("{theirs:#?}"));
                let different = ours.lines().zip(theirs.lines()).enumerate().find(|(_, (one, other))| one != other);
                let line = different.map_or(0, |(line, _)| line);
                let around =
                    |text: &str| text.lines().skip(line.saturating_sub(12)).take(20).collect::<Vec<_>>().join("\n");
                panic!("{about}\nours:\n{}\ntheirs:\n{}", around(&ours), around(&theirs));
            }
        }
    }
}
