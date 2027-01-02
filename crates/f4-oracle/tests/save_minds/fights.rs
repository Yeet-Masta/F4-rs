//! How people fight.

use f4_core::random::Random;
use f4_forms::FormId;
use f4_save::{
    Text,
    actor::{
        Fight,
        fight::{
            area::Area,
            board::{Entry, FleeDoor, Value},
            held::Held,
            weapons::{Item, ThingItem, Weapons},
        },
        mind::Timer,
    },
};

use crate::{
    loaded::as_loaded,
    made_up::{Maker, SOMEBODY, fight_bytes, front, is_known, read_fight},
    original::{Classes, Fighter, FormKind, Original, WORLDS},
    same::assert_same_as,
};

/// Keeps what is there, and not only mentioned. Each gets a number of its own, as the numbers are made up too.
fn keep_things<T>(things: &mut Vec<Held<T>>, next: &mut u64) {
    things.retain(|thing| matches!(thing, Held::Here(..)));
    for thing in things {
        if let Held::Here(number, _) = thing {
            *next += 2;
            *number = *next;
        }
    }
}

/// The place of the first thing in a list, or what stands for none.
fn first<T>(things: &[T]) -> u32 {
    if things.is_empty() { u32::MAX } else { 0 }
}

/// Mentions the first thing of a list, if there is one.
fn mention<T>(things: &[Held<T>]) -> Held<T> {
    match things.first() {
        Some(Held::Here(number, _) | Held::Before(number)) => Held::Before(*number),
        Some(Held::Nothing) | None => Held::Nothing,
    }
}

/// Makes a fight into one that the game can have: it does not look whether numbers of things are right.
fn mend(fight: &mut Fight, random: &mut Random) {
    fight.fighter = SOMEBODY;
    let mut number = 0x1000;
    keep_things(&mut fight.aims, &mut number);
    keep_things(&mut fight.views, &mut number);
    keep_things(&mut fight.areas, &mut number);
    keep_things(&mut fight.selectors, &mut number);
    keep_things(&mut fight.kept, &mut number);
    (fight.best_aim, fight.current_aim) = (first(&fight.aims), first(&fight.aims));
    (fight.best_view, fight.best_area) = (first(&fight.views), first(&fight.areas));
    fight.default_selector = mention(&fight.selectors);
    fight.selector = mention(&fight.selectors);
    mend_weapons(&mut fight.weapons, &mut number);
    // The game looks for trees by their names, and its trees are not there. What is in threads stays as bytes anyway.
    fight.own_trees.clear();
    fight.trees.main = None;
    fight.trees.order.clear();
    fight.trees.resources.clear();
    // Nor are there any dangers in the world.
    fight.state.dangers.clear();
    fight.board.values = values(random);

    let places = fight.state.unreachable_targets.iter_mut().map(|target| &mut target.place.space);
    let places = places.chain(fight.state.unreachable_places.iter_mut().map(|place| &mut place.place.space));
    places.chain(fight.areas.iter_mut().filter_map(space_of)).for_each(|space| {
        *space = FormId(WORLDS.start + random.below(WORLDS.len() as u32));
    });
}

/// The space that an area is in.
fn space_of(area: &mut Held<Area>) -> Option<&mut FormId> {
    let Held::Here(_, area) = area else { return None };
    let basics = match &mut **area {
        Area::Fixed(basics) => basics,
        Area::Around(area) => &mut area.basics,
        Area::Usual(area) => &mut area.basics,
        Area::Hold(area) => &mut area.around.basics,
    };
    Some(&mut basics.bounds.space)
}

fn mend_weapons(weapons: &mut Weapons, number: &mut u64) {
    // The game leaves out what lacks something. Magic lacks it here, as forms have no effects.
    let is_whole = |item: &Held<Item>| {
        let Held::Here(_, item) = item else { return false };
        let Item::Thing(thing) = &**item else { return false };
        let has_ammo = match thing {
            ThingItem::Melee(_) | ThingItem::Shield(_) | ThingItem::OneHandedBlock(_) | ThingItem::Torch(_) => true,
            ThingItem::Ranged(gun) | ThingItem::Thrown(gun) | ThingItem::Grenade(gun) => gun.ammo != FormId(0),
        };
        has_ammo && thing.basics().object.form != FormId(0)
    };
    for items in &mut weapons.by_category.0 {
        items.retain(is_whole);
        keep_things(items, number);
    }
    let some = weapons.by_category.0.iter().find(|items| !items.is_empty());
    let some = some.map_or(Held::Nothing, |items| mention(items));
    for chosen in [&mut weapons.wanted, &mut weapons.current] {
        chosen.items = if some == Held::Nothing { Vec::new() } else { vec![some.clone()] };
    }
    weapons.equipped.truncate(usize::from(some != Held::Nothing));
    weapons.equipped.iter_mut().for_each(|equipped| equipped.item = some.clone());
}

/// Some values that the game knows by their names.
fn values(random: &mut Random) -> Vec<Entry> {
    let mut values = Vec::new();
    let mut add = |name: &str, value| values.push(Entry { name: Text(name.as_bytes().into()), value });
    let timer = Timer { began: -random.unit(), seconds: random.unit() };
    add("DialogueTauntTimer", Value::Timer(timer));
    add("LastGrenadeThrowTimeStamp", Value::Moment(-random.unit()));
    add("CombatAreaInvalidatedAreaSet", Value::References(vec![FormId(random.below(0x1000) + 1)]));
    add("LastFleeDoor", Value::FleeDoor(FleeDoor { door: FormId(random.below(0x1000)), used_at: -random.unit() }));
    values.retain(|_| random.below(2) == 0);
    values
}

/// Lets the game load and save how somebody fights.
fn compare(original: &Original, maker: &mut Maker, mut fight: Fight) {
    mend(&mut fight, &mut maker.random);
    let (bytes, numbers) = fight_bytes(&fight);
    let mut fighter = Fighter::new(original);
    fighter.load(original, &bytes);
    let mut theirs = read_fight(&fighter.save(original), &numbers);
    // The game has both in tables, whose order depends on addresses.
    for fight in [&mut fight, &mut theirs] {
        fight.board.values.sort_by(|one, other| one.name.0.cmp(&other.name.0));
        fight.weapons.counts.sort_by_key(|count| (count.object.form, count.object.stack, count.count));
    }
    assert_same_as(&fight, &theirs, as_loaded(FormKind::Person));
}

#[test]
#[ignore = "needs the game's executable"]
fn made_up_fights_are_loaded_and_saved_the_same() {
    let original = Original::new();
    let mut maker = Maker::new(5);
    for _ in 0..40 {
        let fight = *maker.person(&front::fight()).fight.expect("they fight");
        compare(&original, &mut maker, fight);
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn each_thing_of_a_fight_is_loaded_and_saved_the_same() {
    /// Aims, views, areas, selectors, and what lasts as long as the fight.
    const LISTS: usize = 5;

    let original = Original::new();
    let mut maker = Maker::new(6);
    let classes = original.classes(Classes::Things);
    for list in 0..LISTS {
        for front in classes.iter().map(|&class| front::thing(list, class)).filter(|front| is_known(front)) {
            let fight = *maker.person(&front).fight.expect("they fight");
            compare(&original, &mut maker, fight);
        }
    }
}
