//! Borders of the owner's regions, and the music that goes with the player.

use std::{cell::RefCell, ffi::c_void};

use f4_forms::{FormId, FormType, Link, music::MusicType, region::Region};
use f4_gameplay::player::region::{MusicMessage, PlayerMusic, PlayerRegions, music};
use f4_oracle::game::game;
use f4_world::places::regions::Surroundings;
use glam::Vec2;

use crate::{
    original::{Address, Choices, MANY_USERS, begin, get, memory, put},
    plugins::owned,
    stand_ins::Restored,
};

/// Where the state of regions has its parts.
mod state {
    pub const SOUNDS: usize = 0x18;
    pub const BORDERS: usize = 0x30;
    pub const WEATHER: usize = 0x48;
    pub const MUSIC: usize = 0x50;
    pub const IS_SQUARE_WITHIN: usize = 0x60;
    pub const IS_WITHIN: usize = 0x61;
    /// How many things a list has, behind its beginning.
    pub const COUNT: usize = 0x10;
}

/// Points around the corners of all borders in the owner's plugins, in any combination of up to three regions.
#[test]
#[ignore = "needs the game in private/"]
fn points_are_within_the_same_borders() {
    const IS_BORDER: u32 = 1 << 6;
    const TEST: usize = 0x1_40f0_1c70;
    let game = game();
    begin();
    let owned = owned();
    let regions: Vec<_> = owned.forms.regions.iter().filter(|region| !region.data.areas.is_empty()).collect();
    let borders = regions.iter().filter(|region| region.flags & IS_BORDER != 0).count();
    assert!(borders > 2, "{borders} regions are borders");
    let theirs: Vec<_> = regions
        .iter()
        .map(|region| {
            let (data, version) = &owned.regions[&region.id];
            game.load_form(Region::TAG, *version, data).address
        })
        .collect();
    let mut choices = Choices::new(3);
    let mut counts = [0; 2];
    for _ in 0..20_000 {
        let chosen: Vec<_> = (0..choices.0.below(4)).map(|_| choices.0.below(regions.len() as u32) as usize).collect();
        let list: Vec<_> = chosen.iter().map(|&place| theirs[place]).collect();
        let state = memory(0x80);
        put(state, state::BORDERS, list.as_ptr());
        put(state, state::BORDERS + state::COUNT, list.len() as u32);

        let near = chosen.first().map_or(regions[0], |&place| regions[place]);
        let corners: Vec<_> = near.data.areas.iter().flat_map(|area| &area.corners).collect();
        let [first, second] = [0; 2].map(|_| Vec2::from(*choices.one_of(&corners)));
        let point = first.lerp(second, choices.one_of(&[0.0, 0.3, 0.5, 1.0])) + choices.vector(300.0).truncate();
        let at = point.extend(5.0).to_array();
        // SAFETY: the signature is that of the original, and the regions are its own.
        let is_within = unsafe {
            game.function::<unsafe extern "win64" fn(Address, *const [f32; 3]) -> bool>(TEST)(state, &raw const at)
        };
        let borders = chosen.iter().map(|&place| Link::new(regions[place].id)).collect();
        let mut ours = PlayerRegions { around: Surroundings { borders, ..Surroundings::default() } };
        assert_eq!(ours.is_within_borders(point, &owned.forms), is_within, "{point} in {chosen:?}");
        assert_eq!(get::<bool>(state, state::IS_WITHIN), ours.around.is_within_borders);
        counts[usize::from(is_within)] += 1;
    }
    assert!(counts.iter().all(|&count| count > 2000), "{counts:?}");
}

/// What goes when the player leaves a cell.
#[test]
#[ignore = "needs the game in private/"]
fn regions_end_with_the_cell() {
    const HEAR: usize = 0x1_40f0_1a80;
    let game = game();
    begin();
    let (region, music) = (Link::new(FormId(1)), Link::new(FormId(2)));
    let mut ours = PlayerRegions::default();
    ours.around = Surroundings {
        sounds: vec![f4_forms::region::RegionSound::default(); 2],
        borders: vec![region],
        weather: Some(region),
        music: Some(music),
        is_within_borders: true,
        is_square_within_borders: true,
        ..ours.around
    };
    let state = memory(0x80);
    for (list, count) in [(state::SOUNDS, 2_u32), (state::BORDERS, 1)] {
        put(state, list, memory(0x20));
        put(state, list + state::COUNT, count);
    }
    put(state, state::WEATHER, 1_usize);
    put(state, state::MUSIC, 2_usize);
    put(state, state::IS_SQUARE_WITHIN, [true; 2]);
    // Who left, which cell, and that they left.
    let event = [0_u32, 0, 1];
    // SAFETY: the signature is that of the original, which only reads the last number of the event.
    unsafe {
        game.function::<unsafe extern "win64" fn(Address, *const u32, Address) -> u32>(HEAR)(
            state,
            event.as_ptr(),
            state,
        )
    };
    ours.leave();
    let count = |list: usize| get::<u32>(state, list + state::COUNT) as usize;
    assert_eq!([ours.around.sounds.len(), ours.around.borders.len()], [count(state::SOUNDS), count(state::BORDERS)]);
    let within: [bool; 2] = get(state, state::IS_SQUARE_WITHIN);
    assert_eq!([ours.is_far_from_borders(), ours.around.is_within_borders], within);
    let lasting = [state::WEATHER, state::MUSIC].map(|place| get::<usize>(state, place) != 0);
    assert_eq!([ours.around.weather.is_some(), ours.around.music.is_some()], lasting);
}

