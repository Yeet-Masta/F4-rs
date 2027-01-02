//! Changes of the face by their numbers.

use std::ffi::CString;

use f4_forms::{
    Link,
    head::HeadPart,
    race::{RaceNumbers, face},
};
use f4_oracle::{game::game, records::GameForm};

use crate::{loaded::loaded, races, text};

/// Where the game's races have what heads can look like, and where that has its parts, groups and regions.
const HEADS: usize = 0x698;
const PARTS: usize = 0x30;
const GROUPS: usize = 0x38;
const REGIONS: usize = 0x40;
/// Numbers of changes that are looked for besides those of the race.
const LOW: std::ops::Range<u32> = 0..40;

#[test]
#[ignore = "needs the game's executable and files"]
fn changes_of_the_face_are_found_alike() {
    const CHOICE: usize = 0x1_4060_6590;
    const GROUP_OF_CHOICE: usize = 0x1_4060_4da0;
    const GROUP_OF_CHOICE_FOR_SEX: usize = 0x1_4060_4e20;
    const GROUP_OF_SLIDER: usize = 0x1_4060_4e80;
    const SLIDER: usize = 0x1_4060_4490;
    const REGION: usize = 0x1_4060_4a90;
    const REGION_AT: usize = 0x1_4060_4a50;
    const PART_OF_KIND: usize = 0x1_4060_2bf0;
    const HAS_PART: usize = 0x1_4060_3140;

    let (loaded, game) = (loaded(), game());
    let mut counts = [0; 6];
    for (race, theirs) in races() {
        // The lists of the game, by sex. `2-who-appears` has the changes that races have without saying so.
        // SAFETY: the places are those of the original's classes. Lists without entries can be missing.
        let list = |sex: usize, offset: usize| unsafe {
            let head: usize = theirs.get(HEADS + sex * 8);
            let list = if head == 0 { 0 } else { GameForm { address: head }.get(offset) };
            if list == 0 { Vec::new() } else { GameForm { address: list }.array::<usize>(0) }
        };
        // SAFETY: the callers name functions with these arguments.
        let ask = |function, what: u32| unsafe {
            game.function::<unsafe extern "win64" fn(usize, u32) -> usize>(function)(theirs.address, what)
        };
        // SAFETY: as above.
        let ask_for = |function, sex: usize, what: usize| unsafe {
            let ask = game.function::<unsafe extern "win64" fn(usize, i32, usize) -> usize>(function);
            ask(theirs.address, sex as i32, what)
        };
        let groups = [list(0, GROUPS), list(1, GROUPS)];
        let place_of =
            |sex: usize, group| race.data.heads[sex].shapes.iter().position(|other| std::ptr::eq(other, group));
        let all_groups = || race.data.heads.iter().flat_map(|head| &head.shapes);
        let ids: Vec<_> = all_groups().flat_map(|group| &group.choices).map(|choice| choice.id).chain(LOW).collect();
        for id in ids {
            let (ours, choice) = (race.data.face_shape(id), ask(CHOICE, id));
            assert_eq!(ours.is_some(), choice != 0, "{} {id}", race.id);
            let place =
                ours.and_then(|(group, _)| [0, 1].into_iter().find_map(|sex| Some(groups[sex][place_of(sex, group)?])));
            assert_eq!(place.unwrap_or(0), ask(GROUP_OF_CHOICE, id), "{} {id}", race.id);
            if let Some((group, ours)) = ours {
                let theirs = GameForm { address: choice };
                // SAFETY: the game's change is in the list of its group, which has 0x20 bytes for each.
                let (first, number) =
                    unsafe { (GameForm { address: place.unwrap() }.get::<usize>(8), theirs.get::<u32>(0x1c)) };
                let index = group.choices.iter().position(|other| std::ptr::eq(other, ours)).unwrap();
                assert_eq!((first + index * 0x20, ours.id), (choice, number));
                counts[0] += 1;
            }
            for (sex, groups) in groups.iter().enumerate() {
                let ours = race.data.heads[sex].shape(id).map(|(group, _)| groups[place_of(sex, group).unwrap()]);
                let theirs = ask_for(GROUP_OF_CHOICE_FOR_SEX, sex, id as usize);
                assert_eq!(ours.unwrap_or(0), theirs, "{} {sex} {id}", race.id);
            }
        }

        let has_usual = race.data.sliders.is_empty() && race.data.numbers.flags & RaceNumbers::HAS_FACE_SKELETON != 0;
        for id in LOW.filter(|_| !has_usual) {
            for (sex, groups) in groups.iter().enumerate() {
                let ours = face::group_of_slider(&race.data.heads[sex].shapes, id);
                let ours = ours.map_or(0, |group| groups[place_of(sex, group).unwrap()]);
                assert_eq!(ours, ask_for(GROUP_OF_SLIDER, sex, id as usize), "{} {sex} {id}", race.id);
                counts[1] += usize::from(ours != 0);
            }
            let theirs = ask(SLIDER, id);
            // SAFETY: a slider begins with two names.
            let names = (theirs != 0)
                .then(|| [0, 8].map(|offset| unsafe { text(&game, &GameForm { address: theirs }, offset) }));
            let ours =
                face::slider(&race.data.sliders, id).map(|names| names.each_ref().map(|name| name.to_lowercase()));
            assert_eq!(ours, names, "{} {id}", race.id);
            counts[2] += usize::from(theirs != 0);
        }

        for sex in 0..2 {
            let regions = list(sex, REGIONS);
            let ours = &race.data.heads[sex];
            assert_eq!(regions.len(), ours.regions.len(), "{} {sex}", race.id);
            for (index, region) in ours.regions.iter().enumerate() {
                assert_eq!(regions[index], ask_for(REGION_AT, sex, index));
                // The names of the owner's races are in other files. Here they are only numbers.
                if region.title.is_empty() || !region.title.bytes().all(|byte| byte.is_ascii_alphabetic()) {
                    continue;
                }
                let name = CString::new(region.title.to_uppercase()).unwrap();
                let found = ask_for(REGION, sex, name.as_ptr().addr());
                let ours =
                    ours.regions.iter().position(|other| std::ptr::eq(other, ours.region(&region.title).unwrap()));
                assert_eq!(regions[ours.unwrap()], found, "{} {sex} {index}", race.id);
                counts[3] += 1;
            }
            assert_eq!(ask_for(REGION, sex, c"no such region".as_ptr().addr()), 0);
            assert!(ours.region("no such region").is_none());

            let parts = list(sex, PARTS);
            let links = || parts.iter().map(|part| Link::<HeadPart>::new(loaded.id(*part).unwrap()));
            for part in &parts {
                assert_eq!(ask_for(HAS_PART, sex, *part) as u8, 1);
            }
            for kind in 0..10 {
                let ours = face::part_of_kind(links(), kind, &loaded.forms);
                let theirs = ask_for(PART_OF_KIND, sex, kind as usize);
                assert_eq!(ours.map(|part| part.id), loaded.id(theirs), "{} {sex} {kind}", race.id);
                counts[4] += usize::from(theirs != 0);
            }
            counts[5] += parts.len();
        }
    }
    println!("{counts:?}");
    assert!(counts.iter().all(|count| *count > 20));
}
