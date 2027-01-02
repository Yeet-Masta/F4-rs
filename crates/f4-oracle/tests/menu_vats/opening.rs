//! The key for V.A.T.S. while the menu is closed, who can use it, and who is seen.

use std::{cell::Cell, ffi::c_void};

use f4_core::random::Random;
use f4_gameplay::vats::targets::TargetSettings;
use f4_oracle::game::{Game, game};
use f4_platform::input::{
    buttons::{Button, Device},
    event::Press,
    layers::{Actions, Features, Layers, Sender},
};
use f4_ui::{
    menus::vats::{self, Pixels, Settings, Standing},
    objects::color::GameColors,
};

use super::{
    Address, call,
    ours::Engine,
    pair::Pair,
    read,
    stand_ins::with_stand_ins,
    theirs::{self, STAND_INS},
    world::{PEOPLE, World, set_world, world},
    write, zeros,
};

/// The bits of state that a stand-in gives: what the player does, and what is forbidden.
#[derive(Clone, Copy, Default)]
struct Facts {
    standing: Standing,
    forbidden: [u32; 2],
    is_open: bool,
    /// What the physics say of a line of sight: 1 for a result, 2 for none yet, and whether it hits something, and that
    /// is the target.
    ray: (u32, bool, bool),
}

thread_local!(static FACTS: Cell<Facts> = const { Cell::new(Facts { standing: Standing { rests: false, rides: false, swims: false }, forbidden: [0; 2], is_open: false, ray: (1, false, false) }) });

mod stand_ins {
    use super::*;

