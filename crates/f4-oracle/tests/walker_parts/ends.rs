//! What is added to a step, and what is remembered of it, in both programs.

use std::{cell::RefCell, ffi::c_void};

use f4_navigation::{
    controller::{drift::Drift, last::LastStep},
    walk::{Motion, Step, correction::Nudge, saved::Saved},
};
use f4_oracle::game::{Game, game};
use glam::Vec3;

use super::{
    original::{
        Address, Choices, begin, bits, call, get, is_complete, memory, object, part, put, set_body, state_with,
    },
    streams::{Loading, Saving, read, write},
};

/// Whether two vectors are the same, but for the game's other formula for sines.
fn is_close(ours: Vec3, theirs: Vec3, length: f32) -> bool {
    /// By which part of the length of a vector a rotation can be off.
    const TOLERANCE: f32 = 1e-6;
    ours.abs_diff_eq(theirs, TOLERANCE * length)
}

thread_local! {
    static NUDGES: RefCell<Vec<Nudge>> = const { RefCell::new(Vec::new()) };
}

mod answers {
    use super::*;

    /// Writes how a part moves somebody: `MovementTweenerAgentOutputData`.
    pub unsafe extern "win64" fn nudge(part: Address, _: Address, place: Address) {
        let nudge = NUDGES.with_borrow(|nudges| nudges[get::<u32>(part, 0x20) as usize]);
        put(place, 0, nudge.translation.to_array());
        put(place, 12, nudge.rotation.to_array());
    }

    pub unsafe extern "win64" fn ignore(_: Address, _: Address, _: Address) {}
}

/// What the game writes of one of its stages, and whether it is the same after reading it.
fn saved_by_game(game: &Game, [save, load]: [usize; 2], stage: Address) -> Vec<u8> {
    let save = || {
        let saving = Saving::new(game);
        // SAFETY: the function takes a stage and a stream.
        unsafe { game.function::<unsafe extern "win64" fn(Address, Address)>(save)(stage, saving.stream) };
        saving.written()
    };
    let bytes = save();
    let loading = Loading::new(game, &bytes, 68);
    // SAFETY: as above.
    unsafe { game.function::<unsafe extern "win64" fn(Address, Address)>(load)(stage, loading.stream) };
    assert_eq!(loading.place(), bytes.len());
    assert_eq!(save(), bytes);
    bytes
}

