//! The menu itself: what its movie calls and hears, and what buttons do.

use std::sync::Arc;

use f4_core::{formulas::stealing::Loot, name::Name, settings::settings};
use f4_forms::{FormId, Forms};
use f4_platform::input::controls::Context;
use f4_world::{Message, MessageKind, Payload};

use super::{Access, Companion, Container, Deed, Exchange, Line, Load, Mode, Side, Transfer, Visit, Wish};
use crate::{
    items::{
        Judge, KnownForms, Object, Thing,
        card::{Comparison, Numbers, Ratings, Writer, worn_like},
        list::{Edit, Entry, List, Rules},
        order::SortBy,
        shown::{Pages, Viewer, Wearing},
    },
    menu::{Action, Depth, Features, Menu, MenuKind, Reach, Reaction, Surface},
    movie::{Object as MovieObject, Value},
};

/// The name of the menu, and of its movie.
const MENU: &str = "ContainerMenu";
/// The path to what the menu is in the movie.
const ROOT: &str = "root1.FilterHolder_mc.Menu_mc";
/// Where the menu is drawn.
const MODEL: &str = "Container3D";
/// The menu that makes the edges of the picture darker.
const VIGNETTE: &str = "VignetteMenu";
/// The menu that shows a single thing.
const EXAMINE: &str = "ExamineMenu";

/// What the player and the container have at the moment, with all that decides about it.
pub struct View<'a> {
    /// What the player has. Stacks of the same form are beside each other, in both.
    pub own: &'a [Thing<'a>],
    /// What is in the container.
    pub inside: &'a [Thing<'a>],
    /// The player.
    pub judge: &'a dyn Judge,
    /// All forms.
    pub forms: &'a Forms,
    /// Those that decide about lists.
    pub known: &'a KnownForms,
    /// What the container is.
    pub container: Container<'a>,
    /// What decides about clothes, if the container is somebody.
    pub companion: Option<Companion>,
    /// What somebody carries, if the container is somebody.
    pub load: Load,
    /// Whether the player is in jail.
    pub is_in_jail: bool,
    /// Whether somebody is aware of the player.
    pub is_detected: bool,
    /// Whether the perk `CanPlantExplosive` lets the player plant a grenade, nothing makes the other one invulnerable, and
    /// there is no grenade in their pocket yet.
    pub can_plant: bool,
    /// Whether perks let the player take something worn out of pockets.
    pub can_steal_worn: &'a dyn Fn(&Thing<'_>) -> bool,
    /// Whether two stacks of one kind look the same, which are on this side.
    pub looks_same: &'a dyn Fn(Side, &Thing<'_>, &Thing<'_>) -> bool,
    /// Whether the player steals who takes something of this price out of the container.
    pub is_stolen: &'a dyn Fn(&Thing<'_>, i32) -> bool,
    /// Whether the player looks for a thing, or for something that it is made of.
    pub is_tagged: &'a dyn Fn(FormId) -> bool,
    /// `sInventoryPlayerMoneySingularList`, the name of a single cap.
    pub one_cap: &'a str,
    /// `sItemCardMax`, in which `%s` stands for the name of health or action points.
    pub at_most: &'a str,
    /// When something counts as better.
    pub ratings: &'a Ratings,
    /// Numbers on cards.
    pub numbers: &'a Numbers,
}

/// What the menu is opened for.
#[derive(Clone, Debug, PartialEq)]
pub struct Opening {
    /// What the player wants to do: see [`Mode::for_container`].
    pub mode: Mode,
    /// What the container is called, if it is there. That is empty for somebody whose form has no name.
    pub name: Option<Arc<str>>,
    /// Whether the container opens its lid now. Time goes on until that is done.
    pub waits_for_lid: bool,
}

/// What somebody carries, as the movie shows it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Purse {
    /// How heavy all of it is. Nobody asks for that of a container.
    pub weight: f32,
    /// How much they can carry.
    pub most: f32,
    /// How many caps they have.
    pub caps: u32,
}

/// Whether somebody can wear or hold something now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EquipCheck {
    /// They can.
    Possible,
    /// It works, but they are not to change what they wear at the moment.
    Fixed,
    /// They wear it already, it is broken, or something else keeps them from it.
    Impossible,
}

/// Something that happens when the menu closes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ending {
    /// If the lid of the container is open, the player closes it.
    CloseLid,
    /// The owner of the container notices that so many caps are missing, and raises the alarm.
    RaiseAlarm(u32),
    /// What the weapon in the player's hands is loaded with is counted anew.
    CountLoaded,
}

