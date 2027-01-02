//! A street with a merchant, for the game and the port.

use std::{
    collections::HashMap,
    ffi::c_void,
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicU32, AtomicUsize, Ordering::Relaxed},
    },
};

use f4_core::{formulas::trade::Deal, random::Random};
use f4_forms::{
    Any, FormId, FormType, Forms, Link,
    draw::{Conditions, Taken as Drawn},
    faction::{Faction, Vendor},
    furnishing::Container,
    instance::Assembly,
    keyword::Keyword,
    list::FormList,
    location::{Location, Place},
};
use f4_gameplay::{
    inventory::{
        Inventory, Marks, Particulars, Stack,
        moving::{CAPS, Event, Exchange, Holder, HolderKind, Moved, Supply},
        stack::UniqueNumber,
        trade::{self, Lying},
    },
    workbench::Stocked,
};
use f4_oracle::game::Game;
use f4_world::{
    Reference,
    ownership::{Owner, Who},
};

use super::{
    Address, call,
    loaded::Loaded,
    locked,
    player::{Both, some_particulars, with_player},
    read, write, zeros,
};

/// Numbers of references.
pub const PLAYER: FormId = FormId(0x0100_0001);
pub const MERCHANT: FormId = FormId(0x0100_0002);
const MIDDLE: FormId = FormId(0x0100_0003);
const CONTAINERS: u32 = 0x0100_0010;
const LYING: u32 = 0x0100_0020;
const FACTION: FormId = FormId(0x0100_0030);
const OTHER_FACTION: FormId = FormId(0x0100_0031);
const BOX: FormId = FormId(0x0100_0032);
/// Something that cannot be carried.
const STATIC: FormId = FormId(0x0100_0033);
const LABELS: [FormId; 2] = [FormId(0x0100_0034), FormId(0x0100_0035)];

/// Where a reference has its base, its cell, its inventory and its extra data, and an actor their faction.
const BASE: usize = 0xe0;
const CELL: usize = 0xb8;
const INVENTORY: usize = 0xf8;
const EXTRA: usize = 0x100;
const SELLS_FOR: usize = 0x330;
/// Where somebody has the table of functions for actor values.
const VALUES: usize = 0x58;

/// Where the game has the player.
const PLAYER_HERE: usize = 0x1_45aa_4388;

/// What the game asked others for.
pub static TOLD: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// What the game told scripts.
pub static EVENTS: Mutex<Vec<Event>> = Mutex::new(Vec::new());
/// What perks do in these tests depends on this.
pub static PERKS: AtomicU32 = AtomicU32::new(0);
static DAY: AtomicU32 = AtomicU32::new(0);
/// What is linked to the merchant, by the address of the keyword.
static LINKED: Mutex<Vec<(Address, Address)>> = Mutex::new(Vec::new());
/// What lies near the merchant.
static NEAR: Mutex<Vec<Address>> = Mutex::new(Vec::new());
/// What [`super::player`] has for perks.
static OTHER_PERKS: AtomicUsize = AtomicUsize::new(0);

fn id_of(form: Address) -> FormId {
    FormId(if form == 0 { 0 } else { read(form, 0x14) })
}

/// What perks multiply prices by.
pub fn perk(deal: Deal) -> f32 {
    let chance = PERKS.load(Relaxed);
    let chance = match deal {
        Deal::Buy => chance,
        Deal::Sell => chance >> 2,
    };
    [1.0, 0.8, 1.2, 0.3][(chance % 4) as usize]
}

/// `BGSEntryPoint::HandleEntryPoint`
unsafe extern "win64" fn ask_perks(
    place: u32,
    owner: Address,
    one: Address,
    second: Address,
    third: Address,
    fourth: Address,
) {
    const BUY: u32 = 8;
    const SELL: u32 = 0x3c;
    match place {
        BUY | SELL => {
            // The one is the merchant, on whom perks can depend.
            assert_eq!(id_of(read(one, 0)), MERCHANT);
            let deal = if place == BUY { Deal::Buy } else { Deal::Sell };
            write(second, 0, read::<f32>(second, 0) * perk(deal));
        }
        _ => {
            type Ask = unsafe extern "win64" fn(u32, Address, Address, Address, Address, Address);
            // SAFETY: the address of the stand-in that was there before, which has this signature.
            unsafe {
                let ask: Ask =
                    std::mem::transmute(std::ptr::with_exposed_provenance::<c_void>(OTHER_PERKS.load(Relaxed)));
                ask(place, owner, one, second, third, fourth);
            }
        }
    }
}

extern "win64" fn nothing() -> usize {
    0
}

/// `BGSMod::Template::Items::CreateInstanceDataForObjectAndExtra`: nothing gets parts by chance here.
extern "win64" fn no() -> bool {
    false
}

extern "win64" fn moved(from: u32, to: u32, object: u32, count: u32, reference: u32, unique: u16) {
    let id = |id: u32| Some(FormId(id)).filter(|id| *id != FormId(0));
    locked(&EVENTS).push(Event::Moved(Moved {
        object: FormId(object),
        count,
        from: id(from),
        to: id(to),
        reference: id(reference),
        unique: Some(unique).filter(|&unique| unique != 0),
    }));
}

