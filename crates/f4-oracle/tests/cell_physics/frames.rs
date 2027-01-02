//! How many steps frames have, who hears of them, and the same for cloth and the winds that blow at it.

use std::{cell::RefCell, ffi::c_void};

use f4_core::random::Random;
use f4_oracle::{
    game::{Game, game},
    shading::{Memory, nothing},
};
use f4_physics::{Engine, Layers, cloth::Wind};
use f4_world::{
    physics::{CellPhysics, Listener, Moment, Pace, PhysicsWindSettings, Winds},
    weather::Gusts,
};
use glam::{Vec2, Vec3, Vec4};

use crate::stage::{Stage, prepare};

/// What somebody heard: who it was, what it was, and the numbers of the moment.
type Heard = (usize, &'static str, [u32; 2]);

thread_local! {
    static HEARD: RefCell<Vec<Heard>> = const { RefCell::new(Vec::new()) };
}

fn hear(who: usize, what: &'static str, part: f32, seconds: f32) {
    HEARD.with_borrow_mut(|heard| heard.push((who, what, [part, seconds].map(f32::to_bits))));
}

/// A `bhkIWorldStepListener` of ours that writes down what it hears.
struct Ear(Box<Memory>);

impl Ear {
    const NUMBER: usize = 0x20;

    fn new(number: usize) -> Self {
        /// Where its virtual functions are.
        const FUNCTIONS: usize = 0x40;
        /// The address of a function for what may run on several threads, which has nothing to do here.
        const TASKS: *const c_void = nothing as *const c_void;

        unsafe extern "win64" fn before_all(ear: *const Memory) {
            // SAFETY: the game hands over what it was given, here and below.
            hear(unsafe { (*ear).get(Ear::NUMBER) }, "before all", 0.0, 0.0);
        }
        unsafe extern "win64" fn before_step(ear: *const Memory, part: f32, seconds: f32) {
            // SAFETY: as above.
            hear(unsafe { (*ear).get(Ear::NUMBER) }, "before", part, seconds);
        }
        unsafe extern "win64" fn between(ear: *const Memory, _: usize, part: f32, seconds: f32) {
            // SAFETY: as above.
            hear(unsafe { (*ear).get(Ear::NUMBER) }, "between", part, seconds);
        }
        unsafe extern "win64" fn after_step(ear: *const Memory, part: f32, seconds: f32) {
            // SAFETY: as above.
            hear(unsafe { (*ear).get(Ear::NUMBER) }, "after", part, seconds);
        }
        unsafe extern "win64" fn after_all(ear: *const Memory) {
            // SAFETY: as above.
            hear(unsafe { (*ear).get(Ear::NUMBER) }, "after all", 0.0, 0.0);
        }
        let functions: [*const c_void; 11] = [
            nothing as *const c_void,
            TASKS,
            before_all as *const c_void,
            TASKS,
            before_step as *const c_void,
            TASKS,
            between as *const c_void,
            TASKS,
            after_step as *const c_void,
            TASKS,
            after_all as *const c_void,
        ];
        let mut ear = Memory::new();
        ear.set(FUNCTIONS, functions);
        ear.set(0, ear.address() + FUNCTIONS);
        ear.set(Self::NUMBER, number);
        Self(ear)
    }
}

/// The same for our world.
struct OwnEar(usize);

impl Listener for OwnEar {
    fn before_all(&mut self, _: &mut Engine) {
        hear(self.0, "before all", 0.0, 0.0);
    }
    fn before_step(&mut self, _: &mut Engine, Moment { part, seconds }: Moment) {
        hear(self.0, "before", part, seconds);
    }
    fn between(&mut self, _: &mut Engine, Moment { part, seconds }: Moment) {
        hear(self.0, "between", part, seconds);
    }
    fn after_step(&mut self, _: &mut Engine, Moment { part, seconds }: Moment) {
        hear(self.0, "after", part, seconds);
    }
    fn after_all(&mut self, _: &mut Engine) {
        hear(self.0, "after all", 0.0, 0.0);
    }
}

/// Layers in which everything collides.
pub fn layers() -> Layers {
    Layers { collides: [u64::MAX; 64], triggers: 0 }
}

/// How long a frame is, and how fast time passes in it.
fn any_frame(random: &mut Random, speed: &mut f32) -> f32 {
    /// How the game and its commands let time pass. None stands still, as the original then takes the next frame for the first.
    const SPEEDS: [f32; 8] = [1.0, 1.0, 1.0, 1.0, 0.25, 0.1, 3.0, 0.0];
    if random.below(60) == 0 {
        *speed = SPEEDS[random.below(SPEEDS.len() as u32) as usize];
    }
    let usual = match random.below(20) {
        0 => 0.0,
        1 => random.between(0.1, 0.5),
        2..5 => random.between(0.03, 0.05),
        _ => random.between(0.004, 0.025),
    };
    usual * *speed
}

/// The numbers of a frame in the game: how many steps, how long they are, the time with what was left over, and what is left.
fn steps_of(game: &Game) -> (u32, [u32; 3]) {
    // SAFETY: `uiNumPhysicsSteps`, `fStepTime`, `fPhysicsUpdateTime` and `fPhysicsUpdateRemainder` of `bhkWorld`.
    unsafe {
        let numbers = [0x1_4654_2c1c, 0x1_4654_2c2c, 0x1_4654_2c24].map(|address| *game.global::<u32>(address));
        (*game.global(0x1_4654_2c34), numbers)
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn frames_have_the_same_steps_and_the_same_hear_of_them() {
    let (mut game, mut random) = (game(), Random::new(1));
    prepare(&mut game);
    let stage = Stage::new(&game, false, Vec3::ZERO);
    stage.forget_time();
    let ears = [Ear::new(0), Ear::new(1)];
    let (mut ours, mut pace) = (CellPhysics::outside(layers(), Vec3::ZERO), Pace::default());
    let (mut speed, mut counts) = (1.0, [0; 7]);
    for frame in 0..20_000 {
        let seconds = any_frame(&mut random, &mut speed);
        // Now and then a menu or a command stops everything.
        ours.is_on = random.below(30) != 0;

        stage.set_time(seconds, speed);
        stage.switch(ours.is_on);
        // The one who comes first is another one each time.
        let order = if random.below(2) == 0 { [0, 1] } else { [1, 0] };
        order.iter().for_each(|&ear| stage.listen(&ears[ear].0));
        stage.update();
        let (theirs, heard) = (steps_of(stage.game), HEARD.take());

        let steps = pace.begin_frame(seconds, speed);
        let [mut first, mut second] = order.map(OwnEar);
        ours.update(&mut pace, &steps, &mut [&mut first, &mut second], &mut Vec::new());
        let numbers = [steps.seconds, steps.time, pace.left()].map(f32::to_bits);
        assert_eq!((steps.count, numbers), theirs, "frame {frame} of {seconds} seconds");
        let own = HEARD.take();
        if steps.seconds > 0.0 && ours.is_on {
            assert_eq!(own, heard, "frame {frame}");
            assert_eq!(own.len(), 2 * (2 + 3 * steps.count as usize));
        } else {
            assert!(own.is_empty());
            stage.forget_listeners();
        }
        counts[steps.count as usize] += 1;
    }
    println!("frames with 0 to 6 steps: {counts:?}");
    assert!(counts.iter().all(|&count| count > 50), "{counts:?}");
}

/// A `hclBSClothParameterizedWindAction`, as ours has it.
fn wind(action: *const Memory) -> (Wind, bool) {
    // SAFETY: the game keeps it as long as it runs.
    let action = unsafe { &*action };
    let speeds = [0x20, 0x24].map(|offset| action.get(offset));
    let wind = Wind {
        direction: action.get::<Vec4>(0x10).truncate(),
        speeds,
        frequency: action.get(0x28),
        time: action.get(0x40),
        ..Wind::default()
    };
    (wind, action.get::<u8>(0x58) != 0)
}

#[test]
#[ignore = "needs the game's executable"]
fn cloth_has_the_same_steps_and_winds() {
    let (mut game, mut random) = (game(), Random::new(2));
    prepare(&mut game);
    let stage = Stage::new(&game, false, Vec3::ZERO);
    stage.forget_time();
    let settings = PhysicsWindSettings::default();
    let (mut pace, mut winds) = (Pace::default(), Winds::new(&settings));
    // SAFETY: the list of winds of `bhkWorld`.
    let all: [*mut Memory; Winds::COUNT] = unsafe { **stage.game.global::<*const _>(0x1_4654_2cb8) };
    // A wind of the game only begins to blow once it is given to a cloth, by `BSClothExtraData::CreateInstance`.
    // SAFETY: the game keeps them as long as it runs, and only reads them when it is called.
    all.iter().for_each(|&action| unsafe { action.cast::<u8>().add(0x58).write(1) });
    let theirs = all.map(|action| wind(action));
    // Another test may have let them blow already. None of them has begun then.
    let start = theirs.map(|(wind, _)| wind.time - theirs[0].0.time);
    for (place, start) in start.into_iter().enumerate() {
        let ours = winds.get(place).unwrap().time;
        assert!((ours - start).abs() < 1e-5, "{ours} and {start}");
    }
    let (mut speed, mut is_room) = (1.0, false);
    for frame in 0..5_000 {
        let seconds = any_frame(&mut random, &mut speed);
        stage.set_time(seconds, speed);
        stage.update();
        let steps = pace.begin_frame(seconds, speed);
        CellPhysics::outside(layers(), Vec3::ZERO).update(&mut pace, &steps, &mut [], &mut Vec::new());

        if random.below(40) == 0 {
            is_room = !is_room;
        }
        let weather = (!is_room).then(|| {
            let gusts = Gusts {
                frequency: random.between(0.5, 4.0),
                weakest: random.unit(),
                strongest: random.between(1.0, 1.5),
            };
            (Vec2::from_angle(random.angle()), gusts)
        });
        stage.blow(weather);
        winds.follow(weather, &settings);

        let theirs = stage.cloth();
        let ours = pace.cloth(&steps, seconds, speed);
        assert_eq!(ours.is_some(), steps.seconds > 0.0);
        if let Some(ours) = ours {
            winds.go_on(ours.length);
            assert_eq!((ours.steps.count, ours.left[1].to_bits()), theirs, "frame {frame}");
        }
        for (place, action) in all.into_iter().enumerate() {
            let (theirs, is_blowing) = wind(action);
            assert_eq!(winds.get(place).is_some(), is_blowing, "frame {frame}");
            if let Some(ours) = winds.get(place) {
                assert_eq!(*ours, theirs, "frame {frame}");
            }
        }
    }
}
