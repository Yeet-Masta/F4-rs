//! Timers and time stamps.

use f4_oracle::{
    assert_same,
    game::{Game, game},
    numbers::{many_cases, number, same},
};
use f4_save::{FormNumbers, Reader, Writer};
use f4_world::{Clock, TimeStamp, Timer};
use proptest::prelude::*;

use crate::buffer::{Loading, Saving};

/// Where the game has the seconds of its clock.
const CLOCK: usize = 0x1_45ac_7a08;

/// `AITimer`: start and length.
type Original = [f32; 2];

fn clock(game: &Game, seconds: f32) -> Clock {
    // SAFETY: the game has a number there.
    unsafe { *game.global::<f32>(CLOCK) = seconds };
    let mut clock = Clock::default();
    clock.advance(seconds);
    clock
}

fn timer(length: Option<f32>, start: f32) -> (Timer, Original) {
    match length {
        Some(length) => {
            let mut clock = Clock::default();
            clock.advance(start);
            (Timer::start(length, clock), [start, length])
        }
        None => (Timer::STOPPED, [f32::MIN; 2]),
    }
}

fn written(write: impl FnOnce(&mut Writer<'_>)) -> Vec<u8> {
    let mut numbers = FormNumbers::default();
    let mut writer = Writer::new(&mut numbers);
    write(&mut writer);
    writer.finish()
}

/// Any number of seconds, and often one of a few, so that two are sometimes the same.
fn seconds() -> impl Strategy<Value = f32> {
    prop_oneof![number(), (0u8..4).prop_map(f32::from)]
}

proptest! {
    #![proptest_config(many_cases())]

    #[test]
    #[ignore = "needs the game's executable"]
    fn timers(
        [start, other_start, now, later] in [seconds(), seconds(), seconds(), seconds()],
        [length, other_length] in [proptest::option::of(seconds()), proptest::option::of(seconds())],
    ) {
        let game = game();
        let now = clock(&game, now);
        let (ours, original) = timer(length, start);
        let (other, mut other_original) = timer(other_length, other_start);
        // SAFETY: the signatures of `ElapsedTimePercent`, `MergeObjects`, `SaveGame` and `LoadGame` of `AITimer`.
        unsafe {
            let part: unsafe extern "win64" fn(&Original) -> f32 = game.function(0x1411d01e0);
            assert_same!(ours.part(now), part(&original));

            let mut saving = Saving::new();
            let save: unsafe extern "win64" fn(&Original, &mut Saving) = game.function(0x140e8f060);
            save(&original, &mut saving);
            let saved = written(|writer| ours.save(writer, now));
            prop_assert_eq!(&*saved, saving.written());

            let later = clock(&game, later);
            let mut loaded = [0.0; 2];
            let load: unsafe extern "win64" fn(&mut Original, &mut Loading<'_>) = game.function(0x140e8f110);
            load(&mut loaded, &mut Loading::new(&saved));
            let ours_loaded = Timer::load(&mut Reader::new(&saved, &FormNumbers::default(), 0), later).unwrap();
            assert_same!(ours_loaded.part(later), part(&loaded));
            prop_assert_eq!(ours_loaded.is_started(), loaded[1] > f32::MIN);

            let merge: unsafe extern "win64" fn(usize, &mut Original, &Original) = game.function(0x1409bbbd0);
            merge(0, &mut other_original, &original);
            let sooner = other.sooner(ours);
            save(&other_original, { saving = Saving::new(); &mut saving });
            prop_assert_eq!(&*written(|writer| sooner.save(writer, later)), saving.written());
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn time_stamps([at, other, now] in [seconds(), seconds(), seconds()], is_moment: bool) {
        let game = game();
        let stamp = |seconds| TimeStamp::now(clock(&game, seconds));
        let (ours, original) = if is_moment { (stamp(at), at) } else { (TimeStamp::NEVER, f32::MIN) };
        let ours_other = stamp(other);
        let now = clock(&game, now);
        // SAFETY: the signatures of `ElapsedTime`, `MergeObjects`, `SaveGame` and `LoadGame` of `AITimeStamp`.
        unsafe {
            let elapsed: unsafe extern "win64" fn(&f32) -> f32 = game.function(0x14002a890);
            assert_same!(ours.elapsed(now), elapsed(&original));
            let (mut later, merge): (_, unsafe extern "win64" fn(usize, &mut f32, &f32)) =
                (original, game.function(0x14088d800));
            merge(0, &mut later, &other);
            assert_same!(ours.later(ours_other).elapsed(now), elapsed(&later));

            let mut saving = Saving::new();
            let save: unsafe extern "win64" fn(&f32, &mut Saving) = game.function(0x140e8f180);
            save(&original, &mut saving);
            let saved = written(|writer| ours.save(writer, now));
            prop_assert_eq!(&*saved, saving.written());
            let mut loaded = 0.0;
            let load: unsafe extern "win64" fn(&mut f32, &mut Loading<'_>) = game.function(0x140e8f200);
            load(&mut loaded, &mut Loading::new(&saved));
            let ours = TimeStamp::load(&mut Reader::new(&saved, &FormNumbers::default(), 0), now).unwrap();
            prop_assert!(same(ours.elapsed(now), elapsed(&loaded)));
        }
    }
}
