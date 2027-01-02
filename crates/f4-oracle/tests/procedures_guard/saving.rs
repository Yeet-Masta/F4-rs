//! What saves have of these procedures: the game reads our bytes, and writes them again.

use f4_ai::packages::{
    places::Nearness,
    tree::{
        guard::{
            flee::Flee,
            flight::{Hover, Orbit, Trip},
            grab::Grab,
            saves::{TravelArchive, WayArchive},
            stay_away::StayAway,
            watch::{Guard, KeepAnEyeOn},
        },
        walk::order::WayKey,
    },
};
use f4_core::random::Random;
use f4_formats::Result;
use f4_oracle::game::Game;
use f4_save::{Reader, Writer};
use glam::Vec3;

use super::stage::call;
use super::stage::{
    COUNT, Model, Object, POSITION_IN_LOADED, apply, chance, loaded, read, reading, room, saved, stage, things, write,
    written,
};

/// The bytes that the game has for no way, and for somebody who travels but has not begun.
///
/// A way needs the lists that the game makes for a whole save, so none is in here.
struct Archive {
    no_way: Vec<u8>,
    travel: Vec<u8>,
}

/// The place of `SaveGame` and `LoadGame` in the table of functions of what is remembered.
const SAVE: usize = 6 * 8;
const LOAD: usize = 7 * 8;
const NEW_STAY_AWAY: usize = 0x1_4002_7a80;

fn write_state(game: &Game, state: Object) -> Vec<u8> {
    let save: usize = read(read(state, 0), SAVE);
    written(|buffer| call!(game, save, fn(Object, Object, Object), state, buffer, 0))
}

impl Archive {
    fn new(game: &Game) -> Self {
        const NEW_TRAVEL: usize = 0x1_4070_2640;
        /// Three numbers, no avoided references, and two switches come before the way.
        const BEFORE: usize = 12 + 1 + 2;
        let state = room(8);
        call!(game, NEW_STAY_AWAY, fn(Object) -> Object, state);
        let no_way = write_state(game, state).split_off(BEFORE);
        let travel = room(8);
        call!(game, NEW_TRAVEL, fn(Object) -> Object, travel);
        let travel = write_state(game, travel);
        Self { no_way, travel }
    }
}

impl WayArchive for Archive {
    fn save_way(&self, way: Option<WayKey>, writer: &mut Writer<'_>) {
        assert_eq!(way, None);
        writer.bytes(&self.no_way);
    }

    fn load_way(&self, reader: &mut Reader<'_>) -> Result<Option<WayKey>> {
        assert_eq!(reader.bytes(self.no_way.len())?, self.no_way);
        Ok(None)
    }
}

impl TravelArchive for Archive {
    type Travel = ();

    fn save_travel(&self, (): &(), writer: &mut Writer<'_>) {
        writer.bytes(&self.travel);
    }

    fn load_travel(&self, reader: &mut Reader<'_>) -> Result<()> {
        assert_eq!(reader.bytes(self.travel.len())?, self.travel);
        Ok(())
    }
}

/// Lets the game read our bytes into something new, and write it.
fn again(game: &Game, new: impl FnOnce(Object), ours: &[u8]) -> Vec<u8> {
    let state = room(0x10);
    new(state);
    let buffer = reading(ours);
    let load: usize = read(read(state, 0), LOAD);
    call!(game, load, fn(Object, Object, Object), state, buffer.address(), 0);
    assert_eq!(buffer.get::<u32>(POSITION_IN_LOADED) as usize, ours.len());
    write_state(game, state)
}