thread_local! {
    static MESSAGES: RefCell<Vec<(u32, u32)>> = const { RefCell::new(Vec::new()) };
    /// What cells and people the game finds.
    static MUSIC: RefCell<(Address, Address, Address)> = const { RefCell::new((std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut())) };
}

mod answers {
    use super::*;

    /// The part of a kind of music that the player of music knows is behind its head.
    const PLAYED: usize = 0x20;

    pub unsafe extern "win64" fn message(message: Address) {
        let (music, kind): (Address, u32) = (get(message, 0), get(message, 8));
        // Loading a save can begin no music, which does nothing.
        if !music.is_null() {
            let number = get(music.wrapping_byte_sub(PLAYED), 0x14);
            MESSAGES.with_borrow_mut(|messages| messages.push((kind, number)));
        }
    }

    pub unsafe extern "win64" fn person(_: Address, found: *mut Address) -> bool {
        let person = MUSIC.with_borrow(|known| known.0);
        // The game lets go of them each time.
        put(person, 0x28, MANY_USERS);
        // SAFETY: the game passes a place for a person.
        unsafe { found.write(person) };
        true
    }

    pub unsafe extern "win64" fn cell(_: u32) -> Address {
        MUSIC.with_borrow(|known| known.1)
    }

    pub unsafe extern "win64" fn music_of(_: Address) -> Address {
        MUSIC.with_borrow(|known| known.2)
    }

    pub unsafe extern "win64" fn read_number(_: Address, number: *mut u32) -> bool {
        // SAFETY: the game passes a place for a number.
        unsafe { number.write(1) };
        true
    }

    pub unsafe extern "win64" fn itself(object: Address) -> Address {
        object
    }
}

/// The player goes from cell to cell, dies, loads a save and begins anew, 5,000 times.
#[test]
#[ignore = "needs the game in private/"]
fn music_follows_the_player() {
    const ENTER: usize = 0x1_40e8_ff20;
    const DIE: usize = 0x1_40e9_0030;
    const LOAD: usize = 0x1_40e9_0190;
    const REVERT: usize = 0x1_40e9_0120;
    type Hear = unsafe extern "win64" fn(Address, Address, Address) -> u32;
    let mut game = game();
    begin();
    let _replaced = Restored::replace(
        &mut game,
        &[
            (0x1_4248_6d40, answers::message as *const c_void),
            (0x1_4002_3870, answers::person as *const c_void),
            (0x1_4015_2c90, answers::cell as *const c_void),
            (0x1_403b_50f0, answers::music_of as *const c_void),
            (0x1_4082_fd90, answers::music_of as *const c_void),
            (0x1_40d0_6bc0, answers::read_number as *const c_void),
            (0x1_4293_6c62, answers::itself as *const c_void),
        ],
    );
    let kinds: Vec<_> = (0..4_u32)
        .map(|number| {
            let kind = memory(0x80);
            put(kind, 0x14, number + 1);
            put(kind, 0x28, number & 1);
            kind
        })
        .collect();
    let (changer, cell) = (memory(0x40), memory(0x40));
    let people = [0; 2].map(|_| memory(0x100));
    people.iter().for_each(|&person| put(person, 0x28, MANY_USERS));
    put(changer, 0x10, people[0]);
    put(cell, 0x1a, 0x3f_u8);
    let event = memory(0x20);
    let mut ours = PlayerMusic::default();
    let mut choices = Choices::new(4);
    for step in 0..5_000 {
        let chosen = choices.one_in(4).then_some(None).unwrap_or_else(|| Some(choices.0.below(4)));
        let kind = chosen.map_or(std::ptr::null_mut(), |number| kinds[number as usize]);
        let link = chosen.map(|number| Link::<MusicType>::new(FormId(number + 1)));
        let (who, is_coming) = (usize::from(choices.one_in(4)), !choices.one_in(4));
        let known = |cell| MUSIC.replace((people[who], cell, kind));
        put(event, 8, u32::from(!is_coming));
        // SAFETY: the signatures are those of the originals. What hears of a death is a part of the whole.
        let messages = unsafe {
            match choices.0.below(8) {
                0 => {
                    known(cell);
                    game.function::<Hear>(DIE)(changer.wrapping_byte_add(8), event, event);
                    let music = link.zip(chosen).map(|(link, number)| (link, number & 1));
                    music::on_death(music).filter(|_| who == 0).into_iter().collect()
                }
                1 => {
                    known(kind);
                    game.function::<unsafe extern "win64" fn(Address, Address)>(LOAD)(changer, event);
                    ours.load(link)
                }
                2 => {
                    game.function::<unsafe extern "win64" fn(Address)>(REVERT)(changer);
                    ours.stop().into_iter().collect()
                }
                _ => {
                    known(cell);
                    game.function::<Hear>(ENTER)(changer, event, event);
                    if who == 0 && is_coming { ours.enter(link) } else { Vec::new() }
                }
            }
        };
        let messages: Vec<_> = messages
            .into_iter()
            .map(|message| match message {
                MusicMessage::Begin(music) => (0, music.id.0),
                MusicMessage::End(music) => (1, music.id.0),
                MusicMessage::Stop(music) => (2, music.id.0),
            })
            .collect();
        assert_eq!(messages, MESSAGES.take(), "step {step}");
        let last: Address = get(changer, 0x18);
        let last = (!last.is_null()).then(|| FormId(get(last, 0x14)));
        assert_eq!(ours.of_cell().map(|music| music.id), last, "step {step}");
    }
}
