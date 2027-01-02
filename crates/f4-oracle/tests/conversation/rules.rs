//! Rules about one person at one moment.

use f4_ai::{
    conversation::{
        Talks, can_be_spoken_to, can_speak,
        greeting::{can_approach_player, is_player_free},
        meeting::Step,
        occasions,
    },
    life::{KnockedDown, LifeState},
};
use f4_core::random::Random;
use f4_oracle::game::Game;

use crate::{
    original::{self, Function, read, set_bits, write, zeros},
    passing::Both,
    street::{CROWD, once_in, pick},
};

/// Everybody at once: whether somebody is able to speak, by all that matters for it, and the letters of all occasions.
pub fn stay_the_same(game: &Game) {
    const IS_PARALYZED: u32 = 1 << 31;
    const CAN_SPEAK: u32 = 1 << 13;
    /// How many ways there are to lie on the ground or not, which are numbers in a row.
    const KNOCKED: u8 = 9;
    /// How many occasions the game knows.
    const OCCASIONS: u32 = 125;

    extern "win64" fn is_dead(who: usize, _: bool) -> bool {
        let number = read::<u32>(who + 0x130) >> 17 & 0xf;
        LifeState::ALL.iter().any(|life| u32::from(life.number()) == number && life.is_dead())
    }

    let [actor, table] = [0x500, 0x1000].map(zeros);
    write(actor, table);
    write(table + 0x600, is_dead as Function);
    for is_paralyzed in [false, true] {
        for number in 0..KNOCKED {
            let knocked = KnockedDown::from_number(number);
            for life in LifeState::ALL {
                write(actor + 0x2d0, if is_paralyzed { IS_PARALYZED } else { 0 });
                write(actor + 0x130, u32::from(life.number()) << 17 | u32::from(number) << 21);
                // SAFETY: the signature is that of `Actor::SetCanSpeak`, which reads and writes these places.
                unsafe { game.function::<unsafe extern "win64" fn(usize)>(0x1_40db_b370)(actor) };
                let theirs = read::<u32>(actor + 0x43c) & CAN_SPEAK != 0;
                assert_eq!(can_speak(is_paralyzed, knocked, life), theirs, "{is_paralyzed} {knocked:?} {life:?}");
            }
        }
    }

    for number in 0..OCCASIONS {
        let letters = original::occasion(number);
        assert_eq!(occasions::by_number(number), Some(letters));
        assert_eq!(occasions::number(letters), Some(number));
    }
    assert_eq!(occasions::by_number(OCCASIONS), None);
}

/// What people do about a dead body, and whether they can go to the player.
pub fn hold(both: &mut Both<'_, '_>, random: &mut Random, seed: u32) {
    type WithSomebody = unsafe extern "win64" fn(usize, usize);
    type Asks = unsafe extern "win64" fn(usize, usize) -> bool;
    /// Flags of what somebody does: that they have begun with it.
    const DOES: usize = 0xde;
    const HAS_BEGUN: u8 = 2;
    const KILLER: usize = 0x384;

    let keys = both.ours.keys;
    let who = 1 + random.below(CROWD as u32 - 1) as usize;
    let (key, it) = (keys[who], original::body(who));
    let [is_killer, has_begun] = [(); 2].map(|()| once_in(random, 2));
    let corpse = both.ours.crowd[who].target;
    if let Some(corpse) = corpse {
        write(original::body(corpse).actor + KILLER, if is_killer { who as u32 + 1 } else { 0 });
    }
    set_bits(it.process + DOES, HAS_BEGUN, has_begun);
    both.compare(
        format_args!("{who} and the body of {corpse:?}, {is_killer} {has_begun}"),
        seed,
        |_, stage| {
            if Talks::mourn(stage, key, corpse.map(|corpse| keys[corpse]), is_killer, has_begun) {
                Step::IsDone
            } else {
                Step::GoesOn
            }
        },
        |stage, _| {
            // SAFETY: the signature is that of `AIProcess::ProcessGreetDead_High`.
            unsafe { stage.game.function::<WithSomebody>(0x1_40e5_c830)(it.process, it.actor) };
            original::take_step()
        },
    );

    let own = pick(random, &[None, None, Some(false), Some(true)]);
    original::set_own_speech(own);
    let race_speaks = both.ours.crowd[who].person.race_speaks;
    // SAFETY: the signature is that of `Actor::CanTalk`.
    let theirs =
        unsafe { both.stage.game.function::<unsafe extern "win64" fn(usize) -> bool>(0x1_40d8_89d0)(it.actor) };
    assert_eq!(can_be_spoken_to(own, race_speaks), theirs, "{own:?}, {race_speaks}");

    let depth = pick(random, &[0.0, 0.5, 0.874, 0.875, 1.0]);
    original::set_depth(depth);
    let person = both.ours.crowd[who].person;
    let player = both.ours.crowd[0].person;
    both.compare(
        format_args!("{person:#?} goes to {player:#?}, {depth}"),
        seed,
        |_, stage| (can_approach_player(stage, key, depth), is_player_free(stage)),
        |stage, _| {
            // SAFETY: the signatures are those of `AIProcess::CanForceGreet` and `PlayerCharacter::GetCanForceGreet`.
            unsafe {
                (
                    stage.game.function::<Asks>(0x1_40e3_c770)(it.process, it.actor),
                    stage.game.function::<Asks>(0x1_40ea_6a00)(original::body(0).actor, 0),
                )
            }
        },
    );
}
