//! What plugins can ask about all that the player wears, and about the best things in a list.

use std::{collections::BTreeMap, sync::atomic::Ordering::Relaxed};

use f4_core::random::Random;
use f4_forms::{Link, keyword::Keyword};
use f4_ui::{
    items::{
        Object, Thing,
        extra_worn::{BodyPlace, Protection, Rivals, best_of_each, damage_of_worn, show_best},
        figures::Figures,
    },
    movie::{Movie, Value},
};

use super::{
    Address, call,
    lists::{PLAYER, Situation, entries_there, fill, make_interface, with_references},
    player::{ARMOR_FACTOR, Both, Player, damage_of_ammo, dress},
    read, rounds,
    values::{Raw, Store, Tree},
    write, zeros,
};

/// The label of the frame of power armor, which the game gets too.
fn frame(loaded: &super::loaded::Loaded, game: &f4_oracle::game::Game) -> Option<Link<Keyword>> {
    /// Where the game has the default object, and that its form.
    const FRAME: usize = 0x1_458d_e9a8;
    const FORM: usize = 0x20;
    let object = loaded.forms.named(f4_core::name::Name::new("PowerArmorFrameKeyword_DO")).unwrap();
    let label = loaded.forms.default_objects.get(object).unwrap().data.form.unwrap();
    // SAFETY: the game has a pointer to a form there.
    unsafe { *game.global::<Address>(FRAME + FORM) = loaded.address(label.id) };
    Some(Link::new(label.id))
}

/// The figures that the game gave to a movie, and how many rows there are for each kind.
///
/// For weapons, it gives rows for each that the player holds, in place of one for all together.
fn figures_of(list: &Tree) -> ([f32; 6], usize) {
    let Tree::List(rows) = list else { panic!("a list") };
    let mut sums = [0.0; 6];
    for row in rows {
        let Tree::Object(members) = row else { panic!("an entry") };
        let (Tree::Unsigned(kind), Tree::Number(amount)) = (&members["type"], &members["value"]) else {
            panic!("two numbers")
        };
        sums[*kind as usize - 1] += *amount as f32;
    }
    assert_eq!(rows.len() % sums.len(), 0);
    (sums, rows.len() / sums.len())
}

/// Compares figures, which the game adds in another order, so that the last bits differ.
fn same(ours: Figures, count: usize, theirs: &Tree) {
    let (sums, rows) = figures_of(theirs);
    assert_eq!(count, rows, "{ours:?} {theirs:?}");
    for ((kind, ours), theirs) in ours.iter().zip(sums) {
        assert!((ours - theirs).abs() <= theirs.abs() * 1e-5, "{kind:?}: {ours} and {theirs}");
    }
}