extern "win64" fn renumbered(old: u16, old_container: u32, new: u16, new_container: u32, object: u32) {
    let unique = |number, container| (number != 0).then_some(UniqueNumber { number, container: FormId(container) });
    let (before, after) = (unique(old, old_container), unique(new, new_container));
    locked(&EVENTS).push(Event::Renumbered { object: FormId(object), before, after });
}

/// `ActorEquipManager::UnequipObject`: takes the stack off and joins it with others.
extern "win64" fn take_off(
    _: Address,
    actor: Address,
    object: &Address,
    count: u32,
    _slot: Address,
    stack: u32,
) -> bool {
    const WORN_AND_FIXED: u16 = 0xf;
    const JOIN: usize = 0x1_401a_7ca0;
    let object = id_of(*object);
    locked(&EVENTS).push(Event::TakenOff { holder: id_of(actor), object, count });
    let item = item_of(read(actor, INVENTORY), object).unwrap();
    let place = stack_at(item, stack as usize);
    write(place, 0x24, read::<u16>(place, 0x24) & !WORN_AND_FIXED);
    // SAFETY: the signature is that of the original, which the game has at this address.
    unsafe {
        let join: unsafe extern "win64" fn(Address) =
            std::mem::transmute(std::ptr::with_exposed_provenance::<c_void>(JOIN));
        join(item);
    }
    true
}

/// `TESObjectREFR::GetLinkedRef`
extern "win64" fn linked(_: Address, label: Address) -> Address {
    locked(&LINKED).iter().find(|(other, _)| *other == label).map_or(0, |(_, to)| *to)
}

/// `Calendar::GetDaysPassed`
extern "win64" fn day() -> u32 {
    DAY.load(Relaxed)
}

/// The function of references that fills them again.
extern "win64" fn fill_again(reference: Address, is_only_leveled: bool) {
    locked(&TOLD).push(format!("fill {} {is_only_leveled}", id_of(reference)));
}

/// The function of references that ends what somebody says.
extern "win64" fn stop_talking(_: Address, is_forced: bool) {
    assert!(!is_forced);
    locked(&TOLD).push("stop".to_owned());
}

type Visit = unsafe extern "win64" fn(Address, Address) -> bool;

fn visit_all(visit: Visit, data: Address) {
    let near = locked(&NEAR).clone();
    for thing in near {
        // SAFETY: the game gave this function, and both are references.
        assert!(!unsafe { visit(thing, data) });
    }
}

/// `TESDataHandler::EnumReferencesCloseToRef`
extern "win64" fn look_around(
    _: Address,
    middle: Address,
    one: f32,
    _: Address,
    other: f32,
    visit: Visit,
    data: Address,
) {
    assert_eq!(one, other);
    locked(&TOLD).push(format!("look around {} {one}", id_of(middle)));
    visit_all(visit, data);
}

/// `TESDataHandler::EnumReferencesCloseToPoint`. The place of a reference is a part of it.
extern "win64" fn look_near(
    _: Address,
    cell: Address,
    point: Address,
    one: f32,
    _: Address,
    other: f32,
    visit: Visit,
    data: Address,
) {
    const PLACE: usize = 0xd0;
    assert_eq!(one, other);
    let middle = point - PLACE;
    assert_eq!(read::<Address>(middle, CELL), cell);
    locked(&TOLD).push(format!("look around {} {one}", id_of(middle)));
    visit_all(visit, data);
}

/// The function of the player that picks something up: what it does with their inventory.
extern "win64" fn pick_up(player: Address, thing: Address, count: u32, _: bool) {
    const ADD_REFERENCE: usize = 0x1_403f_9380;
    // SAFETY: the signature is that of the original, which the game has at this address.
    unsafe {
        let add: unsafe extern "win64" fn(Address, Address, u32) =
            std::mem::transmute(std::ptr::with_exposed_provenance::<c_void>(ADD_REFERENCE));
        add(player, thing, count);
    }
}

