//! Which dead bodies go, and who is on the list of the living.

use std::cell::RefCell;

use f4_ai::life::{Body, BodyLimits, BodyRemover, BodyTraits, LifeState, Living};
use f4_core::random::Random;
use f4_oracle::game::game;
use f4_world::ActorKey;
use slotmap::SlotMap;

use super::{
    original::{CROWD, PROCESS_SIZE, Patch, at, crowd_member, place, prepare, write, zeros},
    stage::{PEOPLE, attention, chance},
};

/// Places in `ProcessLists`: the seconds until the next look, who is looked at most closely, and who lives.
const SECONDS: usize = 0x1c;
const CLOSE: usize = 0x40;
const LIVING: usize = 0x180;

/// The list of all handles, and the bit of one that is used.
const HANDLES: usize = 0x1_438c_d030;
const IS_USED: u32 = 1 << 26;

/// The most people here.
const MOST: usize = 45;

thread_local!(static GONE: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) });

extern "win64" fn vanish(_: usize, actor: usize) {
    GONE.with_borrow_mut(|gone| gone.push(actor));
}

extern "win64" fn is_quest_object(actor: usize) -> bool {
    crowd_member(actor).expect("somebody from here").is_for_quest
}

extern "win64" fn nothing() -> usize {
    0
}

/// The list of things that are only there while somebody is: one with one thing, or an empty one.
extern "win64" fn others(actor: usize) -> *const u64 {
    static LISTS: [[u64; 2]; 2] = [[0, 0], [1, 0]];
    LISTS[usize::from(crowd_member(actor).expect("somebody from here").enables_others)].as_ptr()
}

extern "win64" fn has_alias(extra: usize, kind: u8) -> bool {
    // Here, the address of the actor is where others have their extra data.
    kind == 0x88 && crowd_member(extra).expect("somebody from here").has_alias
}

