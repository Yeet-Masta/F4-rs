//! What is done at workbenches, with made-up things whose numbers are easy to check.

use f4_core::formulas::items::Scrapping;
use f4_forms::{
    FormId, Forms, Link,
    instance::{Assembly, Attached},
};
use f4_world::item::NameSource;

use super::{Chosen, Rules, Stocked, Workbench, changing::PartChange};
use crate::{
    crafting::{
        Catalog,
        made_up::{
            AXE, GRIP, HAMMER, Hammers, LONG_GRIP, LOOSE_LONG_GRIP, LOOSE_SHORT_GRIP, SHORT_GRIP, SOUP, SOUPS,
            STEEL_SCRAP, STOVE, SWORD, WOOD, WOOD_SCRAP, catalog, forms, inventory,
        },
        parts::{Offers, PlayerParts, Subject},
        recipes::Menu,
    },
    inventory::{
        Inventory, Marks, Particulars, Stack, Wearing,
        moving::{Exchange, Holder, HolderKind, PLAYER},
        stack::UniqueNumber,
    },
};

const FIRST_AXE: Chosen = Chosen { object: AXE, stack: 0 };

fn with_parts(parts: &[(FormId, u8)]) -> Particulars {
    let part = |&(part, rank)| Attached { part: Link::new(part), index: 0, rank, is_disabled: false };
    let assembly = Assembly { template: None, parts: parts.iter().map(part).collect() };
    Particulars { assembly: Some(assembly), ..Particulars::default() }
}

/// The player and a chest beside them, whose things can be used too. What is left over goes into the chest.
struct Room<'a> {
    catalog: Catalog<'a>,
    player: Inventory,
    chest: Inventory,
}

impl<'a> Room<'a> {
    fn new(player: &[(FormId, u32)], chest: &[(FormId, u32)], forms: &'a Forms) -> Self {
        Self { catalog: catalog(forms), player: inventory(player, forms), chest: inventory(chest, forms) }
    }