/// Lets the game find what only these tests need.
pub fn prepare(game: &mut Game) {
    let functions: [(usize, *const c_void); 28] = [
        (0x1_4005_17b0, no as *const c_void),
        (0x1_4043_5500, moved as *const c_void),
        (0x1_4043_7f20, renumbered as *const c_void),
        (0x1_40e1_c0b0, take_off as *const c_void),
        // `WeaponUtils::GetAnimationTimes`, which needs all races.
        (0x1_4035_2b60, no as *const c_void),
        // `HandleItemRemoval`, what notes changes, and what menus hear.
        (0x1_401a_4050, nothing as *const c_void),
        (0x1_4015_2950, nothing as *const c_void),
        (0x1_4042_c5c0, nothing as *const c_void),
        (0x1_412b_9820, nothing as *const c_void),
        (0x1_401a_33e0, nothing as *const c_void),
        (0x1_40d6_0120, nothing as *const c_void),
        (0x1_401a_3530, nothing as *const c_void),
        (0x1_40ae_1250, nothing as *const c_void),
        (0x1_40ae_1380, nothing as *const c_void),
        (0x1_40ae_1280, nothing as *const c_void),
        // `TESObjectREFR::InitScripts`, `SetStartingWorldOrCellForRef`, `Actor::ClearProcessItems`.
        (0x1_403f_da00, nothing as *const c_void),
        (0x1_4009_6330, nothing as *const c_void),
        (0x1_40da_21b0, nothing as *const c_void),
        (0x1_4048_1000, linked as *const c_void),
        (0x1_40d1_db00, day as *const c_void),
        (0x1_4011_2670, look_around as *const c_void),
        (0x1_4011_25e0, look_near as *const c_void),
        // `BGSInventoryInterface::RequestInventoryItem`, `Actor::GetNPC`, `PlayerCharacter::AddPlayerAddItemEvent`.
        (0x1_401a_3650, asked_item as *const c_void),
        (0x1_40da_4320, nothing as *const c_void),
        (0x1_40e9_f220, traded as *const c_void),
        // `TESForm::RemoveFromDataStructures` and `BGSSaveLoadGame::RemoveChanges`, as references here are in no list, and `TESObjectREFR::GetCalcLevel`.
        (0x1_4015_3940, nothing as *const c_void),
        (0x1_40cd_d070, nothing as *const c_void),
        (0x1_4047_f570, nothing as *const c_void),
    ];
    for (address, function) in functions.into_iter().chain(super::vendors::replacements()) {
        // SAFETY: the signatures are those of the originals, or nothing is read of them. All tests here want the same.
        unsafe { game.replace(address, function) };
    }
}

/// The thing that the game trades.
static ASKED_ITEM: AtomicUsize = AtomicUsize::new(0);

extern "win64" fn asked_item() -> Address {
    ASKED_ITEM.load(Relaxed)
}

/// What the game tells quests of: a thing that is traded.
extern "win64" fn traded(_: Address, _: Address, _: Address, _: Address, how: u32) {
    const BY_TRADE: u32 = 5;
    assert_eq!(how, BY_TRADE);
}

/// Nothing comes from chance.
struct Chance;

impl Supply for Chance {
    fn assemble(&mut self, _: FormId, _: Option<&Conditions>) -> Option<Assembly> {
        None
    }

    fn draw(&mut self, _: FormId, _: u16, _: u16) -> Vec<Drawn<'_>> {
        Vec::new()
    }
}

/// Somebody or something with an inventory, in both.
pub struct Nobody {
    pub holder: Holder,
    pub things: Both,
    /// The reference in the game.
    pub theirs: Address,
}

/// Something that lies somewhere.
pub struct Thing {
    pub reference: Reference,
    pub owner: Option<FormId>,
    pub lying: Lying,
}

/// A merchant with everything around them.
pub struct Shop {
    pub loaded: &'static Loaded,
    pub faction: Link<Faction>,
    pub vendor: Vendor,
    pub labels: Option<FormList>,
    links: HashMap<FormId, FormId>,
    pub player: Nobody,
    pub merchant: Nobody,
    pub containers: Vec<Nobody>,
    pub things: Vec<Thing>,
    pub invested: u32,
    /// Whether containers are filled with all that they had at first, and not just with what comes from leveled lists.
    pub respawns: bool,
}

impl Shop {
    pub fn linked(&self, label: Link<Keyword>) -> Option<FormId> {
        self.links.get(&label.id).copied()
    }

    /// Whether what belongs to this lies in the shop.
    pub fn lies_there(&self, lender: Option<FormId>) -> bool {
        self.things.iter().any(|thing| Some(thing.reference.id()) == lender)
    }

    /// Who takes what the player sells.
    pub fn till(&self) -> &Nobody {
        if self.vendor.container.is_some() { &self.containers[0] } else { &self.merchant }
    }

    /// Does something with the shop of the port.
    pub fn ours<R>(&mut self, lying: Vec<Lying>, action: impl FnOnce(&mut trade::Shop<'_>) -> R) -> R {
        fn stocked(somebody: &mut Nobody) -> Stocked<'_> {
            Stocked { holder: somebody.holder, inventory: &mut somebody.things.ours }
        }
        action(&mut trade::Shop {
            player: stocked(&mut self.player),
            merchant: stocked(&mut self.merchant),
            containers: self.containers.iter_mut().map(stocked).collect(),
            chest: self.vendor.container.map(|_| 0),
            lying,
        })
    }

    /// Lets the port do something of a deal, and gives what others have to hear of. What the player picks up does not lie
    /// there any more.
    pub fn deal(&mut self, action: impl FnOnce(&mut trade::Shop<'_>, &mut Exchange<'_>)) -> Vec<Event> {
        let forms = &self.loaded.forms;
        let mut events = Vec::new();
        let lying = self.things.iter().map(|thing| thing.lying.clone()).collect();
        let left = self.ours(lying, |shop| {
            action(shop, &mut Exchange { forms, supply: &mut Chance, events: &mut events });
            std::mem::take(&mut shop.lying)
        });
        self.things.retain(|thing| left.iter().any(|lying| lying.reference == thing.reference.id()));
        locked(&NEAR).retain(|&thing| left.iter().any(|lying| lying.reference == id_of(thing)));
        events
    }
}

