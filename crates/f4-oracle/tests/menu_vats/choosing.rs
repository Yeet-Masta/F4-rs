//! The same keys, sticks and mouse, and the same changes of the world, do the same in both menus.

use std::collections::BTreeMap;

use f4_ai::{
    combat::weapons::rating::AttackRates,
    values::{Action, ActionCosts},
};
use f4_core::random::Random;
use f4_gameplay::vats::chance::{ChanceSettings, WeaponAccuracy};
use f4_oracle::game::{Game, game};
use f4_ui::menus::vats::{Celebration, Stick, Use};

use super::{
    call,
    flash::Running,
    movies::FRAME,
    pair::Pair,
    rounds,
    stand_ins::with_stand_ins,
    theirs::{self, SHOWING, STAND_INS},
    world::{PEOPLE, Waiting, World, world},
};

/// The state in which the player chooses a part, in the numbers of the game.
pub const CHOOSING: u32 = 3;

const FILE: &str = r"Interface\VATSMenu.swf";

pub fn open_pairs(count: u32) -> Vec<[Running; 2]> {
    super::movies::open_pairs(FILE, count)
}

/// Changes something in the world, so that there are other targets and chances.
fn change_world(random: &mut Random) -> &'static str {
    let what = random.below(12);
    world(|world| {
        let who = random.below(PEOPLE as u32) as usize;
        match what {
            0 | 1 => {
                world.look(random);
                "look"
            }
            2 | 3 => {
                world.find(random);
                "find"
            }
            4 => {
                world.people[who].is_valid = random.below(4) != 0;
                "valid"
            }
            5 => {
                world.places = random.number();
                "places"
            }
            6 => {
                world.is_measured = random.below(5) != 0;
                "measure"
            }
            7 => {
                world.action_points[0] = random.unit() * 170.0;
                "points"
            }
            8 => {
                world.player += (world.people[who].position - world.player) * random.unit();
                "walk"
            }
            9 => {
                world.is_waiting = random.below(3) == 0;
                "waiting"
            }
            10 => {
                world.people[who].is_at_mouse = random.below(2) == 0;
                "at mouse"
            }
            _ => {
                world.people[who].health[0] *= random.unit();
                "health"
            }
        }
    })
}

/// Changes what is left of the plan, as V.A.T.S. does while it is carried out.
fn change_playback(random: &mut Random) -> &'static str {
    const ACTIONS: [Action; 5] = [Action::Shot, Action::Shot, Action::OneHanded, Action::Unarmed, Action::Reload];
    world(|world| match random.below(6) {
        0 => {
            let count = random.below(5);
            world.queue = (0..count)
                .map(|place| Waiting {
                    // No other attack has the number of the one that was shown.
                    number: (world.places + place) % 16,
                    action: ACTIONS[random.below(5) as usize],
                    target: random.below(PEOPLE as u32) as usize,
                    can_be_critical: random.below(3) == 0,
                    is_critical: random.below(3) == 0,
                    costs_charge: random.below(3) == 0,
                })
                .collect();
            world.places = random.number();
            "new queue"
        }
        1 | 2 => {
            if !world.queue.is_empty() {
                world.queue.remove(0);
            }
            "next"
        }
        3 => {
            world.charge = if random.below(2) == 0 { 100.0 } else { random.unit() * 100.0 };
            world.saved = random.below(3).saturating_sub(1);
            "charge"
        }
        4 => {
            world.has_critical = random.below(3) != 0;
            "has critical"
        }
        _ => {
            let who = random.below(PEOPLE as u32) as usize;
            world.people[who].is_dead = random.below(2) == 0;
            "death"
        }
    })
}

