use std::cell::Cell;

use f4_core::{formulas::trade::Deal, name::Name};
use f4_forms::{
    Any, FormId, Forms, Link,
    faction::Vendor,
    list::FormList,
    location::{Location, Place},
};
use f4_world::{ActorKey, Message, Reference, References, ownership::Who};

use super::{
    Lying, Offer, Prices, Shop, Taken,
    offer::{Display, containers, display, surroundings},
    opening::{Counter, open, open_by_command},
};
use crate::{
    factions::vendors::Selling,
    inventory::{
        Inventory, Marks, Particulars, Stack,
        made_up::{ARMOR, Always, CHEST, FACTION, JUNK, LOOT, forms},
        moving::{CAPS, Event, Exchange, Holder, HolderKind, PLAYER},
    },
    workbench::Stocked,
};

const MERCHANT: FormId = FormId(0x950);
const ON_THE_FLOOR: FormId = FormId(0x951);

fn living(id: FormId) -> Holder {
    Holder { id, base: FormId(0x960), kind: HolderKind::Living, owner: None, level: 1 }
}

fn stocked(things: &[(FormId, u32)], forms: &Forms) -> Inventory {
    let mut inventory = Inventory::default();
    for &(object, count) in things {
        inventory.add(object, Stack::new(count, Particulars::default()), forms);
    }
    inventory
}

fn on_the_floor(object: FormId, count: u32) -> Lying {
    let mut particulars = Particulars::default();
    particulars.ownership.owner =
        Some(f4_world::ownership::Owner { who: Who::Base(Link::<Any>::new(FACTION)), is_no_crime: false });
    Lying { reference: ON_THE_FLOOR, flags: 0, object, count, particulars }
}

/// The player with 100 caps, a merchant, their chest, and something on the floor.
struct Everybody {
    player: Inventory,
    merchant: Inventory,
    chest: Inventory,
    events: Vec<Event>,
}

impl Everybody {
    fn new(forms: &Forms) -> Self {
        Self {
            player: stocked(&[(CAPS, 100)], forms),
            merchant: stocked(&[(JUNK, 2), (CAPS, 10)], forms),
            chest: stocked(&[(JUNK, 3), (CAPS, 50)], forms),
            events: Vec::new(),
        }
    }

    fn trade<R>(&mut self, forms: &Forms, deal: impl FnOnce(&mut Shop<'_>, &Offer, &mut Exchange<'_>) -> R) -> R {
        let mut shop = Shop {
            player: Stocked { holder: living(PLAYER), inventory: &mut self.player },
            merchant: Stocked { holder: living(MERCHANT), inventory: &mut self.merchant },
            containers: vec![Stocked { holder: CHEST, inventory: &mut self.chest }],
            chest: Some(0),
            lying: vec![on_the_floor(LOOT, 4)],
        };
        let offer = shop.offer(forms);
        let supply = &mut Always { drawn: Vec::new() };
        deal(&mut shop, &offer, &mut Exchange { forms, supply, events: &mut self.events })
    }

    fn counts(&self, object: FormId) -> [u32; 3] {
        [&self.player, &self.merchant, &self.chest].map(|inventory| inventory.count(object))
    }
}

#[test]
fn an_offer_says_where_things_are() {
    let forms = forms();
    let mut everybody = Everybody::new(&forms);
    let worn = Stack { marks: Marks::FIRST_SLOT, ..Stack::new(1, Particulars::default()) };
    everybody.merchant.add(ARMOR, worn, &forms);
    everybody.trade(&forms, |_, offer, _| {
        let where_is = |object| {
            let stacks = offer.inventory().get(object).map_or(&[][..], |held| held.stacks()).iter();
            stacks.map(|stack| (stack.count, stack.particulars.lent_by.unwrap())).collect::<Vec<_>>()
        };
        assert_eq!(where_is(JUNK), [(2, MERCHANT), (3, CHEST.id)]);
        assert_eq!(where_is(LOOT), [(4, ON_THE_FLOOR)]);
        assert_eq!(where_is(ARMOR), []);
        let lying = &offer.stack(LOOT, 0).unwrap().particulars;
        assert_eq!(lying.ownership.owner, None);
    });
}

/// In the original, one more piece of junk would be gone from the chest.
#[test]
fn only_what_is_bought_goes() {
    let forms = forms();
    let mut everybody = Everybody::new(&forms);
    everybody.trade(&forms, |shop, offer, exchange| assert!(shop.buy(offer, JUNK, [(0, 1)], exchange).is_empty()));
    assert_eq!(everybody.counts(JUNK), [1, 1, 3]);
    everybody.trade(&forms, |shop, offer, exchange| shop.buy(offer, JUNK, [(0, 1), (1, 3)], exchange));
    assert_eq!(everybody.counts(JUNK), [5, 0, 0]);
}