/// The game with all that is made once.
pub struct World<'g> {
    pub game: &'g Game,
    pub loaded: &'static Loaded,
    /// Forms that only these tests have.
    made: &'static HashMap<FormId, Address>,
    /// The functions of references, and those for actor values, which give what [`super::player`] says.
    table: Address,
    values: Address,
}

/// Does something in the world.
pub fn with_world(action: impl FnOnce(&World<'_>)) {
    /// What a container is that the game makes itself, where it has inventories for menus, and where it has the
    /// calendar.
    const LOOT_BAG: usize = 0x1_458d_3068;
    const INVENTORIES: usize = 0x1_458d_4980;
    const EQUIPMENT: usize = 0x1_45aa_4278;
    const STATE: usize = 0x1_45a7_3360;
    const PERKS_ASKED: usize = 0x1_4056_0d00;
    /// What the tests of inventories start too.
    const START: usize = 0x1_40d4_d320;
    with_player(|loaded, game, player| {
        // SAFETY: a jump of `Game::replace` is there, with the address of the function that it goes to. The code can be
        // written, as for every function that is replaced.
        unsafe {
            let target = game.global::<Address>(PERKS_ASKED + 2);
            if target.read_unaligned() != ask_perks as *const () as usize {
                OTHER_PERKS.store(target.read_unaligned(), Relaxed);
                target.write_unaligned(ask_perks as *const () as usize);
            }
        }
        static MADE: OnceLock<HashMap<FormId, Address>> = OnceLock::new();
        static TABLE: OnceLock<Address> = OnceLock::new();
        let made = MADE.get_or_init(|| {
            // SAFETY: the signature is that of the original.
            unsafe { game.function::<unsafe extern "win64" fn()>(START)() };
            let forms = [
                (Faction::TAG, FACTION),
                (Faction::TAG, OTHER_FACTION),
                (Container::TAG, BOX),
                (f4_formats::plugin::Tag(*b"STAT"), STATIC),
                (Keyword::TAG, LABELS[0]),
                (Keyword::TAG, LABELS[1]),
            ];
            forms
                .map(|(tag, id)| {
                    let form = game.create_form(tag).unwrap().address;
                    write(form, 0x14, id.0);
                    (id, form)
                })
                .into()
        });
        let table = *TABLE.get_or_init(|| {
            let reference = new_reference(game);
            let original: Address = read(reference, 0);
            let mut table: Vec<usize> = (0..0x200).map(|place| read(original, place * 8)).collect();
            let functions =
                [(0x308, stop_talking as *const ()), (0x588, fill_again as *const ()), (0x760, pick_up as *const ())];
            for (place, function) in functions {
                table[place / 8] = function as usize;
            }
            table.leak().as_ptr().expose_provenance()
        });
        let room = zeros(0x2000);
        // SAFETY: the game has pointers there.
        let before = unsafe {
            *game.global::<Address>(LOOT_BAG) = made[&BOX];
            *game.global::<Address>(INVENTORIES) = room;
            *game.global::<Address>(EQUIPMENT) = room;
            *game.global::<Address>(STATE) = room;
            *game.global::<Address>(PLAYER_HERE)
        };
        action(&World { game, loaded, made, table, values: read(player, VALUES) });
        // SAFETY: as above.
        unsafe {
            *game.global::<Address>(INVENTORIES) = 0;
            *game.global::<Address>(EQUIPMENT) = 0;
            *game.global::<Address>(STATE) = 0;
            *game.global::<Address>(PLAYER_HERE) = before;
        }
    });
}

/// A reference from the game's own constructor, with room for what actors have.
fn new_reference(game: &Game) -> Address {
    call!(game, 0x1_403e_b590, fn(Address) -> Address, zeros(0x2000))
}

/// The handle by which the game finds a reference. It counts as used from then on.
fn handle(game: &Game, reference: Address) -> u32 {
    const COUNT: usize = 0x28;
    let count: u32 = read(reference, COUNT);
    if count & 0x3ff == 0 {
        write(reference, COUNT, count + 0x100);
    }
    let mut handle = 0;
    call!(game, 0x1_4041_1410, fn(Address, &mut u32) -> Address, reference, &mut handle);
    handle
}

impl World<'_> {
    pub fn set_day(&self, day: u32) {
        DAY.store(day, Relaxed);
    }

    pub fn reference(&self, id: FormId, base: Address, is_actor: bool) -> Address {
        const KIND: usize = 0x1a;
        const ACTOR: u8 = 0x41;
        let reference = new_reference(self.game);
        write(reference, 0, self.table);
        if is_actor {
            write(reference, KIND, ACTOR);
            write(reference, VALUES, self.values);
        }
        write(reference, 0x14, id.0);
        write(reference, BASE, base);
        handle(self.game, reference);
        reference
    }

    fn somebody(&self, id: FormId, is_actor: bool, kinds: u32, random: &mut Random) -> Nobody {
        let theirs = self.reference(id, self.made[&BOX], is_actor);
        let mut things = Both::new(self.game);
        fill(&mut things, kinds, [is_actor, id == PLAYER], random, self.loaded, self.game);
        write(things.theirs, 0x74, id.0);
        write(theirs, INVENTORY, things.theirs);
        let kind = if is_actor { HolderKind::Living } else { HolderKind::Container };
        Nobody { holder: Holder { id, base: BOX, kind, owner: None, level: 1 }, things, theirs }
    }

    /// Something that lies around, and may be for sale.
    fn thing(&self, id: FormId, random: &mut Random) -> Thing {
        let (game, forms) = (self.game, &self.loaded.forms);
        let object = if random.below(12) == 0 { STATIC } else { some_object(random, forms) };
        let base = if object == STATIC { self.made[&STATIC] } else { self.loaded.address(object) };
        let theirs = self.reference(id, base, false);
        let mut particulars =
            if object == STATIC { Particulars::default() } else { some_particulars(object, random, forms) };
        particulars.item.favorite_key = None;
        let weapon = forms.weapons.get(object);
        if weapon.is_some_and(|weapon| weapon.data.stats.ammo.is_none()) || particulars.assembly.is_some() {
            // The game also crashes if what parts make of a weapon shoots nothing.
            particulars.item.rounds = None;
        }
        let owner = [None, Some(OTHER_FACTION), Some(FACTION), Some(FACTION), Some(FACTION)][random.below(5) as usize];
        let is_no_crime = random.below(2) == 0;
        particulars.ownership.owner = None;
        // The game makes the list of extra data, and the reference takes it.
        let mut list = Both::new(game);
        if object != STATIC {
            list.add(object, Stack::new(1, particulars.clone()), self.loaded, game);
            let stack: Address = read(list.item(0), 8);
            write(theirs, EXTRA, read::<Address>(stack, 0x18));
            let extra: Address = read(theirs, EXTRA);
            write(extra, 0, read::<u32>(extra, 0) + 1);
        }
        let extra: Address = read(theirs, EXTRA);
        if let Some(owner) = owner {
            call!(game, 0x1_4008_6740, fn(Address, Address, bool), extra, self.made[&owner], is_no_crime);
        }
        particulars.ownership.owner = owner.map(|owner| Owner { who: Who::Base(Link::<Any>::new(owner)), is_no_crime });
        let count = [1, 1, 7][random.below(3) as usize];
        if count != 1 {
            call!(game, 0x1_4008_6fb0, fn(Address, i16), extra, count as i16);
        }
        let flag = [0, 0, 0, 0, 0, 0, 1 << 5, 1 << 11, 1 << 14][random.below(9) as usize];
        write(theirs, 0x10, flag);
        locked(&NEAR).push(theirs);

        let mut reference = Reference::object(id);
        (reference.base, reference.flags) = (Some(Link::new(object)), flag);
        Thing { reference, owner, lying: Lying { reference: id, flags: flag, object, count, particulars } }
    }

    /// Makes up a merchant.
    pub fn shop(&self, random: &mut Random) -> Shop {
        /// Where a faction has all about trade.
        const RADIUS: usize = 0xac;
        const LOCATION: usize = 0xb8;
        const CHEST: usize = 0xd0;
        const LAST_DAY: usize = 0xd8;
        /// Where a location has its kind and what it is next to.
        const PLACE_KIND: usize = 8;
        const PLACE: usize = 0x18;
        /// The list of keywords for containers.
        const LINKS: usize = 0x1_458d_3198;

        let game = self.game;
        locked(&NEAR).clear();
        let player = self.somebody(PLAYER, true, 1 + random.below(6), random);
        let merchant = self.somebody(MERCHANT, true, random.below(5), random);
        let faction = self.made[&FACTION];
        write(merchant.theirs, SELLS_FOR, faction);

        let mut containers = Vec::new();
        let mut container = |random: &mut Random| {
            let id = FormId(CONTAINERS + containers.len() as u32);
            containers.push(self.somebody(id, false, random.below(8), random));
            (id, containers.last().unwrap().theirs)
        };
        let mut vendor = Vendor { radius: random.below(3000), ..Vendor::default() };
        let chest = (random.below(4) > 0).then(|| container(random));
        vendor.container = chest.map(|(id, _)| Link::new(id));
        let mut links = HashMap::new();
        let mut linked_there = Vec::new();
        for label in LABELS {
            if random.below(3) == 0 {
                let (id, theirs) = container(random);
                links.insert(label, id);
                linked_there.push((self.made[&label], theirs));
            }
        }
        *locked(&LINKED) = linked_there;
        let has_labels = random.below(5) > 0 || !links.is_empty();
        let labels = has_labels
            .then(|| FormList { forms: LABELS.map(|label| Some(Link::new(label))).into(), ..FormList::default() });
        // SAFETY: the game has a pointer to a list there.
        unsafe { *game.global::<Address>(LINKS) = if has_labels { self.list_of_labels() } else { 0 } };

        let middle = self.reference(MIDDLE, self.made[&BOX], false);
        write(middle, CELL, zeros(0x200));
        let place = [
            None,
            Some((Place::Reference(Some(Link::new(MIDDLE))), 0, u64::from(handle(game, middle)))),
            Some((Place::Cell(Some(Link::new(FormId(0x999)))), 1, zeros(0x200) as u64)),
            Some((Place::Itself, 12, 0)),
        ][random.below(4) as usize];
        let location = place.map_or(0, |(_, kind, next_to)| {
            let location = zeros(0x40);
            write(location, PLACE_KIND, kind as u8);
            write(location, PLACE, next_to);
            location
        });
        vendor.location = place.map(|(place, ..)| Location { place, radius: 0, collection_index: 0 });
        write(faction, RADIUS, vendor.radius);
        write(faction, LOCATION, location);
        write(faction, CHEST, chest.map_or(0, |(_, theirs)| theirs));
        write(faction, LAST_DAY, u32::MAX);

        /// Where a container has its flags.
        const FLAGS: usize = 0x149;
        let respawns = random.below(2) == 0;
        write(self.made[&BOX], FLAGS, if respawns { Container::RESPAWNS } else { 0 });

        let things = (0..random.below(6)).map(|place| self.thing(FormId(LYING + place), random)).collect();
        // SAFETY: the game has a pointer to the player there.
        unsafe { *game.global::<Address>(PLAYER_HERE) = player.theirs };
        let (loaded, faction) = (self.loaded, Link::new(FACTION));
        Shop { loaded, faction, vendor, labels, links, player, merchant, containers, things, invested: 0, respawns }
    }

    /// Puts a container into the shop that belongs to the faction, and gives its number.
    pub fn container_in_shop(&self, shop: &mut Shop, things: &[(FormId, u32)]) -> FormId {
        const LOCATION: usize = 0xb8;
        const PLACE: usize = 0x18;
        const IN_CELL: u8 = 1;
        let id = FormId(CONTAINERS + shop.containers.len() as u32);
        let mut stand = self.somebody(id, false, 0, &mut Random::new(0));
        stand.things.ours = Inventory::default();
        for &(object, count) in things {
            stand.things.ours.add(object, Stack::new(count, Particulars::default()), &self.loaded.forms);
        }
        let extra: Address = read(stand.theirs, EXTRA);
        call!(self.game, 0x1_4008_6740, fn(Address, Address, bool), extra, self.made[&FACTION], false);
        *locked(&NEAR) = vec![stand.theirs];
        let location = zeros(0x40);
        write(location, 8, IN_CELL);
        write(location, PLACE, zeros(0x40));
        write(self.made[&FACTION], LOCATION, location);
        shop.containers.push(stand);
        self.renew(shop);
        id
    }

    /// Links a container to the merchant.
    pub fn link(&self, container: &Nobody) {
        const LINKS: usize = 0x1_458d_3198;
        *locked(&LINKED) = vec![(self.made[&LABELS[0]], container.theirs)];
        // SAFETY: the game has a pointer to a list there.
        unsafe { *self.game.global::<Address>(LINKS) = self.list_of_labels() };
    }

    /// Lets the player of a shop have the things of a list of the game.
    pub fn set_player(&self, shop: &Shop, things: Address) {
        write(shop.player.theirs, INVENTORY, things);
    }

    fn list_of_labels(&self) -> Address {
        const ITEMS: usize = 0x20;
        static LIST: OnceLock<Address> = OnceLock::new();
        *LIST.get_or_init(|| {
            let list = self.game.create_form(FormList::TAG).unwrap().address;
            let labels = LABELS.map(|label| self.made[&label]).to_vec().leak();
            write(list, ITEMS, (labels.as_ptr(), labels.len() as u32, 0_u32, labels.len() as u32));
            list
        })
    }

    /// Lets the game put the offer together, and gives its list. [`TOLD`] has what it asked for meanwhile.
    pub fn offer(&self, shop: &Shop) -> Address {
        locked(&TOLD).clear();
        let mut handle = 0;
        call!(
            self.game,
            0x1_4011_9fe0,
            fn(Address, &mut u32, Address) -> Address,
            0,
            &mut handle,
            shop.merchant.theirs
        );
        read(self.offer_reference(), INVENTORY)
    }

    /// Gives everybody their things anew.
    ///
    /// In the game, an offer shares what makes things differ with those who have them, so that a note about who really has
    /// a thing is at that thing too. `the_game_forgets_who_has_what` shows where that leads.
    pub fn renew(&self, shop: &mut Shop) {
        let everybody = [&mut shop.player, &mut shop.merchant].into_iter().chain(&mut shop.containers);
        for somebody in everybody {
            let mut things = Both::new(self.game);
            for held in somebody.things.ours.held() {
                for stack in held.stacks() {
                    things.add(held.object(), stack.clone(), self.loaded, self.game);
                }
            }
            write(things.theirs, 0x74, somebody.holder.id.0);
            write(somebody.theirs, INVENTORY, things.theirs);
            somebody.things = things;
        }
    }

    /// The container with the offer.
    fn offer_reference(&self) -> Address {
        const OFFER: usize = 0x1_458d_31b8;
        // SAFETY: the game has a pointer there.
        unsafe { *self.game.global::<Address>(OFFER) }
    }

    /// What the game wants for one of a stack.
    pub fn price(&self, item: Address, stack: usize, deal: Deal) -> i32 {
        let place = stack_at(item, stack);
        call!(self.game, 0x1_4066_49e0, fn(bool), deal == Deal::Sell);
        call!(
            self.game,
            0x1_401a_8830,
            fn(Address, Address) -> i32,
            read::<Address>(item, 0),
            read::<Address>(place, 0x18)
        )
    }

    /// Says with whom the player trades.
    pub fn trade_with(&self, merchant: Address) {
        let handle = handle(self.game, merchant);
        call!(self.game, 0x1_4066_49d0, fn(&u32), &handle);
    }

    /// Does what a deal does with things of one kind, in a list of the game.
    pub fn trade(&self, shop: &Shop, list: Address, object: FormId, chosen: &[(usize, u32)], deal: Deal) {
        /// How many of each stack, in a `BSTScatterTable`. Places without a next one are free.
        #[repr(C)]
        struct Entry {
            stack: u32,
            count: i32,
            next: usize,
        }
        const SIZE: usize = 0xc;
        const TABLE: usize = 0x28;
        ASKED_ITEM.store(item_of(list, object).unwrap(), Relaxed);
        let entries: Vec<_> = chosen
            .iter()
            .map(|&(stack, count)| {
                let count = count as i32;
                Entry { stack: stack as u32, count: if deal == Deal::Buy { count } else { -count }, next: 1 }
            })
            .collect();
        let chosen = zeros(0x40);
        write(chosen, SIZE, entries.len() as u32);
        write(chosen, TABLE, entries.as_ptr());
        let (actor, offer, till) = (shop.merchant.theirs, self.offer_reference(), shop.till().theirs);
        let about: [&Address; 3] = [&actor, &offer, &till];
        call!(self.game, 0x1_40af_d800, fn(&[&Address; 3], &u32, Address) -> u32, &about, &0, chosen);
    }

    pub fn pay(&self, from: Address, to: Address, caps: u32) {
        call!(self.game, 0x1_403f_a9c0, fn(Address, Address, u32), from, to, caps);
    }

    /// Lets everybody who offers caps pay, until the player has so many.
    pub fn receive(&self, caps_offered: Address, caps: u32) {
        let (mut owed, mut stacks) = (-caps.cast_signed(), 0);
        let about: [&mut i32; 2] = [&mut owed, &mut stacks];
        if caps > 0 {
            call!(self.game, 0x1_40b0_13b0, fn(Address, &[&mut i32; 2]) -> u32, caps_offered, &about);
        }
        assert_eq!(owed, 0);
    }

    pub fn invest(&self, till: Address, caps: u32) {
        call!(self.game, 0x1_4009_bb10, fn(Address, u32), read(till, EXTRA), caps);
    }

    pub fn invested(&self, till: Address) -> u32 {
        call!(self.game, 0x1_4009_bae0, fn(Address) -> u64, read(till, EXTRA)) as u32
    }
}