/// Does something with both, and says what.
fn one_step(pair: &mut Pair<'_>, random: &mut Random) -> String {
    const KEYS: [&str; 13] = [
        "Pick",
        "Pick",
        "Pick",
        "Accept",
        "NextTarget",
        "PrevTarget",
        "NextPart",
        "PrevPart",
        "ZoomIn",
        "Cancel",
        "Accept",
        "Activate",
        "ApplyCritical",
    ];
    const FUNCTIONS: [&str; 8] = [
        "SelectPart",
        "QueueAction",
        "QueueAction",
        "CycleTarget",
        "CycleBodyPart",
        "ExecuteCritical",
        "CancelPlayback",
        "onCancel",
    ];
    world(|world| world.seed = random.number());
    let seed = world(|world| world.seed);
    pair.theirs.as_ref().unwrap().game.random(seed);
    let is_showing = pair.state() == SHOWING;
    // Plans are often taken back again by chance, so some are carried out at once.
    if pair.has_plan() && !is_showing && random.below(6) == 0 {
        pair.act("Accept", 1.0, 0.0, true);
        return "accept".to_owned();
    }
    match random.below(if is_showing { 40 } else { 24 }) {
        0..=7 => {
            // Most plans go on for a while before they are carried out.
            let name = KEYS[random.below(KEYS.len() as u32) as usize];
            let (value, held) = [(1.0, 0.0), (1.0, 0.0), (0.0, 0.2), (1.0, 0.3)][random.below(4) as usize];
            let is_allowed = random.below(10) != 0;
            pair.act(name, value, held, is_allowed);
            format!("key {name}")
        }
        8 => {
            pair.act("ZoomIn", 1.0, 0.0, true);
            theirs::show_world();
            pair.compare("half of a zoom");
            pair.act("ZoomIn", 0.0, 0.4, true);
            "zoom".to_owned()
        }
        9 | 10 => {
            pair.act("Cancel", 1.0, 0.0, true);
            pair.act("Cancel", 0.0, 0.1, true);
            "cancel".to_owned()
        }
        11 | 12 => {
            let stick = if random.below(2) == 0 { Stick::Part } else { Stick::Target };
            let position = [random.unit() * 2.0 - 1.0, random.unit() * 2.0 - 1.0];
            pair.push(stick, if random.below(3) == 0 { [0.0; 2] } else { position });
            format!("stick {stick:?}")
        }
        13 | 14 => {
            let screen = world(|world| world.screen);
            let mut place = screen.map(|size| random.below(size).cast_signed());
            if random.below(3) == 0 {
                let axis = random.below(2) as usize;
                place[axis] = if random.below(2) == 0 { 5 } else { screen[axis].cast_signed() - 5 };
            }
            world(|world| world.mouse = place);
            theirs::show_world();
            pair.point(place);
            "mouse".to_owned()
        }
        15 => {
            pair.act("Click", 0.0, 0.1, true);
            "click".to_owned()
        }
        16 => {
            pair.press_key(37 + random.below(5));
            "arrow".to_owned()
        }
        // Before the menu has begun, a click in the movie would let the game skip the beginning.
        17 | 18 if pair.state() >= CHOOSING => {
            let name = FUNCTIONS[random.below(FUNCTIONS.len() as u32) as usize];
            let part = [random.below(8).into()];
            pair.call(name, if name == "SelectPart" { &part } else { &[] });
            format!("movie {name}")
        }
        19 => {
            pair.cover(true);
            pair.compare("covered");
            pair.cover(false);
            "pause".to_owned()
        }
        20 => {
            let used = if random.below(2) == 0 { Use::Thrown } else { Use::Stimpak };
            pair.use_up(used);
            format!("use {used:?}")
        }
        22 if pair.state() >= CHOOSING && random.below(4) == 0 => {
            pair.hide();
            "hide".to_owned()
        }
        21 | 24 | 25 if is_showing => {
            pair.celebrate(if random.below(2) == 0 { Celebration::Critical } else { Celebration::FourLeafClover });
            "celebrate".to_owned()
        }
        26..=28 if is_showing => {
            pair.act("ApplyCritical", 1.0, 0.0, true);
            "critical".to_owned()
        }
        _ if is_showing => format!("playback {}", change_playback(random)),
        _ => format!("world {}", change_world(random)),
    }
}

