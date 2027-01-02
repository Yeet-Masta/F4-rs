//! Moving things: the game's menu does the same deeds in the same order.

use std::{
    ffi::{CStr, c_char, c_void},
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed},
    },
};

use f4_core::random::Random;
use f4_forms::{Any, FormId, Forms, Link, equipment::Ammo};
use f4_gameplay::inventory::{Marks, Stack};
use f4_oracle::game::Game;
use f4_ui::{
    items::{
        KnownForms, Object, Thing,
        list::{Entry, List},
        order::SortBy,
    },
    menus::container::{
        Acquired, Container, Deed, Exchange, Load, Mode, Move, Reason, Refusal, Side, Transfer, Visit, Wish,
        is_explosive,
    },
};

use super::{
    Address, call,
    lists::{CONTAINER, HAS_GRENADE, IS_INVULNERABLE, PLAYER, Situation, fill, with_references},
    loaded::Loaded,
    locked,
    player::{Both, HAS_PERK_TO_PLANT, Player, ROUNDS_FOR_QUEST, known_owners, mixed},
    read, rounds,
    values::Raw,
    write, zeros,
};

/// What the game did.
pub static DEEDS: Mutex<Vec<Deed>> = Mutex::new(Vec::new());
/// Whose pockets were picked, and of what: the form, how many, and whether they were taken.
pub static PICKS: Mutex<Vec<(FormId, u32, bool)>> = Mutex::new(Vec::new());

// What is made up about the container, for both.
pub static IS_FRAME: AtomicBool = AtomicBool::new(false);
pub static IS_DEAD: AtomicBool = AtomicBool::new(false);
pub static IS_UNNOTICED: AtomicBool = AtomicBool::new(false);
pub static CAN_BE_PLANTED: AtomicBool = AtomicBool::new(false);
/// The object that lies in the world, or 0.
pub static LYING: AtomicUsize = AtomicUsize::new(0);
/// Whether somebody whose picture is drawn anew wore something before.
static WORE: AtomicBool = AtomicBool::new(false);
/// How often the lists are to be made anew.
pub static UPDATES: AtomicUsize = AtomicUsize::new(0);

pub fn note(deed: Deed) {
    locked(&DEEDS).push(deed);
}

pub fn id_of(form: Address) -> FormId {
    FormId(read(form, 0x14))
}

/// An entry of which the game does not say the stacks here.
fn entry_of(object: FormId) -> Entry {
    Entry { object, stacks: Vec::new() }
}

/// Who has an address.
fn side_of(reference: Address) -> Side {
    match read::<u32>(reference, 0x28) >> 11 {
        PLAYER => Side::Player,
        CONTAINER => Side::Container,
        other => panic!("nobody has the number {other}"),
    }
}

unsafe extern "win64" fn tell(text: *const c_char, _: Address, _: bool, _: bool) {
    // SAFETY: the game gives the text for the player.
    let text = unsafe { CStr::from_ptr(text) }.to_str().unwrap();
    note(Deed::Tell(match text {
        "You cannot store that here." => Refusal::WrongThing,
        "You must repair this item before equipping it." => Refusal::Broken,
        "You cannot remove Quest Items from your Inventory." => Refusal::Needed,
        "Dogmeat can't carry any more." => Refusal::TooHeavy,
        other => panic!("the game says {other:?}"),
    }));
}

extern "win64" fn name(_: Address) -> *const c_char {
    c"Dogmeat".as_ptr()
}

/// The function of the player that plays the sound of something that is picked up.
pub extern "win64" fn pick_up_sound(_: Address, object: Address, _: bool, _: bool) {
    note(Deed::PlaySound { object: id_of(object), is_taken: true });
}

extern "win64" fn put_down_sound(object: Address, _: bool) -> Address {
    note(Deed::PlaySound { object: id_of(object), is_taken: false });
    0
}

/// The function of the player that picks something up.
pub extern "win64" fn pick_up(_: Address, reference: Address, count: u32, _: bool) {
    note(Deed::PickUp { reference: id_of(reference), count });
}

