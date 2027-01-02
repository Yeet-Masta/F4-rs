//! Merchants: the game and the port make the same offer out of the same things, with the same prices, and after the same
//! deals everybody has the same.
//!
//! The game works with references that its own constructor made, and with the forms of the owner's plugins. Whom somebody
//! is linked to, what lies near them, the day and the hour, and what perks do is made up for both.

#[path = "../item_cards/loaded.rs"]
mod loaded;
mod losses;
mod owners;
#[path = "../item_cards/player.rs"]
#[expect(dead_code, reason = "other tests need more of it")]
mod player;
mod vendors;
mod world;

use std::sync::{Mutex, MutexGuard, PoisonError, atomic::Ordering::Relaxed};

use f4_core::{
    formulas::{
        items::Condition,
        trade::{Barter, Deal, EnchantedValue},
    },
    random::Random,
};
use f4_forms::FormId;
use f4_gameplay::{
    factions::vendors::Restocking,
    inventory::{
        Inventory, Stack,
        filling::Refilling,
        moving::{CAPS, Event},
        trade::{
            Offer, Prices,
            offer::{containers, display, surroundings},
        },
    },
};
use player::{ARMOR_FACTOR, magic_cost};
use world::{Nobody, Shop, TOLD, item_of, list_here, list_there, perk, with_world};

/// What the tests of `item_cards` put in the place of other parts of the game, and these tests do not.
mod values {
    use f4_oracle::game::Game;

    pub fn replace_scaleform(_: &mut Game) {}
}
mod moves {
    use f4_oracle::game::Game;

    pub fn prepare(_: &mut Game, _: &super::loaded::Loaded) {}
}
mod menus {
    pub use super::world::prepare;
}
mod lists {
    use std::ffi::c_void;

    pub fn replacements() -> impl Iterator<Item = (usize, *const c_void)> {
        std::iter::empty()
    }
}

/// An object of the game.
type Address = usize;

/// Calls a function of the game at an address, as one with these types.
macro_rules! call {
    ($game:expr, $address:literal, fn($($type:ty),*) $(-> $result:ty)? $(, $argument:expr)* $(,)?) => {
        // SAFETY: the signature was compared with what the original's callers pass, and the objects are the game's own or
        // have what the function reads.
        unsafe { $game.function::<unsafe extern "win64" fn($($type),*) $(-> $result)?>($address)($($argument),*) }
    };
}
use call;

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// How many shops a test makes up: these, or twenty times as many if `F4_ALL_MERCHANTS` is set.
fn rounds(usual: u32) -> u32 {
    if std::env::var_os("F4_ALL_MERCHANTS").is_some() { usual * 20 } else { usual }
}

/// Writes into an object of the game.
fn write<T>(object: Address, offset: usize, value: T) {
    // SAFETY: the tests only write numbers and addresses into fields of this type.
    unsafe { ((object + offset) as *mut T).write_unaligned(value) };
}

fn read<T: Copy>(object: Address, offset: usize) -> T {
    // SAFETY: as for `write`.
    unsafe { f4_oracle::records::GameForm { address: object }.get(offset) }
}

/// An object full of zeros, which is never freed.
fn zeros(size: usize) -> Address {
    vec![0_u128; size.div_ceil(16)].leak().as_mut_ptr().expose_provenance()
}

/// What a merchant offers, as the port puts it together.
fn our_offer(shop: &mut Shop, restocking: &mut Restocking, day: u32) -> Offer {
    let forms = &shop.loaded.forms;
    let expected: Vec<_> = containers(&shop.vendor, shop.labels.as_ref(), |label| shop.linked(label));
    assert_eq!(expected, shop.containers.iter().map(|container| container.holder.id).collect::<Vec<_>>());

    // Who is filled again, and whether all of it.
    let is_due = restocking.is_due(shop.faction.id, day, &Refilling::default());
    let filled = expected.iter().filter(|_| is_due).map(|container| format!("fill {container} {}", !shop.respawns));
    let asked = surroundings(&shop.vendor).map(|around| {
        let middle = around.middle.map_or(world::MERCHANT, |middle| middle.id);
        format!("look around {middle} {}", around.radius)
    });
    assert_eq!(filled.chain(asked.clone()).collect::<Vec<_>>(), std::mem::take(&mut *locked(&TOLD)));

    let lies_in_shop = |thing: &world::Thing| {
        let owner = thing.owner;
        display(&thing.reference, owner, shop.faction, &shop.vendor, forms).is_some()
    };
    let lying = shop.things.iter().filter(|thing| asked.is_some() && lies_in_shop(thing));
    let lying = lying.map(|thing| thing.lying.clone()).collect();
    shop.ours(lying, |ours| ours.offer(forms))
}