/// Plays rounds, each with another world from `make`, and counts what was done and called. Of the stand-ins, the game does
/// without those for `own` functions.
fn play(usual: u32, own: &[usize], make: fn(&mut Random) -> World) -> BTreeMap<String, u32> {
    /// Scaleform has no room for many more movies at a time.
    const AT_ONCE: u32 = 8;

    super::owned::owned();
    let stand_ins: Vec<_> = STAND_INS.iter().filter(|(address, _)| !own.contains(address)).copied().collect();
    if !own.is_empty() {
        theirs::read_weapons(&game());
    }
    let mut seen: BTreeMap<String, u32> = BTreeMap::new();
    let first = std::env::var("F4_FROM").map_or(0, |from| from.parse().unwrap());
    for start in (first..first + rounds(usual)).step_by(AT_ONCE as usize) {
        let mut movies = open_pairs(AT_ONCE);
        with_stand_ins(&mut game(), &stand_ins, |game| {
            // What hands out news about colors.
            call!(game, 0x1_41b1_b4f0, fn());
            theirs::prepare(game);
            if !own.is_empty() {
                (game.settings::<ChanceSettings>(0), game.settings::<WeaponAccuracy>(0));
                (game.settings::<AttackRates>(0), game.settings::<ActionCosts>(0));
            }
            for round in start..start + AT_ONCE {
                one_round(game, round, make, movies.pop().unwrap(), &mut seen);
            }
        });
    }
    println!("{seen:?}");
    seen
}

#[test]
#[ignore = "needs the game's executable, files and plugins"]
fn the_same_keys_do_the_same() {
    /// States by the numbers of the game.
    const ALL_STATES: std::ops::RangeInclusive<u32> = 0..=8;
    const CALLS: [&str; 24] = [
        "plan",
        "aim",
        "quit",
        "critical",
        "celebrates",
        "pay",
        "flash",
        "tell",
        "search",
        "measure",
        "rate",
        "way",
        "look",
        "light",
        "glow",
        "camera",
        "hud",
        "keys",
        "mode",
        "calm",
        "end",
        "picture",
        "time",
        "use",
    ];

    let seen = play(192, &[], World::new);
    for state in ALL_STATES {
        assert!(seen.contains_key(&format!("state {state}")), "state {state} never came");
    }
    for call in CALLS {
        assert!(seen.contains_key(&format!("calls {call}")), "nobody called {call}");
    }
}

#[test]
#[ignore = "needs the game's executable, files and plugins"]
fn the_weapons_of_the_owner_do_the_same() {
    let seen = play(96, &theirs::RULES, World::with_owned_weapon);
    for what in ["calls plan", "calls aim", "calls tell"] {
        assert!(seen.get(what).is_some_and(|&count| count > 10), "{what} is too rare");
    }
}

fn one_round(
    game: &Game,
    round: u32,
    make: fn(&mut Random) -> World,
    movies: [Running; 2],
    seen: &mut BTreeMap<String, u32>,
) {
    const STEPS: u32 = 60;

    let mut random = Random::new(round + 1);
    theirs::take_log();
    let world = make(&mut random);
    let mut pair = Pair::new(game, round, &mut random, world, movies);
    let mut count = |what: String| *seen.entry(what).or_default() += 1;
    pair.show(random.below(5) == 0);
    for line in pair.compare(&format!("{round}: open")) {
        count(format!("calls {}", line.split(' ').next().unwrap()));
    }
    for step in 0..STEPS {
        let what = one_step(&mut pair, &mut random);
        theirs::show_world();
        if std::env::var_os("F4_TELL").is_some() {
            eprintln!("{round}, {step}: {what}, in state {}", pair.state());
        }
        let about = format!("{round}, {step}: {what}");
        for line in pair.compare(&about) {
            count(format!("calls {}", line.split(' ').next().unwrap()));
        }
        for frame in 0..random.below(4) {
            count(format!("state {}", pair.state()));
            pair.advance(FRAME * (0.5 + random.unit()));
            for line in pair.compare(&format!("{about}, frame {frame}")) {
                count(format!("calls {}", line.split(' ').next().unwrap()));
            }
        }
        count(what);
        if pair.state() == 8 {
            break;
        }
    }
    pair.close(&format!("{round}"));
    count("state 8".to_owned());
}