/// `RemoveItem` of the player and of the container.
pub extern "win64" fn remove(from: Address, handle: &mut u32, removal: Address) -> Address {
    const INLINE: u32 = 1 << 31;
    let stacks = if read::<u32>(removal, 0) & INLINE != 0 { removal + 8 } else { read(removal, 8) };
    let stacks = (0..read::<u32>(removal, 0x18) as usize).map(|place| read::<u32>(stacks, place * 4) as u16).collect();
    let to: Address = read(removal, 0x30);
    let from = side_of(from);
    assert!(to == 0 || side_of(to) != from);
    note(Deed::Move(Move {
        from,
        object: id_of(read(removal, 0x20)),
        stacks,
        count: read(removal, 0x28),
        reason: match read::<u32>(removal, 0x2c) {
            0 => Reason::None,
            1 => Reason::Theft,
            4 => Reason::Storage,
            5 => Reason::Companion,
            other => panic!("the reason {other}"),
        },
        is_kept: to != 0,
    }));
    *handle = 0;
    std::ptr::from_mut(handle).expose_provenance()
}

extern "win64" fn pick_pocket(_: Address, _: Address, _: Address, item: Address, count: u32, is_taken: bool) -> bool {
    locked(&PICKS).push((id_of(read(item, 0)), count, is_taken));
    IS_UNNOTICED.load(Relaxed)
}

pub extern "win64" fn is_dead(_: Address, _: bool) -> bool {
    IS_DEAD.load(Relaxed)
}

extern "win64" fn acquire(_: Address, object: Address, _: Address, _: Address, how: u32) {
    let how = match how {
        1 => Acquired::Stolen,
        3 => Acquired::FromPocket,
        5 => Acquired::FromContainer,
        6 => Acquired::FromBody,
        other => panic!("things are not acquired by {other}"),
    };
    note(Deed::Acquire(id_of(object), how));
}

extern "win64" fn picked_pocket(_: Address, _: Address, is_first: bool) {
    note(Deed::PickedPocket(is_first));
}

extern "win64" fn opened(_: Address) {
    note(Deed::OpenedContainer);
}

extern "win64" fn stole(count: u32) {
    note(Deed::Stole(count));
}

pub fn value_of(stack: u16, count: u32, is_taken: bool) -> u32 {
    mixed(&[stack.into(), count, is_taken.into()]) % 30
}

extern "win64" fn steal_value(_: Address, _: Address, stack: u32, _: Address, count: u32, is_taken: bool) -> u32 {
    value_of(stack as u16, count, is_taken)
}

extern "win64" fn unfix(item: Address, is_fixed: bool) {
    assert!(!is_fixed);
    note(Deed::Unfix(entry_of(id_of(read(item, 0)))));
}

extern "win64" fn steal_core(_: Address, _: bool) {
    note(Deed::StealCore);
}

extern "win64" fn eject_cores(_: Address) {
    note(Deed::EjectCores);
}

extern "win64" fn change_power_armor(_: Address, object: Address, _: bool, _: Address) {
    note(Deed::ChangePowerArmor(entry_of(id_of(object))));
}

/// The function of somebody that notes what of them has to be drawn anew.
pub extern "win64" fn note_change(_: Address, _: u32) {
    WORE.store(true, Relaxed);
}

extern "win64" fn redraw(_: Address, _: Address, _: bool) {
    note(Deed::Redraw(WORE.swap(false, Relaxed)));
}

extern "win64" fn plant(menu: Address, _: Address) -> bool {
    let works = CAN_BE_PLANTED.load(Relaxed);
    if works {
        write(menu, 0x43e, true);
    }
    works
}

extern "win64" fn inspect(what: &[Address; 4]) {
    let [is_special, is_taken, _, object] = *what;
    if read::<bool>(is_special, 0) && read::<bool>(is_taken, 0) {
        note(Deed::Inspect(id_of(read(object, 0))));
    }
}

extern "win64" fn send(_: Address, _: Address, kind: u32) {
    const HIDE: u32 = 3;
    assert_eq!(kind, HIDE);
    note(Deed::Close);
}

/// Finds the thing that lies in the world, for stacks that stand for one.
extern "win64" fn find_lying(_: Address, _: Address, found: &mut Address) -> bool {
    *found = LYING.load(Relaxed);
    *found != 0
}

extern "win64" fn update(interface: Address) {
    /// Where a list says that it has to be made anew.
    const IS_STALE: usize = 0x78;
    write(interface, IS_STALE, true);
    UPDATES.fetch_add(1, Relaxed);
}

