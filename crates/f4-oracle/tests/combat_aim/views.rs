//! Where fighters look, through many steps.

use f4_ai::combat::{
    aim::{Aim, AimFlags, AimSettings, Moment, Rank, View, ViewRank, ViewSettings},
    controller::Class,
    events::PathState,
    state::VisibilitySettings,
};
use f4_core::random::Random;
use f4_oracle::game::{Game, game};
use f4_world::time::Clock;
use glam::Vec3;
use proptest::prelude::*;

use super::{
    aims::with_stand_ins,
    buffers::{FIRST, Loading, Names, Saving, cases, form, our_load, our_save, prepare},
    stage::{Object, set_time},
    world::{Stage, THING, World, aimer, reference, scene, take_notes},
};

/// The names of the classes, and where the game has their virtual functions.
const CLASSES: [(&str, usize); 3] = [
    ("CombatViewControllerStandard", 0x1_42d1_04a8),
    ("CombatViewControllerGlance", 0x1_42d1_0518),
    ("CombatViewControllerPath", 0x1_42d1_0588),
];
const SAVE: usize = 0x18;
const LOAD: usize = 0x20;
const UPDATE: usize = 0x28;

const RANKS: [ViewRank; 6] =
    [ViewRank::None, ViewRank::Low, ViewRank::Medium, ViewRank::High, ViewRank::VeryHigh, ViewRank::Critical];

const WAYS: [PathState; 10] = [
    PathState::None,
    PathState::Building,
    PathState::Following,
    PathState::Retrying,
    PathState::Paused,
    PathState::Completed,
    PathState::Failed,
    PathState::Queued,
    PathState::Built,
    PathState::Requeuing,
];

fn made_up(class: usize, random: &mut Random) -> Vec<u8> {
    let mut data = Vec::new();
    (0..3).for_each(|_| data.extend(random.between(-900.0, 900.0).to_le_bytes()));
    data.extend(random.below(6).to_le_bytes());
    // Most are not over.
    data.extend([0_u32, 1, 0, 1, 2, 3][random.below(6) as usize].to_le_bytes());
    if class == 1 {
        let at = random.below(4);
        data.extend(form(if at == 0 { 0 } else { FIRST + at }));
    }
    if class > 0 {
        let start = if random.below(6) == 0 { f32::MIN } else { -random.between(0.0, 1.0) };
        data.extend(start.to_le_bytes());
        data.extend(random.between(0.0, 1.0).to_le_bytes());
    }
    data
}

fn function<F: Copy>(game: &Game, class: usize, slot: usize) -> F {
    // SAFETY: callers only ask for what the table has there.
    unsafe { game.function(*game.global::<usize>(CLASSES[class].1 + slot)) }
}

fn their_save(game: &Game, class: usize, view: &Object) -> Vec<u8> {
    let mut buffer = Saving::new();
    // SAFETY: `SaveGame` of the class.
    unsafe {
        function::<unsafe extern "win64" fn(usize, &mut Saving)>(game, class, SAVE)(view.address(), &mut buffer);
    }
    buffer.written()
}

fn our_view(view: &View, clock: Clock) -> Vec<u8> {
    our_save(|writer| view.save(&Names, clock, writer))
}

/// Whether two saves are the same. When a glance begins is added up in another order here, so the last bits can differ.
fn are_same(ours: &[u8], theirs: &[u8], class: usize) -> bool {
    const TIME: std::ops::Range<usize> = 23..27;

    let time = |save: &[u8]| f32::from_le_bytes(save[TIME].try_into().unwrap());
    ours == theirs
        || class == 1
            && (time(ours) - time(theirs)).abs() < 1e-5
            && (&ours[..TIME.start], &ours[TIME.end..]) == (&theirs[..TIME.start], &theirs[TIME.end..])
}