/// Somebody trades with a merchant who has things at all of their places, several times.
#[test]
#[ignore = "needs the game's files"]
fn offers_and_deals_are_the_same() {
    let (mut offered, mut lying, mut bought, mut sold, mut refilled) = (0, 0, 0, 0, 0);
    with_world(|world| {
        for round in 0..rounds(150) {
            let random = &mut Random::new(round);
            let mut shop = world.shop(random);
            let mut restocking = Restocking::default();
            let mut day = random.below(100);
            for visit in 0..4 {
                let context = format!("round {round}, visit {visit}");
                locked(&TOLD).clear();
                world.set_day(day);
                let theirs = world.offer(&shop);
                refilled += u32::from(locked(&TOLD).iter().any(|told| told.starts_with("fill")));
                let ours = our_offer(&mut shop, &mut restocking, day);
                assert_eq!(list_here(ours.inventory()), list_there(theirs), "{context}");
                offered += ours.inventory().held().len();
                let is_lying = |stack: &Stack| {
                    shop.things.iter().any(|thing| Some(thing.reference.id()) == stack.particulars.lent_by)
                };
                lying += stacks(ours.inventory()).filter(|(_, _, stack)| is_lying(stack)).count();

                prices_are_the_same(world, &shop, &ours, theirs, random, &context);
                world.renew(&mut shop);
                bought += buy(world, &mut shop, &ours, theirs, random, &context);
                sold += sell(world, &mut shop, random, &context);
                pay(world, &mut shop, &ours, theirs, random, &context);
                day += random.below(2);
            }
        }
    });
    println!("{offered} kinds offered, {lying} stacks lying, {bought} bought, {sold} sold, {refilled} refilled");
    assert!([offered, lying, bought, sold].iter().all(|&count| count > 100) && refilled > 50);
}

fn stacks(inventory: &Inventory) -> impl Iterator<Item = (FormId, usize, &Stack)> {
    let held = inventory.held().iter();
    held.flat_map(|held| held.stacks().iter().enumerate().map(|(place, stack)| (held.object(), place, stack)))
}

/// Asks what each thing costs, in both directions of a deal and whoever has it.
fn prices_are_the_same(
    world: &world::World<'_>,
    shop: &Shop,
    offer: &Offer,
    theirs: Address,
    random: &mut Random,
    context: &str,
) {
    let charisma = random.below(25) as f32;
    ARMOR_FACTOR.store(charisma.to_bits(), Relaxed);
    world::PERKS.store(random.below(16), Relaxed);
    let prices = Prices {
        barter: &Barter::default(),
        condition: &Condition::default(),
        enchanted: &EnchantedValue::default(),
        charisma,
        magic_cost: &magic_cost,
        perks: &|deal, price| price * perk(deal),
    };
    world.trade_with(shop.merchant.theirs);
    let forms = &shop.loaded.forms;
    for deal in [Deal::Buy, Deal::Sell] {
        for (object, place, stack) in stacks(offer.inventory()) {
            let there = world.price(item_of(theirs, object).unwrap(), place, deal);
            let here = offer.price(object, place, deal, &prices, forms).unwrap();
            assert_eq!(here, there, "{context}: {deal:?} {object} of {:?}", stack.particulars.lent_by);
        }
        for (object, place, stack) in stacks(&shop.player.things.ours) {
            let there = world.price(item_of(shop.player.things.theirs, object).unwrap(), place, deal);
            let here = prices.of(object, &stack.particulars, deal, forms).unwrap();
            assert_eq!(here, there, "{context}: {deal:?} {object} of the player");
        }
    }
}

/// Some stacks of a kind, and how many of each. Only the last one is not taken whole.
fn some_of(stacks: &[Stack], random: &mut Random) -> Vec<(usize, u32)> {
    let mut chosen: Vec<_> = (0..stacks.len()).filter(|_| random.below(2) == 0).collect();
    chosen.reverse();
    let mut chosen: Vec<_> = chosen.into_iter().map(|place| (place, stacks[place].count)).collect();
    if let Some((_, count)) = chosen.last_mut() {
        *count = 1 + random.below(*count);
    }
    chosen
}