extern "win64" fn nothing() -> usize {
    0
}

/// What the game calls in place of its own functions.
fn replacements() -> [(usize, *const c_void); 23] {
    [
        // `SendHUDMessage::ShowHUDMessage`, and `TESObjectREFR::GetDisplayFullName` for a companion.
        (0x1_40ae_1e90, tell as *const c_void),
        (0x1_4040_b760, name as *const c_void),
        // `BGSPickupPutdownSounds::GetPutdownSound`, and playing it.
        (0x1_4014_7050, put_down_sound as *const c_void),
        (0x1_412b_e3f0, nothing as *const c_void),
        // `PlayerCharacter::AttemptPickpocket` and `AddPlayerAddItemEvent`.
        (0x1_40eb_4d40, pick_pocket as *const c_void),
        (0x1_40e9_f220, acquire as *const c_void),
        // Statistics: `ItemPickpocketed`, `ChestLooted` and `ItemSteal`.
        (0x1_40e9_62e0, picked_pocket as *const c_void),
        (0x1_40e9_5cb0, opened as *const c_void),
        (0x1_40e9_6370, stole as *const c_void),
        // `BGSInventoryInterface::GetStealValue` and `BGSInventoryItem::SetEquipStateLocked`.
        (0x1_401a_38f0, steal_value as *const c_void),
        (0x1_401a_6e90, unfix as *const c_void),
        // `PowerArmor::AddRemoveBatteryMod`, `Actor::InitiateClearPowerArmorExit`, `PowerArmor::HandleItemTransfer`.
        (0x1_409c_e4e0, steal_core as *const c_void),
        (0x1_40db_5cc0, nothing as *const c_void),
        (0x1_409c_c290, change_power_armor as *const c_void),
        // `ContainerMenu::RemovePowerArmorBatteries`, `PlantExplosiveWeapon` and `InspectFeaturedItem`.
        (0x1_4126_6530, eject_cores as *const c_void),
        (0x1_4126_6a70, plant as *const c_void),
        (0x1_4126_7580, inspect as *const c_void),
        // `AIProcess::Update3dModel`.
        (0x1_40e3_c9c0, redraw as *const c_void),
        // `UIMessageQueue::AddMessage` and `InventoryUserUIInterface::QueueListUpdate`.
        (0x1_4204_cb90, send as *const c_void),
        (0x1_40ae_d510, update as *const c_void),
        // `InventoryUserUIUtils::FindDroppedItemReference`.
        (0x1_40af_0250, find_lying as *const c_void),
        // Keeping messages about things together while several move.
        (0x1_40ec_2130, nothing as *const c_void),
        (0x1_40ec_2180, nothing as *const c_void),
    ]
}

/// The same for the port.
pub struct World<'a> {
    pub both: &'a Both,
    pub deeds: Vec<Deed>,
    pub picks: Vec<(FormId, u32, bool)>,
}

impl Exchange for World<'_> {
    fn perform(&mut self, deed: Deed) {
        self.deeds.push(match deed {
            Deed::Unfix(entry) => Deed::Unfix(entry_of(entry.object)),
            Deed::ChangePowerArmor(entry) => Deed::ChangePowerArmor(entry_of(entry.object)),
            other => other,
        });
    }

    fn pick_pocket(&mut self, wish: Wish<'_>) -> bool {
        self.picks.push((wish.entry.object, wish.amount, wish.from == Side::Container));
        IS_UNNOTICED.load(Relaxed)
    }

    fn plant(&mut self, _: FormId) -> bool {
        CAN_BE_PLANTED.load(Relaxed)
    }

    fn lying(&self, _: &Entry) -> Option<FormId> {
        let lying = LYING.load(Relaxed);
        (lying != 0).then(|| id_of(lying)).filter(|_| {
            const IS_DISABLED_OR_DELETED: u32 = 1 << 11 | 1 << 5;
            read::<u32>(lying, 0x10) & IS_DISABLED_OR_DELETED == 0
        })
    }

    fn shares_quest(&self, _: &Entry) -> bool {
        false
    }

    fn steal_value(&self, wish: Wish<'_>) -> u32 {
        value_of(wish.entry.stacks[0], wish.amount, wish.from == Side::Container)
    }

    fn is_own(&self, object: FormId) -> bool {
        let held = self.both.ours.held().iter().find(|held| held.object() == object).unwrap();
        let owner = held.stacks().iter().find_map(|stack| stack.particulars.ownership.owner);
        owner.is_some_and(|owner| match owner.who {
            f4_world::ownership::Who::Base(base) => base.id == known_owners(1)[0],
            f4_world::ownership::Who::Actor(_) => false,
        })
    }
}

