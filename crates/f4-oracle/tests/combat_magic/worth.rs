//! What magic is worth: all of it, in the owner's plugins and in one that is made up.

use f4_ai::combat::{
    magic::{appraise, knows_enough},
    weapons::{
        Object as Thing,
        magic::{Magic, Vessel},
    },
};
use f4_forms::{Any, Link};
use f4_world::time::Clock;

use super::{
    fighter::fighter,
    original::{Theirs, call, function, read, slot},
    ours::{Ours, look_around},
    rules::rules,
    scene::{Book, ME, Scene, person, scene},
    stage::Object,
};

const MAKE: usize = 0x1_4105_3b10;
const GATHER: usize = 0x1_4105_3b90;
const COST: usize = 0x1_4105_4010;
const MAKE_ITEM: usize = 0x1_4105_3f70;
const MAKE_CHECKER: usize = 0x1_4105_4430;
const CHECK: usize = 0x1_4105_44c0;

/// Compares all magic of a book, and says how often each way to use magic came up.
fn compare(book: &'static Book, seeds: std::ops::Range<u32>) -> [u32; 16] {
    let mut counts = [0; 16];
    let mut game = book.world.game();
    let mut theirs = Theirs::new(&mut game);
    for seed in seeds {
        let (rules, durations, _) = rules(&game, seed);
        Scene::begin(book, seed);
        let clock = Clock::default();
        let mut who = fighter(person(ME), clock);
        look_around(&mut who, clock);
        for &id in &book.all {
            let magic = book.address(id);
            theirs.look_around(&game, magic);
            let controller = theirs.controller.address();

            let checker = Object::new(0x30);
            call!(MAKE_CHECKER, fn(usize, usize, usize) -> usize, checker.address(), theirs.person(Some(ME)), magic);
            let has_skill = call!(CHECK, fn(usize) -> bool, checker.address());

            let data = Object::new(0x50);
            call!(MAKE, fn(usize, usize, usize) -> usize, data.address(), magic, controller);
            let is_useful = call!(GATHER, fn(usize) -> bool, data.address());
            let ours = Ours::with_magic(id);
            let object = Thing::plain(Link::<Any>::new(id));
            assert_eq!(knows_enough(Link::new(id), person(ME), &ours), has_skill, "{id}");
            let found = appraise(object, who.target(), &ours, &rules);
            assert_eq!(found.is_some(), is_useful, "{id} with {seed}: {found:?}");
            let Some(found) = found else { continue };
            counts[found.caster as usize] += 1;

            let cost = call!(COST, fn(usize) -> f32, data.address());
            assert_eq!(found.cost.to_bits(), cost.to_bits(), "what {id} costs with {seed}: {} {cost}", found.cost);
            let worth: f32 = data.get(0x48);
            assert_eq!(found.worth.to_bits(), worth.to_bits(), "{id} with {seed}: {} {worth}", found.worth);
            let make = |kind: u32, form: usize| {
                call!(MAKE_ITEM, fn(usize, u32, usize, f32) -> usize, data.address(), kind, form, 1.0)
            };
            let item = make(Vessel::Spell.kind() as u32, magic);
            let of_same_class = theirs.item(Vessel::Spell, found.caster, magic, 1.0);
            assert_eq!(read::<usize>(item, 0), read::<usize>(of_same_class, 0), "{id} is used as {:?}", found.caster);
            let list: usize = read(magic, 0x98);
            assert_eq!(read::<usize>(list, found.effect as usize * 8), read::<usize>(item, 0x38), "the effect of {id}");
            let numbers = [found.duration, found.magnitude].map(f32::to_bits);
            assert_eq!(numbers, read::<[u32; 2]>(item, 0x40), "{id} with {seed}: {found:?}");

            // The category is part of the choice of weapons, except whether the magic lasts for good.
            let magic = Magic {
                vessel: Vessel::Spell,
                caster: found.caster,
                effect: Some(found.effect),
                duration: found.duration,
                magnitude: found.magnitude,
                cost: found.cost,
                range: Default::default(),
            };
            let lasts = f4_ai::combat::magic::lasts_for_good(object, &magic, &ours);
            let category = call!(function(item, slot::item::CATEGORY), fn(usize) -> u32, item);
            assert_eq!(magic.category(lasts, &durations) as u32, category, "{id} with {seed}: {found:?}");
        }
        drop(scene(|scene| std::mem::take(&mut scene.log)));
    }
    counts
}

#[test]
#[ignore = "needs the game's executable and plugins"]
fn magic_of_the_game_is_worth_the_same() {
    let counts = compare(Book::real(), 0..8);
    assert!(counts.iter().filter(|&&count| count > 0).count() >= 8, "{counts:?}");
}

#[test]
#[ignore = "needs the game's executable"]
fn made_up_magic_is_worth_the_same() {
    let counts = compare(Book::made_up(), 0..20);
    assert!(counts.iter().all(|&count| count > 20), "{counts:?}");
}
