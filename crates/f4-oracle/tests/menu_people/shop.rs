//! A merchant with a chest and things that lie in the shop, for the game and the port.

use std::{
    ffi::{CStr, CString, c_char, c_void},
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering::Relaxed},
    },
};

use f4_core::{
    formulas::{
        items::Condition,
        trade::{Barter, Deal, EnchantedValue},
    },
    random::Random,
};
use f4_forms::{FormId, Forms};
use f4_gameplay::inventory::{
    Inventory, Marks, Stack,
    trade::{Lying, Offer},
    worth::{self, Carried, PriceRules},
};
use f4_oracle::game::Game;
use f4_ui::items::Thing;

use super::{
    Address, call,
    loaded::Loaded,
    locked, log,
    player::{ARMOR_FACTOR, Both, dress, known_owners, magic_cost, mixed, some_particulars, with_player},
    read, write, zeros,
};

/// The numbers by which the game finds who takes part. Each is also the place among all handles.
pub const PLAYER: u32 = 1;
pub const MERCHANT: u32 = 2;
pub const CHEST: u32 = 3;
/// The container with the offer. Each new one is another one.
const OFFERS: [u32; 2] = [4, 5];
/// The first thing that lies in the shop.
const LYING: u32 = 6;
const LYING_COUNT: u32 = 3;

/// Where somebody has their things, and where a thing has its form and its extra data.
const INVENTORY: usize = 0xf8;
const BASE: usize = 0xe0;
const EXTRA: usize = 0x100;
/// Where the game has the container with the offer.
const CURRENT_OFFER: usize = 0x1_458d_31b8;

/// The offers that the game gets, the next one last.
static NEXT_OFFERS: Mutex<Vec<Address>> = Mutex::new(Vec::new());
/// The containers for them.
static OFFER_REFERENCES: Mutex<[Address; 2]> = Mutex::new([0; 2]);
/// For numbers that differ from round to round.
static SEED: AtomicU32 = AtomicU32::new(0);
/// How many caps perks let the player invest.
static MOST_INVESTED: AtomicU32 = AtomicU32::new(0);
/// What [`super::player`] has for perks.
static OTHER_PERKS: AtomicUsize = AtomicUsize::new(0);
/// Whom the game wants to tell of changes of things, and its questions that wait for an answer.
pub static UPDATED: Mutex<Vec<u32>> = Mutex::new(Vec::new());
pub static QUESTION: AtomicUsize = AtomicUsize::new(0);
/// The function of the game's menu that hears of changes of its lists, and the menu.
static HEAR: AtomicUsize = AtomicUsize::new(0);
pub static MENU: AtomicUsize = AtomicUsize::new(0);

pub fn number(about: u32, most: u32) -> u32 {
    mixed(&[SEED.load(Relaxed), about]) % most
}

fn number_of(reference: Address) -> u32 {
    if reference == 0 { 0 } else { read::<u32>(reference, 0x28) >> 11 }
}

pub fn id_of(form: Address) -> FormId {
    FormId(if form == 0 { 0 } else { read(form, 0x14) })
}

/// Whether the merchant trades something.
pub fn will_trade(object: FormId, deal: Deal, is_stolen: bool) -> bool {
    let (is_sold, is_stolen) = match deal {
        Deal::Buy => (false, false),
        Deal::Sell => (true, is_stolen),
    };
    !mixed(&[object.0, is_sold.into(), is_stolen.into()]).is_multiple_of(7)
}

/// What perks multiply prices by.
fn perk(deal: Deal) -> f32 {
    [1.0, 0.8, 1.2, 0.3][number(
        match deal {
            Deal::Buy => 20,
            Deal::Sell => 21,
        },
        4,
    ) as usize]
}

