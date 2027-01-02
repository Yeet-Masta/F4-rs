//! What all that is worn does together, and which events of animations are steps.

use std::{collections::BTreeMap, sync::atomic::Ordering::Relaxed};

use f4_core::{formulas::items::Condition, name::Name, random::Random};
use f4_forms::{Form, FormId, Link, class::Properties, instance::MadeArmor, race::Race};
use f4_gameplay::{
    equipment::{
        Noise, SpecialForms, choosing,
        figures::{Clothing, Protection, reach_unarmed, resistances, weight_for, weight_worn},
        footsteps::StepEvents,
    },
    inventory::{
        Marks,
        worth::{Perceived, WeightRules},
    },
};
use f4_oracle::game::Game;

use super::{
    Address, call,
    loaded::{Loaded, all_forms},
    locked,
    person::{ARMOR_FACTOR, Person, some_things, with_all_of_game},
    read, rounds,
    stand_ins::{self, BASES},
    write, zeros,
};

/// The places of perks that change what armor stops and weighs, and what any item weighs.
const STOPS: u32 = 0x55;
const WEIGHS: u32 = 0x20;

/// Lets a `BSTArray` of the game have these items.
fn write_array(array: Address, items: Vec<Address>) {
    write(array, 8, items.len() as u32);
    write(array, 0x10, items.len() as u32);
    write(array, 0, items.leak().as_ptr());
}

/// Tells the game all kinds of damage and the label of armor for the chest.
fn prepare(loaded: &Loaded, game: &Game, chest: FormId) {
    const DAMAGE_TYPES: usize = 0x188;
    const CHEST: usize = 0xb28;
    let kinds = loaded.forms.damage_types.iter().map(|kind| loaded.address(kind.id));
    write_array(all_forms() + DAMAGE_TYPES, kinds.collect());
    let objects = call!(game, 0x1_4006_b2a0, fn() -> Address);
    write(objects, CHEST, loaded.address(chest));
}

/// Somebody who wears some of what they have. What is worn stands first.
fn dressed<'a>(loaded: &'static Loaded, game: &'a Game, random: &mut Random) -> Person<'a> {
    let mut person = Person::new(loaded, game, random);
    let mut last = None;
    for (object, mut stack) in some_things(random, &loaded.forms) {
        let is_first = last != Some(object) && person.inventory.get(object).is_none();
        if is_first && random.below(3) > 0 {
            stack.marks = Marks::from_bits_retain([1, 1, 2, 3][random.below(4) as usize]);
        }
        last = Some(object);
        person.add(object, stack);
    }
    person
}

/// The properties of a person, a class and a race, which are those of races here. Gives where the game has them.
fn give_properties(person: &Person<'_>, random: &mut Random) -> [&'static Form<Race>; 2] {
    const OF_RACE: usize = 0xa8;
    const CLASS: usize = 0x240;
    const OF_CLASS: usize = 0x58;
    const OF_PERSON: usize = 0x1a0;
    const SHEET: usize = 8;
    let races: Vec<_> = person.forms().races.iter().filter(|race| !race.data.properties.0.is_empty()).collect();
    let [of_class, of_person] = [(); 2].map(|()| races[random.below(races.len() as u32) as usize]);
    let sheet = |race: &Form<Race>| read::<Address>(person.loaded.address(race.id), OF_RACE + SHEET);
    let class = zeros(0x100);
    write(class, OF_CLASS + SHEET, sheet(of_class));
    write(person.base, CLASS, class);
    write(person.base, OF_PERSON + SHEET, sheet(of_person));
    [of_class, of_person]
}