/// Something that can be carried, also what nobody trades.
fn some_object(random: &mut Random, forms: &Forms) -> FormId {
    static ALL: OnceLock<[Vec<FormId>; 8]> = OnceLock::new();
    let all = ALL.get_or_init(|| {
        [
            forms.weapons.iter().map(|form| form.id).collect(),
            forms.armor.iter().map(|form| form.id).collect(),
            forms.ingestibles.iter().map(|form| form.id).collect(),
            forms.ammo.iter().map(|form| form.id).collect(),
            forms.misc_items.iter().map(|form| form.id).collect(),
            forms.books.iter().map(|form| form.id).collect(),
            forms.keys.iter().map(|form| form.id).collect(),
            forms.holotapes.iter().map(|form| form.id).collect(),
        ]
    });
    let of = &all[random.below(all.len() as u32) as usize];
    of[random.below(of.len() as u32) as usize]
}

/// Some things, of which others may have the same, and caps.
fn fill(
    both: &mut Both,
    kinds: u32,
    [can_wear, has_favorites]: [bool; 2],
    random: &mut Random,
    loaded: &Loaded,
    game: &Game,
) {
    for _ in 0..kinds {
        // A few kinds come often.
        let object = if random.below(3) == 0 {
            loaded.forms.misc_items.iter().nth(40 + random.below(4) as usize).unwrap().id
        } else {
            some_object(random, &loaded.forms)
        };
        for _ in 0..1 + random.below(3) {
            let mut particulars = some_particulars(object, random, &loaded.forms);
            if !has_favorites {
                // The game can make others of them favorites: a test of inventories shows that.
                particulars.item.favorite_key = None;
            }
            let is_worn = can_wear && random.below(8) == 0;
            let marks = if is_worn { Marks::FIRST_SLOT } else { Marks::empty() };
            both.add(object, Stack { count: 1 + random.below(5), marks, particulars }, loaded, game);
        }
    }
    let caps = [0, 20, 3000][random.below(3) as usize];
    if caps > 0 {
        both.add(CAPS, Stack::new(caps, Particulars::default()), loaded, game);
    }
}

