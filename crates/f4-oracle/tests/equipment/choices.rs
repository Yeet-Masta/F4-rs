//! What people put on by themselves.

use f4_core::random::Random;
use f4_forms::{
    Form, FormId, FormType,
    equipment::{Ammo, Armor, Weapon, WeaponKind},
    light::Light,
    list::Outfit,
};
use f4_gameplay::{
    equipment::{
        choosing::{self, Usual},
        rules::can_use_weapon,
    },
    inventory::{Marks, Particulars, Stack},
};

use super::{
    Address, call,
    changes::{is_confusing, same_deeds},
    person::{ByNumber, MANAGER, PROCESS, Person, RACE, some_things, with_game},
    read, rounds,
    stand_ins::{comparable, id_of, take_deeds},
    write,
};

/// Where the record of a person has their outfit.
const OUTFIT: usize = 0x2b0;

/// Outfits of which the pieces are armor, and not lists.
fn outfits(person: &Person<'_>) -> Vec<&'static Form<Outfit>> {
    let forms = person.forms();
    let is_armor = |outfit: &&Form<Outfit>| {
        let mut items = outfit.data.items.iter().flatten().peekable();
        items.peek().is_some() && items.all(|item| forms.armor.get(item.id).is_some())
    };
    forms.outfits.iter().filter(is_armor).collect()
}

const KINDS: [WeaponKind; 12] = [
    WeaponKind::HandToHand,
    WeaponKind::OneHandSword,
    WeaponKind::Dagger,
    WeaponKind::OneHandAxe,
    WeaponKind::Mace,
    WeaponKind::TwoHandSword,
    WeaponKind::TwoHandAxe,
    WeaponKind::Bow,
    WeaponKind::Staff,
    WeaponKind::Gun,
    WeaponKind::Grenade,
    WeaponKind::Mine,
];

/// Both find the same best weapon, for each kind and for all.
fn same_best_weapons(person: &Person<'_>, at: &str) {
    let (game, forms) = (person.game, person.forms());
    let judge = ByNumber(person.truth.seed);
    for kind in std::iter::once(None).chain(KINDS.map(Some)) {
        for keeps_fixed in [false, true] {
            const ANY: i32 = 7;
            let (mut found, mut score) = ([0_usize; 2], 0.0_f32);
            call!(
                game,
                0x1_403f_f8a0,
                fn(Address, &mut [Address; 2], i32, i32, bool, &mut f32) -> Address,
                person.actor,
                &mut found,
                ANY,
                kind.map_or(-1, |kind| kind as i32),
                keeps_fixed,
                &mut score,
            );
            let best = choosing::best_weapon(&person.inventory, &person.race.data, kind, keeps_fixed, &judge, forms);
            let at = format!("{at}: {kind:?}, {keeps_fixed}");
            let ours = best.map_or((FormId(0), f32::MIN), |best| (best.weapon, best.score));
            assert_eq!(ours, (id_of(found[0]), score), "{at}");
            let Some(best) = best else { continue };
            let stack = call!(game, 0x1_403f_dfc0, fn(Address, &[Address; 2]) -> i32, person.actor, &found);
            assert_eq!(best.stack as i32, stack, "{at}");
        }
    }
}

fn same_choices(person: &Person<'_>, at: &str) {
    let (game, actor, forms) = (person.game, person.actor, person.forms());
    same_best_weapons(person, at);
    let known = |form: Address| (form != 0).then(|| id_of(form));
    let ammo = call!(game, 0x1_403f_f5c0, fn(Address, Address) -> Address, actor, 0);
    assert_eq!(choosing::best_ammo(&person.inventory, forms), known(ammo), "{at}");
    let food = call!(game, 0x1_40d8_e180, fn(Address) -> Address, actor);
    assert_eq!(choosing::first_food(&person.inventory, forms), known(food), "{at}");
    for held in person.inventory.held() {
        let weapon = held.object();
        for is_had in [false, true].into_iter().filter(|_| forms.weapons.get(weapon).is_some()) {
            let there = call!(
                game,
                0x1_40d8_eb70,
                fn(Address, &[Address; 2], bool) -> bool,
                actor,
                &[person.loaded.address(weapon), 0],
                is_had
            );
            let has_animations = || super::stand_ins::has_animations(person.truth.seed);
            let here = can_use_weapon((weapon, None), is_had, &person.race.data, has_animations, forms);
            assert_eq!(here, there, "{at}: {weapon}");
        }
    }
}

#[derive(Clone, Debug)]
enum Step {
    WearUsual { outfit: Option<FormId>, takes_weapon: bool },
    WearOutfit { outfit: FormId, may_wait: bool },
    TakeBest,
    WearAgain,
    TakeOffKind { kind: u8, takes_all: bool },
    Forget(FormId, usize),
    ForgetAll,
}

fn here(person: &mut Person<'_>, step: &Step) {
    let forms = person.forms();
    let judge = ByNumber(person.truth.seed);
    let gets_outfit = !person.truth.is_dead || !super::stand_ins::is_changed(person.truth.seed);
    person.here(|dressing| match *step {
        Step::WearUsual { outfit, takes_weapon } => {
            let outfit = outfit.and_then(|outfit| forms.outfits.get(outfit));
            let usual = Usual { outfit, gets_outfit, far_skin: None, takes_weapon, of_parts: &[] };
            dressing.wear_usual(usual, &judge);
        }
        Step::WearOutfit { outfit, may_wait } => dressing.wear_outfit(outfit, may_wait),
        Step::TakeBest => dressing.take_best_weapon(&judge),
        Step::WearAgain => dressing.wear_again(),
        Step::TakeOffKind { kind, takes_all } => {
            let tag = TYPES.iter().find(|(number, _)| *number == kind).unwrap().1;
            dressing.take_off_where(|object| forms.type_of(object) == Some(tag), takes_all);
        }
        Step::Forget(object, stack) => dressing.gear.forget(object, stack),
        Step::ForgetAll => dressing.gear.waiting.clear(),
    });
}

/// The numbers of the game for types of what can be worn.
const TYPES: [(u8, f4_formats::plugin::Tag); 4] =
    [(0x1d, Armor::TAG), (0x22, Light::TAG), (0x2b, Weapon::TAG), (0x2c, Ammo::TAG)];

fn there(person: &Person<'_>, step: &Step) {
    let (game, actor) = (person.game, person.actor);
    // SAFETY: the tests put an object there.
    let manager = unsafe { *game.global::<Address>(MANAGER) };
    let process: Address = read(actor, PROCESS);
    let form = |id: FormId| person.loaded.address(id);
    match *step {
        Step::WearUsual { outfit, takes_weapon } => {
            write(person.base, OUTFIT, outfit.map_or(0, form));
            call!(game, 0x1_40db_a9e0, fn(Address, bool, bool), actor, takes_weapon, true);
        }
        Step::WearOutfit { outfit, may_wait } => {
            call!(game, 0x1_40dc_0310, fn(Address, Address, bool), actor, form(outfit), may_wait);
        }
        Step::TakeBest => call!(game, 0x1_40d8_e290, fn(Address), actor),
        Step::WearAgain => call!(game, 0x1_40d8_e400, fn(Address), actor),
        Step::TakeOffKind { kind, takes_all } => {
            call!(game, 0x1_40e1_c690, fn(Address, Address, u32, bool), manager, actor, kind.into(), takes_all);
        }
        Step::Forget(object, stack) => {
            call!(game, 0x1_40e7_0d50, fn(Address, Address, u32), process, form(object), stack as u32);
        }
        Step::ForgetAll => call!(game, 0x1_40e7_0e40, fn(Address), process),
    }
}

/// People with an outfit and several weapons put on the same by themselves, and find the same things the best.
#[test]
#[ignore = "needs the game's executable and files"]
fn people_choose_the_same() {
    with_game(|loaded, game| {
        let mut told = 0;
        let first = std::env::var("F4_SEED").ok().and_then(|seed| seed.parse().ok());
        for seed in first.map_or(0..rounds(300), |seed| seed..seed + 1) {
            let random = &mut Random::new(seed);
            let mut person = Person::new(loaded, game, random);
            assert_eq!(read::<Address>(person.actor, RACE), loaded.address(person.race.id));
            let outfits = outfits(&person);
            let outfit = outfits[random.below(outfits.len() as u32) as usize];
            let has_outfit = random.below(3) > 0;
            for piece in outfit.data.items.iter().flatten().filter(|_| has_outfit) {
                let mut particulars = Particulars::default();
                particulars.item.outfit = Some(outfit.id);
                person.add(piece.id, Stack { count: 1, marks: Marks::empty(), particulars });
            }
            for (object, mut stack) in some_things(random, &loaded.forms) {
                if random.below(8) == 0 {
                    stack.marks = Marks::WEAR_AGAIN;
                }
                person.add(object, stack);
            }
            for number in 0..8 {
                let at = format!("seed {seed}, step {number}");
                if is_confusing(&person) {
                    break;
                }
                same_choices(&person, &at);
                let step = match random.below(12) {
                    0..4 => Step::WearUsual {
                        outfit: (random.below(5) > 0).then_some(outfit.id),
                        takes_weapon: random.below(4) > 0,
                    },
                    4 | 5 => Step::WearOutfit { outfit: outfit.id, may_wait: random.below(2) == 0 },
                    6 | 7 => Step::TakeBest,
                    8 => Step::WearAgain,
                    9 => Step::TakeOffKind { kind: TYPES[random.below(4) as usize].0, takes_all: random.below(2) == 0 },
                    10 => match person.gear.waiting.first() {
                        Some(waiting) => Step::Forget(waiting.object(), random.below(2) as usize),
                        None => Step::TakeBest,
                    },
                    _ => Step::ForgetAll,
                };
                here(&mut person, &step);
                there(&person, &step);
                person.show_worn();
                let kind = |id| loaded.forms.type_of(id);
                let ours: Vec<_> = person.deeds.drain(..).map(|deed| comparable(deed, kind)).collect();
                let theirs: Vec<_> = take_deeds().into_iter().map(|deed| comparable(deed, kind)).collect();
                let at = format!("{at}: {step:?}");
                same_deeds(&ours, &theirs, &at);
                person.state_here().assert_same(&person.state_there(), &at);
                told += ours.len();
            }
        }
        assert!(first.is_some() || told > 20_000, "{told}");
    });
}
