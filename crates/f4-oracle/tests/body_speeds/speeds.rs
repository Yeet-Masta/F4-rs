//! How fast somebody can be.

use f4_ai::movement::{
    body::Nature,
    speed::{Hindrances, Hold, Known, Runner, SpeedSettings, factor, movement_type, way},
};
use f4_core::{formulas, random::Random};
use f4_forms::{
    Forms, Link,
    movement::{MovementType, Speeds},
    race::Race,
};
use f4_oracle::game::{Game, game};
use f4_save::actor::Attention;

use crate::{
    loaded::{Loaded, loaded},
    original::{self, ACTION_POINTS, Made, SPEED, TURNING, World, chance, pick, place},
};

/// `DoGetCurrentMaxSpeeds` and `ComputeCurrentMaxSpeeds`, and what forgets them.
const TOP_SPEEDS: usize = 0x1_40dc_32c0;
const WORK_OUT: usize = 0x1_40db_8000;
const REMEMBER: usize = 0x1_40db_7dd0;
/// Where the part for those close by has the movement type: a name, the speeds and two more numbers.
const KNOWN: usize = 0x1a0;
/// Where a movement type has how strongly somebody turns in the air.
const GAIN: usize = 0x7c;

/// Settings of both sides.
pub struct Settings {
    pub speeds: SpeedSettings,
    pub weights: formulas::movement::Movement,
}

impl Settings {
    pub fn new(game: &Game, seed: u32) -> Self {
        Self { speeds: game.settings(seed), weights: game.settings(seed) }
    }
}

pub fn hindrances(world: &World, nature: Nature, settings: &Settings) -> Hindrances {
    let runner = Runner {
        is_player: world.is_player,
        crippled_legs: world.crippled_legs,
        moves_regardless: nature.moves_regardless,
        swims_in_power_armor: world.wears_power_armor && world.posture.movement.contains(f4_ai::life::Movement::SWIMS),
        is_overloaded: world.is_overloaded,
        runs_overloaded: world.runs_overloaded && world.value(ACTION_POINTS) != 0.0,
        held_weight: world.heavy_weight,
        has_controls: world.has_controls,
    };
    Hindrances {
        weapon_weight: world.weapon_weight,
        weapon_effect: world.weapon_effect,
        scale: world.scale,
        speed_percent: world.value(SPEED),
        turning_percent: world.value(TURNING),
        legs: runner.legs(&settings.speeds),
    }
}

pub fn hold(world: &World, nature: Nature) -> Hold {
    Hold {
        is_player: world.is_player,
        is_held: world.is_held,
        life: world.life,
        knocked: world.posture.knocked,
        is_fixed: nature.is_fixed,
        moves_regardless: nature.moves_regardless,
        seat: world.seat,
        is_on_moving_thing: world.is_on_moving_thing,
    }
}

/// The movement type of somebody, worked out by the port.
fn work_out(
    world: &World,
    race: &Race,
    asked: Option<Link<MovementType>>,
    settings: &Settings,
    forms: &Forms,
) -> Option<MovementType> {
    let posture = &world.posture;
    let link = movement_type(asked, Some(race), way(posture.flight, posture.movement, posture.stance), forms)?;
    let mut movement = race.movement_type(link, forms)?;
    hindrances(world, Nature::from(&race.numbers), settings).change(&mut movement, &settings.speeds, &settings.weights);
    Some(movement)
}

fn bits(speeds: &Speeds) -> Vec<u32> {
    speeds.as_flattened().iter().map(|speed| speed.to_bits()).collect()
}

/// Asks the game for speeds. `part` is where the object is that the function takes.
fn theirs(game: &Game, made: &Made, address: usize, part: usize) -> Option<Speeds> {
    let mut speeds = [[0.0; 4]; 7];
    // SAFETY: the signature is that of both originals.
    let is_known = unsafe {
        let ask = game.function::<unsafe extern "win64" fn(usize, &mut Speeds) -> bool>(address);
        ask(made.actor + part, &mut speeds)
    };
    is_known.then_some(speeds)
}