/// What the owner's armor stops and weighs together, bit for bit, with its parts, in any condition, and with perks.
#[test]
#[ignore = "needs the game's executable and files"]
fn what_is_worn_does_the_same() {
    with_all_of_game(|loaded, game| {
        let forms = &loaded.forms;
        // The plugins leave the label for the chest open, so the game's own would show nothing.
        assert!(SpecialForms::find(forms).chest.is_none());
        let chest = Link::new(forms.named(Name::new("ArmorBodyPartChest")).unwrap());
        prepare(loaded, game, chest.id);
        let (mut for_chest, mut stopping) = (0, 0);
        for seed in 0..rounds(100) {
            let at = format!("seed {seed}");
            let random = &mut Random::new(seed);
            let (condition, clothing): (Condition, Clothing) = (game.settings(seed), game.settings(seed));
            let factor = [0.0, 1.0, 1.35][random.below(3) as usize];
            ARMOR_FACTOR.store(f32::to_bits(factor), Relaxed);
            let person = dressed(loaded, game, random);
            let [of_class, of_person] = give_properties(&person, random);
            let actor = person.actor;
            let inventory = &person.inventory;

            let stops = |armor: &MadeArmor<'_>, points| stand_ins::ask_perks_of(armor.form.id, STOPS, points);
            let protection = Protection { condition: &condition, chest: Some(chest), factor, perks: &stops };
            const RATING: usize = 0x47c;
            write(actor, RATING, -1.0_f32);
            let rating = call!(game, 0x1_40d9_7050, fn(Address) -> f32, actor);
            assert_eq!(protection.of_worn(inventory, forms).to_bits(), rating.to_bits(), "{at}");

            let weighs = |armor: &MadeArmor<'_>, weight| stand_ins::ask_perks_of(armor.form.id, WEIGHS, weight);
            let weight = call!(game, 0x1_40dc_3f20, fn(Address) -> f32, actor);
            assert_eq!(
                weight_worn(inventory, &WeightRules::default(), weighs, forms).to_bits(),
                weight.to_bits(),
                "{at}"
            );

            let value = call!(game, 0x1_40d8_a290, fn(Address) -> f32, actor);
            assert_eq!(clothing.impression(inventory, &condition, |_| 0.0, forms), value, "{at}");

            locked(&BASES).clear();
            call!(game, 0x1_40ca_6040, fn(Address), actor);
            let sheets = [&person.race.data, &of_class.data, &of_person.data].map(|race| Some(&race.properties));
            let sheets: [Option<&Properties>; 3] = sheets;
            let ours: BTreeMap<FormId, f32> =
                resistances(inventory, sheets, forms).into_iter().map(|(value, amount)| (value.id, amount)).collect();
            assert_eq!(ours, *locked(&BASES), "{at}");
            stopping += ours.values().filter(|amount| **amount != 0.0).count();

            // `Actor::GetReach`, for races that have a weapon of their own for it.
            if let Some(fists) = choosing::unarmed(&person.race.data, None) {
                let reach = call!(game, 0x1_40d8_9a10, fn(Address) -> f32, actor);
                assert_eq!(reach_unarmed(fists, forms), Some(reach), "{at}");
            }

            for held in inventory.held() {
                let object = held.object();
                let (form, item) = (loaded.address(object), person.item(object).unwrap());
                if let Some(armor) = forms.armor.get(object) {
                    for_chest += usize::from(armor.data.equipment.keywords.0.contains(&chest));
                    for stack in 0..held.stacks().len() {
                        let there =
                            call!(game, 0x1_40d9_7160, fn(Address, Address, u32) -> f32, actor, item, stack as u32);
                        assert_eq!(protection.of_piece(held, Some(stack), forms), Some(there), "{at}: {object}");
                    }
                    let there = call!(game, 0x1_40d8_e540, fn(Address, Address, Address) -> f32, actor, 0, form);
                    assert_eq!(protection.desirability(held, forms), there, "{at}: {object}");
                }
                let mut place: Address = read(item, 8);
                for stack in held.stacks() {
                    let weight = random.below(100) as f32 * 0.25;
                    let mut is_for_all = false;
                    let there = call!(
                        game,
                        0x1_40d8_e930,
                        fn(Address, Address, Address, f32, &mut bool) -> f32,
                        actor,
                        form,
                        place,
                        weight,
                        &mut is_for_all
                    );
                    let state = (person.special.power_armor, person.truth.is_in_power_armor);
                    let here = match weight_for((held, stack), weight, state, weighs, forms) {
                        Perceived::Each(weight) => (weight, true),
                        Perceived::One(weight) => (weight, false),
                    };
                    assert_eq!(here, (there, is_for_all), "{at}: {object}");
                    place = read(place, 0x10);
                }
            }
        }
        // Other tests find the settings as the game has them.
        let _: (Condition, Clothing) = (game.settings(0), game.settings(0));
        assert!(for_chest > 5 && stopping > 100, "{for_chest} {stopping}");
    });
}

