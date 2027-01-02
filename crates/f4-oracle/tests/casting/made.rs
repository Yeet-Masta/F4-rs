//! Magic that was made while the game ran, and powers that have to rest.

use f4_core::random::Random;
use f4_forms::{
    FormId,
    magic::{Casting, Delivery, SpellKind},
};
use f4_gameplay::magic::{
    Costs, MagicItem,
    cast::Powers,
    made::{MadeMagic, Prefixes},
};
use f4_oracle::{game::Game, numbers::same};
use f4_save::{
    Part, PartContents, Reader, Writer,
    item::{CreatedMagic, CreatedMagicItem, MagicEffect},
};

use crate::{
    buffer::{Loading, Saving},
    casting::scene::{LATEST, below, one_in, pick},
    original,
    stage::{Person, Stage},
    world::World as Plugins,
};

/// Random things of one kind. Some have effects that do not exist.
fn items(plugins: &Plugins, next: &mut u32, random: &mut Random) -> Vec<CreatedMagicItem> {
    let effects: Vec<_> = plugins.forms.magic_effects.iter().map(|effect| effect.id).collect();
    let mut item = || {
        *next += 1;
        let effect = |random: &mut Random| MagicEffect {
            effect: if one_in(random, 8) { FormId(0x12_3456) } else { pick(random, &effects) },
            magnitude: below(random, 100) as f32 * 0.5,
            duration: random.number() % 60,
            area: random.number() % 20,
            cost: 0.0,
        };
        let effects = (0..below(random, 4)).map(|_| effect(random)).collect();
        CreatedMagicItem { form: FormId(0xff00_1000 + *next), uses: random.number() % 5 + 1, effects }
    };
    (0..3).map(|_| item()).collect()
}