/// What the player does in a test.
#[derive(Clone, Copy, Debug)]
enum Act {
    Move { place: u32, amount: u32 },
    TakeAll,
    StoreJunk,
}

impl Act {
    /// Lets the game's menu do it.
    fn do_there(self, menu: Address, is_taken: bool, game: &Game) {
        match self {
            Self::Move { place, amount } => {
                call!(game, 0x1_4126_5810, fn(Address, u32, u32, bool), menu, place, amount, is_taken);
            }
            Self::TakeAll => call!(game, 0x1_4126_6150, fn(Address), menu),
            Self::StoreJunk => call!(game, 0x1_4126_62f0, fn(Address), menu),
        }
    }
}

/// A container that is only for some things, as the game and the port have it.
fn some_filter(things: &[Thing<'_>], random: &mut Random, loaded: &Loaded) -> (Address, Vec<Option<Link<Any>>>) {
    let mut only = Vec::new();
    for thing in things.iter().step_by(2) {
        let labels = thing.object.labels();
        only.push(match labels.first().filter(|_| random.below(2) == 0) {
            Some(label) if loaded.forms.get(*label).is_some() => label.id,
            _ => thing.object.id(),
        });
    }
    let list = zeros(0x60);
    let forms: Vec<Address> = only.iter().map(|id| loaded.address(*id)).collect();
    write(list, 0x30, forms.len() as u32);
    write(list, 0x20, forms.leak().as_ptr());
    (list, only.into_iter().map(|id| Some(Link::new(id))).collect())
}

/// Where a menu has its lists.
const LISTS: [usize; 2] = [0x1a0, 0x220];

#[test]
#[ignore = "needs the game's executable and files"]
fn things_move_with_the_same_deeds() {
    with_references(|loaded, game, player, container| {
        let mut seen = std::collections::BTreeMap::new();
        for round in 0..rounds(1500) {
            let random = &mut Random::new(round);
            let mut situation = Situation { page: 0, sort: SortBy::Name, ..Situation::some(random, container, player) };
            let rare = Rare::ALL.get(round as usize % 12).copied();
            if let Some(rare) = rare {
                rare.prepare(&mut situation, [player, container]);
            }
            one_visit(&situation, rare, random, (loaded, game), [player, container], &mut seen);
        }
        println!("{seen:?}");
        assert_eq!(seen.len(), 26);
    });
}

/// What hardly happens by chance.
#[derive(Clone, Copy, Debug)]
enum Rare {
    /// The player puts a grenade into a pocket.
    Grenade,
    /// The player takes the core of armor that somebody wears.
    Core,
    /// The player puts broken armor on a frame.
    Broken,
    /// A companion carries as much as they can.
    Heavy,
    /// The player looks at a grenade that they planted.
    Planted,
    /// The player takes something that is only shown in the pocket, and is no core.
    Dropped,
    /// The player stores junk, and a quest needs some.
    Needed,
}

impl Rare {
    const ALL: [Self; 7] =
        [Self::Grenade, Self::Core, Self::Broken, Self::Heavy, Self::Planted, Self::Dropped, Self::Needed];

    fn prepare(self, situation: &mut Situation, [player, container]: [Address; 2]) {
        /// Where the player has what says that they are in jail.
        const JAILED: usize = 0xa30;
        (situation.mode, situation.side) = match self {
            Self::Grenade => (Mode::Pickpocket, Side::Player),
            Self::Core | Self::Planted | Self::Dropped => (Mode::Pickpocket, Side::Container),
            Self::Needed => (Mode::Workbench, Side::Player),
            Self::Broken => (Mode::PowerArmor, Side::Player),
            Self::Heavy => (Mode::Companion, Side::Player),
        };
        (situation.is_actor, situation.companion, situation.is_in_jail) = (true, None, false);
        write(container, 0x1a, 0x41_u8);
        write(player, JAILED, 0_u32);
    }

    /// Something that leads to it.
    fn thing(self, forms: &Forms) -> Option<(FormId, Stack)> {
        const IS_NOT_PLAYABLE: u32 = 1 << 2;
        let mut stack = Stack::new(3, Default::default());
        let object = match self {
            Self::Grenade | Self::Planted => {
                if matches!(self, Self::Planted) {
                    stack.marks = Marks::IS_TEMPORARY;
                }
                let is_grenade = |id: &FormId| is_explosive(Object::find(forms, *id).unwrap(), forms);
                forms.weapons.iter().map(|form| form.id).find(is_grenade).unwrap()
            }
            Self::Core => {
                stack.marks = Marks::IS_TEMPORARY;
                usual_core(forms).id
            }
            Self::Broken => {
                stack.particulars.item.set_health(0.0);
                let label = KnownForms::find(forms).power_armor.unwrap();
                let armor = forms.armor.iter().filter(|form| form.flags & IS_NOT_PLAYABLE == 0);
                let mut kinds = armor.map(|form| (form.id, Object::find(forms, form.id).unwrap()));
                kinds.find(|(_, object)| !object.title().is_empty() && object.labels().contains(&label)).unwrap().0
            }
            Self::Dropped | Self::Needed => {
                if matches!(self, Self::Dropped) {
                    stack.marks = Marks::IS_TEMPORARY;
                } else {
                    stack.particulars.item.rounds = Some(ROUNDS_FOR_QUEST);
                }
                let is_junk = |id: &FormId| {
                    let object = Object::find(forms, *id).unwrap();
                    !object.title().is_empty() && !object.components().is_empty()
                };
                let junk = forms.misc_items.iter().filter(|form| form.flags & IS_NOT_PLAYABLE == 0);
                junk.map(|form| form.id).find(is_junk).unwrap()
            }
            Self::Heavy => return None,
        };
        Some((object, stack))
    }
}

/// Makes up what is true of the container, and of what the player can do there.
pub fn make_up(random: &mut Random) {
    for (switch, chance) in [
        (&IS_FRAME, 4),
        (&IS_DEAD, 3),
        (&CAN_BE_PLANTED, 2),
        (&HAS_PERK_TO_PLANT, 2),
        (&IS_INVULNERABLE, 5),
        (&HAS_GRENADE, 5),
    ] {
        switch.store(random.below(chance) == 0, Relaxed);
    }
    IS_UNNOTICED.store(random.below(3) > 0, Relaxed);
}

/// The game's menu, without a movie.
fn make_menu(situation: &Situation, visit: Visit, loads: [Load; 2]) -> Address {
    const MODE: usize = 0x410;
    let menu = zeros(0x440);
    write(menu, 0, vec![nothing as *const () as usize; 0x80].leak().as_ptr());
    write(menu, 0x428, CONTAINER);
    write(menu, MODE, situation.mode as u32);
    for (place, number) in LISTS.into_iter().zip([PLAYER, CONTAINER]) {
        write(menu, place + 0x58, number);
    }
    // Where all menus have their root in the movie.
    write(menu, 0x20, Raw::object());
    write(menu, 0x438, visit.stolen);
    write(menu, 0x43c, visit.has_taken);
    write(menu, 0x43e, visit.has_planted);
    for (place, load) in loads.iter().enumerate() {
        write(menu, 0x418 + place * 8, load.now);
        write(menu, 0x418 + place * 8 + 4, load.most);
    }
    menu
}

/// The form of a container with a list of what it is for.
fn make_base(only: Address) -> Address {
    let base = zeros(0x200);
    write(base, 0x1a, 0x1f_u8);
    write(base, 0x168, only);
    base
}

/// Something that lies in the world, for what is only shown in the container.
fn make_lying(flags: u32) -> Address {
    let lying = zeros(0x110);
    write(lying, 0x14, 0x777_u32);
    write(lying, 0x28, 0x100_u32);
    write(lying, 0x20, vec![nothing as *const () as usize; 8].leak().as_ptr());
    write(lying, 0x10, flags);
    lying
}

fn one_visit(
    situation: &Situation,
    rare: Option<Rare>,
    random: &mut Random,
    (loaded, game): (&'static Loaded, &Game),
    [player, container]: [Address; 2],
    seen: &mut std::collections::BTreeMap<String, u32>,
) {
    let forms: &Forms = &loaded.forms;
    let known = KnownForms::find(forms);
    let (number, owner) = if situation.side == Side::Player { (PLAYER, player) } else { (CONTAINER, container) };
    make_up(random);
    let is_actor = read::<u8>(container, 0x1a) == 0x41;

    let mut both = Both::new(game);
    let wanted = rare.and_then(|rare| rare.thing(forms));
    let wanted_object = wanted.as_ref().map(|(object, _)| *object);
    if let Some((object, stack)) = wanted {
        both.add(object, stack, loaded, game);
    }
    if matches!(rare, Some(Rare::Broken)) {
        IS_FRAME.store(true, Relaxed);
    }
    fill(&mut both, 1 + random.below(6), situation.is_actor, random, loaded, game);
    write(both.theirs, 0x74, number);
    write(owner, 0xf8, both.theirs);
    write(player, 0xe0, loaded.address(known_owners(1)[0]));
    let things = both.things(forms);

    // The container is for some things only, or for all.
    let (filter_there, only) = some_filter(&things, random, loaded);
    let is_filtered = !is_actor && random.below(3) == 0;
    write(container, 0xe0, make_base(if is_filtered { filter_there } else { 0 }));

    let mut visit =
        Visit { has_taken: random.below(2) == 0, has_planted: random.below(4) == 0, stolen: random.below(100) };
    let loads = [(); 2].map(|()| match random.below(3) {
        0 => Load { now: random.below(300) as f32, most: random.below(320) as f32 },
        _ if matches!(rare, Some(Rare::Heavy)) => Load { now: 300.0, most: 300.5 },
        _ => Load::UNLIMITED,
    });
    let menu = make_menu(situation, visit, loads);
    let is_lying = situation.side == Side::Container && random.below(5) == 0;
    // Nobody can pick up what is disabled or deleted.
    let flags = [0_u32, 0, 1 << 5, 1 << 11][random.below(4) as usize];
    LYING.store(if is_lying { make_lying(flags) } else { 0 }, Relaxed);
    write(menu, 0x43d, is_lying);

    let interface = menu + LISTS[situation.side as usize];
    let [filter, sorter] = situation.there(number);
    call!(game, 0x1_40b0_e6d0, fn(Address, Address, Address), interface, filter, sorter);
    let own = f4_gameplay::inventory::Inventory::default();
    let judge = Player { forms, own: &own };
    let mut list = List::default();
    situation.with_rules(&things, &both, &judge, |rules| list.fill(&things, rules));
    let count = list.entries().len() as u32;
    assert_eq!(count, read::<u32>(interface, 0x70));

    let act = match random.below(4) {
        _ if matches!(rare, Some(Rare::Needed)) => Act::StoreJunk,
        0 if situation.side == Side::Container => Act::TakeAll,
        0 => Act::StoreJunk,
        _ => {
            let is_wanted = |entry: &Entry| Some(entry.object) == wanted_object;
            let place = list.entries().iter().position(is_wanted).map(|place| place as u32);
            Act::Move { place: place.unwrap_or_else(|| random.below(count + 1)), amount: random.below(7) }
        }
    };
    let least_ratio = [f32::MAX, 5.0, 40.0][random.below(3) as usize];
    // SAFETY: `fPackratRatio:Interface` has its value there.
    unsafe { *game.global::<f32>(0x1_4380_5cb8) = least_ratio };
    locked(&DEEDS).clear();
    locked(&PICKS).clear();
    UPDATES.store(0, Relaxed);
    WORE.store(false, Relaxed);
    write(container, 0x440, 0_u32);
    act.do_there(menu, situation.side == Side::Container, game);
    if read::<u32>(container, 0x440) != 0 {
        // The game does this behind all others.
        note(Deed::ChooseClothes);
    }

    let only = is_filtered.then_some(&*only);
    let transfer = make_transfer(situation.mode, is_actor, only, &known, forms);
    let mut world = World { both: &both, deeds: Vec::new(), picks: Vec::new() };
    let mut is_new = false;
    match act {
        Act::Move { place, amount } => {
            if let Some(entry) = list.get(place as i32) {
                let load = loads[1 - situation.side as usize];
                is_new = transfer.move_chosen(
                    Wish { entry, amount, from: situation.side },
                    &things,
                    |thing, count| load.room_for(thing, count),
                    &mut visit,
                    &mut world,
                );
            }
        }
        Act::TakeAll => transfer.take_all(list.entries(), least_ratio, &things, &mut visit, &mut world),
        Act::StoreJunk => transfer.store_junk(list.entries(), &things, &mut visit, &mut world),
    }
    let about = format!("{:?} {act:?} {:?} {:?}", situation.mode, situation.side, transfer.container.is_actor);
    // Which of several entries changed clothes does not matter.
    let theirs = std::mem::take(&mut *locked(&DEEDS));
    assert_eq!(without_repeated_clothes(world.deeds), without_repeated_clothes(theirs.clone()), "{about}");
    assert_eq!(world.picks, *locked(&PICKS), "{about}");
    assert_eq!(is_new, UPDATES.load(Relaxed) == 2, "{about}");
    let seen_there = Visit { has_taken: read(menu, 0x43c), has_planted: read(menu, 0x43e), stolen: read(menu, 0x438) };
    assert_eq!(visit, seen_there, "{about}");
    for deed in theirs {
        *seen.entry(name_of(deed)).or_default() += 1;
    }
}

/// What the test counts a deed as.
fn name_of(deed: Deed) -> String {
    match deed {
        Deed::Tell(refusal) => format!("{refusal:?}"),
        Deed::Acquire(_, how) => format!("{how:?}"),
        Deed::Move(moved) => format!("{:?} {}", moved.reason, moved.is_kept),
        other => format!("{other:?}").split(['(', ' ']).next().unwrap().to_owned(),
    }
}

/// The port's rules for what was made up.
fn make_transfer<'a>(
    mode: Mode,
    is_actor: bool,
    only: Option<&'a [Option<Link<Any>>]>,
    known: &'a KnownForms,
    forms: &'a Forms,
) -> Transfer<'a> {
    Transfer {
        mode,
        container: Container {
            only,
            is_power_armor: IS_FRAME.load(Relaxed),
            is_actor,
            is_dead: IS_DEAD.load(Relaxed),
            usual_core: Some(usual_core(forms)),
        },
        can_plant: HAS_PERK_TO_PLANT.load(Relaxed) && !IS_INVULNERABLE.load(Relaxed) && !HAS_GRENADE.load(Relaxed),
        known,
        forms,
    }
}

