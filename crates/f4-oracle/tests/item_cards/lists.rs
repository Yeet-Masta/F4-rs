//! The lists of the menu for containers: entries, order, filter and lines.

use std::{
    cmp::Ordering,
    ffi::c_void,
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
};

use f4_core::random::Random;
use f4_forms::{
    Form, FormId, Forms,
    equipment::Armor,
    instance::{Assembly, MadeArmor},
};
use f4_gameplay::inventory::{Marks, Particulars, Stack, Then};
use f4_oracle::game::Game;
use f4_ui::{
    items::{
        Judge, KnownForms, Object, Thing,
        card::{Comparison, Numbers, Ratings, Writer, worn_like},
        figures::{Figures, Kind},
        list::{Edit, List, Rules},
        order::SortBy,
        shown::{Pages, Viewer},
    },
    menus::container::{Access, Companion, Line, Load, Mode, Side, is_explosive},
    movie::{Movie, Value},
};

use super::{
    Address, call,
    loaded::Loaded,
    locked, menus, moves,
    player::{
        ARMOR_FACTOR, Both, HAS_PERK_TO_PLANT, IS_IN_POWER_ARMOR, Player, can_steal_worn, dress, is_wanted,
        owner_allows, some_particulars, with_player,
    },
    read,
    values::{Raw, Store, Tree},
    write, zeros,
};

const MODES: [Mode; 9] = [
    Mode::Loot,
    Mode::Steal,
    Mode::Pickpocket,
    Mode::Companion,
    Mode::PowerArmor,
    Mode::JunkJet,
    Mode::Workbench,
    Mode::Syringer,
    Mode::StealPowerArmor,
];

const SORTS: [SortBy; 7] =
    [SortBy::Name, SortBy::Damage, SortBy::Rate, SortBy::Range, SortBy::Accuracy, SortBy::Price, SortBy::Weight];

/// The pages of a list, in the order in which the menu numbers them.
const PAGES: [Pages; 8] =
    [Pages::all(), Pages::WEAPONS, Pages::APPAREL, Pages::AID, Pages::MISC, Pages::JUNK, Pages::MODS, Pages::AMMO];

/// What the game said about changes of a list.
static EDITS: Mutex<Vec<(u32, usize)>> = Mutex::new(Vec::new());

/// `BSTEventSource<InvInterfaceStateChangeEvent>::Notify`.
extern "win64" fn note_edit(interface: Address, event: &[u32; 2]) {
    let [kind, place] = *event;
    locked(&EDITS).push((kind, place as usize));
    menus::hear(interface, event);
}

/// What the port says about changes of a list, as the game does.
fn in_numbers(edits: &[Edit]) -> Vec<(u32, usize)> {
    let number = |edit: &Edit| match edit {
        Edit::Added(place, _) => (0, *place),
        Edit::Removed(place) => (1, *place),
    };
    edits.iter().map(number).collect()
}

/// The function of a companion that says whether they have a label.
extern "win64" fn has_label(_: Address, label: Address, _: Address) -> bool {
    if label == moves::FRAME_LABEL.load(Relaxed) { moves::IS_FRAME.load(Relaxed) } else { SHOWS_WORN.load(Relaxed) }
}
static SHOWS_WORN: AtomicBool = AtomicBool::new(false);

/// The function of somebody that says whether nothing can hurt them.
extern "win64" fn is_invulnerable(_: Address) -> bool {
    IS_INVULNERABLE.load(Relaxed)
}
pub static IS_INVULNERABLE: AtomicBool = AtomicBool::new(false);

/// Whether there is a grenade in their pocket already.
extern "win64" fn has_grenade(_: Address) -> bool {
    HAS_GRENADE.load(Relaxed)
}
pub static HAS_GRENADE: AtomicBool = AtomicBool::new(false);

/// The numbers by which the game finds the player and the container. Each is also the place among all handles.
pub const PLAYER: u32 = 1;
pub const CONTAINER: u32 = 2;

/// Where the game has its interface for inventories.
const INTERFACE: usize = 0x1_458d_4980;

