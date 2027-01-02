//! Changes that are applied to an object without a part, and how much room parts need.

use f4_core::random::Random;
use f4_forms::{
    FormId, FormType,
    added::AddedEntries,
    draw::{Draw, DrawSettings, Levels},
    equipment::{Armor, Weapon},
    instance::{Assembly, MadeArmor, MadePerson, MadeWeapon},
    person::Person,
    template::{Operation, PropertyChange},
};
use f4_oracle::{game::Game, records::GameForm};

use super::{Instance, first_value_of, objects, same_armor, same_person, same_weapon, seed_game, with_forms};

/// The parts and the changes of a `BGSMod::Container`, and how many there are.
type Contents = [usize; 3];

/// Where a part has its container.
const CONTAINER: usize = 0x88;

/// What the container of a part has in the game.
fn contents(game: &Game, part: usize) -> Contents {
    let mut contents = [0; 3];
    // SAFETY: the signature of `BGSMod::Container::GetData`, and the place of the container of a part.
    unsafe {
        let read: unsafe extern "win64" fn(usize, *mut Contents) = game.function(0x1_4004_e6a0);
        read(part + CONTAINER, &raw mut contents);
    }
    contents
}

#[test]
#[ignore = "needs the game's executable and files"]
fn parts_need_the_same_room() {
    with_forms(|loaded, game, _| {
        let forms = &loaded.forms;
        let mut largest = 0;
        for part in &forms.parts {
            let contents = contents(game, loaded.address(part.id));
            let size = |address| {
                // SAFETY: the signature of `GetSaveSize` of `Container::Data` and of `Attachment::Mod::Data`.
                unsafe {
                    game.function::<unsafe extern "win64" fn(*const Contents) -> u32>(address)(&raw const contents)
                }
            };
            let ours = [part.data.modifications.saved_size(forms), part.data.saved_size(forms)];
            assert_eq!(ours.map(|size| size as u32), [size(0x1_4004_a490), size(0x1_402f_1830)], "{}", part.id);
            largest = largest.max(ours[0]);
        }
        println!("{} parts, {largest} bytes at most", forms.parts.len());
        assert!(largest > 1000);
    });
}

/// The changes of a part as the game has them: it has sorted them by what they do.
fn sorted(changes: &[PropertyChange]) -> Vec<PropertyChange> {
    let mut changes = changes.to_vec();
    changes.sort_by_key(|change| match change.operation {
        Operation::Set => 0,
        Operation::Multiply => 1,
        Operation::Add => 2,
        Operation::Other => 3,
    });
    changes
}

/// Applies the changes of a part to an object that the game makes for that.
fn changed<'a>(game: &'a Game, object: usize, [_, changes, counts]: Contents, times: usize) -> Instance<'a> {
    /// The other `TESBoundObject::ApplyMods`.
    const APPLY: usize = 0x1_4032_4540;
    let mut address = 0;
    for _ in 0..times {
        // SAFETY: the signature is that of the original, which makes the object if there is none.
        unsafe {
            let apply: unsafe extern "win64" fn(usize, &mut usize, usize, u32) = game.function(APPLY);
            apply(object, &mut address, changes, (counts >> 32) as u32);
        }
    }
    Instance { game, address }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn single_changes_are_applied_the_same() {
    with_forms(|loaded, game, set_level| {
        let forms = &loaded.forms;
        game.settings::<DrawSettings>(0);
        set_level(5);
        let draw = Draw {
            forms,
            added: &AddedEntries::default(),
            globals: &first_value_of(loaded),
            settings: DrawSettings::default(),
            special_keyword: None,
            player_level: 5,
            is_limited_to_player: false,
            levels: Levels::AllBelow,
        };
        let objects: Vec<FormId> = objects(loaded).into_iter().map(|(id, ..)| id).collect();
        let of_type = |tag| objects.iter().copied().filter(|&id| forms.type_of(id) == Some(tag)).collect::<Vec<_>>();
        let objects = [Weapon::TAG, Armor::TAG, Person::TAG].map(|tag| (tag, of_type(tag)));
        let mut random = Random::new(1);
        let mut counts = [0; 3];
        let parts: Vec<_> = forms.parts.iter().filter(|part| !part.data.modifications.changes.is_empty()).collect();
        for (place, part) in parts.iter().cycle().take(4000).enumerate() {
            for (kind, (tag, objects)) in objects.iter().enumerate() {
                if part.data.target.is_some_and(|target| target != *tag) {
                    continue;
                }
                let id = objects[random.below(objects.len() as u32) as usize];
                let times = 1 + place % 2;
                let changes = sorted(&part.data.modifications.changes);
                let contents = contents(game, loaded.address(part.id));
                seed_game(game, place as u32);
                let object = GameForm { address: loaded.address(id) };
                let instance = changed(game, object.address, contents, times);
                let theirs = GameForm { address: instance.address };
                let (assembly, mut dice) = (Assembly::default(), Random::new(place as u32));
                match kind {
                    0 => {
                        let mut ours = MadeWeapon::new(forms.weapons.get(id).unwrap(), &assembly, forms);
                        (0..times).for_each(|_| ours.change(&changes, forms));
                        same_weapon(&ours, &theirs, &object, loaded);
                    }
                    1 => {
                        let mut ours = MadeArmor::new(forms.armor.get(id).unwrap(), &assembly, forms);
                        (0..times).for_each(|_| ours.change(&changes, forms));
                        same_armor(&ours, &theirs, &object, loaded);
                    }
                    _ => {
                        let person = forms.people.get(id).unwrap();
                        let mut ours = MadePerson::new(person, &assembly, &draw, &mut dice);
                        (0..times).for_each(|_| ours.change(&changes, &draw, &mut dice));
                        same_person(&ours, &theirs, loaded);
                    }
                }
                counts[kind] += 1;
            }
        }
        println!("{counts:?} weapons, pieces of armor and people");
        assert!(counts.iter().all(|&count| count > 100));
    });
}