/// In the original, the other three would be gone.
#[test]
fn what_is_not_bought_stays_on_the_floor() {
    let forms = forms();
    let mut everybody = Everybody::new(&forms);
    let taken = everybody.trade(&forms, |shop, offer, exchange| shop.buy(offer, LOOT, [(0, 1)], exchange));
    assert_eq!(taken, [Taken { reference: ON_THE_FLOOR, left: 3 }]);
    let bought = &everybody.player.get(LOOT).unwrap().stacks()[0];
    assert_eq!((bought.count, bought.particulars.ownership.owner), (1, None));
    assert_eq!(everybody.counts(LOOT), [1, 0, 0]);
}

/// In the original, they count as paid and do not come.
#[test]
fn caps_on_the_floor_pay_as_well() {
    let forms = forms();
    let mut everybody = Everybody::new(&forms);
    let taken = everybody.trade(&forms, |shop, _, exchange| {
        shop.lying = vec![on_the_floor(CAPS, 9)];
        // Behind those of the merchant and of the chest.
        let offer = shop.offer(&forms);
        shop.receive(&offer, 2, 9, exchange)
    });
    assert_eq!(taken, Some(Taken { reference: ON_THE_FLOOR, left: 0 }));
    assert_eq!(everybody.counts(CAPS), [109, 10, 50]);
}

#[test]
fn sold_things_and_caps_go_into_the_chest() {
    let forms = forms();
    let mut everybody = Everybody::new(&forms);
    let mut invested = 5;
    everybody.player.add(ARMOR, Stack::new(3, Particulars::default()), &forms);
    everybody.trade(&forms, |shop, offer, exchange| {
        shop.sell(ARMOR, [(0, 2)], exchange);
        shop.pay(30, exchange);
        shop.invest(20, &mut invested, exchange);
        // Those that the merchant carries.
        assert_eq!(shop.receive(offer, 0, 7, exchange), None);
    });
    assert_eq!(everybody.counts(ARMOR), [1, 0, 2]);
    assert_eq!(everybody.counts(CAPS), [57, 3, 100]);
    assert_eq!(invested, 25);
}

/// The original takes three of the first stack then, and none of the second.
#[test]
fn as_many_of_each_stack_are_sold_as_one_wants() {
    let forms = forms();
    let mut everybody = Everybody::new(&forms);
    for (health, count) in [(0.25, 4), (0.5, 3), (0.75, 2)] {
        let mut particulars = Particulars::default();
        particulars.item.set_health(health);
        everybody.player.add(ARMOR, Stack::new(count, particulars), &forms);
    }
    everybody.trade(&forms, |shop, _, exchange| shop.sell(ARMOR, [(0, 1), (1, 2), (2, 2)], exchange));
    let left = everybody.player.get(ARMOR).unwrap().stacks().iter();
    let left: Vec<_> = left.map(|stack| (stack.count, stack.particulars.item.health().unwrap())).collect();
    assert_eq!(left, [(3, 0.25), (1, 0.5)]);
}

#[test]
fn without_a_chest_the_merchant_takes_all() {
    let forms = forms();
    let mut everybody = Everybody::new(&forms);
    everybody.trade(&forms, |shop, _, exchange| {
        shop.chest = None;
        shop.pay(40, exchange);
    });
    assert_eq!(everybody.counts(CAPS), [60, 50, 50]);
}

#[test]
fn a_container_is_only_offered_once() {
    let [first, second] = [0x801, 0x802].map(|label| Some(Link::new(FormId(label))));
    let list = FormList { forms: vec![first, None, second], ..FormList::default() };
    let linked = |label: Link<_>| Some(if label.id == FormId(0x801) { CHEST.id } else { FormId(0x999) });
    let mut vendor = Vendor { container: Some(Link::new(CHEST.id)), ..Vendor::default() };
    assert_eq!(containers(&vendor, Some(&list), linked), [CHEST.id, FormId(0x999)]);
    assert_eq!(containers(&vendor, None, linked), [CHEST.id]);
    vendor.container = None;
    assert_eq!(containers(&vendor, Some(&list), |_| None), []);
}