/// `Actor::CalculateSellsBuysObject`
extern "win64" fn will_trade_there(_: Address, object: Address, is_sold: bool, is_stolen: bool, _: bool) -> bool {
    will_trade(id_of(object), if is_sold { Deal::Sell } else { Deal::Buy }, is_stolen)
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
    const INVEST: u32 = 0x81;
    match place {
        BUY | SELL => {
            let deal = if place == BUY { Deal::Buy } else { Deal::Sell };
            write(second, 0, read::<f32>(second, 0) * perk(deal));
        }
        INVEST => write(second, 0, MOST_INVESTED.load(Relaxed) as f32),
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

/// `TESDataHandler::CreateBarterContainer`, whose result is a handle.
extern "win64" fn renew_offer(_: Address, handle: &mut u32, merchant: Address) -> Address {
    assert_eq!(number_of(merchant), MERCHANT);
    let mut next = locked(&NEXT_OFFERS);
    let place = next.len() % 2;
    let reference = locked(&OFFER_REFERENCES)[place];
    write(reference, INVENTORY, next.pop().expect("enough offers"));
    // SAFETY: the game has a pointer there.
    unsafe { *(CURRENT_OFFER as *mut Address) = reference };
    *handle = read::<u32>(reference, 0x28) >> 11;
    log("new offer");
    std::ptr::from_mut(handle).expose_provenance()
}

/// What the game has to say about removing things.
mod removal {
    pub const STACKS: usize = 0x8;
    pub const STACK_COUNT: usize = 0x18;
    pub const OBJECT: usize = 0x20;
    pub const COUNT: usize = 0x28;
    pub const TO: usize = 0x30;
}

/// The function of references that takes something out of them.
extern "win64" fn remove(from: Address, handle: Address, data: Address) -> Address {
    const INLINE: u32 = 1 << 31;
    let stacks = if read::<u32>(data, 0) & INLINE != 0 { data + removal::STACKS } else { read(data, removal::STACKS) };
    let count = read::<u32>(data, removal::STACK_COUNT) as usize;
    let mut stacks: Vec<u32> = (0..count).map(|place| read(stacks, place * 4)).collect();
    stacks.sort_unstable();
    let object = id_of(read(data, removal::OBJECT));
    let (count, to) = (read::<u32>(data, removal::COUNT), number_of(read(data, removal::TO)));
    log(format!("{object} x{count} {stacks:?} from {} to {to}", number_of(from)));
    handle
}

/// The function of the player that picks something up.
extern "win64" fn pick_up(_: Address, thing: Address, count: u32, _: bool) {
    let extra: Address = read(thing, EXTRA);
    let owner = call_owner(extra);
    log(format!("pick up {} x{count}, which belongs to {owner}", number_of(thing)));
}

/// `ExtraDataList::GetOwner`
fn call_owner(extra: Address) -> FormId {
    // SAFETY: the signature is that of the original, which is at this address.
    unsafe {
        let owner: unsafe extern "win64" fn(Address) -> Address = std::mem::transmute(0x1_4008_afa0_usize);
        id_of(owner(extra))
    }
}

/// `TESObjectREFR::PayGoldToContainer`
extern "win64" fn pay(from: Address, to: Address, caps: i32) {
    // The original also pays nothing, which changes nothing.
    if caps != 0 {
        log(format!("{caps} caps from {} to {}", number_of(from), number_of(to)));
    }
}

/// `PlayerCharacter::AddPlayerAddItemEvent`
extern "win64" fn acquire(_: Address, object: Address, _: Address, _: Address, kind: u32) {
    assert_eq!(kind, 5);
    log(format!("traded {}", id_of(object)));
}

/// `MessageMenuManager::Create`
unsafe extern "win64" fn ask(
    _: Address,
    title: *const c_char,
    text: *const c_char,
    callback: Address,
    _: u32,
    yes: *const c_char,
    no: *const c_char,
) {
    // SAFETY: the game gives texts.
    let [title, text, yes, no] =
        [title, text, yes, no].map(|text| unsafe { CStr::from_ptr(text) }.to_str().unwrap().to_owned());
    log(format!("ask {title}{text} {yes} {no}"));
    QUESTION.store(callback, Relaxed);
}

unsafe extern "win64" fn play(sound: *const c_char) {
    // SAFETY: the game gives a name.
    log(format!("play {}", unsafe { CStr::from_ptr(sound) }.to_str().unwrap()));
}

extern "win64" fn sound_up(object: Address, _: bool) -> Address {
    log(format!("sound of {} true", id_of(object)));
    0
}

extern "win64" fn sound_down(object: Address, _: bool) -> Address {
    log(format!("sound of {} false", id_of(object)));
    0
}

unsafe extern "win64" fn tell_player(text: *const c_char, _: Address, _: bool, _: bool) {
    // SAFETY: the game gives a text.
    log(format!("tell {}", unsafe { CStr::from_ptr(text) }.to_str().unwrap()));
}

extern "win64" fn tell_scripts() {
    log("invested");
}

/// `UIMessageQueue::AddMessage`, without and with something that belongs to the message.
extern "win64" fn send(_: Address, _: Address, kind: u32) {
    log(format!("message {kind}"));
}

extern "win64" fn send_update(_: Address, _: Address, _: u32, data: &Address) {
    locked(&UPDATED).push(read(*data, 0x18));
}

/// The text of an entry, by the address that the game has for it.
fn entry_at(address: Address) -> String {
    const INLINE: u32 = 1 << 31;
    let stacks = if read::<u32>(address, 8) & INLINE != 0 { address + 0x10 } else { read(address, 0x10) };
    format!("{}", read::<u16>(stacks, 0))
}

extern "win64" fn show_model(_: Address, entry: Address) {
    /// What the game has in place of an entry that is not there.
    const NO_ENTRY: Address = 0x1_45a6_6bb0;
    if entry != NO_ENTRY {
        log(format!("model {}", entry_at(entry)));
    }
}

extern "win64" fn show_alone(owner: &u32, entry: Address, stack: u32) {
    let _ = entry;
    log(format!("inspect {} {stack}", if *owner == PLAYER { "own" } else { "offered" }));
}

pub fn weights() -> [f32; 2] {
    [number(5, 9000) as f32 / 16.0, number(6, 9000) as f32 / 16.0]
}

extern "win64" fn encumbrance(_: Address, weight: &mut f32, most: &mut f32) {
    [*weight, *most] = weights();
}

/// The short name of the merchant's form, if there is one, and their name.
pub fn names() -> [&'static CStr; 2] {
    [if number(7, 2) == 0 { c"" } else { c"Myrna" }, c"Percy"]
}

extern "win64" fn short_name(_: Address) -> *const c_char {
    names()[0].as_ptr()
}

extern "win64" fn name(_: Address) -> *const c_char {
    names()[1].as_ptr()
}

extern "win64" fn nothing() -> usize {
    0
}

/// Whether the game shows what is dark behind parts of its menu.
pub static IS_SHADED: AtomicBool = AtomicBool::new(true);

/// `BSGFxShaderFXTarget::SetBackgroundEnabled`
extern "win64" fn set_shaded(_: Address, is_shaded: bool) {
    IS_SHADED.store(is_shaded, Relaxed);
}

/// `BSTEventSource<InvInterfaceStateChangeEvent>::Notify`
extern "win64" fn hear(list: Address, event: Address) {
    /// Where a menu has its lists, and what listens to them.
    const LISTS: [usize; 2] = [0x1a0, 0x220];
    const LISTENER: usize = 0xe0;
    let menu = MENU.load(Relaxed);
    if LISTS.iter().any(|place| menu + place == list) {
        // SAFETY: this is `ContainerMenuBase::ProcessEvent`, and the menu is one.
        unsafe {
            let hear: unsafe extern "win64" fn(Address, Address, Address) -> u32 =
                std::mem::transmute(HEAR.load(Relaxed));
            hear(menu + LISTENER, event, list);
        }
    }
}

/// Lets the game find what only these tests need.
pub fn prepare(game: &mut Game) {
    let functions: [(usize, *const c_void); 31] = [
        (0x1_40d7_ee00, will_trade_there as *const c_void),
        // `Actor::CalculateCurrentVendorFaction`.
        (0x1_40d7_ef90, nothing as *const c_void),
        (0x1_4011_9fe0, renew_offer as *const c_void),
        (0x1_403f_a9c0, pay as *const c_void),
        (0x1_40e9_f220, acquire as *const c_void),
        // `TESObjectREFR::SetItemOriginalReference`, for the caps of the player.
        (0x1_403f_def0, nothing as *const c_void),
        (0x1_412a_d190, ask as *const c_void),
        (0x1_412b_e320, play as *const c_void),
        // `UIUtils::PlayMenuSound` and `BGSPickupPutdownSounds`.
        (0x1_412b_e3f0, nothing as *const c_void),
        (0x1_4014_6f40, sound_up as *const c_void),
        (0x1_4014_7050, sound_down as *const c_void),
        // `SendHUDMessage::ShowHUDMessage` and `InvestmentMade::NotifyOfInvestmentMade`.
        (0x1_40ae_1e90, tell_player as *const c_void),
        (0x1_40e9_61c0, tell_scripts as *const c_void),
        (0x1_4204_cb90, send as *const c_void),
        (0x1_40af_f8e0, send_update as *const c_void),
        // `Inventory3DManager`: drawing or not, how far the last one was turned, and another thing.
        (0x1_4128_b720, nothing as *const c_void),
        (0x1_4128_b670, nothing as *const c_void),
        (0x1_4128_be80, nothing as *const c_void),
        (0x1_4128_a810, show_model as *const c_void),
        // `ExamineMenu::ShowInspectMenu`, and `BSGFxShaderFXTarget::SetBackgroundEnabled`.
        (0x1_40b1_9a90, show_alone as *const c_void),
        (0x1_420f_1d10, set_shaded as *const c_void),
        // `PlayerCharacter::GetInventoryEncumbrance`, `TESNPC::GetShortName`, `TESObjectREFR::GetDisplayFullName`.
        (0x1_40e9_a4c0, encumbrance as *const c_void),
        (0x1_405b_40b0, short_name as *const c_void),
        (0x1_4040_b760, name as *const c_void),
        // Keeping messages about things together while several move.
        (0x1_40ec_2130, nothing as *const c_void),
        (0x1_40ec_2180, nothing as *const c_void),
        // Whether what the player wears changed.
        (0x1_40e7_49a0, nothing as *const c_void),
        // Listening to a list: `hear` does that.
        (0x1_40b1_0680, nothing as *const c_void),
        (0x1_40aa_25e0, hear as *const c_void),
        // `TaskQueueInterface::QueueInventoryItemStackUpdated`, which tells menus later.
        (0x1_40d6_0120, nothing as *const c_void),
        // `BGSOpenCloseForm::GetOpenState`, for the offer.
        (0x1_4014_39b0, nothing as *const c_void),
    ];
    for (address, function) in functions {
        // SAFETY: the signatures are those of the originals, or nothing is read of them. All tests here want the same.
        unsafe { game.replace(address, function) };
    }
    HEAR.store(0x1_40b0_ab50, Relaxed);
}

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

/// A new list of extra data of the game.
fn extra_data(game: &Game) -> Address {
    call!(game, 0x1_4008_0750, fn(Address) -> Address, zeros(0x28))
}

/// The game with everybody who takes part.
pub struct Shop<'g> {
    pub game: &'g Game,
    pub loaded: &'static Loaded,
    player: Address,
    merchant: Address,
    chest: Address,
    lying: Vec<Address>,
}

/// Does something in a shop.
pub fn with_shop(action: impl FnOnce(&Shop<'_>)) {
    const PLAYER_NUMBER: usize = 0x1_45aa_4390;
    const PLAYER_REFERENCE: usize = 0x1_459d_6fd0;
    const INVENTORIES: usize = 0x1_458d_4980;
    const PERKS: usize = 0x1_4056_0d00;
    with_player(|loaded, game, player| {
        // SAFETY: a jump of `Game::replace` is there, with the address of the function that it goes to. The code can be
        // written, as for every function that is replaced.
        unsafe {
            let target = game.global::<Address>(PERKS + 2);
            if target.read_unaligned() != ask_perks as *const () as usize {
                OTHER_PERKS.store(target.read_unaligned(), Relaxed);
                target.write_unaligned(ask_perks as *const () as usize);
            }
        }
        let table = vec![nothing as *const () as usize; 0x200].leak();
        let player_table: Address = read(player, 0);
        for (place, function) in [(0x368, remove as *const () as usize), (0x760, pick_up as *const () as usize)] {
            write(player_table, place, function);
            table[place / 8] = function;
        }
        write(player, 0x20, table.as_ptr());
        write(player, EXTRA, extra_data(game));
        give_handle(player, PLAYER, game);
        let make = |number: u32, kind: u8| {
            let reference = zeros(0x1000);
            write(reference, 0, table.as_ptr());
            write(reference, 0x20, table.as_ptr());
            write(reference, 0x1a, kind);
            write(reference, EXTRA, extra_data(game));
            give_handle(reference, number, game);
            reference
        };
        let merchant = make(MERCHANT, 0x41);
        write(merchant, BASE, zeros(0x200));
        let chest = make(CHEST, 0x40);
        *locked(&OFFER_REFERENCES) = OFFERS.map(|number| make(number, 0x40));
        let lying = (LYING..LYING + LYING_COUNT).map(|number| make(number, 0x40)).collect();
        let inventories = call!(game, 0x1_40d4_5280, fn(Address) -> Address, zeros(0xd0));
        // SAFETY: the game has pointers and a number there.
        unsafe {
            *game.global::<Address>(INVENTORIES) = inventories;
            *game.global::<u32>(PLAYER_NUMBER) = PLAYER;
            *game.global::<Address>(PLAYER_REFERENCE) = player;
        }
        action(&Shop { game, loaded, player, merchant, chest, lying });
        // SAFETY: as above.
        unsafe {
            *game.global::<Address>(INVENTORIES) = 0;
            *game.global::<Address>(PLAYER_REFERENCE) = 0;
            *game.global::<Address>(CURRENT_OFFER) = 0;
        }
    });
}

/// What everybody has in a round.
pub struct Goods {
    pub own: Both,
    merchant: Both,
    chest: Both,
    /// What lies in the shop: the form and how many.
    lying: Vec<(FormId, u32)>,
    /// The offers, one after the other.
    pub offers: Vec<Both>,
    /// Whether the merchant has a chest.
    pub has_chest: bool,
    pub charisma: f32,
    pub invested: u32,
    pub most_invested: u32,
    pub is_in_jail: bool,
}

/// Some things of all kinds that can be traded, and caps.
fn fill(both: &mut Both, kinds: u32, can_wear: bool, random: &mut Random, loaded: &Loaded, game: &Game) {
    const CAPS: FormId = FormId(0xf);
    let forms = &loaded.forms;
    let all: [Vec<FormId>; 6] = [
        forms.weapons.iter().map(|form| form.id).collect(),
        forms.armor.iter().map(|form| form.id).collect(),
        forms.ingestibles.iter().map(|form| form.id).collect(),
        forms.ammo.iter().map(|form| form.id).collect(),
        forms.misc_items.iter().map(|form| form.id).collect(),
        forms.books.iter().map(|form| form.id).collect(),
    ];
    for _ in 0..kinds {
        let of = &all[random.below(all.len() as u32) as usize];
        let object = of[random.below(of.len() as u32) as usize];
        for _ in 0..1 + random.below(4) {
            let particulars = some_particulars(object, random, forms);
            let marks = Marks::from_bits_retain(if can_wear { [0, 0, 1][random.below(3) as usize] } else { 0 });
            both.add(object, Stack { count: 1 + random.below(5), marks, particulars }, loaded, game);
        }
    }
    let caps = [0, 20, 3000][random.below(3) as usize];
    if caps > 0 {
        both.add(CAPS, Stack::new(caps, Default::default()), loaded, game);
    }
}

impl<'g> Shop<'g> {
    /// Makes up a round with so many offers.
    pub fn goods(&self, round: u32, random: &mut Random, offers: u32) -> Goods {
        /// Where the player has what says that they are in jail, and a merchant their faction.
        const JAIL: usize = 0xa30;
        const FACTION: usize = 0x330;
        /// Where a faction has its chest.
        const FACTION_CHEST: usize = 0xd0;
        let (game, loaded) = (self.game, self.loaded);
        SEED.store(round, Relaxed);
        IS_SHADED.store(true, Relaxed);
        locked(&UPDATED).clear();
        // The only actor value that prices ask for. Armor asks for one too.
        let charisma = random.below(25) as f32;
        ARMOR_FACTOR.store(charisma.to_bits(), Relaxed);
        let most_invested = if round.is_multiple_of(2) { 500 } else { [0, 500][random.below(2) as usize] };
        MOST_INVESTED.store(most_invested, Relaxed);
        let is_in_jail = random.below(8) == 0;
        write(self.player, JAIL, u32::from(is_in_jail));
        write(self.player, BASE, loaded.address(known_owners(1)[0]));

        let mut own = dress(self.player, random, loaded, game);
        fill(&mut own, 1 + random.below(6), true, random, loaded, game);
        write(own.theirs, 0x74, PLAYER);
        let has_chest = random.below(4) > 0;
        let faction = zeros(0x200);
        write(faction, FACTION_CHEST, if has_chest { self.chest } else { 0 });
        write(self.merchant, FACTION, faction);
        let invested = [0, 200, 500][random.below(3) as usize];
        let purse = if has_chest { self.chest } else { self.merchant };
        write(purse, EXTRA, extra_data(game));
        if invested > 0 {
            call!(game, 0x1_4009_bb10, fn(Address, u32), read(purse, EXTRA), invested);
        }

        let (mut merchant, mut chest) = (Both::new(game), Both::new(game));
        fill(&mut merchant, random.below(4), false, random, loaded, game);
        if has_chest {
            fill(&mut chest, 1 + random.below(8), false, random, loaded, game);
        }
        for (reference, both, number) in [(self.merchant, &merchant, MERCHANT), (self.chest, &chest, CHEST)] {
            write(both.theirs, 0x74, number);
            write(reference, INVENTORY, both.theirs);
        }
        let objects: Vec<_> = loaded.forms.misc_items.iter().chain([]).map(|form| form.id).collect();
        let lying: Vec<_> = self.lying[..random.below(LYING_COUNT + 1) as usize]
            .iter()
            .map(|reference| {
                let (object, count) = (objects[random.below(objects.len() as u32) as usize], 1 + random.below(3));
                write(*reference, BASE, loaded.address(object));
                (object, count)
            })
            .collect();
        let mut goods = Goods {
            own,
            merchant,
            chest,
            lying,
            offers: Vec::new(),
            has_chest,
            charisma,
            invested,
            most_invested,
            is_in_jail,
        };
        goods.offers = (0..offers).map(|_| self.offer(&goods)).collect();
        *locked(&NEXT_OFFERS) = goods.offers.iter().rev().map(|offer| offer.theirs).collect();
        goods
    }

    /// All that the merchant has, with a note about who really has it.
    fn offer(&self, goods: &Goods) -> Both {
        let (game, loaded) = (self.game, self.loaded);
        let mut ours = Offer::default();
        let mut both = Both::new(game);
        // `BGSInventoryList::SetItemOriginalReference`, for all that has no such note yet.
        let note = |list: Address, number: u32| {
            call!(game, 0x1_401a_caa0, fn(Address, &u32, bool, Address), list, &number, false, 0);
        };
        for (number, from) in [(MERCHANT, &goods.merchant), (CHEST, &goods.chest)] {
            for held in from.ours.held() {
                for stack in held.stacks() {
                    both.add(held.object(), stack.clone(), loaded, game);
                }
            }
            note(both.theirs, number);
            ours.add_container(FormId(number), &from.ours, &loaded.forms);
        }
        for (number, (object, count)) in (LYING..).zip(&goods.lying) {
            both.add(*object, Stack::new(*count, Default::default()), loaded, game);
            note(both.theirs, number);
            let (reference, particulars) = (FormId(number), Default::default());
            let lying = Lying { reference, flags: 0, object: *object, count: *count, particulars };
            ours.add_lying(&lying, &loaded.forms);
        }
        let number = OFFERS[0];
        write(both.theirs, 0x74, number);
        both.ours = ours.inventory().clone();
        both
    }
}

impl Goods {
    /// Where sold things and caps of the player go.
    pub fn till(&self) -> u32 {
        if self.has_chest { CHEST } else { MERCHANT }
    }

    /// What somebody gets or pays for a thing.
    pub fn price(&self, both: &Both, thing: &Thing<'_>, deal: Deal, forms: &Forms) -> i32 {
        let object = thing.object.id();
        let held = both.ours.held().iter().find(|held| held.object() == object).unwrap();
        let particulars = &held.stacks()[usize::from(thing.stack)].particulars;
        let price = |price| Barter::default().price(price, self.charisma, deal, |price| price * perk(deal));
        let (condition, enchanted) = (Condition::default(), EnchantedValue::default());
        let rules = PriceRules { condition: &condition, enchanted: &enchanted, magic_cost: &magic_cost, deal: &price };
        worth::price(Carried::find(forms, object).unwrap(), particulars, &rules, forms)
    }

    /// The things that somebody has, with their prices in a deal.
    pub fn things<'a>(&self, both: &'a Both, deal: Deal, forms: &'a Forms) -> Vec<Thing<'a>> {
        let things = both.things(forms);
        things.into_iter().map(|thing| Thing { price: self.price(both, &thing, deal, forms), ..thing }).collect()
    }

    /// Who really has a stack of an offer, and its place there, if it does not lie in the shop.
    pub fn lender(&self, offer: &Inventory, object: FormId, stack: u16) -> (u32, Option<usize>) {
        let of = |inventory: &Inventory| {
            let held = inventory.held().iter().find(|held| held.object() == object)?;
            Some(held.stacks().to_vec())
        };
        let mut wanted = of(offer).unwrap()[usize::from(stack)].clone();
        let lender = wanted.particulars.lent_by.take().unwrap().0;
        let from = match lender {
            MERCHANT => &self.merchant.ours,
            CHEST => &self.chest.ours,
            _ => return (lender, None),
        };
        let is_same = |stack: &Stack| stack.particulars == wanted.particulars && stack.marks == wanted.marks;
        (lender, Some(of(from).unwrap().iter().position(is_same).unwrap()))
    }
}

/// A text for the game that is never freed.
pub fn c_text(text: &str) -> *const c_char {
    CString::new(text).unwrap().into_raw()
}