    pub extern "win64" fn rests() -> u32 {
        u32::from(FACTS.get().standing.rests) * 3
    }
    pub extern "win64" fn rides() -> bool {
        FACTS.get().standing.rides
    }
    pub extern "win64" fn swims(_: Address, state: u32) -> bool {
        assert_eq!(state, 0x400, "swimming");
        FACTS.get().standing.swims
    }
    pub extern "win64" fn allows_actions(_: Address, actions: u32) -> bool {
        FACTS.get().forbidden[0] & actions == 0
    }
    pub extern "win64" fn allows_features(_: Address, features: u32) -> bool {
        FACTS.get().forbidden[1] & features == 0
    }
    pub extern "win64" fn is_open() -> bool {
        FACTS.get().is_open
    }
    thread_local!(pub static OPEN: Cell<&'static str> = const { Cell::new("") });
    pub extern "win64" fn is_open_by_name(_: Address, name: &Address) -> bool {
        theirs::text(*name) == OPEN.get()
    }
    pub extern "win64" fn send(_: Address, kind: u32, number: u32) {
        assert_eq!(number, 4, "what says that the player looks around first");
        theirs::log(format!("send VATSMenu {kind} around"));
    }
    pub extern "win64" fn sees_somebody() -> bool {
        world(|world| world.sees_somebody)
    }
    pub extern "win64" fn ray_result(_: Address, _: Address) -> u32 {
        FACTS.get().ray.0
    }
    pub extern "win64" fn hits() -> bool {
        FACTS.get().ray.1
    }
    /// An object of the physics whose parts only have to be there.
    pub extern "win64" fn physics() -> Address {
        thread_local!(static OBJECT: Address = {
            let object = zeros(0x1000);
            write(object, 0x60, zeros(0x1000));
            object
        });
        OBJECT.with(|object| *object)
    }
    thread_local!(pub static TARGET: Cell<Address> = const { Cell::new(0) });
    pub extern "win64" fn who_is_hit() -> Address {
        if FACTS.get().ray.2 { TARGET.get() } else { 1 }
    }
    pub extern "win64" fn nothing() -> usize {
        0
    }
}

/// Runs something with the game, whose functions are replaced by those of the other tests, or by these.
fn with_game(more: &[(usize, *const c_void)], without: &[usize], action: impl FnOnce(&Game)) {
    super::owned::owned();
    let others = STAND_INS
        .iter()
        .filter(|(address, _)| !without.contains(address) && more.iter().all(|(other, _)| other != address));
    let all: Vec<_> = others.chain(more).copied().collect();
    with_stand_ins(&mut game(), &all, |game| {
        theirs::prepare(game);
        theirs::take_log();
        action(game);
    });
}

const CAN_CHOOSE: usize = 0x1_40bd_5630;

#[test]
#[ignore = "needs the game's executable and plugins"]
fn the_same_players_can_use_it() {
    let more = [
        (0x1_4002_4370, stand_ins::rides as *const c_void),
        (0x1_40e2_3070, stand_ins::swims as *const c_void),
        (0x1_41b2_0ce0, stand_ins::allows_actions as *const c_void),
        (0x1_41b2_0d70, stand_ins::allows_features as *const c_void),
    ];
    with_game(&more, &[CAN_CHOOSE], |game| {
        theirs::let_player_rest(stand_ins::rests as *const c_void);
        let mut random = Random::new(1);
        set_world(World::new(&mut random));
        let mut count = 0;
        for _ in 0..2000 {
            let [rests, rides, swims] = [(); 3].map(|()| random.below(5) == 0);
            let standing = Standing { rests, rides, swims };
            let bits = |random: &mut Random| random.number() & random.number() & random.number();
            let forbidden = [bits(&mut random), bits(&mut random)];
            FACTS.set(Facts { standing, forbidden, ..Facts::default() });
            let theirs = call!(game, 0x1_40bd_5630, fn() -> bool);

            let mut layers = Layers::default();
            let layer = layers.allocate("").unwrap();
            layers.set_actions(layer, Actions::from_bits_retain(forbidden[0]), false, Sender::Menu);
            layers.set_features(layer, Features::from_bits_retain(forbidden[1]), false, Sender::Menu);
            assert_eq!(standing.allows(&layers), theirs, "{standing:?} {forbidden:x?}");
            count += u32::from(theirs);
        }
        assert!((400..1600).contains(&count), "{count}");
    });
}

#[test]
#[ignore = "needs the game's executable and plugins"]
fn the_key_does_the_same() {
    let more = [
        (0x1_4204_2160, stand_ins::is_open as *const c_void),
        (0x1_4204_f590, stand_ins::send as *const c_void),
        // Whether an actor can be a target. There are no projectiles here.
        (0x1_40bd_4740, stand_ins::sees_somebody as *const c_void),
    ];
    with_game(&more, &[], |game| {
        /// Where the game has everybody near, and everything that flies.
        const NEAR: usize = 0x1_458c_ee98;
        const FLYING: usize = 0x1_458d_32f0;
        const ANNOUNCES_CRITICAL: usize = 0x1_4378_2bc8;
        let near: Address = read(NEAR, 0);
        write(near, 0x40, zeros(0x10));
        write(near, 0x50, 1_u32);
        write(FLYING, 0, zeros(0x1000));
        let mut random = Random::new(1);
        let settings: Settings = game.settings(0);
        let mut engine = Engine::new(game, settings, GameColors::default());
        let mut opened = [0; 2];
        set_world(World::new(&mut random));
        theirs::empty_search();
        for step in 0..4000 {
            world(|world| {
                world.find(&mut random);
                world.can_choose = random.below(6) != 0;
                world.sees_somebody = random.below(4) != 0;
                world.is_waiting = random.below(3) == 0;
                world.charge = if random.below(3) == 0 { 100.0 } else { random.unit() * 100.0 };
                world.saved = random.below(2);
            });
            theirs::show_world();
            FACTS.set(Facts { is_open: random.below(3) == 0, ..Facts::default() });
            let is_open = FACTS.get().is_open;
            if !is_open && random.below(2) == 0 {
                let (value, held) = [(1.0, 0.0), (1.0, 0.24), (1.0, 0.25), (1.0, 0.5), (0.0, 0.1), (0.0, 0.0)]
                    [random.below(6) as usize];
                let press = Press { device: Device::Keyboard, button: Button(81), value, held };
                vats::press(&press, &mut engine);
                let event = zeros(0x40);
                write(event, 0x38, [value, held]);
                call!(game, 0x1_40bd_3c90, fn(Address), event);
            }
            vats::follow_search(&mut engine, is_open);
            call!(game, 0x1_40bd_4530, fn());
            let (ours, theirs) = (engine.take_log(), theirs::take_log());
            assert_eq!(ours, theirs, "{step}");
            assert_eq!(engine.announces_critical, read::<u8>(ANNOUNCES_CRITICAL, 0) != 0, "{step}");
            opened[0] += ours.iter().filter(|line| *line == "send VATSMenu 1").count();
            opened[1] += ours.iter().filter(|line| *line == "send VATSMenu 1 around").count();
            if random.below(4) == 0 {
                // As when the critical hit was heard.
                engine.announces_critical = false;
                write(ANNOUNCES_CRITICAL, 0, false);
            }
            if random.below(4) == 0 {
                engine.forget_search();
                theirs::empty_search();
            }
        }
        println!("opened {opened:?} times, with a target and to look around");
        assert!(opened.iter().all(|&count| count > 100), "{opened:?}");
    });
}

#[test]
#[ignore = "needs the game's executable and plugins"]
fn the_same_people_are_seen() {
    let more = [
        (0x1_41db_cea0, stand_ins::ray_result as *const c_void),
        (0x1_41db_f500, stand_ins::hits as *const c_void),
        (0x1_41db_f580, stand_ins::nothing as *const c_void),
        (0x1_403b_49a0, stand_ins::physics as *const c_void),
        (0x1_4063_baf0, stand_ins::who_is_hit as *const c_void),
    ];
    with_game(&more, &[0x1_40be_7790], |game| {
        const IS_SEEN: usize = 0x1c;
        const ALL: usize = 0x98;
        let mut random = Random::new(1);
        set_world(World::new(&mut random));
        let mut count = [0; 2];
        for number in 0..20_000 {
            theirs::show_world();
            let settings: TargetSettings = game.settings(if number % 2 == 0 { 0 } else { number });
            let all = 1 + random.below(if number % 3 == 0 { 30 } else { 5000 });
            let pixels = Pixels { all, seen: 1 + random.below(all + 3) / (1 + random.below(20)) };
            let effect = zeros(0xa8);
            write(effect, ALL, [pixels.all, pixels.seen]);
            let who = random.below(PEOPLE as u32) as usize;
            stand_ins::TARGET.set(theirs::address_of(who));
            let ray = (1, random.below(3) != 0, random.below(2) == 0);
            FACTS.set(Facts { ray, ..Facts::default() });
            let distance = random.unit() * 5000.0;
            let (candidate, mut is_waiting) = (zeros(0x20), 0_u8);
            write(candidate, 0, who as u32 + 1);
            write(candidate, 8, 7_u64);
            write(candidate, 0x10, effect);
            write(candidate, 0x18, distance);
            let closure = [(&raw mut is_waiting).expose_provenance()];
            call!(game, 0x1_40bd_5330, fn(&[usize; 1], Address) -> u32, &closure, candidate);
            // A line that hits nothing ends at the target.
            let is_free = !ray.1 || ray.2;
            let ours = pixels.show_target(Some(is_free), distance > settings.sight_distance);
            let theirs = read::<u8>(candidate, IS_SEEN) != 0;
            assert_eq!(ours, theirs, "{number}: {pixels:?} {is_free} from {distance}");
            assert_eq!(is_waiting, 0);
            count[usize::from(ours)] += 1;

            // The same pixels for a part of somebody.
            let part = zeros(0x38);
            write(part, 0x10, effect);
            write(part, 0x18, [u32::MAX; 2]);
            write(part, 0x20, u64::MAX);
            let all = if random.below(8) == 0 { 0 } else { pixels.all };
            write(effect, ALL, all);
            assert!(call!(game, 0x1_40be_7790, fn(Address) -> bool, part));
            let share = Pixels { all, ..pixels }.share();
            assert_eq!(share.to_bits(), read::<u32>(part, 0x28), "{pixels:?}");
        }
        assert!(count.iter().all(|&count| count > 2000), "{count:?}");
    });
}

#[test]
#[ignore = "needs the game's executable, files and plugins"]
fn other_menus_keep_it_closed() {
    const OTHERS: [&str; 3] = ["PauseMenu", "FavoritesMenu", "PipboyMenu"];
    /// Where the Pip-Boy has whether the player lifts it, lowers it, or why.
    const PIPBOY: usize = 0x1_459d_9dd0;
    const IS_BUSY: [usize; 3] = [0x1c6, 0x1c7, 0x1a8];

    let more = [(0x1_4204_2160, stand_ins::is_open_by_name as *const c_void)];
    let mut movies = super::choosing::open_pairs(7);
    with_game(&more, &[], |game| {
        call!(game, 0x1_41b1_b4f0, fn());
        for case in 0..7_usize {
            let mut random = Random::new(case as u32 + 1);
            stand_ins::OPEN.set("");
            let mut pair = Pair::new(game, 0, &mut random, World::new(&mut Random::new(1)), movies.pop().unwrap());
            theirs::take_log();
            let pipboy: Address = read(PIPBOY, 0);
            if let Some(other) = OTHERS.get(case) {
                stand_ins::OPEN.set(other);
                pair.ours.others = vec![other];
            } else if let Some(&place) = IS_BUSY.get(case - OTHERS.len()) {
                write(pipboy, place, 1_u8);
                pair.ours.engine.pipboy_is_busy = true;
            }
            let opens = pair.try_to_show();
            assert_eq!(opens, case == 6, "{case}");
            if !opens {
                assert_eq!(pair.ours.engine.take_log(), theirs::take_log(), "{case}");
            }
            stand_ins::OPEN.set("");
            IS_BUSY.iter().for_each(|&place| write(pipboy, place, 0_u8));
        }
    });
}