#[test]
fn only_things_of_the_faction_are_for_sale() {
    let forms = forms();
    let faction = Link::new(FACTION);
    let vendor = Vendor { container: Some(Link::new(CHEST.id)), ..Vendor::default() };
    let thing = |id, flags| {
        let mut thing = Reference::object(id);
        (thing.base, thing.flags) = (Some(Link::new(JUNK)), flags);
        thing
    };
    let shown = |thing: &Reference, owner| display(thing, owner, faction, &vendor, &forms);
    assert_eq!(shown(&thing(ON_THE_FLOOR, 0), Some(FACTION)), Some(Display::Lying));
    assert_eq!(shown(&thing(ON_THE_FLOOR, 0), None), None);
    assert_eq!(shown(&thing(ON_THE_FLOOR, 0), Some(MERCHANT)), None);
    assert_eq!(shown(&thing(CHEST.id, 0), Some(FACTION)), None);
    for flag in [5, 11, 14] {
        assert_eq!(shown(&thing(ON_THE_FLOOR, 1 << flag), Some(FACTION)), None);
    }
    let mut nothing = thing(ON_THE_FLOOR, 0);
    nothing.base = Some(Link::new(FACTION));
    assert_eq!(shown(&nothing, Some(FACTION)), None);
}

#[test]
fn a_shop_is_a_cell_or_around_something() {
    let around = |place| {
        let location = Location { place, radius: 1, collection_index: 0 };
        let found = surroundings(&Vendor { radius: 300, location: Some(location), ..Vendor::default() });
        found.map(|found| (found.middle.map(|middle| middle.id), found.radius))
    };
    let somewhere = Some(Link::new(ON_THE_FLOOR));
    assert_eq!(around(Place::Reference(somewhere)), Some((Some(ON_THE_FLOOR), 300.0)));
    assert_eq!(around(Place::Cell(somewhere)), Some((None, 10_000.0)));
    assert_eq!(around(Place::Itself), None);
}

#[test]
fn perks_change_prices() {
    let forms = forms();
    let particulars = Particulars::default();
    let price = |deal, perk: f32| {
        let prices = Prices {
            barter: &Default::default(),
            condition: &Default::default(),
            enchanted: &Default::default(),
            charisma: 0.0,
            magic_cost: &|_| 0.0,
            perks: &|_, price| price * perk,
        };
        prices.of(JUNK, &particulars, deal, &forms)
    };
    // Junk costs 5 caps. Without charisma, one pays 2.5 times as much, or gets the 2.5th part.
    assert_eq!([Deal::Buy, Deal::Sell].map(|deal| price(deal, 1.0)), [Some(13), Some(2)]);
    assert_eq!([Deal::Buy, Deal::Sell].map(|deal| price(deal, 2.0)), [Some(25), Some(4)]);
}

/// Somebody, and an intercom through which they talk.
#[derive(Default)]
struct Street {
    somebody: ActorKey,
    is_trading: bool,
    done: Vec<String>,
}

const INTERCOM: FormId = FormId(0x970);

impl Counter for Street {
    fn actor(&self, who: FormId) -> Option<ActorKey> {
        (who == MERCHANT).then_some(self.somebody)
    }

    fn voice_of(&self, thing: FormId) -> Option<ActorKey> {
        (thing == INTERCOM).then_some(self.somebody)
    }

    fn is_open(&self, menu: &Name) -> bool {
        self.is_trading && *menu == Name::new("BarterMenu")
    }

    fn stop_talking(&mut self, _: ActorKey) {
        self.done.push("stop".to_owned());
    }

    fn send(&mut self, message: Message) {
        self.done.push(format!("{:?} {}", message.kind, message.menu));
    }
}

#[test]
fn one_trades_with_a_single_person() {
    let mut references = References::default();
    let key = references.add(Reference::actor(MERCHANT)).unwrap();
    let mut street = Street { somebody: references.actor(key).unwrap(), ..Street::default() };
    open(&mut street, references.actor(key).unwrap());
    assert_eq!(street.done, ["stop", "Show BarterMenu"]);
    street.done.clear();
    for nobody in [None, Some(PLAYER), Some(CHEST.id)] {
        open_by_command(&mut street, nobody);
    }
    assert!(street.done.is_empty());
    open_by_command(&mut street, Some(INTERCOM));
    assert_eq!(street.done.len(), 2);
    street.is_trading = true;
    open_by_command(&mut street, Some(MERCHANT));
    assert_eq!(street.done.len(), 2);
}

#[test]
fn nobody_looks_for_another_faction_at_once() {
    let forms = forms();
    let is_working = Cell::new(false);
    let mut selling = Selling::default();
    let mut ask = |now| selling.update(now, &[Link::new(FACTION)], &forms, |_| is_working.get()).is_some();
    assert!(!ask(5.0));
    is_working.set(true);
    assert_eq!([24.5, 25.0].map(&mut ask), [false, true]);
    is_working.set(false);
    assert_eq!([44.5, 45.0].map(&mut ask), [true, false]);
}