/// What a list has: kinds with their stacks, and each with its number, marks and what makes it differ.
type Listed = Vec<(FormId, Vec<(u32, u16, Vec<(u8, u64)>)>)>;

/// The place of a kind in a list of the game.
pub fn item_of(list: Address, object: FormId) -> Option<Address> {
    items(list).find(|&item| id_of(read(item, 0)) == object)
}

fn stack_at(item: Address, place: usize) -> Address {
    (0..place).fold(read(item, 8), |stack, _| read(stack, 0x10))
}

fn items(list: Address) -> impl Iterator<Item = Address> {
    const SIZE: usize = 0x10;
    let first: Address = read(list, 0x58);
    (0..read::<u32>(list, 0x68) as usize).map(move |place| first + place * SIZE)
}

pub fn list_there(list: Address) -> Listed {
    let stacks = |item: Address| {
        let mut stacks = Vec::new();
        let mut stack: Address = read(item, 8);
        while stack != 0 {
            let count = read(stack, 0x20);
            // What is left of an empty one shares its extra data with what was taken out of it.
            let extras = if count == 0 { Vec::new() } else { extras_there(read(stack, 0x18)) };
            stacks.push((count, read(stack, 0x24), extras));
            stack = read(stack, 0x10);
        }
        stacks
    };
    items(list).map(|item| (id_of(read(item, 0)), stacks(item))).collect()
}