settings! {
    /// What decides when everything is taken at once.
    pub struct TakingAll {
        /// From how many entries on the player is asked before.
        least_entries_to_ask: u32 = Ini("uConfirmContainerTakeAllMinimumItems:Interface", 11),
        /// What weighs something stays if it is not worth more caps than this for each pound. The greatest number turns
        /// that off.
        least_ratio: f32 = Ini("fPackratRatio:Interface", f32::MAX),
    }
}

/// What the menu needs from the rest of the game.
pub trait Host {
    /// Looks at what there is now.
    fn look<R>(&self, action: impl FnOnce(&View<'_>) -> R) -> R;

    /// Looks at what there is now, and changes it. The things that are seen are those from before, all the time.
    ///
    /// The menu does [`Deed::Inspect`] and [`Deed::Close`] itself.
    fn trade<R>(&mut self, action: impl FnOnce(&View<'_>, &mut dyn Exchange) -> R) -> R;

    /// What the menu is opened for.
    fn opening(&self) -> Opening;

    /// The settings for taking everything.
    fn taking_all(&self) -> TakingAll;

    /// Sends a message to a menu.
    fn send(&mut self, message: Message);

    /// Plays a sound of menus.
    fn play(&mut self, sound: &str);

    /// Shows a tutorial about something that begins or ends, such as `PickpocketingEntered`.
    fn teach(&mut self, event: &'static str);

    /// Switches the HUD to its mode `ContainerMode`, or back.
    fn set_shown(&mut self, is_shown: bool);

    /// Draws the list of the container in the color of the HUD, or in the one that warns.
    fn set_warning(&mut self, warns: bool);

    /// Shows things in the container that whoever it is dropped into the world. They are only there as long as the menu is
    /// open.
    fn show_dropped(&mut self);

    /// Shows the core of the power armor that somebody wears among their things, in the same way. There is none if
    /// something they wear has the label that keeps it, if they are leaving the armor, or if the armor is not in its
    /// usual state.
    fn show_core(&mut self);

    /// Takes those things away again.
    fn hide_temporary(&mut self);

    /// Whether the lid of the container is still opening.
    fn is_lid_opening(&self) -> bool;

    /// Does something because the menu closes.
    fn end(&mut self, ending: Ending);

    /// The kinds of things of which somebody has more or less since this was last asked, or nothing if all is the same. An
    /// empty list says that everything can be different.
    fn take_changes(&mut self, side: Side) -> Option<Vec<FormId>>;

    /// What somebody carries.
    fn purse(&self, side: Side) -> Purse;

    /// What something weighs without its parts.
    fn plain_weight(&self, object: FormId) -> f32;

    /// How likely it is that nobody notices when the player takes or gives this, in percent
    /// ([`Pickpocketing::chance`](f4_core::formulas::stealing::Pickpocketing::chance)).
    fn pickpocket_chance(&self, wish: Wish<'_>, loot: Loot) -> i32;

    /// Whether somebody can use a weapon at all, or their race can wear some armor. Nobody asks about other things.
    fn can_use(&self, side: Side, object: FormId) -> bool;

    /// Whether somebody can wear or hold something now.
    fn check_equip(&self, side: Side, entry: &Entry) -> EquipCheck;

    /// Lets somebody put something on, or take it off, and draws them anew. What they wear changes at once, and
    /// whoever is not the player is not to change it back by themselves.
    fn toggle(&mut self, side: Side, entry: &Entry);

    /// Shows the model of something, as if it was not turned or moved yet.
    fn show_model(&mut self, side: Side, entry: &Entry);

    /// Opens the menu that shows a single thing.
    fn inspect(&mut self, side: Side, entry: &Entry);

    /// Does the same for a special thing that the player just got, and notes that they saw it. Says whether the player
    /// has one that they did not see yet.
    fn inspect_new(&mut self, object: FormId) -> bool;

    /// Asks the player whether they want to take everything (`sConfirmContainerTakeAll`). The answer comes as a message of
    /// the kind [`MessageKind::Custom`], with [`Payload::Bool`].
    fn ask_to_take_all(&mut self);
}

/// The game's half of `ContainerMenu`.
#[derive(Debug)]
pub struct ContainerMenu {
    /// The menu in the movie.
    root: Option<MovieObject>,
    mode: Mode,
    /// The lists of the player and the container, in this order.
    lists: [SortedList; 2],
    /// What the container can take.
    load: Load,
    visit: Visit,
    waits_for_lid: bool,
    /// Whether the movie still shows how the menu opens.
    is_appearing: bool,
    inspecting: Inspecting,
}

#[derive(Debug, Default)]
struct SortedList {
    list: List,
    sorting: Sorting,
    /// Whether things moved, so that the list has to be made anew.
    is_old: bool,
}

/// How a list is sorted. Each tab has its own way.
#[derive(Debug, Default)]
struct Sorting {
    tab: usize,
    by: [SortBy; Self::TABS.len()],
}

/// Whether the player looks at a single thing in another menu.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Inspecting {
    #[default]
    No,
    /// The other menu is about to open.
    Soon,
    /// It is open.
    Now,
}

/// How the menu is registered.
pub fn kind<E: Host + 'static>() -> MenuKind<E> {
    const FUNCTIONS: [&str; 17] = [
        "PlaySound",
        "transferItem",
        "onIntroAnimComplete",
        "show3D",
        "exitMenu",
        "takeAllItems",
        "getItemValue",
        "updateItemPickpocketInfo",
        "getSelectedItemEquippable",
        "getSelectedItemEquipped",
        "toggleSelectedItemEquipped",
        "confirmInvest",
        "sendXButton",
        "sendYButton",
        "updateSortButtonLabel",
        "sortItems",
        "inspectItem",
    ];
    let features = Features::PAUSES
        | Features::NAVIGATES
        | Features::IS_UPDATED
        | Features::CURSOR_WITHOUT_GAMEPAD
        | Features::SHOWS_ITEMS
        | Features::DRAWS_CURSOR
        | Features::WALKING_IS_DIRECTION;
    let mut kind =
        MenuKind::new(MENU, ROOT, Depth::Standard, features, FUNCTIONS, |_| Box::new(ContainerMenu::default()));
    kind.behavior.keys = Some(Context::VirtualController);
    kind.behavior.surface = Surface::Model(Name::new(MODEL));
    kind
}

fn message(menu: &str, kind: MessageKind) -> Message {
    Message { menu: Name::new(menu), kind, payload: Payload::None }
}

impl Default for ContainerMenu {
    fn default() -> Self {
        Self {
            root: None,
            mode: Mode::Loot,
            lists: Default::default(),
            load: Load::UNLIMITED,
            visit: Visit::default(),
            waits_for_lid: false,
            is_appearing: true,
            inspecting: Inspecting::No,
        }
    }
}

impl Sorting {
    /// The pages that each tab shows, in the order of the tabs.
    const TABS: [Pages; 8] =
        [Pages::all(), Pages::WEAPONS, Pages::APPAREL, Pages::AID, Pages::MISC, Pages::JUNK, Pages::MODS, Pages::AMMO];

    fn by(&self) -> SortBy {
        self.by.get(self.tab).copied().unwrap_or_default()
    }

    fn go_on(&mut self) {
        if let (Some(by), Some(pages)) = (self.by.get_mut(self.tab), Self::TABS.get(self.tab)) {
            *by = by.next(*pages);
        }
    }
}

impl Side {
    const BOTH: [Self; 2] = [Self::Player, Self::Container];

    fn of_container(is_inside: bool) -> Self {
        if is_inside { Self::Container } else { Self::Player }
    }

    /// The array in the movie with the entries.
    fn array(self) -> &'static str {
        match self {
            Self::Player => "playerListArray",
            Self::Container => "containerListArray",
        }
    }
}

impl<'a> View<'a> {
    fn things(&self, side: Side) -> &'a [Thing<'a>] {
        match side {
            Side::Player => self.own,
            Side::Container => self.inside,
        }
    }

    /// Does something with the rules of a list.
    fn with_rules<R>(&self, mode: Mode, side: Side, sort: SortBy, action: impl FnOnce(&Rules<'a, '_>) -> R) -> R {
        let looks_same = |one: &Thing<'_>, other: &Thing<'_>| (self.looks_same)(side, one, other);
        let access = Access {
            mode,
            side,
            is_in_jail: self.is_in_jail,
            is_detected: self.is_detected,
            companion: self.companion.filter(|_| side == Side::Container),
            can_steal_worn: self.can_steal_worn,
            looks_same: &looks_same,
            known: self.known,
            forms: self.forms,
        };
        let things = self.things(side);
        action(&Rules {
            is_shown: &|thing| access.shows(thing, things),
            looks_same: &looks_same,
            compare: &|one, other| sort.compare(one, other, self.judge, self.forms),
        })
    }

    fn transfer(&self, mode: Mode) -> Transfer<'a> {
        Transfer { mode, container: self.container, can_plant: self.can_plant, known: self.known, forms: self.forms }
    }

    /// What a list shows of an entry, unless it is gone.
    fn line(&self, menu: &ContainerMenu, side: Side, entry: &Entry) -> Option<Line> {
        let things = self.things(side);
        let first = entry.first(things)?;
        let (judge, forms, known) = (self.judge, self.forms, self.known);
        let viewer = Viewer { judge, forms, known, own: self.own, one_cap: self.one_cap, is_tagged: self.is_tagged };
        let writer =
            Writer { judge, forms, known, ratings: self.ratings, numbers: self.numbers, at_most: self.at_most };
        let worn: Vec<_> = worn_like(first.object, self.own).cloned().collect();
        let card = writer.card(first, Comparison { worn: &worn, ..Comparison::default() });
        let is_stolen =
            side == Side::Container && entry.things(things).any(|thing| (self.is_stolen)(thing, first.price));
        let is_to_plant = side == Side::Player && self.transfer(menu.mode).is_to_plant(first, &menu.visit);
        let shown = viewer.show(entry, things)?;
        Some(Line::new((shown, card), first, (menu.mode, side), menu.load_of_other(side), is_stolen, is_to_plant))
    }
}

/// Passes on what happens, but keeps what the menu does itself.
struct Kept<'a> {
    game: &'a mut dyn Exchange,
    /// The special things that the player got.
    found: Vec<FormId>,
    closes: bool,
}

