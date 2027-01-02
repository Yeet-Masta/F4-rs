//! Which plugins have a record of a form.

use f4_core::random::Random;
use f4_formats::plugin::Tag;
use f4_forms::form::sources::Sources;

use super::{Object, alone, call, memory, read, write};

#[test]
#[ignore = "needs the game's executable"]
fn plugins_of_a_form_are_the_same() {
    const SET_FILE: usize = 0x1_4015_3710;
    const FILE: usize = 0x1_4015_3690;
    const LAST_FILE: usize = 0x1_4015_36c0;
    const LAST_MASTER: usize = 0x1_4015_36f0;
    const MASTER: usize = 0x1_4015_1420;
    const PLACE: usize = 0x1_4015_0ef0;
    /// Where a form has its plugins. The list begins with their addresses, and then has their number.
    const FILES: usize = 8;
    /// The size of a plugin, and where it has its flags, of which the first is that of masters.
    const FILE_SIZE: usize = 0x600;
    const FILE_FLAGS: usize = 0x334;

    let game = alone();
    let plugins: Vec<Object> = (0..12).map(|_| memory(FILE_SIZE)).collect();
    plugins.iter().step_by(2).for_each(|&plugin| write(plugin, FILE_FLAGS, 1_u32));
    let is_master = |plugin: Object| read::<u32>(plugin, FILE_FLAGS) & 1 != 0;
    let mut random = Random::new(4);
    let mut most = 0;
    for _ in 0..300 {
        let form = game.create_form(Tag(*b"GLOB")).unwrap().address;
        write(form, FILES, 0_usize);
        let mut ours = Sources::default();
        for _ in 0..12 {
            if ours.all().is_empty() || random.below(5) != 0 {
                // Mostly in order, as plugins are read.
                let plugin = plugins[random.below(plugins.len() as u32) as usize];
                ours.add(plugin, is_master);
                call!(game, SET_FILE, fn(Object, Object), form, plugin);
            } else {
                ours.remove_last();
                call!(game, SET_FILE, fn(Object, Object), form, 0);
            }
            let list: Object = read(form, FILES);
            let count = if list == 0 { 0 } else { read::<u32>(list, 8) as usize };
            let theirs: Vec<Object> = (0..count).map(|place| read(read(list, 0), place * 8)).collect();
            assert_eq!(ours.all(), theirs);
            most = most.max(count);

            let or_none = |plugin: Option<Object>| plugin.unwrap_or(0);
            let file = |place: i32| call!(game, FILE, fn(Object, i32) -> Object, form, place);
            assert_eq!((file(-1), file(20)), (or_none(ours.last()), or_none(ours.last())));
            assert_eq!(file(0), or_none(ours.all().first().copied()));
            assert_eq!(call!(game, LAST_FILE, fn(Object) -> Object, form), or_none(ours.last()));
            assert_eq!(call!(game, LAST_MASTER, fn(Object) -> Object, form), or_none(ours.last_master(is_master)));
            let first = call!(game, MASTER, fn(Object, bool) -> Object, form + FILES, true);
            assert_eq!(first, or_none(ours.first_master(is_master)));
            if count > 0 {
                let plugin = plugins[random.below(plugins.len() as u32) as usize];
                let place = ours.all().iter().position(|&other| other == plugin).unwrap_or(count);
                assert_eq!(call!(game, PLACE, fn(Object, Object) -> u32, list, plugin), place as u32);
            }
        }
    }
    assert!(most >= 5, "{most}");
}