    fn with<R>(&mut self, action: impl FnOnce(&mut Workbench<'_>, &Rules<'_>, &mut Exchange<'_>) -> R) -> R {
        let holder = |id, kind| Holder { id, base: id, kind, owner: None, level: 1 };
        let Self { catalog, player, chest } = self;
        let mut workbench = Workbench {
            player: Stocked { holder: holder(PLAYER, HolderKind::Living), inventory: player },
            containers: vec![Stocked { holder: holder(FormId(0x900), HolderKind::Container), inventory: chest }],
            uses_own_things: true,
            rest_goes_to: Some(0),
        };
        let (parts, scrapping) = (PlayerParts::default(), Scrapping::default());
        let rules = Rules { catalog, parts, scrapping, magic_cost: &|_| 0.0 };
        let mut events = Vec::new();
        let exchange = &mut Exchange { forms: catalog.forms, supply: &mut Hammers, events: &mut events };
        action(&mut workbench, &rules, exchange)
    }

    /// Puts a part on the axe, by its number.
    fn build(&mut self, chosen: Chosen, part: FormId) -> Option<super::Built> {
        self.with(|workbench, rules, exchange| {
            let mut bench = workbench.look(rules.catalog);
            let particulars = &workbench.player.inventory.get(AXE)?.stacks()[chosen.stack].particulars;
            let subject = Subject::new(AXE, particulars, rules.catalog)?;
            let Offers { parts, none: _ } =
                subject.offers(Link::new(GRIP), bench.stock(), &rules.parts, &|_| true, &mut Hammers, rules.catalog);
            let offer = parts.iter().rfind(|offer| offer.part.id == part)?;
            workbench.build(chosen, offer, &mut bench, rules, exchange)
        })
    }
}

fn parts(stack: &Stack) -> Vec<FormId> {
    let parts = stack.particulars.assembly.iter().flat_map(|assembly| &assembly.parts);
    parts.map(|attached| attached.part.id).collect()
}

fn counts(inventory: &Inventory) -> Vec<(FormId, u32)> {
    inventory.held().iter().map(|held| (held.object(), held.count())).collect()
}

#[test]
fn a_part_takes_what_its_recipe_says() {
    let forms = forms();
    let mut room = Room::new(&[(AXE, 2), (HAMMER, 1)], &[(HAMMER, 2)], &forms);
    // Four steel and a wood are in two hammers, which leave a wood.
    let built = room.build(FIRST_AXE, LONG_GRIP).unwrap();
    // No component has a price here.
    assert_eq!((built.worth, built.is_worn), (Some(0), false));
    assert_eq!(counts(&room.chest), [(WOOD_SCRAP, 1)]);
    assert_eq!(counts(&room.player), [(AXE, 2), (HAMMER, 1)]);
    let stacks: Vec<_> =
        room.player.get(AXE).unwrap().stacks().iter().map(|stack| (stack.count, parts(stack))).collect();
    assert_eq!(stacks, [(1, vec![]), (1, vec![LONG_GRIP])]);

    // Now there is not enough.
    let before = room.player.clone();
    assert_eq!(room.build(FIRST_AXE, LONG_GRIP), None);
    assert_eq!(room.player, before);
}

#[test]
fn a_loose_part_is_used_first() {
    let forms = forms();
    let mut room = Room::new(&[(HAMMER, 9)], &[(LOOSE_SHORT_GRIP, 1)], &forms);
    room.player.add(AXE, Stack::new(1, with_parts(&[(LONG_GRIP, 2)])), &forms);
    let particulars = Particulars { part_rank: Some(1), ..Particulars::default() };
    room.chest = Inventory::default();
    room.chest.add(LOOSE_SHORT_GRIP, Stack::new(1, particulars), &forms);

    let built = room.build(FIRST_AXE, SHORT_GRIP).unwrap();
    assert_eq!(built.worth, None);
    assert!(room.chest.is_empty());
    assert_eq!(counts(&room.player), [(HAMMER, 9), (AXE, 1), (LOOSE_LONG_GRIP, 1)]);
    // What comes off is as good as it was.
    assert_eq!(room.player.get(LOOSE_LONG_GRIP).unwrap().stacks()[0].particulars.part_rank, Some(2));
}

#[test]
fn what_is_on_already_is_not_made_again() {
    let forms = forms();
    let mut room = Room::new(&[(HAMMER, 9)], &[], &forms);
    room.player.add(AXE, Stack::new(1, with_parts(&[(LONG_GRIP, 1)])), &forms);
    let before = room.player.clone();
    assert_eq!(room.build(FIRST_AXE, LONG_GRIP), None);
    assert_eq!(room.player, before);
}

#[test]
fn only_the_changed_one_stays_worn_and_a_favorite() {
    let forms = forms();
    let mut room = Room::new(&[(AXE, 3), (HAMMER, 9)], &[], &forms);
    let wearing = Wearing { like: None, slot: Marks::FIRST_SLOT, is_fixed: true, is_forced: false };
    room.player.put_on(AXE, 3, wearing, &forms);
    room.player.set_favorite(AXE, None, Some(4), &forms);
    assert!(room.build(FIRST_AXE, LONG_GRIP).unwrap().is_worn);
    let [changed, others] = room.player.get(AXE).unwrap().stacks() else { panic!("{:?}", room.player) };
    assert_eq!((changed.count, parts(changed)), (1, vec![LONG_GRIP]));
    assert_eq!(changed.marks, Marks::FIRST_SLOT | Marks::IS_FIXED);
    assert_eq!(changed.particulars.item.favorite_key, Some(4));
    assert_eq!((others.count, others.marks, others.is_favorite()), (2, Marks::empty(), false));
}

#[test]
fn soup_takes_wood() {
    let forms = forms();
    let mut room = Room::new(&[(HAMMER, 2)], &[(WOOD_SCRAP, 1)], &forms);
    let cook = |room: &mut Room<'_>| {
        room.with(|workbench, rules, exchange| {
            let menu = Menu::of(&[Link::new(STOVE)], &|_| true, rules.catalog.forms);
            let offers = menu.offers(Link::new(SOUPS), &mut Hammers, rules.catalog);
            let soup = offers.iter().find(|offer| offer.product == SOUP).unwrap();
            assert_eq!(soup.ingredients, [(Link::new(WOOD), 2)]);
            workbench.cook(soup, &mut workbench.look(rules.catalog), rules, exchange)
        })
    };
    assert!(cook(&mut room).is_some());
    // The recipe says nothing about how many, so there are none, but the wood is gone. The steel of the hammer is left.
    assert_eq!(counts(&room.chest), [(STEEL_SCRAP, 2)]);
    assert_eq!(room.player.count(HAMMER), 1);
    assert!(cook(&mut room).is_none());
}

