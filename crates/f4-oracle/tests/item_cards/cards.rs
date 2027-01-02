//! The cards themselves.

use std::sync::atomic::Ordering::Relaxed;

use f4_core::random::Random;
use f4_forms::FormId;
use f4_gameplay::inventory::{Marks, Stack};
use f4_ui::{
    items::{
        KnownForms, Object,
        card::{Comparison, Numbers, Ratings, Writer, worn_like},
    },
    movie::{Movie, Value},
};

use super::{
    Address, call,
    player::{
        ARMOR_FACTOR, Both, HAS_LOADED_THINGS, IS_AT_POWER_ARMOR, IS_IN_POWER_ARMOR, Player, dress, some_particulars,
        with_player,
    },
    read,
    values::{Raw, Store, Tree},
    write,
};

/// A `BSScrapArray`.
#[repr(C)]
#[derive(Default)]
struct ScrapArray {
    heap: usize,
    items: usize,
    capacity: u64,
    size: u32,
}

/// What both have on a card, as text for a message.
fn rows(card: &Tree) -> Vec<&Tree> {
    let Tree::Object(members) = card else { panic!("a card is an object") };
    match members.get("ItemCardInfoList") {
        Some(Tree::List(rows)) => rows.iter().collect(),
        other => panic!("no rows: {other:?}"),
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn cards_say_the_same() {
    with_player(|loaded, game, player| {
        let forms = &loaded.forms;
        let known = KnownForms::find(forms);
        let random = &mut Random::new(5);
        let objects: Vec<FormId> = [
            forms.weapons.iter().map(|form| form.id).collect::<Vec<_>>(),
            forms.armor.iter().map(|form| form.id).collect(),
            forms.ingestibles.iter().map(|form| form.id).collect(),
            forms.ammo.iter().map(|form| form.id).collect(),
            forms.misc_items.iter().map(|form| form.id).collect(),
            forms.books.iter().map(|form| form.id).collect(),
            forms.keys.iter().map(|form| form.id).collect(),
            forms.holotapes.iter().map(|form| form.id).collect(),
        ]
        .concat();
        let mut compared = 0;
        let mut own = dress(player, random, loaded, game);
        for (number, &object) in objects.iter().enumerate() {
            if number % 16 == 0 {
                own = dress(player, random, loaded, game);
            }
            let is_likely = |random: &mut Random| random.below(3) == 0;
            IS_IN_POWER_ARMOR.store(is_likely(random), Relaxed);
            IS_AT_POWER_ARMOR.store(is_likely(random), Relaxed);
            HAS_LOADED_THINGS.store(is_likely(random), Relaxed);
            ARMOR_FACTOR.store([0.0_f32, 1.0, 1.35][random.below(3) as usize].to_bits(), Relaxed);
            write(player, 0xd80, usize::from(HAS_LOADED_THINGS.load(Relaxed)));
            let seed = number as u32 / 200;
            let (ratings, numbers): (Ratings, Numbers) = (game.settings(seed), game.settings(seed));
            let includes_worth_of_armor = is_likely(random);

            let mut container = Both::new(game);
            let marks = Marks::from_bits_retain(random.below(2) as u16);
            let particulars = some_particulars(object, random, forms);
            container.add(object, Stack { count: 1 + random.below(9), marks, particulars }, loaded, game);

            let menu = Raw::object();
            let item = container.item(0);
            let mut worn = ScrapArray::default();
            call!(game, 0x1_40af_1da0, fn(Address, &mut ScrapArray), loaded.address(object), &mut worn);
            call!(
                game,
                0x1_40ae_d830,
                fn(&Raw, Address, u32, &ScrapArray, bool),
                &menu,
                item,
                0,
                &worn,
                includes_worth_of_armor
            );

            let worn_items = worn.items;
            let (own_things, things) = (own.things(forms), container.things(forms));
            let judge = Player { forms, own: &own.ours };
            let writer =
                Writer { judge: &judge, forms, known: &known, ratings: &ratings, numbers: &numbers, at_most: "Max %s" };
            let same: Vec<_> = worn_like(things[0].object, &own_things).cloned().collect();
            assert_eq!(same.len(), worn.size as usize);
            let comparison =
                Comparison { worn: &same, includes_worth_of_armor, is_at_power_armor: IS_AT_POWER_ARMOR.load(Relaxed) };
            let card = writer.card(&things[0], comparison);
            let mut store = Store::new();
            let Value::Object(entry) = store.create_object(None) else { unreachable!() };
            card.show(&mut store, &entry);
            let (ours, theirs) = (store.object(entry.number()), menu.tree());
            if ours != theirs {
                let (ours, theirs) = (rows(&ours), rows(&theirs));
                for (ours, theirs) in ours.iter().zip(&theirs).filter(|(ours, theirs)| ours != theirs) {
                    println!("ours   {ours:?}\ntheirs {theirs:?}");
                }
                println!("{} rows here, {} there", ours.len(), theirs.len());
                let is_weapon = matches!(things[0].object, Object::Weapon(_));
                let thing = &things[0];
                let (item, parts) = (&thing.item, &thing.assembly);
                for (place, worn) in same.iter().enumerate() {
                    let their_item: Address = read(worn_items, place * 16);
                    let price = call!(
                        game,
                        0x1_401a_7550,
                        fn(Address, u32, bool) -> i32,
                        their_item,
                        read(worn_items, place * 16 + 8),
                        false
                    );
                    println!(
                        "worn {:?} {} {} {:?} {:?} {} there {price}",
                        [read::<u32>(worn_items, place * 16 + 8), read(their_item, 0x0)],
                        worn.object.id(),
                        worn.worn.bits(),
                        worn.item,
                        worn.assembly,
                        worn.price
                    );
                }
                panic!("{number} {object} (a weapon: {is_weapon}) {item:?} {parts:?} worn: {}", same.len());
            }
            compared += rows(&theirs).len();
        }
        game.settings::<Ratings>(0);
        game.settings::<Numbers>(0);
        println!("{} things, {compared} rows", objects.len());
    });
}