impl Exchange for Kept<'_> {
    fn perform(&mut self, deed: Deed) {
        match deed {
            Deed::Inspect(object) => self.found.push(object),
            Deed::Close => self.closes = true,
            other => self.game.perform(other),
        }
    }

    fn pick_pocket(&mut self, wish: Wish<'_>) -> bool {
        self.game.pick_pocket(wish)
    }

    fn plant(&mut self, grenade: FormId) -> bool {
        self.game.plant(grenade)
    }

    fn lying(&self, entry: &Entry) -> Option<FormId> {
        self.game.lying(entry)
    }

    fn shares_quest(&self, entry: &Entry) -> bool {
        self.game.shares_quest(entry)
    }

    fn steal_value(&self, wish: Wish<'_>) -> u32 {
        self.game.steal_value(wish)
    }

    fn is_own(&self, object: FormId) -> bool {
        self.game.is_own(object)
    }
}

impl ContainerMenu {
    fn entry(&self, side: Side, place: i32) -> Option<&Entry> {
        self.lists[side as usize].list.get(place)
    }

    /// What the one can carry who gets things from this side. The player can always take more.
    fn load_of_other(&self, side: Side) -> Load {
        match side {
            Side::Player => self.load,
            Side::Container => Load::UNLIMITED,
        }
    }

