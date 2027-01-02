//! What races give to the looks of their people.

use f4_oracle::{game::game, records::GameForm};

use crate::{map_entries, numbered::forms, templates::complete_people, text};

#[test]
#[ignore = "needs the game's executable and files"]
fn heads_of_races_are_the_same() {
    /// Where races have what their heads can look like, for each sex, and the sliders.
    const HEADS: usize = 0x698;
    const SLIDERS: usize = 0x648;
    /// Where heads have their parts and the groups of changes.
    const PARTS: usize = 0x30;
    const GROUPS: usize = 0x38;

    let game_forms = complete_people();
    drop(game());
    let mut counts = [0; 2];
    for race in &forms().races {
        let theirs = game_forms.get(race.id.0).unwrap();
        for sex in 0..2 {
            // SAFETY: the places and types are those of the original's classes.
            unsafe {
                let head = GameForm { address: theirs.get(HEADS + sex * 8) };
                if head.address == 0 {
                    continue;
                }
                let list = |offset| match head.get::<usize>(offset) {
                    0 => Vec::new(),
                    address => GameForm { address }.array::<usize>(0),
                };
                let parts: Vec<_> = list(PARTS).into_iter().map(|part| game_forms.id(part)).collect();
                let ours: Vec<_> = race.data.default_head_parts(sex, forms()).map(|part| part.id).collect();
                assert_eq!(ours, parts, "{} {sex}", race.id);
                counts[0] += parts.len();
                let groups = list(GROUPS).into_iter().map(|address| {
                    let group = GameForm { address };
                    (text(&group, 0).to_lowercase(), group.array::<u32>(0x20))
                });
                let ours = race.data.face_shapes(sex);
                let ours = ours.iter().map(|group| (group.name.to_lowercase(), group.sliders.clone()));
                assert_eq!(ours.collect::<Vec<_>>(), groups.collect::<Vec<_>>(), "{} {sex}", race.id);
            }
        }
        // SAFETY: as above.
        let sliders = unsafe { map_entries(theirs.address + SLIDERS, 0x10) }.into_iter().map(|entry| {
            // SAFETY: as above.
            let slider = GameForm { address: unsafe { entry.get(8) } };
            // SAFETY: as above.
            (unsafe { entry.get::<u32>(0) }, [0, 8].map(|offset| text(&slider, offset).to_lowercase()))
        });
        let mut sliders: Vec<_> = sliders.collect();
        sliders.sort();
        let ours = race.data.face_sliders();
        let ours = ours.iter().map(|(id, names)| (*id, names.clone().map(|name| name.to_lowercase())));
        let mut ours: Vec<_> = ours.collect();
        ours.sort();
        assert_eq!(ours, sliders, "{}", race.id);
        counts[1] += usize::from(race.data.sliders.is_empty() && !sliders.is_empty());
    }
    println!("{} parts of heads, {} races with the usual sliders", counts[0], counts[1]);
    assert!(counts.iter().all(|count| *count > 0));
}