/// Whether the player wears another stack of something than the first. The game takes the condition of the first, and
/// the worth of the first that is worn.
fn wears_later_stack(things: &[Thing<'_>]) -> bool {
    things.iter().any(|thing| thing.is_worn() && thing.stack != 0)
}

#[test]
#[ignore = "needs the game's executable and files"]
fn all_that_is_worn_does_the_same() {
    with_references(|loaded, game, player, _| {
        let forms = &loaded.forms;
        let frame = frame(loaded, game);
        let random = &mut Random::new(7);
        let mut compared = [0; 2];
        for _ in 0..rounds(400) {
            ARMOR_FACTOR.store([0.0_f32, 1.0, 1.35][random.below(3) as usize].to_bits(), Relaxed);
            let own = dress(player, random, loaded, game);
            let things = own.things(forms);
            if wears_later_stack(&things) {
                continue;
            }
            let judge = Player { forms, own: &own.ours };
            let damage = Raw::list(0);
            call!(game, 0x1_40ae_f920, fn(&Raw), &damage);
            let ours = damage_of_worn(&things, &judge, forms);
            let worn = |is_it: &dyn Fn(Object<'_>) -> bool| {
                things.iter().filter(|thing| thing.is_worn() && is_it(thing.object)).count()
            };
            let weapons = worn(&|object| matches!(object, Object::Weapon(_)));
            same(ours.unwrap_or_default(), weapons, &damage.tree());
            compared[0] += usize::from(ours.is_some());

            let [total, places] = [(); 2].map(|()| Raw::list(0));
            call!(game, 0x1_40ae_fb70, fn(&Raw, &Raw), &total, &places);
            let ours = Protection::of_worn(&things, frame, &judge, forms);
            let armor = worn(&|object| matches!(object, Object::Armor(_)));
            same(ours.total, armor.min(1), &total.tree());
            let Tree::List(theirs) = places.tree() else { unreachable!() };
            assert_eq!(theirs.len(), ours.places.len());
            for (place, (ours, theirs)) in ours.places.into_iter().zip(&theirs).enumerate() {
                let count = worn(&|object| BodyPlace::of(object, frame)[place]);
                same(ours, count.min(1), theirs);
            }
            compared[1] += usize::from(armor > 0);
        }
        println!("{compared:?} with weapons and with armor");
        assert!(compared.iter().all(|&count| count > 50));
    });
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_same_things_are_the_best() {
    /// Where the game has the best of each kind: guns, for two hands, bows, ammunition, and then armor by its first
    /// part of the body.
    const WEAPONS: [(Rivals, usize); 4] =
        [(Rivals::Guns, 0x98), (Rivals::TwoHanded, 0xa0), (Rivals::Bows, 0xa8), (Rivals::Ammo, 0x1b0)];
    const ARMOR: usize = 0xb0;
    const SIZE: usize = 0x1b8;
    with_references(|loaded, game, player, container| {
        let forms = &loaded.forms;
        let random = &mut Random::new(8);
        let frame = frame(loaded, game);
        let (mut count, mut dolls) = (0, 0);
        for _ in 0..rounds(300) {
            let situation = Situation::some(random, container, player);
            let mut own = Both::new(game);
            fill(&mut own, 12, false, random, loaded, game);
            write(own.theirs, 0x74, PLAYER);
            write(player, 0xf8, own.theirs);
            let interface = make_interface(PLAYER);
            let [filter, sorter] = situation.there(PLAYER);
            call!(game, 0x1_40b0_e6d0, fn(Address, Address, Address), interface, filter, sorter);
            let entries = entries_there(interface, &own, game);
            let all = own.things(forms);
            let things: Vec<_> = entries
                .iter()
                .map(|(object, stacks)| {
                    let is_it = |thing: &&Thing<'_>| thing.object.id() == *object && thing.stack == stacks[0];
                    all.iter().find(is_it).unwrap().clone()
                })
                .collect();
            // The game rates armor by another stack than the one that is listed: the one that is worn, and if none is,
            // without its parts. So only what has no parts and is alone is the same.
            let is_odd = |thing: &Thing<'_>| {
                matches!(thing.object, Object::Armor(_))
                    && (thing.assembly.is_some()
                        || all.iter().filter(|other| other.object.id() == thing.object.id()).count() > 1)
            };
            let usual: Vec<_> = (0..things.len()).filter(|&place| !is_odd(&things[place])).collect();
            let compared: Vec<_> = usual.iter().map(|&place| things[place].clone()).collect();
            let judge = Player { forms, own: &own.ours };
            let of_ammo = |thing: &Thing<'_>| damage_of_ammo(thing.object.id(), thing.item.health());
            let ours = best_of_each(&compared, &judge, of_ammo, forms);
            let ours: BTreeMap<_, _> = ours.into_iter().map(|(rivals, place)| (rivals, usual[place])).collect();

            // Its constructor also looks at what the player wears, which this does not need.
            let best = zeros(SIZE);
            let first = read::<Address>(interface, 0x60);
            for &place in &usual {
                call!(game, 0x1_40af_1170, fn(Address, Address) -> i32, best, first + place * 0x20);
            }
            let armor = (0..32_u8).map(|part| (Rivals::Armor(part), ARMOR + usize::from(part) * 8));
            let theirs: BTreeMap<_, _> = WEAPONS
                .into_iter()
                .chain(armor)
                .map(|(rivals, offset)| (rivals, read::<Address>(best, offset)))
                .filter(|(_, entry)| *entry != 0)
                .map(|(rivals, entry)| (rivals, (entry - first) / 0x20))
                .collect();
            assert_eq!(ours, theirs);
            count += ours.len();

            let lines = Raw::list(entries.len());
            call!(game, 0x1_40af_12c0, fn(Address, Address, &Raw), best, interface, &lines);
            let mut store = Store::new();
            let shown: Vec<_> = things.iter().map(|_| store.create_object(None)).collect();
            show_best(&ours, &shown, &mut store);
            let tree = |line: &Value| {
                let Value::Object(line) = line else { unreachable!() };
                store.object(line.number())
            };
            assert_eq!(Tree::List(shown.iter().map(tree).collect()), lines.tree());

            for (place, thing) in things.iter().enumerate() {
                let doll = Raw::list(0);
                call!(game, 0x1_40af_00d0, fn(Address, &Raw), first + place * 0x20, &doll);
                let covered = BodyPlace::of(thing.object, frame).map(Tree::Bool).to_vec();
                // What is no armor leaves the list empty.
                let ours = if matches!(thing.object, Object::Armor(_)) { covered } else { Vec::new() };
                assert_eq!(Tree::List(ours), doll.tree());
                dolls += usize::from(matches!(thing.object, Object::Armor(_)));
            }
        }
        println!("{count} best things, {dolls} pieces of armor");
        assert!(count > 100 && dolls > 20);
    });
}