    /// Calls a function of the movie.
    fn tell<E: Host>(&mut self, reach: &mut Reach<'_, E>, function: &str, arguments: &[Value]) {
        if let Some(root) = self.root.clone() {
            reach.invoke(self, &root, function, arguments);
        }
    }

    fn set<E: Host>(&self, reach: &mut Reach<'_, E>, name: &str, value: Value) {
        if let Some(root) = &self.root {
            reach.movie.set_member(root, name, value);
        }
    }

    fn open<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        self.root = object(reach.movie.variable(ROOT));
        let host = &mut *reach.engine;
        host.set_shown(true);
        host.send(message(VIGNETTE, MessageKind::Show));

        let opening = host.opening();
        self.mode = opening.mode;
        self.waits_for_lid = opening.waits_for_lid;
        if self.waits_for_lid {
            reach.behavior.features.remove(Features::PAUSES);
        }
        self.weigh(host);
        if Self::is_power_armor(host) {
            host.teach("PowerArmorTransferEntered");
        }
        let title = match opening.mode {
            Mode::JunkJet => "$JUNK JET".into(),
            Mode::Syringer => "$SYRINGER".into(),
            _ => opening.name.unwrap_or_else(|| "$CONTAINER".into()),
        };
        self.tell(reach, "SetContainerInfo", &[Value::Text(title), Value::Unsigned(self.mode as u32)]);

