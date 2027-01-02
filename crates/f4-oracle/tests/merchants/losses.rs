//! Where the original loses things, the port does not. Each test shows both.

use f4_core::{formulas::trade::Deal, random::Random};
use f4_forms::{FormId, Link};
use f4_gameplay::inventory::{Inventory, Particulars, Stack, trade::Offer};

use super::{
    Address, read,
    world::{Shop, World, list_there, with_world},
};

/// The same junk for everybody, and another kind.
const KINDS: [usize; 2] = [40, 41];

/// A merchant with a chest and nothing else around, where everybody has only these things: the player, the merchant and
/// the chest.
fn shop_with(world: &World<'_>, things: [&[(FormId, u32)]; 3]) -> Shop {
    let mut shop = (0..)
        .map(|seed| world.shop(&mut Random::new(seed)))
        .find(|shop| shop.containers.len() == 1 && shop.vendor.container.is_some() && shop.things.is_empty())
        .unwrap();
    let everybody = [&mut shop.player, &mut shop.merchant, &mut shop.containers[0]];
    for (somebody, things) in everybody.into_iter().zip(things) {
        somebody.things.ours = Inventory::default();
        for &(object, count) in things {
            somebody.things.ours.add(object, Stack::new(count, Particulars::default()), &shop.loaded.forms);
        }
    }
    world.renew(&mut shop);
    shop
}

fn junk(world: &World<'_>) -> [FormId; 2] {
    KINDS.map(|place| world.loaded.forms.misc_items.iter().nth(place).unwrap().id)
}

/// How many of a kind a list of the game has.
fn count_there(list: Address, object: FormId) -> u32 {
    let listed = list_there(list);
    listed.iter().filter(|(kind, _)| *kind == object).flat_map(|(_, stacks)| stacks).map(|(count, ..)| count).sum()
}

fn offer(shop: &mut Shop) -> Offer {
    let forms = &shop.loaded.forms;
    shop.ours(Vec::new(), |ours| ours.offer(forms))
}

#[test]
#[ignore = "needs the game's files"]
fn the_game_loses_what_is_not_in_the_chest() {
    with_world(|world| {
        let [object, _] = junk(world);
        let mut shop = shop_with(world, [&[], &[(object, 2)], &[(object, 3)]]);
        let (theirs, ours) = (world.offer(&shop), offer(&mut shop));
        // One of those that the merchant carries.
        world.trade(&shop, theirs, object, &[(0, 1)], Deal::Buy);
        shop.deal(|shop, exchange| drop(shop.buy(&ours, object, [(0, 1)], exchange)));
        let everybody = [&shop.player, &shop.merchant, &shop.containers[0]];
        assert_eq!(everybody.map(|somebody| count_there(somebody.things.theirs, object)), [1, 1, 2]);
        assert_eq!(everybody.map(|somebody| somebody.things.ours.count(object)), [1, 1, 3]);
    });
}

#[test]
#[ignore = "needs the game's files"]
fn the_game_forgets_who_has_what() {
    with_world(|world| {
        let [object, _] = junk(world);
        // The player buys something from one merchant, and sells it to another one.
        let first = shop_with(world, [&[], &[(object, 1)], &[]]);
        world.trade(&first, world.offer(&first), object, &[(0, 1)], Deal::Buy);
        let mut second = shop_with(world, [&[(object, 1)], &[], &[]]);
        let bought: Address = read(first.player.theirs, 0xf8);
        world.set_player(&second, bought);
        world.trade(&second, bought, object, &[(0, 1)], Deal::Sell);
        second.deal(|shop, exchange| shop.sell(object, [(0, 1)], exchange));
        assert_eq!(count_there(bought, object), 0);
        assert_eq!(count_there(second.containers[0].things.theirs, object), 1);

        // The game still believes that the first one has it. So whoever buys it back gets nothing, and it is gone.
        let (theirs, ours) = (world.offer(&second), offer(&mut second));
        world.trade(&second, theirs, object, &[(0, 1)], Deal::Buy);
        second.deal(|shop, exchange| drop(shop.buy(&ours, object, [(0, 1)], exchange)));
        assert_eq!(count_there(bought, object), 0);
        assert_eq!(count_there(second.containers[0].things.theirs, object), 0);
        assert_eq!(second.player.things.ours.count(object), 1);
    });
}

#[test]
#[ignore = "needs the game's files"]
fn a_container_in_the_shop_hides_all_else_in_the_game() {
    with_world(|world| {
        let [object, other] = junk(world);
        let mut shop = shop_with(world, [&[], &[(object, 2)], &[(object, 3)]]);
        let stand = world.container_in_shop(&mut shop, &[(other, 4)]);
        let theirs = list_there(world.offer(&shop));
        assert_eq!(theirs, [(other, vec![(4, 0, vec![])])]);

        let forms = &shop.loaded.forms;
        let ours = shop.ours(Vec::new(), |ours| ours.offer(forms));
        let lent = |object, place| {
            let stack = ours.stack(object, place).unwrap();
            (stack.count, stack.particulars.lent_by)
        };
        assert_eq!([lent(object, 0).0, lent(object, 1).0], [2, 3]);
        assert_eq!(lent(other, 0), (4, Some(stand)));
    });
}

#[test]
#[ignore = "needs the game's files"]
fn the_game_offers_a_container_twice() {
    with_world(|world| {
        let [object, _] = junk(world);
        let shop = shop_with(world, [&[], &[], &[(object, 3)]]);
        world.link(&shop.containers[0]);
        let theirs = world.offer(&shop);
        assert_eq!(count_there(theirs, object), 6);
        let linked = |_: Link<_>| Some(shop.containers[0].holder.id);
        let labels = f4_forms::list::FormList { forms: vec![Some(Link::new(FormId(1)))], ..Default::default() };
        let ours = f4_gameplay::inventory::trade::offer::containers(&shop.vendor, Some(&labels), linked);
        assert_eq!(ours, [shop.containers[0].holder.id]);
    });
}