/// The kinds of extra data that these things have.
mod extra {
    pub const LENT_BY: u8 = 0x20;
    pub const OWNER: u8 = 0x21;
    /// How many there were in the world, which the stack says as well.
    pub const COUNT: u8 = 0x24;
    pub const HEALTH: u8 = 0x25;
    pub const PARTS: u8 = 0x35;
    pub const FAVORITE: u8 = 0x49;
    pub const ROUNDS: u8 = 0x6a;
    pub const NAME: u8 = 0x99;
    pub const ENCHANTMENT: u8 = 0x9b;
    /// What is calculated from parts.
    pub const CALCULATED: u8 = 0xba;
}

fn extras_there(list: Address) -> Vec<(u8, u64)> {
    /// The game's list of all references with handles, whose items are 16 bytes long.
    const HANDLES: usize = 0x1_438c_d030;
    let mut extras = Vec::new();
    let mut next: Address = read(list, 8);
    while next != 0 {
        let kind: u8 = read(next, 0x12);
        let (word, form): (u32, Address) = (read(next, 0x18), read(next, 0x18));
        let value = match kind {
            extra::LENT_BY => {
                let counted: Address = read(HANDLES + (word & 0x1f_ffff) as usize * 16, 8);
                Some(id_of(counted - 0x20).0.into())
            }
            extra::OWNER => Some(id_of(form).0.into()),
            extra::HEALTH | extra::ROUNDS => Some(word.into()),
            extra::FAVORITE => Some(u64::from(word as u8)),
            extra::ENCHANTMENT => Some(id_of(read(next, 0x20)).0.into()),
            extra::NAME => Some(0),
            extra::PARTS => Some(if form == 0 { 0 } else { u64::from(read::<u32>(form, 8)) }),
            extra::CALCULATED | extra::COUNT => None,
            other => panic!("nobody gave anything {other:#x}"),
        };
        extras.extend(value.map(|value| (kind, value)));
        next = read(next, 8);
    }
    extras.sort_unstable();
    extras
}