        let host = &mut *reach.engine;
        host.show_dropped();
        if self.mode == Mode::Pickpocket {
            host.teach("PickpocketingEntered");
            host.show_core();
        }
        host.set_warning(matches!(self.mode, Mode::Steal | Mode::Pickpocket));
        self.refresh_all(reach);
        self.show_junk(reach);
    }

    fn close<E: Host>(&self, host: &mut E) {
        if Self::is_power_armor(host) {
            host.teach("PowerArmorTransferExited");
        }
        if self.mode == Mode::Pickpocket {
            host.teach("PickpocketingExited");
        }
        host.hide_temporary();
        host.end(Ending::CloseLid);
        match self.mode {
            Mode::Steal | Mode::StealPowerArmor if self.visit.stolen > 0 => {
                host.end(Ending::RaiseAlarm(self.visit.stolen));
            }
            Mode::JunkJet | Mode::Syringer => host.end(Ending::CountLoaded),
            _ => {}
        }
        host.set_shown(false);
        host.send(message(VIGNETTE, MessageKind::Hide));
    }

    fn is_power_armor(host: &impl Host) -> bool {
        host.look(|view| view.container.is_power_armor)
    }

    /// Learns how much whoever the container is can still carry. The dead do not mind.
    fn weigh(&mut self, host: &impl Host) {
        self.load = host.look(|view| {
            let carries = view.container.is_actor && !view.container.is_dead;
            if carries { view.load } else { Load::UNLIMITED }
        });
    }

    /// Makes a list anew, or only the entries of some kinds, and tells the movie what is different.
    fn refresh<E: Host>(&mut self, side: Side, changed: &[FormId], reach: &mut Reach<'_, E>) {
        /// More than any list has.
        const ALL: u32 = u32::MAX;

        let SortedList { mut list, sorting, .. } = std::mem::take(&mut self.lists[side as usize]);
        let root = self.root.as_ref();
        let array = root.and_then(|root| object(reach.movie.member(root, side.array())));
        if let Some(array) = array.as_ref().filter(|_| changed.is_empty()) {
            reach.invoke(self, array, "splice", &[Value::Integer(0), Value::Unsigned(ALL)]);
        }
        let lines = reach.engine.look(|view| {
            let things = view.things(side);
            let edits = view.with_rules(self.mode, side, sorting.by(), |rules| {
                if changed.is_empty() { list.fill(things, rules) } else { list.update(changed, things, rules) }
            });
            let lines = edits.into_iter().map(|edit| match edit {
                Edit::Added(place, entry) => (place, Some(view.line(self, side, &entry))),
                Edit::Removed(place) => (place, None),
            });
            lines.collect::<Vec<_>>()
        });
        self.lists[side as usize] = SortedList { list, sorting, is_old: false };

        if let Some(array) = array {
            for (place, added) in lines {
                let place = Value::Integer(place as i32);
                let Some(line) = added else {
                    reach.invoke(self, &array, "splice", &[place, Value::Unsigned(1)]);
                    continue;
                };
                let new = reach.movie.create_object(None);
                if let (Some(line), Value::Object(entry)) = (line, &new) {
                    line.show(reach.movie, entry);
                }
                reach.invoke(self, &array, "splice", &[place, Value::Unsigned(0), new]);
            }
        }
        self.show_purse(side, reach);
    }

    /// Makes both lists anew.
    fn refresh_all<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        for side in Side::BOTH {
            self.refresh(side, &[], reach);
        }
        self.tell(reach, "InvalidateLists", &[]);
        for side in Side::BOTH {
            self.show_purse(side, reach);
        }
    }

    /// Makes the lists anew of whoever has other things now.
    fn refresh_changed<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        for side in Side::BOTH {
            let changes = reach.engine.take_changes(side);
            if changes.is_some() || self.lists[side as usize].is_old {
                self.refresh(side, &changes.unwrap_or_default(), reach);
                self.tell(reach, "InvalidateLists", &[]);
            }
        }
    }

    fn show_purse<E: Host>(&mut self, side: Side, reach: &mut Reach<'_, E>) {
        let Purse { weight, most, caps } = reach.engine.purse(side);
        let (is_inside, [weight, most]) = match side {
            Side::Player => (false, [weight, most].map(|number| number as i64 as u32)),
            Side::Container => (true, [0; 2]),
        };
        // The last one is how many caps come or go, which only merchants show.
        let about = [
            Value::Bool(is_inside),
            Value::Unsigned(weight),
            Value::Unsigned(most),
            Value::Unsigned(caps),
            Value::Integer(0),
        ];
        self.tell(reach, "UpdateEncumbranceAndCaps", &about);
    }

    /// Tells the movie whether the player has junk, which can be stored in a workbench.
    fn show_junk<E: Host>(&self, reach: &mut Reach<'_, E>) {
        let is_junk = |thing: &Thing<'_>| !thing.is_needed_by_quest && !thing.object.components().is_empty();
        let has_junk = reach.engine.look(|view| view.own.iter().any(is_junk));
        self.set(reach, "playerHasJunk", Value::Bool(has_junk));
    }

    /// Lets things change hands, and does what the menu itself has to do then.
    fn trade<E: Host, R>(
        &mut self,
        reach: &mut Reach<'_, E>,
        action: impl FnOnce(&Self, &Transfer<'_>, &View<'_>, &mut Visit, &mut dyn Exchange) -> R,
    ) -> R {
        let mut visit = self.visit;
        let (result, found, closes) = reach.engine.trade(|view, game| {
            let mut kept = Kept { game, found: Vec::new(), closes: false };
            let result = action(self, &view.transfer(self.mode), view, &mut visit, &mut kept);
            (result, kept.found, kept.closes)
        });
        self.visit = visit;
        for object in found {
            if reach.open.last().is_some_and(|top| **top == *MENU) && reach.engine.inspect_new(object) {
                self.set(reach, "visible", Value::Bool(false));
                self.set(reach, "inspectingFeaturedItem", Value::Bool(true));
            }
        }
        if closes {
            reach.engine.send(message(MENU, MessageKind::Hide));
        }
        result
    }

    /// Does what the player chose in the movie.
    fn move_chosen<E: Host>(&mut self, place: i32, amount: u32, from: Side, reach: &mut Reach<'_, E>) {
        self.set(reach, "playFocusSounds", Value::Bool(false));
        if let Some(entry) = self.entry(from, place).cloned() {
            let is_moved = self.trade(reach, |menu, transfer, view, visit, game| {
                let room = |thing: &Thing<'_>, count| menu.load_of_other(from).room_for(thing, count);
                transfer.move_chosen(Wish { entry: &entry, amount, from }, view.things(from), room, visit, game)
            });
            if is_moved {
                for list in &mut self.lists {
                    list.list.expire();
                    list.is_old = true;
                }
                reach.engine.send(message(MENU, MessageKind::InventoryUpdate));
            }
        }
        self.weigh(reach.engine);
        self.set(reach, "playFocusSounds", Value::Bool(true));
        self.show_junk(reach);
    }

    fn take_all<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        let least_ratio = reach.engine.taking_all().least_ratio;
        self.trade(reach, |menu, transfer, view, visit, game| {
            let entries = menu.lists[Side::Container as usize].list.entries();
            transfer.take_all(entries, least_ratio, view.inside, visit, game);
        });
    }

    fn store_junk<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        self.trade(reach, |menu, transfer, view, visit, game| {
            transfer.store_junk(menu.lists[Side::Player as usize].list.entries(), view.own, visit, game);
        });
        self.refresh_all(reach);
        self.show_junk(reach);
    }

    /// Does what a button stands for, and says whether it has a meaning here.
    fn press<E: Host>(&mut self, button: &str, reach: &mut Reach<'_, E>) -> bool {
        match button {
            "Cancel" => reach.engine.send(message(MENU, MessageKind::Hide)),
            "XButton" => {
                let count = self.lists[Side::Container as usize].list.last_count();
                if count as u32 >= reach.engine.taking_all().least_entries_to_ask {
                    reach.engine.ask_to_take_all();
                    self.set(reach, "messageBoxIsActive", Value::Bool(true));
                } else {
                    self.take_all(reach);
                }
            }
            "YButton" if self.mode == Mode::Workbench => self.store_junk(reach),
            "YButton" => self.tell(reach, "onToggleEquip", &[]),
            "L3" => self.tell(reach, "requestSort", &[]),
            "R3" => self.tell(reach, "onInspect", &[]),
            _ => return false,
        }
        true
    }

    /// Tells the movie how likely it is that nobody notices, while somebody's pockets are picked.
    fn show_chance<E: Host>(&mut self, place: i32, side: Side, amount: i32, reach: &mut Reach<'_, E>) {
        /// The movie says this for all of an entry.
        const ALL: i32 = -1;

        if self.mode != Mode::Pickpocket {
            return;
        }
        let entry = self.entry(side, place).cloned();
        let amount = entry.as_ref().and_then(|entry| {
            reach.engine.look(|view| {
                let things = view.things(side);
                let first = entry.first(things)?;
                let can_be_planted = view.transfer(self.mode).is_to_plant(first, &self.visit);
                Some(match amount {
                    _ if can_be_planted => 1,
                    ALL => entry.count(things),
                    amount => amount as u32,
                })
            })
        });
        let wish = entry.as_ref().zip(amount).map(|(entry, amount)| Wish { entry, amount, from: side });
        let is_actor = reach.engine.look(|view| view.container.is_actor);
        let chance = wish.filter(|_| is_actor).map_or(0, |wish| {
            let value = reach.engine.trade(|_, game| game.steal_value(wish)).max(1);
            let weight = reach.engine.plain_weight(wish.entry.object) * wish.amount as f32;
            reach.engine.pickpocket_chance(wish, Loot { value, weight })
        });
        let is_there = wish.is_some();
        let about = [Value::Bool(is_there), Value::Bool(side == Side::Container), Value::Unsigned(chance as u32)];
        self.tell(reach, "UpdatePickpocketInfo", &about);
    }

    /// Whether whoever has something can wear or hold it, which the movie offers then.
    fn can_equip<E: Host>(&self, place: i32, side: Side, host: &E) -> bool {
        let Some(entry) = self.entry(side, place).filter(|_| Self::is_somebody(side, host)) else { return false };
        let can_be_worn = host.look(|view| {
            let first = entry.first(view.things(side));
            first.is_some_and(|first| matches!(first.object, Object::Weapon(_) | Object::Armor(_)))
        });
        can_be_worn
            && host.can_use(side, entry.object)
            && match host.check_equip(side, entry) {
                EquipCheck::Possible => true,
                EquipCheck::Fixed => side == Side::Container,
                EquipCheck::Impossible => false,
            }
    }

    fn is_equipped<E: Host>(&self, place: i32, side: Side, host: &E) -> bool {
        let Some(entry) = self.entry(side, place).filter(|_| Self::is_somebody(side, host)) else { return false };
        host.look(|view| {
            let first = entry.first(view.things(side));
            first.is_some_and(|first| Wearing::of(first, view.forms) != Wearing::No)
        })
    }

    fn is_somebody(side: Side, host: &impl Host) -> bool {
        side == Side::Player || host.look(|view| view.container.is_actor)
    }

    fn toggle<E: Host>(&self, place: i32, side: Side, host: &mut E) {
        let Some(entry) = self.entry(side, place).filter(|_| Self::is_somebody(side, host)) else { return };
        let can_be_toggled = host.look(|view| {
            let first = entry.first(view.things(side));
            first.is_some_and(|first| !matches!(first.object, Object::Ammo(_)))
        });
        if can_be_toggled {
            if self.mode == Mode::Companion {
                host.trade(|_, game| game.perform(Deed::ChooseClothes));
            }
            host.toggle(side, entry);
            host.send(message(MENU, MessageKind::InventoryUpdate));
        }
    }

    /// Shows the entry alone that is chosen in the movie.
    fn inspect<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        let Some(root) = self.root.clone() else { return };
        let side = Side::of_container(boolean(&reach.movie.member(&root, "containerIsSelected")));
        let place = whole(&reach.movie.member(&root, "selectedIndex"));
        let Some(entry) = place.and_then(|place| self.entry(side, place)).cloned() else { return };
        self.set(reach, "visible", Value::Bool(false));
        self.inspecting = Inspecting::Soon;
        reach.engine.inspect(side, &entry);
    }

    /// Goes on when the player has seen enough of a single thing.
    fn end_inspecting<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        self.inspecting = Inspecting::No;
        self.set(reach, "visible", Value::Bool(true));
        self.tell(reach, "onEndInspect", &[]);
    }
}