/// The same events of animations are steps, for all footsteps of the plugins and for what is none.
#[test]
#[ignore = "needs the game's executable and files"]
fn the_same_events_are_steps() {
    with_all_of_game(|loaded, game| {
        const FOOTSTEPS: usize = 0xb18;
        let forms = &loaded.forms;
        let all = forms.footsteps.iter().map(|footstep| loaded.address(footstep.id)).collect();
        write_array(all_forms() + FOOTSTEPS, all);
        call!(game, 0x1_40e8_f510, fn());
        let ours = StepEvents::find(forms, "JumpDown,JumpFall,JumpUp,PowerArmorHardLanding");
        let tags = forms.footsteps.iter().map(|footstep| footstep.data.tag.as_str());
        let others = ["JumpDown", "jumpfall", "JUMPUP", "PowerArmorHardLanding", "footleft", "weaponFire", "Jump", "x"];
        let mut steps = [0; 2];
        for name in tags.chain(others).filter(|name| !name.is_empty()) {
            let text = std::ffi::CString::new(name).unwrap();
            let mut fixed: Address = 0;
            // `BSFixedString::BSFixedString`.
            call!(game, 0x1_41b4_1d40, fn(&mut Address, *const std::ffi::c_char) -> Address, &mut fixed, text.as_ptr());
            let event = [0, fixed];
            let is_step = call!(game, 0x1_40e8_f4d0, fn(Address, &[Address; 2]) -> bool, 0, &event);
            let is_in_air = call!(game, 0x1_40e8_f4f0, fn(Address, &Address) -> bool, 0, &fixed);
            let event = Name::new(name);
            assert_eq!([ours.is_step(event), ours.is_step_in_air(event)], [is_step, is_in_air], "{name}");
            steps[0] += usize::from(is_step);
            steps[1] += usize::from(is_in_air);
        }
        assert!(steps[0] > 50 && steps[1] >= 4, "{steps:?}");
    });
}

/// The same sound is heard of all that one can wear or use, when it is taken, put down and used.
#[test]
#[ignore = "needs the game's executable and files"]
fn things_sound_the_same() {
    with_all_of_game(|loaded, game| {
        let forms = &loaded.forms;
        let ids = (forms.armor.iter().map(|form| form.id))
            .chain(forms.weapons.iter().map(|form| form.id))
            .chain(forms.ammo.iter().map(|form| form.id))
            .chain(forms.ingestibles.iter().map(|form| form.id))
            .chain(forms.books.iter().map(|form| form.id));
        let mut heard = [0; 3];
        for id in ids {
            let noises = [(Noise::PickUp, true, false), (Noise::PutDown, false, false), (Noise::Use, true, true)];
            for (place, (noise, is_picked_up, is_used)) in noises.into_iter().enumerate() {
                let sound = call!(
                    game,
                    0x1_40d7_0ab0,
                    fn(Address, Address, bool, bool) -> Address,
                    0,
                    loaded.address(id),
                    is_picked_up,
                    is_used
                );
                let here = noise.sound(id, forms).map(|sound| sound.id);
                // The game has no usual sounds here; `form_basics` compares those.
                let own = forms.parts(id).unwrap().sounds;
                let own = own.and_then(|own| if noise == Noise::PutDown { own.put_down } else { own.pick_up });
                let is_food_used = noise == Noise::Use && forms.ingestibles.get(id).is_some();
                let here = here.filter(|_| own.is_some() || is_food_used);
                assert_eq!(here, (sound != 0).then(|| stand_ins::id_of(sound)), "{id}: {noise:?}");
                heard[place] += usize::from(sound != 0);
            }
        }
        assert!(heard.iter().all(|heard| *heard > 300), "{heard:?}");
    });
}