/// Lets the game find a reference by a number.
fn give_handle(reference: Address, number: u32, game: &Game) {
    /// The game's list of all references with numbers, whose items are 16 bytes long.
    const HANDLES: usize = 0x1_438c_d030;
    const IS_USED: u32 = 1 << 26;
    const HAS_HANDLE: u32 = 1 << 10;
    /// Who counts references never gets to 0 here.
    const IN_USE: u32 = 0x100;
    write(reference, 0x28, number << 11 | HAS_HANDLE | IN_USE);
    let handle = HANDLES + number as usize * 16;
    // SAFETY: this is in the game's list, and nobody else has these numbers.
    unsafe {
        *game.global::<u32>(handle) = IS_USED;
        *game.global::<Address>(handle + 8) = reference + 0x20;
    }
}

extern "win64" fn nothing() -> usize {
    0
}

/// Does something with the game that has an interface for inventories, while the player and a container have numbers.
pub fn with_references(action: impl FnOnce(&'static Loaded, &Game, Address, Address)) {
    /// Where the game has the number of the player, and the player once more.
    const PLAYER_NUMBER: usize = 0x1_45aa_4390;
    const PLAYER_REFERENCE: usize = 0x1_459d_6fd0;
    with_player(|loaded, game, player| {
        let table = vec![nothing as *const () as usize; 0x200].leak();
        let labels = vec![has_label as *const () as usize; 4].leak();
        let container = zeros(0x1000);
        // What both are asked when things are moved.
        let player_table: Address = read(player, 0);
        for (place, function) in [
            (0x368, moves::remove as *const () as usize),
            (0x630, moves::pick_up_sound as *const () as usize),
            (0x760, moves::pick_up as *const () as usize),
            (0x600, moves::is_dead as *const () as usize),
            (0x3b8, moves::note_change as *const () as usize),
        ] {
            write(player_table, place, function);
            table[place / 8] = function;
        }
        write(container, 0x300, 1_usize);
        write(container, 0, table.as_ptr());
        write(container, 0x20, table.as_ptr());
        write(container, 0x50, labels.as_ptr());
        for somebody in [player, container] {
            write(somebody, 0x100, call!(game, 0x1_4008_0750, fn(Address) -> Address, zeros(0x28)));
        }
        write(container, 0x110, vec![is_invulnerable as *const () as usize; 8].leak().as_ptr());
        write(player, 0x20, table.as_ptr());
        give_handle(player, PLAYER, game);
        give_handle(container, CONTAINER, game);
        let interface = call!(game, 0x1_40d4_5280, fn(Address) -> Address, zeros(0xd0));
        // SAFETY: the game has pointers and a number there.
        unsafe {
            *game.global::<Address>(INTERFACE) = interface;
            *game.global::<u32>(PLAYER_NUMBER) = PLAYER;
            *game.global::<Address>(PLAYER_REFERENCE) = player;
        }
        action(loaded, game, player, container);
        // SAFETY: as above.
        unsafe {
            *game.global::<Address>(INTERFACE) = 0;
            *game.global::<Address>(PLAYER_REFERENCE) = 0;
        }
    });
}

/// The functions that only these tests replace, also those of [`super::held`] and
/// [`super::quick`]. Other tests use the same player without them.
pub fn replacements() -> impl Iterator<Item = (usize, *const c_void)> {
    let of_lists = [
        // `AIProcess::GetPlantedExplosive`.
        (0x1_40e3_c420, has_grenade as *const c_void),
        // `TaskQueueInterface::QueueInventoryItemStackUpdated`, which tells menus later.
        (0x1_40d6_0120, nothing as *const c_void),
        (0x1_40aa_25e0, note_edit as *const c_void),
        // `TESObjectREFR::GetOwner`, for a container.
        (0x1_4047_ed20, nothing as *const c_void),
    ];
    of_lists.into_iter().chain(super::held::replacements()).chain(super::quick::replacements())
}

/// An `InventoryUserUIInterface` for the things of somebody.
pub fn make_interface(number: u32) -> Address {
    let interface = zeros(0x80);
    write(interface, 0x58, number);
    interface
}

/// The entries of the game: the form, and the places of the stacks.
pub fn entries_there(interface: Address, things: &Both, game: &Game) -> Vec<(FormId, Vec<u16>)> {
    const INLINE: u32 = 1 << 31;
    // SAFETY: the game has a pointer there.
    let inventories = unsafe { *game.global::<Address>(INTERFACE) };
    let (items, count): (Address, u32) = (read(interface, 0x60), read(interface, 0x70));
    let entry = |place| {
        let entry = items + place * 0x20;
        let item = call!(game, 0x1_401a_3650, fn(Address, Address) -> Address, inventories, entry);
        assert!(item >= things.item(0));
        let stacks = if read::<u32>(entry, 8) & INLINE != 0 { entry + 0x10 } else { read(entry, 0x10) };
        let stacks = (0..read::<u32>(entry, 0x18) as usize).map(|place| read(stacks, place * 2)).collect();
        (FormId(read(read(item, 0), 0x14)), stacks)
    };
    (0..count as usize).map(entry).collect()
}

fn entries_here(list: &List) -> Vec<(FormId, Vec<u16>)> {
    list.entries().iter().map(|entry| (entry.object, entry.stacks.clone())).collect()
}

/// Things that are in containers together: a few of each of some kinds, and some of one kind that differ.
pub fn fill(
    both: &mut Both,
    count: u32,
    can_wear: bool,
    random: &mut Random,
    loaded: &Loaded,
    game: &Game,
) -> Vec<FormId> {
    let forms = &loaded.forms;
    let all = objects(forms);
    let known = KnownForms::find(forms);
    let labelled = |label: Option<f4_forms::Link<f4_forms::keyword::Keyword>>| {
        let label = label.unwrap();
        let has = |id: &FormId| Object::find(forms, *id).unwrap().labels().contains(&label);
        all.iter().flatten().copied().filter(has).collect::<Vec<_>>()
    };
    let thrown = |id: &FormId| is_explosive(Object::find(forms, *id).unwrap(), forms);
    let rare = [
        labelled(known.syringer_ammo),
        labelled(known.battery),
        labelled(known.power_armor),
        all[0].iter().copied().filter(thrown).collect(),
        forms.misc_items.iter().filter(|form| !form.data.components.is_empty()).map(|form| form.id).collect(),
    ];
    let mut kinds = Vec::new();
    for _ in 0..count {
        let of = if random.below(2) == 0 {
            &rare[random.below(rare.len() as u32) as usize]
        } else {
            &all[random.below(all.len() as u32) as usize]
        };
        let object = of[random.below(of.len() as u32) as usize];
        for _ in 0..1 + random.below(4) {
            let particulars = some_particulars(object, random, forms);
            let marks = [0, 0, 1, 3, 0x10][random.below(5) as usize];
            let marks = Marks::from_bits_retain(if can_wear { marks } else { 0 });
            both.add(object, Stack { count: 1 + random.below(5), marks, particulars }, loaded, game);
        }
        kinds.push(object);
    }
    kinds
}

/// What can be carried, by type.
fn objects(forms: &Forms) -> Vec<Vec<FormId>> {
    vec![
        forms.weapons.iter().map(|form| form.id).collect(),
        forms.armor.iter().map(|form| form.id).collect(),
        forms.ingestibles.iter().map(|form| form.id).collect(),
        forms.ammo.iter().map(|form| form.id).collect(),
        forms.misc_items.iter().map(|form| form.id).collect(),
        forms.books.iter().map(|form| form.id).collect(),
        forms.keys.iter().map(|form| form.id).collect(),
        forms.holotapes.iter().map(|form| form.id).collect(),
        vec![FormId(0xf)],
    ]
}

/// What decides about a list, for both.
pub struct Situation {
    pub mode: Mode,
    pub side: Side,
    pub is_in_jail: bool,
    pub is_detected: bool,
    /// Whether whoever has the things can wear them.
    pub is_actor: bool,
    pub companion: Option<Companion>,
    /// The same, whoever has the things.
    pub clothes: Companion,
    pub sort: SortBy,
    pub page: usize,
}

impl Situation {
    pub fn some(random: &mut Random, container: Address, player: Address) -> Self {
        let mut some = |count: u32| random.below(count) as usize;
        let side = [Side::Player, Side::Container][some(2)];
        let (is_actor, body) = (some(2) == 0, 2 + some(12) as u32);
        IS_IN_POWER_ARMOR.store(some(3) == 0, Relaxed);
        ARMOR_FACTOR.store([0.0_f32, 1.35][some(2)].to_bits(), Relaxed);
        SHOWS_WORN.store(some(3) == 0, Relaxed);
        write(container, 0x1a, if is_actor { 0x41_u8 } else { 0x40 });
        /// Where somebody has their race, and where a race has the place for clothes on the body.
        const RACE: usize = 0x418;
        const BODY: usize = 0x1c4;
        let race = zeros(0x6d8);
        write(race, BODY, body);
        write(container, RACE, race);
        let is_in_jail = some(3) == 0;
        write(player, 0xa30, u32::from(is_in_jail));
        let companion = Companion { body_part: 1 << body, shows_worn: SHOWS_WORN.load(Relaxed) };
        Self {
            mode: MODES[some(9)],
            side,
            is_in_jail,
            is_detected: some(2) == 0,
            is_actor: is_actor || side == Side::Player,
            companion: (is_actor && side == Side::Container).then_some(companion),
            clothes: companion,
            sort: SORTS[some(7)],
            page: some(PAGES.len() as u32),
        }
    }

    /// The game's `nsContainerMenu::ValidFunc` and `ContainerMenuBase::ItemSorter`.
    pub fn there(&self, number: u32) -> [Address; 2] {
        const IS_VALID: usize = 0x1_4126_92b0;
        let filter = zeros(0x20);
        write(filter, 0, vec![IS_VALID; 2].leak().as_ptr());
        write(filter, 8, number);
        write(filter, 0x18, self.mode as u32);
        write(filter, 0x1c, if self.is_detected { 30 } else { -5 });
        let sorter = zeros(0x3c);
        write(sorter, self.page * 4, self.sort as u32);
        write(sorter, 0x38, self.page as u32);
        [filter, sorter]
    }

    /// Does something with our rules.
    pub fn with_rules<'a, R>(
        &self,
        things: &[Thing<'a>],
        both: &'a Both,
        judge: &Player<'_>,
        action: impl FnOnce(&Rules<'a, '_>) -> R,
    ) -> R {
        let forms = judge.forms;
        let known = KnownForms::find(forms);
        let looks_same = |one: &Thing<'_>, other: &Thing<'_>| {
            let stacks = both.ours.held().iter().find(|held| held.object() == one.object.id()).unwrap().stacks();
            let [one, other] = [one, other].map(|thing| &stacks[usize::from(thing.stack)].particulars);
            one.looks_like(other, forms)
        };
        let access = Access {
            mode: self.mode,
            side: self.side,
            is_in_jail: self.is_in_jail,
            is_detected: self.is_detected,
            companion: self.companion,
            can_steal_worn: &|thing| can_steal_worn(thing.object.id()),
            looks_same: &looks_same,
            known: &known,
            forms,
        };
        let compare = |one: &Thing<'_>, other: &Thing<'_>| {
            // The game asks the player about the second one only if there is a stack of the first one with its number.
            let has_such =
                things.iter().any(|thing| thing.object.id() == one.object.id() && thing.stack == other.stack);
            let load = if has_such { other.load } else { other.weight };
            self.sort.compare(one, &Thing { load, ..other.clone() }, judge, forms)
        };
        action(&Rules { is_shown: &|thing| access.shows(thing, things), looks_same: &looks_same, compare: &compare })
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn lists_have_the_same_entries() {
    with_references(|loaded, game, player, container| {
        let forms = &loaded.forms;
        let random = &mut Random::new(11);
        let (mut entries, mut shown) = (0, [0; 9]);
        for round in 0..400 {
            let situation = Situation::some(random, container, player);
            let (owner, number) = match situation.side {
                Side::Player => (player, PLAYER),
                Side::Container => (container, CONTAINER),
            };
            let mut both = Both::new(game);
            let count = 1 + random.below(25);
            let kinds = fill(&mut both, count, situation.is_actor, random, loaded, game);
            write(both.theirs, 0x74, number);
            write(owner, 0xf8, both.theirs);
            let interface = make_interface(number);
            let [filter, sorter] = situation.there(number);
            locked(&EDITS).clear();
            call!(game, 0x1_40b0_e6d0, fn(Address, Address, Address), interface, filter, sorter);

            let mut list = List::default();
            let own = f4_gameplay::inventory::Inventory::default();
            let judge = Player { forms, own: &own };
            let things = both.things(forms);
            let edits = situation.with_rules(&things, &both, &judge, |rules| list.fill(&things, rules));
            let (here, there) = (entries_here(&list), entries_there(interface, &both, game));
            if here != there {
                let place = here.iter().zip(&there).position(|(here, there)| here != there).unwrap_or(0);
                for (object, stacks) in [here.get(place), there.get(place)].into_iter().flatten() {
                    let thing = things.iter().find(|thing| thing.object.id() == *object && thing.stack == stacks[0]);
                    let Thing { name, count, load, weight, price, item, assembly, .. } = thing.unwrap();
                    println!("{object} {name} {count} {load} {weight} {price} {item:?} {assembly:?}");
                }
                println!("sorted by {:?}", situation.sort);
            }
            assert_eq!(here, there, "{round}: {:?}", situation.mode);
            assert_eq!(in_numbers(&edits), std::mem::take(&mut *locked(&EDITS)), "{round}");
            entries += list.entries().len();
            shown[situation.mode as usize] += list.entries().len();
            drop(things);

            // Some things are gone, and others came.
            let mut changed: Vec<FormId> = Vec::new();
            for &kind in &kinds {
                if random.below(3) == 0 && !changed.contains(&kind) {
                    let (form, all) = (loaded.address(kind), 1000);
                    while both.ours.held().iter().any(|held| held.object() == kind) {
                        call!(
                            game,
                            0x1_401a_bfb0,
                            fn(Address, Address, u32, u32, bool) -> u32,
                            both.theirs,
                            form,
                            0,
                            all,
                            false
                        );
                        both.ours.remove(kind, 0, all, Then::Join, forms);
                    }
                    changed.push(kind);
                }
            }
            let more = random.below(4);
            let new = fill(&mut both, more, situation.is_actor, random, loaded, game);
            // The game forgets what was gone for a moment, so that it takes the old entries out earlier.
            let came_back = new.iter().any(|kind| changed.contains(kind));
            changed.extend(new);
            let addresses: Vec<_> = changed.iter().map(|&kind| loaded.address(kind)).collect();
            let wanted = [addresses.as_ptr().expose_provenance(), 0, addresses.len()];
            call!(game, 0x1_40b0_fab0, fn(Address, &[usize; 3], Address, Address), interface, &wanted, filter, sorter);
            let things = both.things(forms);
            let edits = situation.with_rules(&things, &both, &judge, |rules| list.update(&changed, &things, rules));
            assert_eq!(entries_here(&list), entries_there(interface, &both, game), "{round}, again");
            let theirs = std::mem::take(&mut *locked(&EDITS));
            assert!(came_back || in_numbers(&edits) == theirs, "{round}, again: {edits:?} {theirs:?}");
        }
        println!("{entries} entries, by mode {shown:?}");
        assert!(shown.iter().all(|count| *count > 20), "{shown:?}");
    });
}

#[test]
#[ignore = "needs the game's executable"]
fn the_button_for_sorting_goes_on_the_same() {
    with_player(|_, game, _| {
        for (place, pages) in PAGES.into_iter().enumerate() {
            for sort in SORTS {
                let sorter = zeros(0x3c);
                write(sorter, place * 4, sort as u32);
                write(sorter, 0x38, place as u32);
                call!(game, 0x1_40b0_af60, fn(Address), sorter);
                assert_eq!(sort.next(pages) as u32, read::<u32>(sorter, place * 4), "{sort:?} {pages:?}");
            }
            // SAFETY: the game has the pages of each tab there.
            let theirs = unsafe { *game.global::<u32>(0x1_4377_d260 + place * 4) };
            assert_eq!(Pages::from_bits_truncate(theirs), pages);
        }
        for (place, sort) in SORTS.into_iter().enumerate() {
            // SAFETY: the game has a text for each there.
            let label = unsafe { f4_oracle::game::text(*game.global::<*const u8>(0x1_4377_d220 + place * 8)) };
            assert_eq!(sort.label(), label);
        }
    });
}

#[test]
#[ignore = "needs the game's executable and files"]
fn lines_show_the_same() {
    /// Where the menu has its mode, and for the player and then the container, what they carry and can carry.
    const MODE: usize = 0x410;
    const LOADS: usize = 0x418;
    const SHOWN_CONTAINER: usize = 0x428;
    with_references(|loaded, game, player, container| {
        let forms = &loaded.forms;
        let known = KnownForms::find(forms);
        let random = &mut Random::new(3);
        let (mut better, mut stolen, mut planted) = (0, 0, 0);
        for round in 0..250 {
            let [has_perk, is_invulnerable, has_grenade] = [(); 3].map(|()| random.below(4) == 0);
            let has_perk = !has_perk;
            HAS_PERK_TO_PLANT.store(has_perk, Relaxed);
            IS_INVULNERABLE.store(is_invulnerable, Relaxed);
            HAS_GRENADE.store(has_grenade, Relaxed);
            let mut situation = Situation::some(random, container, player);
            (situation.page, situation.sort) = (0, SortBy::Name);
            if round % 3 == 0 {
                // Somebody's pocket, where grenades can be planted.
                (situation.mode, situation.side) = (Mode::Pickpocket, Side::Player);
                situation.companion = None;
                write(container, 0x1a, 0x41_u8);
            }
            let has_planted = round % 4 == 0;
            let can_plant = situation.mode == Mode::Pickpocket
                && situation.side == Side::Player
                && !has_planted
                && has_perk
                && read::<u8>(container, 0x1a) == 0x41
                && !is_invulnerable
                && !has_grenade;
            let mut own = dress(player, random, loaded, game);
            if situation.side == Side::Player {
                fill(&mut own, 6, true, random, loaded, game);
            }
            write(own.theirs, 0x74, PLAYER);
            let mut inside = Both::new(game);
            fill(&mut inside, 6, situation.is_actor, random, loaded, game);
            write(inside.theirs, 0x74, CONTAINER);
            write(container, 0xf8, inside.theirs);
            let (both, number) = match situation.side {
                Side::Player => (&own, PLAYER),
                Side::Container => (&inside, CONTAINER),
            };
            let interface = make_interface(number);
            let [filter, sorter] = situation.there(number);
            call!(game, 0x1_40b0_e6d0, fn(Address, Address, Address), interface, filter, sorter);
            let count = read::<u32>(interface, 0x70) as usize;

            let menu = zeros(0x440);
            let loads = [(); 2].map(|()| Load { now: random.below(300) as f32, most: random.below(320) as f32 });
            for (place, load) in loads.iter().enumerate() {
                write(menu, LOADS + place * 8, load.now);
                write(menu, LOADS + place * 8 + 4, load.most);
            }
            write(menu, MODE, situation.mode as u32);
            write(menu, SHOWN_CONTAINER, CONTAINER);
            write(menu, 0x43e, has_planted);

            let (own_things, things) = (own.things(forms), both.things(forms));
            let judge = Player { forms, own: &own.ours };
            let mut list = List::default();
            situation.with_rules(&things, both, &judge, |rules| list.fill(&things, rules));
            assert_eq!(list.entries().len(), count);
            let viewer = Viewer {
                judge: &judge,
                forms,
                known: &known,
                own: &own_things,
                one_cap: "Bottle Cap",
                is_tagged: &is_wanted,
            };
            let (ratings, numbers) = (Ratings::default(), Numbers::default());
            let writer =
                Writer { judge: &judge, forms, known: &known, ratings: &ratings, numbers: &numbers, at_most: "Max %s" };
            for (place, entry) in list.entries().iter().enumerate() {
                let line = Raw::object();
                let theirs = read::<Address>(interface, 0x60) + place * 0x20;
                call!(game, 0x1_4126_5010, fn(Address, &u32, Address, &Raw), menu, &number, theirs, &line);

                let first = entry.first(&things).unwrap();
                let shown = viewer.show(entry, &things).unwrap();
                let worn: Vec<_> = worn_like(first.object, &own_things).cloned().collect();
                let card = writer.card(first, Comparison { worn: &worn, ..Comparison::default() });
                let is_stolen = entry.things(&things).any(|thing| !owner_allows(both.owner(thing), first.price));
                let is_to_plant = can_plant && is_explosive(first.object, forms);
                planted += usize::from(is_to_plant);
                let load = loads[1 - situation.side as usize];
                better += usize::from(shown.is_better);
                stolen += usize::from(is_stolen);
                let ours =
                    Line::new((shown, card), first, (situation.mode, situation.side), load, is_stolen, is_to_plant);
                let mut store = Store::new();
                let Value::Object(object) = store.create_object(None) else { unreachable!() };
                ours.show(&mut store, &object);
                compare_members(&store.object(object.number()), &line.tree(), first);
            }
        }
        println!("{better} better, {stolen} stolen, {planted} to plant");
        assert!(better > 20 && stolen > 20 && planted > 5);
    });
}

/// Says which member of an entry differs, as there are many.
fn compare_members(ours: &Tree, theirs: &Tree, thing: &Thing<'_>) {
    let (Tree::Object(ours), Tree::Object(theirs)) = (ours, theirs) else { unreachable!() };
    for (name, theirs) in theirs {
        assert_eq!(ours.get(name), Some(theirs), "{name} of {thing:?}");
    }
    assert_eq!(ours.len(), theirs.len());
}

/// Where the port does what makes sense and the game does not. Each is a row in CHANGES.md.
#[test]
#[ignore = "needs the game's executable and files"]
fn the_game_looks_at_the_wrong_stack() {
    with_references(|loaded, game, player, _| {
        let forms = &loaded.forms;
        ARMOR_FACTOR.store(1.0_f32.to_bits(), Relaxed);
        let own = Both::new(game);
        write(player, 0xf8, own.theirs);
        let judge = Player { forms, own: &own.ours };
        let of_health = |health: f32| {
            let mut particulars = Particulars::default();
            particulars.item.set_health(health);
            particulars
        };
        let heavy = |weight: f32, rating: u16| weight > 1.0 && rating > 10;
        // Perks here make some armor useless.
        let helps = |armor: &&Form<Armor>| {
            judge.armor_rating(&MadeArmor::new(armor, &Assembly::default(), forms), 1.0) > 0.0
                && heavy(armor.data.weight, armor.data.rating)
        };
        let armor = forms.armor.iter().find(helps).unwrap().id;

        // The second of two stacks of armor is in a better condition, but the game takes that of the first.
        let mut both = Both::new(game);
        for health in [1.0, 1.9] {
            both.add(armor, Stack::new(1, of_health(health)), loaded, game);
        }
        let resistance_there = |stack: u32| {
            let figures = zeros(0x20);
            let item = both.item(0);
            let stack = call!(game, 0x1_401a_7c70, fn(Address, u32) -> Address, item, stack);
            call!(game, 0x1_40c0_b0d0, fn(Address, Address, Address, f32), item, stack, figures, 1.0);
            // The first one is for bullets.
            read::<f32>(read(figures, 8), 4)
        };
        let things = both.things(forms);
        let here = [0, 1].map(|stack: usize| Figures::resistance(&things[stack], &judge, forms).of(Kind::Physical));
        assert_eq!([here[0], here[0]], [0, 1].map(resistance_there));
        assert!(here[1] > here[0]);

        // Somebody has armor only in its second place. The game compares with armor that has no weight and no price.
        let mut worn = Both::new(game);
        let second = Stack { count: 1, marks: Marks::SECOND_SLOT, particulars: Particulars::default() };
        worn.add(armor, second, loaded, game);
        assert_eq!(call!(game, 0x1_401a_6cd0, fn(Address) -> i32, worn.item(0)), -1);
        assert_eq!(call!(game, 0x1_401a_7550, fn(Address, i32, bool) -> i32, worn.item(0), -1, false), 0);
        let things = worn.things(forms);
        let other = worn_like(things[0].object, &things).next().unwrap();
        assert!(other.price > 0);

        // Two things are sorted by weight, of which only the second stack of the second kind is worn and feels light.
        let heavier = forms.armor.iter().find(|other| other.id != armor && heavy(other.data.weight, 11)).unwrap().id;
        let mut both = Both::new(game);
        both.add(armor, Stack::new(1, Particulars::default()), loaded, game);
        both.add(heavier, Stack::new(1, of_health(0.5)), loaded, game);
        both.add(heavier, Stack { count: 1, marks: Marks::FIRST_SLOT, particulars: of_health(0.7) }, loaded, game);
        let compared = |place: usize, stack: u32, other: usize, other_stack: u32| {
            let item = |place| both.item(place);
            const WEIGHT: usize = 0x1_40b0_ca50;
            // SAFETY: the signature was compared with what the original's callers pass, and the things are the game's.
            let compare = unsafe {
                game.function::<unsafe extern "win64" fn(Address, Address, u32, Address, u32) -> i32>(WEIGHT)
            };
            // SAFETY: as above.
            unsafe { compare(0, item(place), stack, item(other), other_stack) }
        };
        let things = both.things(forms);
        let worn = things.iter().position(|thing| thing.is_worn()).unwrap();
        let stack = u32::from(things[worn].stack);
        // Each of the two comes first, if it is the second one. Here only one of them does.
        assert_eq!([compared(0, 0, 1, stack), compared(1, stack, 0, 0)], [1, 1]);
        let orders = [[0, worn], [worn, 0]]
            .map(|[one, other]| SortBy::Weight.compare(&things[one], &things[other], &judge, forms));
        assert_eq!(orders, [Ordering::Less, Ordering::Greater]);
    });
}