fn buy(
    world: &world::World<'_>,
    shop: &mut Shop,
    offer: &Offer,
    theirs: Address,
    random: &mut Random,
    context: &str,
) -> usize {
    let mut bought = 0;
    for held in offer.inventory().held() {
        let (object, chosen) = (held.object(), some_of(held.stacks(), random));
        // If the chest has the same kind, the game loses things: see `the_game_loses_what_is_not_in_the_chest`.
        let till = shop.till().holder.id;
        let has_same = shop.till().things.ours.count(object) > 0;
        let is_lost = |&(place, _): &(usize, u32)| held.stacks()[place].particulars.lent_by != Some(till);
        // And of those on the floor, it loses what one does not buy: see `the_game_loses_what_stays_on_the_floor`.
        let is_left = |&(place, count): &(usize, u32)| {
            let Stack { count: all, particulars, .. } = &held.stacks()[place];
            count < *all && shop.things.iter().any(|thing| Some(thing.reference.id()) == particulars.lent_by)
        };
        // If the player has a favorite of the kind, the game makes one of the merchant's too, as a test of inventories shows.
        let has_favorite = shop.player.things.ours.get(object).is_some_and(|held| held.favorite_key().is_some());
        if random.below(3) > 0
            || has_favorite
            || chosen.is_empty()
            || has_same && chosen.iter().any(is_lost)
            || chosen.iter().any(is_left)
        {
            continue;
        }
        locked(&world::EVENTS).clear();
        world.trade(shop, theirs, object, &chosen, Deal::Buy);
        let events = shop.deal(|ours, exchange| {
            ours.buy(offer, object, chosen.iter().copied(), exchange);
        });
        same_everywhere(shop, &events, &format!("{context}: bought {object} {chosen:?}"));
        bought += 1;
    }
    bought
}

fn sell(world: &world::World<'_>, shop: &mut Shop, random: &mut Random, context: &str) -> usize {
    let mut sold = 0;
    let kinds: Vec<_> = shop.player.things.ours.held().iter().map(|held| held.object()).collect();
    for object in kinds.into_iter().filter(|&object| object != CAPS) {
        let chosen = some_of(shop.player.things.ours.get(object).unwrap().stacks(), random);
        if random.below(4) > 0 || chosen.is_empty() {
            continue;
        }
        locked(&world::EVENTS).clear();
        world.trade(shop, shop.player.things.theirs, object, &chosen, Deal::Sell);
        let events = shop.deal(|ours, exchange| ours.sell(object, chosen.iter().copied(), exchange));
        same_everywhere(shop, &events, &format!("{context}: sold {object} {chosen:?}"));
        sold += 1;
    }
    sold
}

/// The player pays, invests, and gets caps.
fn pay(world: &world::World<'_>, shop: &mut Shop, offer: &Offer, theirs: Address, random: &mut Random, context: &str) {
    let caps = random.below(40);
    locked(&world::EVENTS).clear();
    world.pay(shop.player.theirs, shop.till().theirs, caps);
    let events = shop.deal(|ours, exchange| ours.pay(caps, exchange));
    same_everywhere(shop, &events, &format!("{context}: paid {caps}"));

    let caps = random.below(100);
    locked(&world::EVENTS).clear();
    world.pay(shop.player.theirs, shop.till().theirs, caps);
    world.invest(shop.till().theirs, caps);
    let mut invested = shop.invested;
    let events = shop.deal(|ours, exchange| ours.invest(caps, &mut invested, exchange));
    shop.invested = invested;
    same_everywhere(shop, &events, &format!("{context}: invested {caps}"));
    assert_eq!(world.invested(shop.till().theirs), invested);

    let Some(purse) = offer.inventory().get(CAPS) else { return };
    // Caps on the floor are lost in the game.
    let is_lying =
        |stack: &Stack| shop.things.iter().any(|thing| Some(thing.reference.id()) == stack.particulars.lent_by);
    if purse.stacks().iter().any(is_lying) {
        return;
    }
    let caps = random.below(200).min(purse.count());
    locked(&world::EVENTS).clear();
    world.receive(item_of(theirs, CAPS).unwrap(), caps);
    let counts: Vec<_> = purse.stacks().iter().map(|stack| stack.count).collect();
    let events = shop.deal(|ours, exchange| {
        let mut left = caps;
        for (place, count) in counts.into_iter().enumerate() {
            let now = left.min(count);
            assert_eq!(ours.receive(offer, place, now, exchange), None);
            left -= now;
        }
    });
    same_everywhere(shop, &events, &format!("{context}: got {caps}"));
}

/// Everybody has the same in both, and others heard of the same.
fn same_everywhere(shop: &Shop, events: &[Event], context: &str) {
    for somebody in [&shop.player, &shop.merchant].into_iter().chain(&shop.containers) {
        let Nobody { holder, things, .. } = somebody;
        assert_eq!(list_here(&things.ours), list_there(things.theirs), "{context}: {}", holder.id);
    }
    assert_eq!(events, *locked(&world::EVENTS), "{context}");
}