fn random_body(random: &mut Random) -> BodyTraits {
    let is_plain = chance(random, 2);
    let mut flag = || !is_plain && chance(random, 8);
    BodyTraits {
        is_fading: flag(),
        is_for_quest: flag(),
        is_unique: flag(),
        has_alias: flag(),
        is_placed_dead: flag(),
        has_terminal: flag(),
        enables_others: flag(),
        state: if chance(random, 3) { LifeState::ALL[random.below(9) as usize] } else { LifeState::Dead },
        attention: if is_plain { Some(f4_save::actor::Attention::High) } else { attention(random) },
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn the_same_bodies_go() {
    const UPDATE: usize = 0x1_40f0_58c0;
    const IS_BUSY: usize = 0x1_45aa_4258;
    let mut game = game();
    prepare(&mut game);
    let _patch = Patch::stand_ins(
        &mut game,
        &[
            (0x1_40e4_4bf0, vanish as _),
            (0x1_403f_5d50, is_quest_object as _),
            (0x1_403f_5d70, nothing as _),
            (0x1_4002_3f30, has_alias as _),
            (0x1_4048_2070, others as _),
            (0x1_4015_47a0, nothing as _),
        ],
    );
    let mut random = Random::new(41);
    let people: Vec<[usize; 5]> =
        (0..MOST).map(|_| [zeros(0x490), zeros(PROCESS_SIZE + 8), zeros(0x5a0), zeros(0x400), zeros(0x10)]).collect();
    let mut made = SlotMap::<ActorKey, ()>::with_key();
    let keys: Vec<ActorKey> = people.iter().map(|_| made.insert(())).collect();
    let (lists, handles) = (zeros(0x400), zeros(4 * MOST));
    let mut gone = [0usize; 2];
    for case in 0..6_000u32 {
        let limits: BodyLimits = game.settings(if case % 2 == 0 { 0 } else { case });
        let mut ours = BodyRemover::default();
        let count = random.below(MOST as u32 + 1) as usize;
        let mut close = Vec::new();
        let mut crowd = Vec::new();
        for (index, &[actor, process, high, base, _]) in people.iter().take(count).enumerate() {
            let body = random_body(&mut random);
            let has_faded_out = chance(&mut random, 10);
            let dead_seconds = if chance(&mut random, 8) { 0.0 } else { random.between(-5.0, 90.0).round() };
            crowd.push((actor, body));
            let is_close = body.attention == Some(f4_save::actor::Attention::High);
            // SAFETY: the places of the original's fields.
            unsafe {
                write(actor + place::COUNT, 100u32);
                write(actor + place::FORM_FLAGS, u32::from(has_faded_out) << 21);
                write(actor + 0x100, actor);
                write(actor + place::POSTURE, u32::from(body.state.number()) << 17);
                write(actor + place::BASE, base);
                write(base + 0x70, u32::from(body.is_unique) << 5);
                write(base + 0x210, usize::from(body.has_terminal));
                write(actor + place::PROCESS, if body.attention.is_some() { process } else { 0 });
                write(process + 0xdf, body.attention.map_or(0, |attention| attention as u8));
                write(process + 0x10, if is_close { high } else { 0 });
                write(process + PROCESS_SIZE, actor);
                write(high + 0x3dc, -dead_seconds);
                write(handles + 4 * index, (PEOPLE + index) as u32 + 1);
            }
            if !has_faded_out {
                let dead_seconds = body.may_be_removed().then_some(dead_seconds);
                close.push(Body { actor: keys[index], dead_seconds });
            }
        }
        CROWD.set(crowd);
        // SAFETY: an array of the game has its data and its length there.
        unsafe {
            write(lists + SECONDS, 0.0f32);
            write(lists + CLOSE, handles);
            write(lists + CLOSE + 0x10, count as u32);
        }
        for step in 0..4 {
            let seconds = random.between(0.0, 12.0);
            let is_busy = chance(&mut random, 2);
            GONE.take();
            // SAFETY: a number of the game, and the function has this signature.
            unsafe {
                *game.global::<u32>(IS_BUSY) = u32::from(is_busy);
                game.function::<unsafe extern "win64" fn(usize, f32)>(UPDATE)(lists, seconds);
            }
            let theirs: Vec<ActorKey> = GONE
                .take()
                .into_iter()
                .map(|actor| keys[people.iter().position(|parts| parts[0] == actor).expect("somebody from here")])
                .collect();
            let removed = ours.update(seconds, is_busy, &close, &limits);
            assert_eq!(theirs, removed, "case {case}, step {step}: {seconds}, {is_busy}, {close:?}, {limits:?}");
            gone[usize::from(is_busy)] += removed.len();
        }
    }
    CROWD.take();
    assert!(gone.iter().all(|count| *count > 500), "{gone:?}");
}

/// Reads a list of the game: the first handle is in the list itself, and each has a pointer to the next one.
fn handles(list: usize) -> Vec<u32> {
    let mut handles = Vec::new();
    let mut node = list;
    while node != 0 {
        // SAFETY: a node has both there.
        let (handle, next): (u32, usize) = unsafe { (at(node), at(node + 0x8)) };
        if handle != 0 {
            handles.push(handle);
        }
        node = next;
    }
    handles
}

#[test]
#[ignore = "needs the game's executable"]
fn the_same_people_live() {
    let mut game = game();
    let cast = prepare(&mut game);
    let _patch = Patch::originals(&[0x1_40f0_6310]);
    let mut random = Random::new(43);
    let mut made = SlotMap::<ActorKey, ()>::with_key();
    let keys: [ActorKey; PEOPLE] = std::array::from_fn(|_| made.insert(()));
    let key_of = |handle: u32| keys[handle as usize - 1];
    let (lists, close) = (zeros(0x400), zeros(4 * PEOPLE));
    for case in 0..2_000 {
        let states: [LifeState; PEOPLE] = std::array::from_fn(|_| LifeState::ALL[random.below(9) as usize]);
        let count = random.below(PEOPLE as u32 + 1) as usize;
        // SAFETY: the places of the original's fields, and the function has this signature.
        unsafe {
            for (place_, (actor, state)) in cast.addresses().iter().zip(states).enumerate() {
                // To add somebody, the game looks itself whether the handle is good: in the list of all handles, and in
                // the count of the actor, whose upper bits are the handle's number.
                let handle = place_ as u32 + 1;
                write(actor + place::COUNT, handle << 11 | 100);
                let entry = HANDLES + 0x10 * handle as usize;
                write(entry, handle | IS_USED);
                write(entry + 0x8, actor + place::COUNT - 0x8);
                write(actor + place::POSTURE, u32::from(state.number()) << 17);
                write(close + 4 * place_, place_ as u32 + 1);
            }
            write(lists + CLOSE, close);
            write(lists + CLOSE + 0x10, count as u32);
            game.function::<unsafe extern "win64" fn(usize)>(0x1_40f0_6330)(lists);
        }
        let mut ours = Living::new(keys.into_iter().zip(states).take(count));
        for step in 0..12 {
            let theirs: Vec<ActorKey> = handles(lists + LIVING).into_iter().map(key_of).collect();
            assert_eq!(theirs, ours.actors(), "case {case}, step {step}");
            let handle = random.below(PEOPLE as u32) + 1;
            // SAFETY: the functions have these signatures.
            unsafe {
                if chance(&mut random, 2) {
                    game.function::<unsafe extern "win64" fn(usize, &u32)>(0x1_40f0_6210)(lists, &handle);
                    ours.add(key_of(handle));
                } else {
                    game.function::<unsafe extern "win64" fn(usize, &u32)>(0x1_40f0_6310)(lists, &handle);
                    ours.remove(key_of(handle));
                }
            }
        }
    }
    for handle in 1..=PEOPLE {
        // SAFETY: as above.
        unsafe { write(HANDLES + 0x10 * handle, [0u64; 2]) };
    }
}