impl<E: Host> Menu<E> for ContainerMenu {
    fn call(&mut self, function: &str, arguments: &[Value], reach: &mut Reach<'_, E>) -> Value {
        // A place in a list, and whether that is the one of the container.
        let chosen = || match arguments {
            [place, is_inside, ..] => Some((whole(place)?, Side::of_container(boolean(is_inside)))),
            _ => None,
        };
        match function {
            "PlaySound" => {
                if let [Value::Text(sound)] = arguments {
                    reach.engine.play(sound);
                }
            }
            "transferItem" => {
                if let [place, amount, is_inside, ..] = arguments
                    && let (Some(place), Some(amount)) = (whole(place), whole(amount))
                {
                    self.move_chosen(place, amount as u32, Side::of_container(boolean(is_inside)), reach);
                }
            }
            "onIntroAnimComplete" => self.is_appearing = false,
            "show3D" => {
                if let Some((place, side)) = chosen()
                    && let Some(entry) = self.entry(side, place)
                {
                    reach.engine.show_model(side, entry);
                }
            }
            "exitMenu" => {
                self.press("Cancel", reach);
            }
            "takeAllItems" | "sendXButton" => {
                self.press("XButton", reach);
            }
            "sendYButton" => {
                self.press("YButton", reach);
            }
            "getItemValue" => {
                let price = chosen().and_then(|(place, side)| {
                    let entry = self.entry(side, place)?;
                    reach.engine.look(|view| Some(entry.first(view.things(side))?.price))
                });
                return Value::Unsigned(price.unwrap_or(0) as u32);
            }
            "updateItemPickpocketInfo" => {
                if let (Some((place, side)), Some(amount)) = (chosen(), arguments.get(2).and_then(whole)) {
                    self.show_chance(place, side, amount, reach);
                }
            }
            "getSelectedItemEquippable" => {
                return Value::Bool(chosen().is_some_and(|(place, side)| self.can_equip(place, side, reach.engine)));
            }
            "getSelectedItemEquipped" => {
                return Value::Bool(chosen().is_some_and(|(place, side)| self.is_equipped(place, side, reach.engine)));
            }
            "toggleSelectedItemEquipped" => {
                if let Some((place, side)) = chosen() {
                    self.toggle(place, side, reach.engine);
                }
            }
            "updateSortButtonLabel" => {
                if let Some((side, tab)) = tab(arguments) {
                    let sorting = &mut self.lists[side as usize].sorting;
                    sorting.tab = tab;
                    let label = sorting.by().label();
                    self.set(reach, "sortButtonLabel", Value::Text(label.into()));
                }
            }
            "sortItems" => {
                if let Some((side, tab)) = tab(arguments) {
                    let sorting = &mut self.lists[side as usize].sorting;
                    sorting.tab = tab;
                    if arguments.get(2).is_some_and(boolean) {
                        sorting.go_on();
                    }
                    self.refresh(side, &[], reach);
                    self.tell(reach, "InvalidateLists", &[]);
                }
            }
            "inspectItem" => self.inspect(reach),
            // Only merchants have something to confirm.
            _ => {}
        }
        Value::Undefined
    }