#[test]
#[ignore = "needs the game's executable and files"]
fn people_of_all_races_are_as_fast() {
    const TURNING_SPEED: usize = 0x1_40d8_6fd0;
    const WALK_SPEED: usize = 0x1_40d9_7b30;
    const RUN_SPEED: usize = 0x1_40d9_7ad0;
    const FLOAT_HEIGHT: usize = 0x1_40d8_6820;
    const CAN_RUN: usize = 0x1_40d7_2380;
    const FACTOR: usize = 0x1_40d7_a5d0;

    let (Loaded { forms, .. }, mut game) = (loaded(), game());
    let made = original::prepare(&mut game);
    let mut random = Random::new(1);
    let all: Vec<_> = forms.movement_types.iter().map(|form| form.id).collect();
    let [mut slowed, mut stopped, mut floating] = [0; 3];
    for round in 0..1000 {
        let settings = Settings::new(&game, round % 5);
        for race in forms.races.iter() {
            let nature = Nature::from(&race.data.numbers);
            let asked = chance(&mut random, 2).then(|| pick(&mut random, &all));
            let mut world = World::new(&mut random);
            world.race = loaded().address(race.id);
            world.has_animations = true;
            world.asked = asked.map_or(0, |asked| loaded().address(asked));
            let attention = pick(&mut random, &[Attention::High, Attention::MiddleHigh, Attention::Low]);
            made.set(&game, &world, attention as u8);
            // SAFETY: an empty name.
            unsafe { *((made.high + KNOWN) as *mut usize) = 0 };

            let movement = work_out(&world, &race.data, asked.map(Link::new), &settings, forms).unwrap();
            assert_eq!(
                theirs(&game, &made, WORK_OUT, 0).map(|it| bits(&it)),
                Some(bits(&movement.speeds)),
                "{world:?}"
            );
            assert_eq!(made.ask(&game, FACTOR, 0), factor(world.value(SPEED)));
            let runner = hindrances(&world, nature, &settings);
            assert_eq!(
                made.is(&game, CAN_RUN, 0),
                runner.legs == f4_ai::movement::speed::Legs::Run
                    || runner.legs == f4_ai::movement::speed::Legs::Useless && world.crippled_legs == 0
            );

            let mut known = Known::default();
            if chance(&mut random, 2) && attention != Attention::Low {
                // SAFETY: the signature is that of the original.
                unsafe { game.function::<unsafe extern "win64" fn(usize)>(REMEMBER)(made.actor) };
                // Everybody has the part for those close by here, which in the game only they have.
                known.set(Some(movement.clone()), Attention::High);
                // SAFETY: the last number of what the game remembers.
                let gain = unsafe { *((made.high + KNOWN + GAIN) as *const f32) };
                assert_eq!(gain, movement.flight_angle_gain);
                // Something changes, and nobody notices.
                let old = world.race;
                world = World::new(&mut random);
                (world.race, world.asked) = (old, 0);
                made.set(&game, &world, attention as u8);
            }
            let asked = asked.filter(|asked| world.asked == loaded().address(*asked));
            let now = known.get().cloned();
            let now = now.or_else(|| work_out(&world, &race.data, asked.map(Link::new), &settings, forms)).unwrap();
            let mut top = now.speeds;
            let freedom = hold(&world, nature).freedom();
            freedom.limit(&mut top);
            let original = theirs(&game, &made, TOP_SPEEDS, place::STATE).unwrap();
            assert_eq!(bits(&original), bits(&top), "{} {freedom:?} {world:?}", race.id);
            slowed += usize::from(top != movement.speeds);
            stopped += usize::from(top[2] == [0.0; 4]);

            let flight = world.posture.flight;
            let turning = settings.speeds.turning(Some(&top), flight);
            assert_eq!(made.ask(&game, TURNING_SPEED, 0).to_bits(), turning.to_bits());
            let straight = [f4_navigation::walk::speed::walking(&top), f4_navigation::walk::speed::running(&top)];
            assert_eq!(
                [WALK_SPEED, RUN_SPEED].map(|address| made.ask(&game, address, 0).to_bits()),
                straight.map(f32::to_bits)
            );
            let height = if nature.floats { known.float_height(Some(attention), || Some(now)) } else { 0.0 };
            floating += usize::from(nature.floats);
            assert_eq!(made.ask(&game, FLOAT_HEIGHT, 0), height);
        }
    }
    println!("{slowed} slowed, {stopped} stopped, {floating} floating");
    assert!(slowed > 1000 && stopped > 100 && floating > 10);
}