/// What the game saves again after it loaded something.
fn through_game(game: &Game, saved: &[u8]) -> Vec<u8> {
    const SIZE: usize = 0x100;
    const CREATE: usize = 0x1_40d1_39b0;
    const LOAD: usize = 0x1_40d1_4030;
    const SAVE: usize = 0x1_40d1_3d30;
    let manager = original::zeros(SIZE);
    let (mut loading, mut saving) = (Loading::new(saved), Saving::new());
    // SAFETY: the signatures of the functions of `BGSCreatedObjectManager`.
    unsafe {
        game.function::<unsafe extern "win64" fn(usize)>(CREATE)(manager);
        game.function::<unsafe extern "win64" fn(usize, &mut Loading<'_>)>(LOAD)(manager, &mut loading);
        game.function::<unsafe extern "win64" fn(usize, &mut Saving)>(SAVE)(manager, &mut saving);
    }
    saving.written().to_vec()
}

#[test]
#[ignore = "needs the game's executable and files"]
fn made_magic_is_loaded_and_saved_the_same() {
    for plugins in [Plugins::real(), Plugins::made_up()] {
        let mut game = plugins.game();
        original::let_forms_be_made(&game);
        original::prepare(&mut game);
        original::finish_effects(plugins, &game);
        original::set_names(plugins);
        crate::buffer::prepare(&game);
        let costs = Costs::default();
        for seed in 0..50 {
            let (mut random, mut next) = (Random::new(seed), 100 * seed);
            let mut items = || items(plugins, &mut next, &mut random);
            let saved = CreatedMagic {
                weapon_enchantments: items(),
                armor_enchantments: items(),
                potions: items(),
                poisons: items(),
            };
            let made = MadeMagic::from_saved(&saved, &plugins.forms, Prefixes::default());
            let theirs = original::with_numbers(|numbers| {
                let mut writer = Writer::new(numbers);
                PartContents::CreatedObjects(saved).write(&mut writer);
                writer.finish()
            });
            let theirs = through_game(&game, &theirs);
            let theirs = original::with_numbers(|numbers| {
                PartContents::read(Part::CreatedObjects, Reader::new(&theirs, numbers, LATEST)).unwrap()
            });
            let PartContents::CreatedObjects(mut theirs) = theirs else { panic!("another part") };
            // The game saves what was brewed in the order of its table.
            for brewed in [&mut theirs.potions, &mut theirs.poisons] {
                brewed.sort_by_key(|item| item.form);
            }
            compare(&made.saved(&plugins.forms, &costs), &theirs, seed);
            compare_kinds(plugins, &made);
        }
    }
}

fn compare(ours: &CreatedMagic, theirs: &CreatedMagic, seed: u32) {
    let lists = |magic: &CreatedMagic| {
        let CreatedMagic { weapon_enchantments, armor_enchantments, potions, poisons } = magic.clone();
        [weapon_enchantments, armor_enchantments, potions, poisons]
    };
    for (ours, theirs) in lists(ours).into_iter().zip(lists(theirs)) {
        assert_eq!(ours.len(), theirs.len(), "{seed}");
        for (ours, theirs) in ours.iter().zip(&theirs) {
            assert_eq!((ours.form, ours.uses, ours.effects.len()), (theirs.form, theirs.uses, theirs.effects.len()));
            for (ours, theirs) in ours.effects.iter().zip(&theirs.effects) {
                // The game also saves costs below 0, which it counts as 0 everywhere.
                let cost = if theirs.cost < 0.0 { 0.0 } else { theirs.cost };
                assert!(same(ours.cost, cost), "{seed} {ours:?} {theirs:?}");
                let rest = |effect: &MagicEffect| MagicEffect { cost: 0.0, ..effect.clone() };
                assert_eq!(rest(ours), rest(theirs), "{seed}");
            }
        }
    }
}

/// What was made has the same kind, and reaches the same people.
///
/// That poison is poison comes from a record of the game, which the test does not have.
fn compare_kinds(plugins: &Plugins, made: &MadeMagic) {
    for (id, source) in made.iter() {
        let item = MagicItem::new(source, &plugins.forms);
        let [kind, casting, delivery] = original::kinds(id);
        let of_item = (item.kind(), item.casting(), item.delivery());
        let theirs = (
            [SpellKind::Enchantment, SpellKind::Potion].into_iter().find(|&other| other as u32 == kind),
            [Casting::AsLongAsWorn, Casting::OnceStarted].into_iter().find(|&other| other as u32 == casting),
            [Delivery::Caster, Delivery::Touched].into_iter().find(|&other| other as u32 == delivery),
        );
        assert_eq!(of_item, theirs, "{id}");
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn powers_rest_as_long() {
    const ADD: usize = 0x1_40e1_1ac0;
    const REMOVE: usize = 0x1_40e1_1810;
    const UPDATE: usize = 0x1_40e1_5ad0;
    let plugins = Plugins::made_up();
    let mut game = plugins.game();
    original::let_forms_be_made(&game);
    original::prepare(&mut game);
    let actor = original::actor(&game, Person::new(0).id);
    original::with(|it| (it.stage, it.people) = (Stage::default(), vec![actor]));
    let spells: Vec<_> = plugins.forms.spells.iter().take(6).map(|spell| (spell.id, plugins.theirs(spell))).collect();
    let mut powers = Powers::default();
    let mut random = Random::new(1);
    for step in 0..2000 {
        let (power, theirs) = pick(&mut random, &spells);
        // SAFETY: the signatures of the functions of `Actor`, and one of the people.
        unsafe {
            match below(&mut random, 8) {
                0..3 => {
                    let kind = pick(&mut random, &[SpellKind::Power, SpellKind::LesserPower]);
                    let time_scale = pick(&mut random, &[1.0, 20.0, 100_000.0]);
                    let rest = original::rest_of(&game, kind, time_scale);
                    game.function::<unsafe extern "win64" fn(usize, usize, f32)>(ADD)(actor, theirs, rest);
                    powers.add(power, kind, true, time_scale);
                }
                3 => {
                    game.function::<unsafe extern "win64" fn(usize, usize)>(REMOVE)(actor, theirs);
                    powers.remove(power);
                }
                _ => {
                    let seconds = pick(&mut random, &[1.0 / 60.0, 0.5, 2.0, 600.0]);
                    game.function::<unsafe extern "win64" fn(usize, f32)>(UPDATE)(actor, seconds);
                    powers.update(seconds);
                }
            }
        }
        let ours: Vec<_> = powers.saved().0.iter().map(|used| (used.power, used.left)).collect();
        assert_eq!(ours, original::used_powers(actor), "{step}");
        assert!(ours.iter().all(|&(power, _)| powers.contains(power)));
    }
    assert_eq!(Powers::from_saved(&powers.saved()).saved().0.len(), powers.saved().0.len());
    powers.clear();
    assert_eq!(powers, Powers::default());
}
