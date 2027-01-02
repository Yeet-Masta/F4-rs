use std::cmp::Ordering;

use f4_forms::FormId;
use f4_world::item::Item;

use super::{Basket, Deed, Investment, Question, Way};
use crate::{
    items::{
        Object, Thing,
        list::Entry,
        testing::{junk, thing},
    },
    menus::container::Side,
};

const CUP: FormId = FormId(2);
const CAP: FormId = FormId(0xf);

/// Puts up to `amount` of 3 cups for 5 caps and 4 cups for 7 caps in, or takes them out.
fn change(basket: &mut Basket, way: Way, owner: Side, amount: u32) -> bool {
    let (item, cup) = (Item::default(), junk(CUP.0, "Cup", &[]));
    let cups = |stack, count, price| Thing { price, ..thing(Object::Misc(&cup), stack, count, &item) };
    let things = [cups(0, 3, 5), cups(1, 4, 7)];
    let entry = Entry { object: CUP, stacks: vec![0, 1] };
    basket.change(way, (owner, &entry), amount, &things, |_, _| true, |_, _| Ordering::Equal)
}

/// What a deal does with a merchant who has two stacks of caps.
fn deeds(basket: Basket, purses: [u32; 2]) -> Vec<Deed> {
    let (item, cap) = (Item::default(), junk(CAP.0, "Cap", &[]));
    let caps = |stack: u16| thing(Object::Misc(&cap), stack, purses[usize::from(stack)], &item);
    basket.deeds(&[caps(0), caps(1)])
}

#[test]
fn what_is_bought_costs_the_price_of_its_stack() {
    let mut basket = Basket::default();
    assert!(change(&mut basket, Way::In, Side::Container, 5));
    assert_eq!(basket.owed(), 3 * 5 + 2 * 7);
    assert_eq!(basket.entries(Side::Container), [Entry { object: CUP, stacks: vec![0, 1] }]);
    assert!(basket.has(Side::Container, CUP) && !basket.has(Side::Player, CUP));
    // The first stack goes back first.
    assert!(change(&mut basket, Way::Out, Side::Container, 4));
    assert_eq!(basket.owed(), 7);
    assert_eq!(basket.chosen()[0].stacks, [(1, 1)]);
    assert!(change(&mut basket, Way::Out, Side::Container, 99));
    assert!(basket.is_empty() && basket.entries(Side::Container).is_empty());
}

#[test]
fn nobody_sells_more_than_they_have() {
    let mut basket = Basket::default();
    change(&mut basket, Way::In, Side::Player, 99);
    change(&mut basket, Way::In, Side::Player, 99);
    assert_eq!(basket.owed(), -(3 * 5 + 4 * 7));
    assert_eq!(basket.count(Side::Player, &Entry { object: CUP, stacks: vec![1] }), 4);
}

#[test]
fn a_merchant_pays_what_they_have() {
    let sold = || {
        let mut basket = Basket::default();
        change(&mut basket, Way::In, Side::Player, 7);
        basket
    };
    let sell = Deed::Sell { object: CUP, stacks: vec![(0, 3), (1, 4)] };
    let receive = |stack, caps| Deed::Receive { stack, caps };
    assert_eq!(deeds(sold(), [40, 99]), [sell.clone(), receive(0, 40), receive(1, 3)]);
    assert_eq!(deeds(sold(), [0, 20]), [sell, receive(1, 20)], "the rest is a present");
}

#[test]
fn a_player_who_buys_pays() {
    let mut basket = Basket::default();
    change(&mut basket, Way::In, Side::Container, 1);
    assert_eq!(deeds(basket, [9, 9]), [Deed::Buy { object: CUP, stacks: vec![(0, 1)] }, Deed::Pay(5)]);
}

#[test]
fn an_even_deal_needs_no_caps() {
    let mut basket = Basket::default();
    change(&mut basket, Way::In, Side::Container, 1);
    change(&mut basket, Way::In, Side::Player, 1);
    let cup = || vec![(0, 1)];
    let both = [Deed::Buy { object: CUP, stacks: cup() }, Deed::Sell { object: CUP, stacks: cup() }];
    assert_eq!(deeds(basket, [9, 9]), both);
}

#[test]
fn a_merchant_can_give_their_last_cap() {
    let mut basket = Basket::default();
    change(&mut basket, Way::In, Side::Player, 1);
    assert_eq!([4, 5, 6].map(|caps| basket.can_be_paid(caps)), [false, true, true]);
}

/// The original still takes the caps for things that it forgets when the player invests.
#[test]
fn what_is_given_up_costs_nothing() {
    let mut basket = Basket::default();
    change(&mut basket, Way::In, Side::Container, 7);
    change(&mut basket, Way::In, Side::Player, 1);
    assert!(basket.give_up(Side::Container));
    assert_eq!(basket.owed(), -5);
    assert!(!basket.give_up(Side::Container));
}

#[test]
fn a_shop_gets_all_that_is_missing_or_nothing() {
    let started = Investment { most: 500.0, done: 100 };
    assert_eq!([399, 400, 9999].map(|caps| started.possible(caps)), [0, 400, 400]);
    assert_eq!(Investment { done: 500, ..started }.possible(9999), 0);
    assert_eq!(Question::Invest(400).text("Invest %u caps?"), "Invest 400 caps?");
}