    fn receive(&mut self, message: &Message, reach: &mut Reach<'_, E>) -> Reaction {
        match message.kind {
            MessageKind::Show => self.open(reach),
            MessageKind::Hide | MessageKind::ForceHide => self.close(reach.engine),
            MessageKind::Update => {
                if self.waits_for_lid && !reach.engine.is_lid_opening() {
                    self.waits_for_lid = false;
                    reach.behavior.features.insert(Features::PAUSES);
                }
                return Reaction::PassOn;
            }
            MessageKind::InventoryUpdate => self.refresh_changed(reach),
            MessageKind::Custom => {
                let Payload::Bool(takes_all) = message.payload else { return Reaction::PassOn };
                self.set(reach, "messageBoxIsActive", Value::Bool(false));
                if takes_all {
                    self.take_all(reach);
                }
            }
            MessageKind::ShowAgain | MessageKind::InputDeviceChanged => return Reaction::PassOn,
        }
        Reaction::Handled
    }

    fn wants(&self, action: &Action) -> bool {
        !self.is_appearing
            && self.inspecting == Inspecting::No
            && !action.is_forbidden
            && (action.is_new() || action.is_released())
    }

    fn act(&mut self, action: &Action, reach: &mut Reach<'_, E>) -> bool {
        action.is_released() && self.press(&action.name, reach)
    }