#[test]
#[ignore = "needs private/kit and private/pdb"]
fn saves_are_the_same() {
    let game = stage();
    let archive = Archive::new(&game);
    assert!(!archive.no_way.is_empty() && !archive.travel.is_empty());
    let new = |address: usize| {
        move |state: Object, game: &Game| {
            call!(game, address, fn(Object) -> Object, state);
        }
    };
    for seed in 1..1000 {
        let mut random = Random::new(seed);
        let nearness = game.settings::<Nearness>(0);
        let mut model = Model::new(&mut random);
        model.things.iter_mut().for_each(|thing| thing.is_gone = false);
        apply(&model);
        let world = &model;
        let key =
            |random: &mut Random| (!chance(random, 3)).then(|| things().keys[random.below(COUNT as u32) as usize]);
        let area = |random: &mut Random| (!chance(random, 3)).then(|| model.any_area(random, &nearness));
        let switch = |random: &mut Random| chance(random, 2);
        let number = |random: &mut Random| random.between(-100.0, 3000.0);
        let some = random.below(5) as usize;
        let avoided = things().keys[random.below(4) as usize..][..some].iter().copied().collect();
        let r = &mut random;

        let flee = Flee {
            goal: area(r),
            travel: switch(r).then_some(()),
            way: None,
            unused_position: Vec3::new(number(r), number(r), number(r)),
            distance: number(r),
            goal_radius: number(r),
            avoided_radius: number(r),
            silence: number(r),
            longest_distance: number(r),
            avoided,
            door: key(r),
            refuge: key(r),
            has_escaped: switch(r),
            finds_own_goal: switch(r),
        };
        let bytes = saved(|writer| flee.save(world, &archive, writer));
        assert_eq!(again(&game, |state| new(0x1_406d_4580)(state, &game), &bytes), bytes, "{flee:?}");
        assert_eq!(loaded(&bytes, |reader| Flee::load(world, &archive, reader)).unwrap(), flee);

        let stay = StayAway {
            avoided: flee.avoided.clone(),
            distance: number(r),
            goal_radius: number(r),
            avoided_radius: number(r),
            is_quiet: switch(r),
            faces_danger: switch(r),
        };
        let bytes = saved(|writer| stay.save(world, &archive, writer));
        assert_eq!(again(&game, |state| new(NEW_STAY_AWAY)(state, &game), &bytes), bytes, "{stay:?}");
        assert_eq!(loaded(&bytes, |reader| StayAway::load(world, &archive, reader)).unwrap(), stay);

        // The game only writes that there is a way if it has found it again, so these have none.
        let hover = Hover { area: area(r), trip: Trip::None };
        let bytes = saved(|writer| hover.save(world, writer));
        assert_eq!(again(&game, |state| new(0x1_406e_5f60)(state, &game), &bytes), bytes, "{hover:?}");
        assert_eq!(loaded(&bytes, |reader| Hover::load(world, reader)).unwrap(), hover);

        let orbit = Orbit { area: area(r), trip: Trip::None, begins_in_air: switch(r) };
        let bytes = saved(|writer| orbit.save(world, writer));
        assert_eq!(again(&game, |state| new(0x1_406e_af80)(state, &game), &bytes), bytes, "{orbit:?}");
        assert_eq!(loaded(&bytes, |reader| Orbit::load(world, reader)).unwrap(), orbit);

        let grab = Grab { target: key(r), way: None, begins_in_air: switch(r), is_grabbing: switch(r) };
        let bytes = saved(|writer| grab.save(world, &archive, writer));
        assert_eq!(again(&game, |state| new(0x1_406d_9550)(state, &game), &bytes), bytes, "{grab:?}");
        assert_eq!(loaded(&bytes, |reader| Grab::load(world, &archive, reader)).unwrap(), grab);

        let guard =
            Guard { warned_area: area(r), guarded_area: area(r), attacked_area: area(r), warning_place: area(r) };
        let bytes = saved(|writer| guard.save(world, writer));
        assert_eq!(again(&game, |state| new(0x1_406e_2420)(state, &game), &bytes), bytes, "{guard:?}");
        assert_eq!(loaded(&bytes, |reader| Guard::load(world, reader)).unwrap(), guard);

        const KEEP_AN_EYE_ON: usize = 0x1_42cf_0408 - 0x30;
        let eye = KeepAnEyeOn { observed_area: area(r), final_area: area(r) };
        let bytes = saved(|writer| eye.save(world, writer));
        assert_eq!(again(&game, |state| write(state, 0, KEEP_AN_EYE_ON), &bytes), bytes, "{eye:?}");
        assert_eq!(loaded(&bytes, |reader| KeepAnEyeOn::load(world, reader)).unwrap(), eye);
    }
}