fn run(seed: u32, class: usize) -> Result<(), TestCaseError> {
    let mut game = game();
    prepare(&mut game);
    let seed_of_settings = if seed % 4 == 0 { 0 } else { seed };
    let settings: ViewSettings = game.settings(seed_of_settings);
    let visibility: VisibilitySettings = game.settings(seed_of_settings);
    let mut random = Random::new(seed);
    let mut stage = Stage::new(&game);
    let mut now = 50.0;
    let mut clock = set_time(&game, now);
    stage.change(&mut random, clock);
    with_stand_ins(&mut game, |game| {
        let mut ours;
        let mut theirs = Object::new(0x40);
        theirs.set(0, CLASSES[class].1);
        theirs.set(8, 1000_u32);
        if random.below(3) == 0 {
            // A new one, as its constructor makes it.
            let rank = random.below(6);
            let chance = random.number();
            let random_here = &mut Random::new(chance);
            let our_rank = RANKS[rank as usize];
            let [delay, seconds] = [random.between(0.0, 1.0), random.between(-0.5, 1.0)];
            game.random(chance);
            let (address, controller) = (theirs.address(), stage.controller.address());
            // SAFETY: the constructors of these classes. What they call to be found again does nothing here.
            unsafe {
                match class {
                    0 => {
                        ours = View::of_target(our_rank);
                        game.function::<unsafe extern "win64" fn(usize, usize, u32)>(0x1_409b_c040)(
                            address, controller, rank,
                        );
                    }
                    1 => {
                        ours = View::glance(
                            reference(THING),
                            delay,
                            Some(seconds),
                            our_rank,
                            &settings,
                            random_here,
                            clock,
                        );
                        game.function::<unsafe extern "win64" fn(usize, usize, u32, &u32, f32, f32)>(0x1_409b_c4a0)(
                            address,
                            controller,
                            rank,
                            &stage.people[THING].handle(),
                            delay,
                            seconds,
                        );
                    }
                    _ => {
                        ours = View::of_way(our_rank);
                        game.function::<unsafe extern "win64" fn(usize, usize, u32)>(0x1_409b_c7b0)(
                            address, controller, rank,
                        );
                    }
                }
            }
        } else {
            let data = made_up(class, &mut random);
            ours = View::of_class(Class::named(CLASSES[class].0)).unwrap();
            our_load(&data, |reader| ours.load(&Names, clock, reader));
            let mut buffer = Loading::new(&data);
            // SAFETY: `LoadGame` of the class.
            unsafe {
                function::<unsafe extern "win64" fn(usize, &mut Loading<'_>)>(game, class, LOAD)(
                    theirs.address(),
                    &mut buffer,
                );
            }
            assert_eq!(buffer.position as usize, data.len());
            theirs.set(0x20, stage.controller.address());
        }
        let saves = [our_view(&ours, clock), their_save(game, class, &theirs)];
        prop_assert!(are_same(&saves[0], &saves[1], class), "at the beginning: {saves:?}");

        for index in 0..12 {
            now += random.between(0.0, 0.5);
            clock = set_time(game, now);
            if random.below(3) == 0 {
                stage.change(&mut random, clock);
            }
            let mut aim = Aim::at(Vec3::new(random.between(-9.0, 9.0), 7.0, 5.0), Rank::Low, clock);
            aim.flags = AimFlags::from_bits_retain(random.below(1 << 15) & (1 << 14 | 1 << 4 | 3) | random.below(2));
            let mut their_aim = Object::new(0x40);
            their_aim.set(0x18, aim.place.to_array());
            their_aim.set(0x34, aim.flags.bits());
            let has_aim = random.below(2) == 0;
            stage.controller.set(0xb8, if has_aim { their_aim.address() } else { 0 });
            let (sight, target) = scene(|scene| (scene.sight.unwrap(), scene.target));
            // The original does not look for a target that is not there.
            let sight = if target.is_some() { sight } else { f4_ai::combat::state::TargetSight::UNKNOWN };
            if target.is_none() {
                stage.forget_sight();
            }
            let chance = random.number();
            take_notes();
            let way =
                (class == 2 && random.below(3) == 0).then(|| [random.below(10) as usize, random.below(10) as usize]);
            if let Some([from, to]) = way {
                ours.change_way(WAYS[from], WAYS[to]);
                let mut event = Object::new(0x18);
                event.set(0x10, from as u32);
                event.set(0x14, to as u32);
                // SAFETY: `CombatViewControllerPath::OnPathStateChange`, whose first argument holds on to the view. What
                // it asks for that is replaced by the view itself.
                unsafe {
                    game.function::<unsafe extern "win64" fn(usize, usize)>(0x1_409b_ced0)(
                        theirs.address(),
                        event.address(),
                    );
                }
            } else {
                // The frame does not update what does not count.
                if theirs.get::<u32>(0x2c) & 2 != 0 {
                    prop_assert!(ours.has_ended());
                    continue;
                }
                let mut moment = Moment {
                    aimer: aimer(&sight, target),
                    world: &mut World,
                    settings: &AimSettings::default(),
                    random: &mut Random::new(chance),
                    clock,
                    seconds: 0.0,
                };
                ours.update(has_aim.then_some(&aim), &settings, &visibility, &mut moment);
                let our_notes = take_notes();
                game.random(chance);
                // SAFETY: `Update` of the class.
                unsafe { function::<unsafe extern "win64" fn(usize)>(game, class, UPDATE)(theirs.address()) };
                prop_assert_eq!(our_notes, take_notes(), "{}", index);
            }
            let saves = [our_view(&ours, clock), their_save(game, class, &theirs)];
            prop_assert!(are_same(&saves[0], &saves[1], class), "{index} {way:?} {ours:?}: {saves:?}");
            let [is_active, is_disabled] = [1, 2].map(|flag| theirs.get::<u32>(0x2c) & flag != 0);
            prop_assert_eq!(ours.rank(), (is_active && !is_disabled).then(|| RANKS[theirs.get::<u32>(0x28) as usize]));
        }
        Ok(())
    })
}

proptest! {
    #![proptest_config(cases(3_000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn views_go_the_same_way(seed: u32, class in 0..CLASSES.len()) {
        run(seed, class)?;
    }
}