    fn update(&mut self, _: f32, reach: &mut Reach<'_, E>) {
        let is_open = reach.open.iter().any(|menu| **menu == *EXAMINE);
        match self.inspecting {
            Inspecting::Soon if is_open => self.inspecting = Inspecting::Now,
            Inspecting::Now if !is_open => self.end_inspecting(reach),
            Inspecting::No | Inspecting::Soon | Inspecting::Now => {}
        }
    }
}

fn object(value: Value) -> Option<MovieObject> {
    if let Value::Object(object) = value { Some(object) } else { None }
}

fn boolean(value: &Value) -> bool {
    matches!(value, Value::Bool(true))
}

/// A whole number, whatever kind of number the movie gives.
fn whole(value: &Value) -> Option<i32> {
    match *value {
        Value::Integer(number) => Some(number),
        Value::Unsigned(number) => Some(number as i32),
        Value::Number(number) => Some(number as i32),
        Value::Undefined | Value::Null | Value::Bool(_) | Value::Text(_) | Value::Object(_) => None,
    }
}

/// Which list, and which tab of it, a movie wants to sort.
fn tab(arguments: &[Value]) -> Option<(Side, usize)> {
    let [is_inside, tab, ..] = arguments else { return None };
    Some((Side::of_container(boolean(is_inside)), usize::try_from(whole(tab)?).ok()?))
}
