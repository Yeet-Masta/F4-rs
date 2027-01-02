//! What others do when the player is put elsewhere or rests.

use std::{cell::RefCell, collections::HashMap, ffi::c_void};

use f4_gameplay::player::travel::{Order, RestMoment, Stage};
use f4_oracle::game::game;

use crate::{
    original::{Address, MANY_USERS, begin, memory, object, put},
    stand_ins::{Restored, nothing},
};

thread_local! {
    static DID: RefCell<Vec<Order>> = const { RefCell::new(Vec::new()) };
}

fn note(order: Order) {
    DID.with_borrow_mut(|did| {
        // Both lists of people can have several.
        if did.last() != Some(&order) {
            did.push(order);
        }
    });
}

mod answers {
    use super::*;

    pub unsafe extern "win64" fn stop_loading() {
        note(Order::PauseWorld);
    }

    pub unsafe extern "win64" fn resume() {
        note(Order::ResumeWorld);
    }

    pub unsafe extern "win64" fn finish_ways() {
        note(Order::FinishWays);
    }

    pub unsafe extern "win64" fn forget_obstacles(_: Address, signal: u32) {
        assert_eq!(signal, 1);
        note(Order::ForgetObstacles);
    }

    pub unsafe extern "win64" fn as_if_far(_: Address) {
        note(Order::MoveAsIfFar);
    }

    pub unsafe extern "win64" fn as_near(_: Address) {
        note(Order::MoveAsNear);
    }

    pub unsafe extern "win64" fn person(_: *const u32, found: *mut Address) -> bool {
        // SAFETY: the game passes a place for a person.
        unsafe { found.write(super::person()) };
        true
    }

    pub unsafe extern "win64" fn mover_of(_: Address) -> Address {
        let holder = memory(0x10);
        put(holder, 0, super::mover());
        holder
    }
}

fn person() -> Address {
    let person = memory(0x200);
    put(person, 0x28, MANY_USERS);
    person
}

/// Who moves somebody, with a part that is told of it too.
fn mover() -> Address {
    let mover = object(&[]);
    crate::original::set_functions(mover, 0x128, &[(2, nothing as *const c_void)]);
    mover
}

/// Each of the adapters hears each stage and moment, as the game tells them.
#[test]
#[ignore = "needs the game in private/"]
fn others_do_the_same_meanwhile() {
    /// Whether ways are found at once, and whether bumps are noticed.
    const AT_ONCE: usize = 0x1_458c_d0c1;
    const BUMPS: usize = 0x1_45aa_4720;
    const WORLD: usize = 0x1_400f_ed60;
    const BUMP_ADAPTER: usize = 0x1_40d5_16d0;
    const OBSTACLE_ADAPTER: usize = 0x1_40d5_1810;
    const WAY_ADAPTER: usize = 0x1_40d5_1870;
    const MOVER_ADAPTER: usize = 0x1_40d5_1b30;
    type Hear = unsafe extern "win64" fn(Address, *const (u32, bool), Address) -> u32;
    type Act = unsafe extern "win64" fn(Address, Address, Address) -> u32;

    let mut game = game();
    begin();
    let _replaced = Restored::replace(
        &mut game,
        &[
            // How many threads load things, which there is no need for here.
            (0x1_41b4_8700, nothing as *const c_void),
            (0x1_41ca_f2a0, nothing as *const c_void),
            (0x1_4035_de00, nothing as *const c_void),
            (0x1_41ca_45c0, nothing as *const c_void),
            (0x1_400e_57f0, nothing as *const c_void),
            (0x1_4039_2290, nothing as *const c_void),
            (0x1_4018_c5b0, answers::stop_loading as *const c_void),
            (0x1_4018_c890, answers::resume as *const c_void),
            (0x1_4253_0c50, answers::forget_obstacles as *const c_void),
            (0x1_424a_5210, answers::finish_ways as *const c_void),
            (0x1_40f2_87d0, answers::as_if_far as *const c_void),
            (0x1_40f2_8710, answers::as_near as *const c_void),
            (0x1_4002_3740, answers::person as *const c_void),
            (0x1_40da_dbf0, answers::mover_of as *const c_void),
        ],
    );
    let (bumps, people) = (memory(0x40), memory(0x400));
    put(people, 0x40, memory(0x40));
    put(people, 0x50, 2_u32);
    // SAFETY: variables of the game with these types.
    unsafe {
        game.global::<Address>(BUMPS).write(bumps);
        game.global::<Address>(crate::stand_ins::global::PEOPLE).write(people);
    }
    /// A number that a flag never has.
    const UNTOUCHED: u8 = 9;
    let hear = |tell: &dyn Fn()| {
        // SAFETY: bytes of the game.
        unsafe { game.global::<u8>(AT_ONCE).write(UNTOUCHED) };
        put(bumps, 0xa, UNTOUCHED);
        DID.take();
        tell();
        let mut did = DID.take();
        // SAFETY: as above.
        let (at_once, notices) = unsafe { (game.global::<u8>(AT_ONCE).read(), *bumps.byte_add(0xa).cast::<u8>()) };
        did.extend(match at_once {
            0 => Some(Order::FindWaysAside),
            1 => Some(Order::FindWaysAtOnce),
            _ => None,
        });
        did.extend(match notices {
            0 => Some(Order::IgnoreBumps),
            1 => Some(Order::NoticeBumps),
            _ => None,
        });
        did
    };
    let in_any_order = |orders: &[Order]| {
        let mut counts = HashMap::new();
        orders.iter().for_each(|&order| *counts.entry(order).or_insert(0) += 1);
        counts
    };
    let stages = [Stage::Leaves, Stage::PassesTime, Stage::HasPassedTime, Stage::IsThere, Stage::Arrives];
    for (number, stage) in stages.into_iter().enumerate() {
        let event = (number as u32, false);
        // Each adapter hears of it on its own.
        let theirs = hear(&|| {
            for adapter in [WORLD, BUMP_ADAPTER, OBSTACLE_ADAPTER, WAY_ADAPTER, MOVER_ADAPTER] {
                let listener = memory(0x80).wrapping_byte_add(0x20);
                // The world is the only one that is no adapter: it gets the event as its second argument too.
                // SAFETY: the signature is that of the originals.
                unsafe { game.function::<Hear>(adapter)(listener, &raw const event, listener) };
            }
        });
        assert_eq!(in_any_order(stage.orders()), in_any_order(&theirs), "{stage:?}");
    }
    // Two adapters hear of sleep and of waiting, by a function for each.
    let moments = [
        (RestMoment::Begins, [0x1_40d5_1970, 0x1_40d5_1b90]),
        (RestMoment::Begins, [0x1_40d5_1a50, 0x1_40d5_1c30]),
        (RestMoment::Ends, [0x1_40d5_19e0, 0x1_40d5_1bd0]),
        (RestMoment::Ends, [0x1_40d5_1ac0, 0x1_40d5_1c70]),
    ];
    for (moment, adapters) in moments {
        let theirs = hear(&|| {
            for adapter in adapters {
                let (listener, event) = (memory(0x80), memory(0x20));
                // SAFETY: the signature is that of the originals.
                unsafe { game.function::<Act>(adapter)(listener, event, listener) };
            }
        });
        assert_eq!(in_any_order(moment.orders()), in_any_order(&theirs), "{moment:?}");
    }
}