#[test]
#[ignore = "needs the game's executable"]
fn nudges_add_up_in_the_same_way() {
    /// Where the game's stage has its parts, and who notes what each does.
    const PARTS: usize = 0xe8;
    const NOTES: usize = 0x108;
    /// How many bytes the totals have, at the end of what is saved.
    const TOTALS: usize = 40;
    let game = game();
    let mut pushed = 0;
    for seed in 0..3_000 {
        begin();
        let choices = &mut Choices::new(seed);
        let stage = memory(0x140);
        call!(game, 0x1_424f_6470, (Address) -> Address, stage);
        put(stage, 0x10, object(&state_with(&[])));
        put(stage, NOTES, object(&[(1, answers::ignore as *const c_void)]));
        let mut ours = Drift::default();
        ours.restart();
        call!(game, 0x1_424f_6840, (Address), stage);
        for step in 0..20 {
            let (body, seconds) = (choices.body(), choices.seconds());
            set_body(&body);
            let count = choices.0.below(4);
            let nudges: Vec<_> = (0..count)
                .map(|_| Nudge { translation: choices.vector(30.0), rotation: choices.vector(0.5) })
                .collect();
            NUDGES.replace(nudges.clone());
            if choices.one_in(10) {
                ours.restart();
                call!(game, 0x1_424f_6840, (Address), stage);
            }
            let list = memory(8 * 4);
            for number in 0..count {
                let part = object(&[(2, answers::nudge as *const c_void)]);
                put(part, 0x20, number);
                put(list, 8 * number as usize, part);
            }
            put(stage, PARTS, list);
            put(stage, PARTS + 0x10, count);
            let (plan, result) = (memory(0x40), memory(0x20));
            put(plan, 0x30, seconds);
            call!(game, 0x1_424f_6e80, (Address, Address, Address), stage, plan, result);
            let push = ours.next(&nudges, &body, seconds);
            let theirs = get::<Vec3>(result, 0);
            let fastest = nudges.iter().map(|nudge| nudge.translation.length()).sum::<f32>() / seconds;
            assert!(is_close(push.velocity, theirs, fastest), "{seed} {step}: {push:?} {theirs} {nudges:?}");
            assert_eq!(bits(push.turn), bits(get::<Vec3>(result, 12)), "{seed} {step}: {nudges:?}");
            pushed += u32::from(count > 0);

            let speeds = memory(0x20);
            call!(game, 0x1_424f_6a50, (Address, Address, Address) -> bool, part(stage, 0x20), speeds, part(speeds, 12));
            if count > 0 {
                assert_eq!(get::<[u32; 3]>(speeds, 0), get::<[u32; 3]>(result, 0), "{seed} {step}");
                assert_eq!(ours.velocity(), push.velocity, "{seed} {step}");
            }
            assert_eq!(ours.turn().to_bits(), get::<u32>(speeds, 12), "{seed} {step}");
        }
        let theirs = saved_by_game(&game, [0x1_424f_6cf0, 0x1_424f_6db0], stage);
        let theirs = &theirs[theirs.len() - TOTALS..];
        let mut again = Drift::default();
        read(theirs, 68, |input| again.visit(input));
        assert_eq!(write(|output| again.visit(output)), theirs, "{seed}");
        assert_eq!((again.total, again.turn()), (ours.total, ours.turn()), "{seed}");
        let fastest = ours.velocity().length().max(1.0);
        // Two nudges can nearly cancel each other out, so this is wider than above.
        assert!(is_close(again.velocity(), ours.velocity(), 30.0 * fastest), "{seed}: {again:?} {ours:?}");
        assert!(is_complete(), "{seed}");
    }
    assert!(pushed > 40_000, "{pushed}");
}

#[test]
#[ignore = "needs the game's executable"]
fn the_last_step_is_remembered_in_the_same_way() {
    /// Where the game has what the stages before have found out.
    const MOTION: usize = 0xf0;
    /// Where the stage has the parts that others ask for where a step leads, and tell how far it really did.
    const DESTINATION: usize = 0x18;
    const STORE: usize = 0x20;
    let game = game();
    for seed in 0..20_000 {
        begin();
        let choices = &mut Choices::new(seed);
        let stage = memory(0xc0);
        call!(game, 0x1_4253_9210, (Address) -> Address, stage);
        put(stage, 0x10, object(&state_with(&[])));
        let body = choices.body();
        set_body(&body);
        let (motion, turn) = (Motion { direction: choices.vector(3.2), speed: choices.speed() }, choices.vector(4.0));
        let seconds = choices.seconds();
        let data = memory(0x140);
        put(data, MOTION, motion.direction.to_array());
        put(data, MOTION + 0x10, turn.to_array());
        put(data, MOTION + 0x20, motion.speed);
        put(data, MOTION + 0x30, seconds);
        call!(game, 0x1_4253_9570, (Address, Address), stage, data);
        let mut ours = LastStep::new(Step { motion, turn }, &body, seconds);
        if choices.one_in(3) {
            let way = choices.vector(30.0);
            ours.way = Some(way);
            call!(game, 0x1_4253_9c30, (Address, &[f32; 3]), part(stage, STORE), &way.to_array());
        }
        let place = memory(0x10);
        call!(game, 0x1_4253_9980, (Address, Address), part(stage, DESTINATION), place);
        let way = ours.way.map_or(motion.speed * seconds, Vec3::length);
        let (destination, theirs) = (ours.destination(), get::<Vec3>(place, 0));
        assert!(
            is_close(destination, theirs, body.position.length() + way),
            "{seed}: {destination} {theirs} {ours:?}"
        );

        let theirs = saved_by_game(&game, [0x1_4253_96a0, 0x1_4253_97e0], stage);
        let bytes = write(|output| ours.visit(output));
        assert_eq!(bytes, theirs, "{seed}: {ours:?}");
        let mut again = LastStep::default();
        read(&bytes, 68, |input| again.visit(input));
        assert_eq!(again, ours);
        assert!(is_complete(), "{seed}");
    }
}