#[test]
#[ignore = "needs the game's executable"]
fn who_has_no_race_turns_as_fast() {
    const TURNING_SPEED: usize = 0x1_40d8_6fd0;
    let mut game = game();
    let made = original::prepare(&mut game);
    let mut random = Random::new(2);
    for round in 0..1000 {
        let settings = Settings::new(&game, round % 5);
        let mut world = World::new(&mut random);
        // The original looks at the race of whoever lies.
        world.posture.knocked = f4_ai::life::KnockedDown::No;
        made.set(&game, &world, 0);
        // SAFETY: an empty name.
        unsafe { *((made.high + KNOWN) as *mut usize) = 0 };
        assert_eq!(made.ask(&game, TURNING_SPEED, 0), settings.speeds.turning(None, world.posture.flight));
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn speeds_change_by_the_same_factors() {
    use f4_ai::movement::speed::{change_running, change_turning, change_walking};
    type Change = fn(&mut Speeds, f32);
    let changes: [(usize, Change); 3] =
        [(0x1_40de_c130, change_running), (0x1_40de_c1b0, change_walking), (0x1_40de_c080, change_turning)];
    let game = game();
    let mut random = Random::new(3);
    for _ in 0..20_000 {
        let speeds: Speeds = [[(); 4]; 7].map(|row| row.map(|()| original::amount(&mut random, 500.0)));
        let factor = original::amount(&mut random, 2.0);
        for (address, change) in changes {
            let [mut ours, mut theirs] = [speeds; 2];
            change(&mut ours, factor);
            // SAFETY: the signature is that of the three.
            unsafe { game.function::<unsafe extern "win64" fn(&mut Speeds, f32)>(address)(&mut theirs, factor) };
            assert_eq!(bits(&ours), bits(&theirs), "{factor}");
        }
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn races_have_the_same_traits() {
    const WALKS: usize = 0x1_40d7_1a00;
    const FLOATS: usize = 0x1_40d7_1a20;
    const CROSSES_WATER: usize = 0x1_40d7_1b00;
    const AVOIDS_ROADS: usize = 0x1_40d7_1b30;
    const IS_FIXED: usize = 0x1_40da_75a0;

    let (loaded, mut game) = (loaded(), game());
    let made = original::prepare(&mut game);
    let mut counts = [0; 5];
    for race in loaded.forms.races.iter() {
        let nature = Nature::from(&race.data.numbers);
        let world = World { race: loaded.address(race.id), ..World::new(&mut Random::new(race.id.0)) };
        made.set(&game, &world, 0);
        let ours = [nature.walks, nature.floats, nature.crosses_water(), nature.avoids_roads, nature.is_fixed];
        let theirs = [WALKS, FLOATS, CROSSES_WATER, AVOIDS_ROADS, IS_FIXED].map(|address| made.is(&game, address, 0));
        assert_eq!(ours, theirs, "{}", race.id);
        counts.iter_mut().zip(ours).for_each(|(count, is_so)| *count += usize::from(is_so));
    }
    println!("{counts:?}");
    assert!(counts.iter().all(|count| *count > 0));
}
