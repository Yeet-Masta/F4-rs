//! How fast people of a race move.

use f4_core::name::Name;
use f4_forms::{
    Link,
    movement::{MovementType, names::MovementNames},
    race::movement::Way,
};
use f4_oracle::game::game;

use crate::{GameName, loaded::loaded, races};

const SPEEDS: usize = 28;

#[test]
#[ignore = "needs the game's executable and files"]
fn races_move_at_the_same_speeds() {
    const TOP_SPEEDS: usize = 0x1_4060_2a40;
    const TYPE_FOR_RACE: usize = 0x1_4060_29d0;
    const TYPE_FOR_WAY: usize = 0x1_4060_2ac0;
    /// The size of `Movement::TypeData`: a name, the speeds and two more numbers.
    const TYPE_SIZE: usize = 0x80;

    let (loaded, game) = (loaded(), game());
    let (mut own, mut usual) = (0, 0);
    for (race, theirs) in races() {
        for movement in &loaded.forms.movement_types {
            let (link, address) = (Link::new(movement.id), loaded.address(movement.id));
            let mut speeds = [0_f32; SPEEDS];
            // SAFETY: the signature is that of the original, which fills the speeds.
            let is_there = unsafe {
                let ask = game.function::<unsafe extern "win64" fn(usize, usize, *mut f32) -> bool>(TOP_SPEEDS);
                ask(theirs.address, address, speeds.as_mut_ptr())
            };
            let ours = race.data.top_speeds(link, &loaded.forms).unwrap();
            assert!(is_there);
            assert_eq!(ours.as_flattened(), speeds, "{} {}", race.id, movement.id);
            own += usize::from(*ours != movement.data.speeds);

            // The name is that of the game's form, which the original would let go.
            let mut data = [0_u64; TYPE_SIZE / 8];
            let ours = race.data.movement_type(link, &loaded.forms).unwrap();
            // SAFETY: as above. An empty name is a null pointer.
            let name = unsafe {
                let ask = game.function::<unsafe extern "win64" fn(usize, usize, *mut u64) -> bool>(TYPE_FOR_RACE);
                assert!(ask(theirs.address, address, data.as_mut_ptr()));
                game.text(data.as_ptr().addr())
            };
            assert_eq!(ours.name.to_lowercase(), name.to_lowercase());
            let numbers: Vec<_> = data[1..].iter().flat_map(|pair| [*pair as u32, (pair >> 32) as u32]).collect();
            let expected = ours.speeds.as_flattened().iter().chain([&ours.float_height, &ours.flight_angle_gain]);
            assert_eq!(expected.map(|number| number.to_bits()).collect::<Vec<_>>(), numbers[..30], "{}", race.id);
        }
        for way in Way::ALL {
            // SAFETY: the signature is that of the original.
            let theirs = unsafe {
                let ask = game.function::<unsafe extern "win64" fn(usize, i32) -> usize>(TYPE_FOR_WAY);
                ask(theirs.address, way as i32)
            };
            let ours = race.data.movement(way, &loaded.forms).map(|movement| movement.id);
            assert_eq!(ours, loaded.id(theirs), "{} {way:?}", race.id);
            usual += usize::from(race.data.movements[way as usize].map(|own| own.id) != ours);
        }
    }
    println!("{own} speeds of their own, {usual} usual types");
    assert!(own > 100 && usual > 100);
}

#[test]
#[ignore = "needs the game's executable and files"]
fn names_mean_the_same_movement_types() {
    const TYPE_OF_NAME: usize = 0x1_4056_cf30;
    const IS_DELETED: u32 = 1 << 5;

    let (loaded, game) = (loaded(), game());
    let mut forms = f4_forms::Forms::default();
    forms.movement_types = loaded.forms.movement_types.clone();
    let names = MovementNames::new(&forms);
    let [mut shared, mut gone] = [0; 2];
    let all = forms.movement_types.iter().map(|form| form.data.name.as_str());
    for name in all.chain(["npcdefault", "Made Up", "no such name", ""]) {
        let theirs = GameName::new(&game, name);
        // SAFETY: the signature is that of the original.
        let ask =
            || unsafe { game.function::<unsafe extern "win64" fn(usize) -> usize>(TYPE_OF_NAME)(theirs.address()) };
        let ours = names.get(Name::new(name)).map(|link: Link<MovementType>| link.id);
        assert_eq!(ours, loaded.id(ask()), "{name}");
        let same = forms.movement_types.iter().filter(|form| form.data.name.eq_ignore_ascii_case(name));
        shared += usize::from(same.count() > 1);

        // One that a plugin takes out of the game later.
        let Some(found) = ours else {
            gone += 1;
            continue;
        };
        let flags = (loaded.address(found) + 0x10) as *mut u32;
        // SAFETY: all forms have their flags there, and nothing else reads them now.
        unsafe { *flags |= IS_DELETED };
        assert_eq!(ask(), 0);
        // SAFETY: as above.
        unsafe { *flags &= !IS_DELETED };
    }
    // The last one with a name can be deleted, and then an earlier one counts.
    let hides = forms.movement_types.iter().filter(|form| form.is_deleted()).count();
    println!("{shared} shared names, {gone} without a type, {hides} deleted types");
    assert!(shared > 10 && gone > 1 && hides > 5);
}