#[test]
fn repairs_take_what_a_new_one_does() {
    let forms = forms();
    let mut room = Room::new(&[(HAMMER, 2)], &[], &forms);
    let first = Chosen { object: SWORD, stack: 0 };
    room.player.add(SWORD, Stack::new(1, Particulars::default()), &forms);
    let repair = |room: &mut Room<'_>, chosen| {
        room.with(|workbench, rules, exchange| {
            workbench.repair(chosen, &mut workbench.look(rules.catalog), rules, exchange).map(|built| built.is_worn)
        })
    };
    assert_eq!(repair(&mut room, first), None);

    room.player = inventory(&[(HAMMER, 2)], &forms);
    let mut damaged = Particulars::default();
    damaged.item.set_health(0.25);
    room.player.add(SWORD, Stack::new(2, damaged), &forms);
    let wearing = Wearing { like: None, slot: Marks::FIRST_SLOT, is_fixed: false, is_forced: false };
    room.player.put_on(SWORD, 1, wearing, &forms);
    assert_eq!(repair(&mut room, first), Some(true));
    let stacks = room.player.get(SWORD).unwrap().stacks();
    let stacks: Vec<_> = stacks.iter().map(|stack| (stack.is_worn(), stack.particulars.item.health())).collect();
    assert_eq!(stacks, [(true, None), (false, Some(0.25))]);
    // Three steel are in two hammers, which leave the rest.
    assert_eq!(room.player.count(HAMMER), 0);
    assert_eq!(counts(&room.chest), [(STEEL_SCRAP, 1), (WOOD_SCRAP, 2)]);

    // The other one is damaged too, but there is not enough any more.
    assert_eq!(repair(&mut room, Chosen { stack: 1, ..first }), None);
}

#[test]
fn one_axe_is_taken_apart() {
    let forms = forms();
    let mut room = Room::new(&[], &[], &forms);
    room.player.add(AXE, Stack::new(2, with_parts(&[(LONG_GRIP, 1)])), &forms);
    let gains = room.with(|workbench, rules, exchange| {
        let bench = &mut workbench.look(rules.catalog);
        workbench.take_apart(FIRST_AXE, bench, &|part| part, rules, exchange)
    });
    // Half of the 6 steel of the axe and the 4 of the grip. Half of a wood is none.
    assert_eq!(gains, Some(vec![(STEEL_SCRAP, 5)]));
    assert_eq!(counts(&room.player), [(AXE, 1), (STEEL_SCRAP, 5)]);
}

#[test]
fn scripts_change_one_of_a_stack() {
    let forms = forms();
    let mut things = Inventory::default();
    things.add(AXE, Stack::new(2, with_parts(&[(LONG_GRIP, 1)])), &forms);
    let unique = Some(UniqueNumber { number: 7, container: PLAYER });
    things.add(AXE, Stack::new(1, Particulars { unique, ..with_parts(&[(SHORT_GRIP, 1)]) }), &forms);
    let (object, stack) = things.find_unique(7).unwrap();
    assert_eq!((object, stack, things.find_unique(8)), (AXE, 1, None));

    let mut change = |stack, change| things.change_parts(AXE, stack, change, &forms).unwrap().is_done;
    assert!(!change(0, PartChange::Detach(Link::new(SHORT_GRIP))));
    assert!(change(0, PartChange::Detach(Link::new(LONG_GRIP))));
    // With its last part, all that says something about parts is gone. Then whatever comes off is off.
    assert!(change(1, PartChange::Detach(Link::new(LONG_GRIP))));
    assert!(change(1, PartChange::Attach(Some(Link::new(SHORT_GRIP)), 0)));
    let stacks: Vec<_> = things.get(AXE).unwrap().stacks().iter().map(|stack| (stack.count, parts(stack))).collect();
    assert_eq!(stacks, [(1, vec![LONG_GRIP]), (1, vec![SHORT_GRIP]), (1, vec![SHORT_GRIP])]);
}

#[test]
fn the_player_names_one_axe() {
    let forms = forms();
    let mut room = Room::new(&[(AXE, 2)], &[], &forms);
    room.player.rename(FIRST_AXE, "Bess", &room.catalog);
    let names = room.player.get(AXE).unwrap().stacks().iter().map(|stack| stack.particulars.item.name.clone());
    let names: Vec<_> = names.map(|name| name.map(|name| name.source)).collect();
    assert_eq!(names, [None, Some(NameSource::Written("Bess".to_owned()))]);
}
