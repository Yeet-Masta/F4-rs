//! The links of races after the game has followed them.

use f4_forms::{FormType, Link, quest::Quest, race::Burst};
use f4_oracle::game::game;

use crate::{loaded::loaded, races};

/// Links of races lead to the forms that the port finds, and to nothing where it finds nothing: no form, or one of
/// another type.
#[test]
#[ignore = "needs the game's executable and files"]
fn races_link_to_the_same_forms() {
    /// Whether there is a link, and the address of the form that it leads to.
    fn to<T: FormType>(link: Option<Link<T>>) -> (bool, usize) {
        (link.is_some(), loaded().target(link))
    }
    /// Where the numbers of a race begin.
    const NUMBERS: usize = 0x180;

    drop((loaded(), game()));
    let [mut found, mut missing] = [0; 2];
    for (race, theirs) in races() {
        let data = &race.data;
        let numbers = &data.numbers;
        let dialogue = data.dialogue.map(|quest| Link::<Quest>::new(quest.id));
        let mut links = vec![
            (0x368, to(data.voices[0])),
            (0x370, to(data.voices[1])),
            (0x378, to(data.body_part_data)),
            (0x3a8, to(data.blood)),
            (0x3b0, to(data.lost_limb)),
            (0x3b8, to(data.meat_cap)),
            (0x3c0, to(data.meat_collar)),
            (0x3c8, to(data.open_sound)),
            (0x3d0, to(data.close_sound)),
            (0x5f8, to(data.unarmed)),
            (0x600, to(data.face_race)),
            (0x608, to(data.armor_race)),
            (0x610, to(dialogue)),
            (NUMBERS + 0xe8, to(numbers.part_explosion)),
        ];
        links.extend(data.part_values.iter().enumerate().map(|(part, value)| (0x4d8 + part * 8, to(*value))));
        links.extend(data.movements.iter().enumerate().map(|(way, movement)| (0x678 + way * 8, to(*movement))));
        for (Burst { explosion, debris, impacts, .. }, place) in
            [(numbers.crippled, 0x88), (numbers.dismembered, 0xa8), (numbers.exploded, 0xc8)]
        {
            let forms = [to(explosion), to(debris), to(impacts)];
            links.extend(forms.into_iter().enumerate().map(|(link, form)| (NUMBERS + place + link * 8, form)));
        }
        for (place, (is_there, form)) in links {
            // SAFETY: the places are those of pointers in the original's class.
            assert_eq!(unsafe { theirs.get::<usize>(place) }, form, "{} {place:x}", race.id);
            found += usize::from(form != 0);
            missing += usize::from(is_there && form == 0);
        }
    }
    println!("{found} links, {missing} to nothing");
    assert!(found > 1000 && missing > 100);
}
