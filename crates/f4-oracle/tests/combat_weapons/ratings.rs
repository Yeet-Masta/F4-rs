//! Each weapon of the owner's plugins and all magic by itself: how fast it is, how far it reaches, where it is held, and
//! what it is good for.

use f4_ai::combat::{
    formulas::Range,
    weapons::{
        Object,
        magic::{Caster, Magic, Vessel},
        slots::Hands,
    },
};
use f4_forms::{Link, equipment::Ammo};
use f4_oracle::{
    game::{Game, game},
    records::GameForm,
};
use proptest::prelude::*;

use super::{
    forms::{At, EFFECTS, loaded},
    original::{Theirs, stand_ins},
    scene::scene,
    stage::{replaced, set_time},
    whole::{Case, cases, pick, rules},
    wielder::Ours,
};

fn bits(range: Range) -> [u32; 2] {
    [range.min, range.max].map(f32::to_bits)
}

/// `CombatUtilities::CalculateItemRanges`.
unsafe fn ranges(game: &Game, actor: usize, object: [usize; 2], ammo: usize) -> Range {
    const RANGES: usize = 0x1_410b_7a30;
    let mut range = [0.0_f32; 2];
    // SAFETY: the caller gives an actor and forms of the game.
    unsafe {
        game.function::<unsafe extern "win64" fn(usize, *const usize, *mut f32, usize)>(RANGES)(
            actor,
            object.as_ptr(),
            range.as_mut_ptr(),
            ammo,
        );
    }
    let [min, max] = range;
    Range { min, max }
}

/// Compares every weapon as it is and with made-up parts.
fn compare_weapons(game: &mut Game, seed: u32, default_settings: bool) -> Result<(), TestCaseError> {
    const ATTACKS: usize = 0x1_4065_f340;
    const SHOTS: usize = 0x1_4034_d0b0;
    const PLACE: usize = 0x1_4103_fa80;

    let loaded = loaded(game);
    let pointer = std::ptr::from_ref(game);
    // SAFETY: the signatures are those of the originals. The game stays where it is.
    unsafe {
        replaced(game, &stand_ins(), || {
            let game = &*pointer;
            let Case { mut random, mut parts, .. } = Case::new(seed, loaded);
            let rules = rules(game, if default_settings { 0 } else { seed | 1 });
            set_time(game, 50.0);
            let theirs = Theirs::new(game);
            // `CombatInventory::Init`, which looks up the slots of the race.
            theirs.call(game, 0x1_4103_e3e0);
            let ours = Ours::new();
            let actor: usize = theirs.controller.get(0x178);
            let (scale, slots, optional) = scene(|scene| (scene.scale, scene.slots.clone(), scene.optional.clone()));
            let hands = Hands { slots: &slots, optional: &optional, forms: &loaded.forms };

            let ammo: Vec<Link<Ammo>> = loaded.forms.ammo.iter().map(|ammo| Link::new(ammo.id)).collect();
            for form in loaded.forms.weapons.iter() {
                let object = Object::plain(Link::<f4_forms::Any>::new(form.id));
                // There is room for the parts of some hundred weapons.
                let made = if random.below(6) == 0 { parts.make(form.id, loaded, &mut random) } else { None };
                let parts = made.map(|(number, tweak)| {
                    scene(|scene| scene.tweaks.insert(number, tweak));
                    number
                });
                for object in [Some(object), parts.map(|_| Object { parts, ..object })].into_iter().flatten() {
                    let weapon = scene(|scene| scene.weapon(object)).unwrap();
                    let address = loaded.address(form.id);
                    let pair = [address, object.parts.unwrap_or(0) as usize];

                    let attacks = game.function::<unsafe extern "win64" fn(usize, *const usize) -> f32>(ATTACKS);
                    let attacks = attacks(actor, pair.as_ptr());
                    prop_assert_eq!(rules.rates.attacks(&weapon).to_bits(), attacks.to_bits(), "{:?}", object);
                    let shots = game.function::<unsafe extern "win64" fn(usize, usize) -> f32>(SHOTS);
                    let shots = shots(pair[0], pair[1]);
                    prop_assert_eq!(rules.rates.shots(&weapon).to_bits(), shots.to_bits(), "{:?}", object);

                    if weapon.stats.kind != Some(f4_forms::equipment::WeaponKind::Staff) {
                        for ammo in [None, weapon.stats.ammo, Some(pick(&mut random, &ammo))] {
                            let ammo = ammo.filter(|ammo| loaded.forms.get(*ammo).is_some());
                            let theirs = ranges(game, actor, pair, ammo.map_or(0, |ammo| loaded.address(ammo.id)));
                            let ours = rules.ranges.of_weapon(&weapon, ammo, scale, &rules, &loaded.forms);
                            prop_assert_eq!(bits(ours), bits(theirs), "{:?} {:?} {:?}", ours, theirs, object);
                        }
                    }
                }
            }

            for slot in loaded.forms.equip_slots.iter() {
                let mut places = [0_u16; 2];
                let find = game.function::<unsafe extern "win64" fn(usize, *mut u16, usize) -> usize>(PLACE);
                find(theirs.inventory.address(), places.as_mut_ptr(), loaded.address(slot.id));
                let place = hands.place(Link::new(slot.id));
                prop_assert_eq!([place.used.bits(), place.required.bits()], places, "{}", slot.id);
            }

            let magic = loaded.forms.spells.iter().map(|form| form.id);
            for id in magic.chain(loaded.forms.enchantments.iter().map(|form| form.id)) {
                let theirs = ranges(game, actor, [loaded.address(id), 0], 0);
                let ours = rules.ranges.of_spell(ours.reach(id), &rules, &loaded.forms);
                prop_assert_eq!(bits(ours), bits(theirs), "{:?} {:?} {}", ours, theirs, id);
            }
            Ok(())
        })
    }
}