pub fn list_here(inventory: &Inventory) -> Listed {
    let extras = |particulars: &Particulars| {
        let item = &particulars.item;
        let owner = particulars.ownership.owner.map(|owner| match owner.who {
            Who::Base(base) => base.id.0,
            Who::Actor(actor) => panic!("nobody gave anything to {actor}"),
        });
        let all = [
            (extra::LENT_BY, particulars.lent_by.map(|lender| lender.0.into())),
            (extra::OWNER, owner.map(Into::into)),
            (extra::HEALTH, item.health().map(|health| health.to_bits().into())),
            (extra::PARTS, particulars.assembly.as_ref().map(|assembly| assembly.parts.len() as u64 * 8)),
            (extra::FAVORITE, item.favorite_key.map(|key| key.cast_unsigned().into())),
            (extra::ROUNDS, item.rounds.map(Into::into)),
            (extra::NAME, item.name.as_ref().map(|_| 0)),
            (extra::ENCHANTMENT, item.enchantment.map(|(magic, _)| magic.id.0.into())),
        ];
        all.into_iter().filter_map(|(kind, value)| Some((kind, value?))).collect()
    };
    let stack = |stack: &Stack| {
        let extras = if stack.count == 0 { Vec::new() } else { extras(&stack.particulars) };
        (stack.count, stack.marks.bits(), extras)
    };
    inventory.held().iter().map(|held| (held.object(), held.stacks().iter().map(stack).collect())).collect()
}