/// The deeds with at most one mention of new clothes, at the end, as the game only keeps a mark for that.
pub fn without_repeated_clothes(deeds: Vec<Deed>) -> Vec<Deed> {
    let has_clothes = deeds.contains(&Deed::ChooseClothes);
    let others = deeds.into_iter().filter(|deed| *deed != Deed::ChooseClothes);
    others.chain(has_clothes.then_some(Deed::ChooseClothes)).collect()
}

/// The label of frames of power armor, in the game.
pub static FRAME_LABEL: AtomicUsize = AtomicUsize::new(0);

/// What power armor uses if nothing else is known.
pub fn usual_core(forms: &Forms) -> Link<Ammo> {
    let name = f4_core::name::Name::new("PowerArmorDefaultBatteryObject_DO");
    let object = forms.default_objects.get(forms.named(name).unwrap()).unwrap();
    let core = Link::new(object.data.form.unwrap().id);
    assert!(matches!(Object::find(forms, core.id), Some(Object::Ammo(_))));
    core
}

/// Lets the game find what only these tests need.
pub fn prepare(game: &mut Game, loaded: &Loaded) {
    const FORM: usize = 0x20;
    for (address, function) in replacements() {
        // SAFETY: the signatures are those of the originals, or nothing is read of them. All tests here want the same.
        unsafe { game.replace(address, function) };
    }
    let name = f4_core::name::Name::new("PowerArmorKeyword_DO");
    let forms = &loaded.forms;
    let label = forms.default_objects.get(forms.named(name).unwrap()).unwrap().data.form.unwrap().id;
    FRAME_LABEL.store(loaded.address(label), Relaxed);
    // SAFETY: the game has a pointer to a form there: `PowerArmorDefaultBatteryObject_DO` and `PowerArmorKeyword_DO`.
    unsafe {
        *game.global::<Address>(0x1_458d_ee40 + FORM) = loaded.address(usual_core(forms).id);
        *game.global::<Address>(0x1_458d_e900 + FORM) = loaded.address(label);
    }
}