proptest! {
    #![proptest_config(cases(40))]

    /// Every weapon of the plugins is as fast, reaches as far and is held in the same places, and magic reaches as far.
    #[test]
    #[ignore = "needs the game's executable and plugins"]
    fn all_weapons_are_as_fast_and_reach_as_far(seed: u32, default_settings: bool) {
        compare_weapons(&mut game(), seed, default_settings)?;
    }
}

/// All 64 kinds of magic have the same number in saves, and are good for the same at any duration.
#[test]
#[ignore = "needs the game's executable and plugins"]
fn all_magic_has_the_same_class_and_category() {
    /// Where the original makes magic of a kind, and how far it is from one kind to the next.
    const CREATE: usize = 0x1_4105_ab70;
    const SIZE: usize = 0x1b0;
    /// The functions of an item that give its class and its category.
    const CLASS: usize = 2 * 8;

    let mut game = game();
    let game = &mut *game;
    let loaded = loaded(game);
    let game = &*game;
    let (object, effects) = {
        let potion = loaded.forms.ingestibles.iter().next().unwrap().id;
        let address = loaded.address(potion);
        (address, GameForm { address }.at::<usize>(0x98))
    };
    // Other tests leave their settings in the game.
    let durations = rules(game, 0).durations;
    let mut count = 0;
    for (place, caster) in Caster::ALL.into_iter().enumerate() {
        for vessel in Vessel::ALL {
            // SAFETY: the signature of the original, which the stand-in in `original` uses as well.
            let item = unsafe {
                game.function::<unsafe extern "win64" fn(u32, usize, f32) -> usize>(CREATE + place * SIZE)(
                    vessel.kind() as u32,
                    object,
                    1.0,
                )
            };
            let functions = GameForm { address: GameForm { address: item }.at(0) };
            // SAFETY: the functions of items get nothing but the item.
            let ask = |place: usize| unsafe {
                game.function::<unsafe extern "win64" fn(usize) -> u32>(functions.at(place))(item)
            };
            // All of them have one that says their category, and these stand next to each other in the program.
            let category = (0..0x20)
                .map(|slot| slot * 8)
                .find(|&slot| (0x1_4107_f410..0x1_4107_fbd0).contains(&functions.at::<usize>(slot)));
            let category = category.unwrap();
            for duration in [0.0, 0.1, 5.0, 9.9, 10.0, 29.9, 30.0, 31.0, 1_000.0] {
                for effect in 0..EFFECTS {
                    let magic = Magic {
                        vessel,
                        caster,
                        effect: Some(effect as u32),
                        duration,
                        magnitude: 1.0,
                        cost: 0.0,
                        range: Range::default(),
                    };
                    // SAFETY: these are the places of the effect and the duration in the item.
                    unsafe {
                        *((item + 0x38) as *mut usize) = GameForm { address: effects }.at(effect * 8);
                        *((item + 0x40) as *mut f32) = duration;
                    }
                    assert_eq!(magic.class().0, ask(CLASS), "{vessel:?} {caster:?}");
                    let lasts = caster == Caster::Reanimate && effect == EFFECTS - 1;
                    let ours = magic.category(lasts, &durations);
                    assert_eq!(ours as u32, ask(category), "{vessel:?} {caster:?} {duration} {effect}");
                    count += 1;
                }
            }
        }
    }
    assert_eq!(count, 64 * 9 * EFFECTS);
}
