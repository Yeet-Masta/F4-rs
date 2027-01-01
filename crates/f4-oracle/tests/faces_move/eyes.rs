//! Eyes that go to a target and dart around it.

use f4_ai::{
    faces::BlinkSettings,
    looking::{EyeSettings, EyeView, Eyes},
};
use f4_core::random::Random;
use f4_oracle::game::{Game, game};
use glam::{EulerRot, Mat3, Vec2, Vec3};
use proptest::{collection::vec, prelude::*};

use crate::{Object, set_global};

/// How many eyes the game's list has.
const COUNT: usize = 0x145a5d3a0;
/// The state of each pair of eyes, as 16 bits.
const STATES: usize = 0x145a5d4a8;

/// A pair of eyes in the game, and the objects that it belongs to.
struct Original {
    eyes: Object,
    shading: Object,
    material: Object,
    head: Object,
    target: Option<Object>,
    face: Object,
}

impl Original {
    const TURN: usize = 0x70;
    const PLACE: usize = 0xa0;
    const MIDDLE: usize = 0xb0;
    const BLINK_TIME: usize = 0x2ac;
    const LIDS: usize = 0x2b0;

    fn new(offset: Vec2, has_target: bool) -> Self {
        let eyes = Object::new(0x180);
        let shading = Object::new(0x80);
        let material = Object::new(0x40);
        eyes.set(0x138, shading.address());
        shading.set(0x58, material.address());
        material.set(0xc, [offset, offset]);
        Self {
            eyes,
            shading,
            material,
            head: Object::new(0x180),
            target: has_target.then(|| Object::new(0x180)),
            face: Object::new(0x2e8),
        }
    }

    /// Puts the eyes into the game's lists, at `index`.
    fn add(&self, game: &Game, index: usize) {
        let nowhere = 0;
        set_global(game, 0x145a5d660 + 8 * index, self.eyes.address());
        set_global(game, 0x145a5d750 + 8 * index, self.head.address());
        set_global(game, 0x145a5d570 + 8 * index, self.target.as_ref().map_or(nowhere, Object::address));
        set_global(game, 0x145a5daa0 + 8 * index, self.face.address());
        set_global(game, 0x145a5d3b0 + 4 * index, index as u32);
        set_global(game, 0x145a5d430 + 4 * index, -1.0f32);
        set_global(game, 0x145a5d4f0 + 4 * index, 0.0f32);
        set_global(game, 0x145a5d930 + 12 * index, [0.0f32; 3]);
        set_global(game, STATES + 2 * index, 0x10u16);
    }

    fn set_view(&self, view: EyeView) {
        self.eyes.set(Self::PLACE, view.origin);
        self.eyes.set(Self::MIDDLE, view.middle);
        for (index, axis) in view.head.to_cols_array_2d().into_iter().enumerate() {
            self.head.set(Self::TURN + 16 * index, axis);
        }
        if let (Some(object), Some(place)) = (&self.target, view.target) {
            object.set(Self::MIDDLE, place);
        }
    }

    fn offset(&self) -> Vec2 {
        assert_eq!(self.eyes.get::<usize>(0x138), self.shading.address());
        self.material.get(0xc)
    }
}

/// Gives both sides the same settings, and lets the game work out what it keeps of them.
fn settings(game: &Game, seed: u32) -> EyeSettings {
    let settings = game.settings(seed);
    let handlers = [
        (0x1409bdfd0, 0x143733090),
        (0x1409be030, 0x1437330a8),
        (0x1409be090, 0x1437330d8),
        (0x1409be130, 0x143733150),
        (0x1409be1d0, 0x143733180),
        (0x1409be270, 0x1437331e0),
        (0x1409be2c0, 0x1437331b0),
    ];
    for (handler, setting) in handlers {
        // SAFETY: the functions that the game calls with a setting that has changed.
        unsafe { game.function::<unsafe extern "win64" fn(usize)>(handler)(setting) };
    }
    settings
}

/// Lets eyes strain that are as far to a side, up or down as they can be. With the game's own settings that never
/// happens, as they strain only exactly at places which they do not reach.
fn let_eyes_strain(game: &Game, settings: &mut EyeSettings) {
    let farthest = |degrees: f32| degrees.to_radians().sin() * settings.projection;
    let [up, down, aside] = [settings.up_angle, settings.down_angle, settings.side_angle].map(farthest);
    (settings.strain_up, settings.strain_down, settings.strain_aside) = (up, down, aside);
    set_global(game, 0x143733050, up);
    set_global(game, 0x143733068, down);
    set_global(game, 0x143733080, aside);
}

/// Something that somebody else wants of a pair of eyes.
#[derive(Clone, Copy, Debug)]
enum Wish {
    Nothing,
    NewTarget,
    LookFor(f32),
    LetGo(bool),
}

fn wish() -> impl Strategy<Value = Wish> {
    prop_oneof![
        20 => Just(Wish::Nothing),
        1 => Just(Wish::NewTarget),
        1 => (0.0f32..1.0).prop_map(Wish::LookFor),
        2 => any::<bool>().prop_map(Wish::LetGo),
    ]
}

/// Where the eyes look and what is wanted of them, in one frame.
#[derive(Clone, Copy, Debug)]
struct Moment {
    seconds: f32,
    wish: Wish,
    blink_in: f32,
    view: EyeView,
}

prop_compose! {
    fn moment()(
        seconds in prop_oneof![12 => 0.0f32..0.4, 1 => Just(0.0)],
        wish in wish(),
        blink_in in 0.0f32..10.0,
        turn in prop::array::uniform3(-3.2f32..3.2),
        middle in prop::array::uniform3(-500.0f32..500.0),
        origin in prop::array::uniform3(-3.0f32..3.0),
        way in prop::array::uniform3(-100.0f32..100.0),
    ) -> Moment {
        let middle = Vec3::from(middle);
        let head = Mat3::from_euler(EulerRot::XYZ, turn[0], turn[1], turn[2]);
        let view = EyeView {
            middle,
            origin: middle + Vec3::from(origin),
            head,
            target: Some(middle + head * (Vec3::from(way) + Vec3::Y * 120.0)),
        };
        Moment { seconds, wish, blink_in, view }
    }
}

fn wish_both(game: &Game, index: usize, wish: Wish, ours: &mut Eyes, theirs: &Original) {
    let handle = index as u32;
    // SAFETY: the signatures of `EyeTrackingService::ChangeEyeTarget`, `TrackTargetFor`, `ReleaseAtExtents` and
    // `MaintainAtExtents`.
    unsafe {
        match wish {
            Wish::Nothing => {}
            Wish::NewTarget => {
                let target = theirs.target.as_ref().map_or(0, Object::address);
                game.function::<unsafe extern "win64" fn(u32, &usize)>(0x1409bfff0)(handle, &target);
                ours.look_at_new_target();
            }
            Wish::LookFor(seconds) => {
                game.function::<unsafe extern "win64" fn(u32, f32)>(0x1409c0360)(handle, seconds);
                ours.look_for(seconds);
            }
            Wish::LetGo(lets_go) => {
                let address = if lets_go { 0x1409c0af0 } else { 0x1409c0b80 };
                game.function::<unsafe extern "win64" fn(u32)>(address)(handle);
                ours.let_go_at_sides(lets_go);
            }
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(3_000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn eyes_dart_around_their_target(
        seed: u32,
        strains: bool,
        people in vec((any::<bool>(), prop::array::uniform2(-0.1f32..0.1)), 1..4),
        moments in vec(moment(), 1..60),
    ) {
        let game = game();
        let mut settings = settings(&game, seed);
        if strains {
            let_eyes_strain(&game, &mut settings);
        }
        let blinking: BlinkSettings = game.settings(seed);
        // How long before its time a blink may come.
        let hurry = 6.0;
        set_global(&game, 0x1437332f0, hurry);
        let mut random = game.random(seed);
        let mut all: Vec<_> = people
            .iter()
            .map(|&(has_target, offset)| (Eyes::new(offset.into()), Original::new(offset.into(), has_target)))
            .collect();
        for (index, (_, theirs)) in all.iter().enumerate() {
            theirs.add(&game, index);
            if let Some(target) = &theirs.target {
                // Enough users that the game does not take it down.
                target.set(8, 1_000_000u32);
            }
        }
        set_global(&game, COUNT, all.len() as u32);

        for moment in &moments {
            for (index, (ours, theirs)) in all.iter_mut().enumerate() {
                wish_both(&game, index, moment.wish, ours, theirs);
                theirs.set_view(moment.view);
                theirs.face.set(Original::BLINK_TIME, moment.blink_in);
                // No height is the same, so that it is always taken over.
                theirs.face.set(Original::LIDS, 1234.5f32);
            }
            // SAFETY: the signature of `EyeTrackingService::UpdateEyeTracking`.
            unsafe { game.function::<unsafe extern "win64" fn(f32)>(0x1409c0410)(moment.seconds) };
            for (ours, theirs) in &mut all {
                let view = EyeView { target: moment.view.target.filter(|_| theirs.target.is_some()), ..moment.view };
                let step = ours.update(view, moment.seconds, &settings, &mut random);
                prop_assert_eq!(ours.offset(), theirs.offset());
                let Some(step) = step else { continue };
                prop_assert_eq!(blinking.follow_eyes * step.height, theirs.face.get::<f32>(Original::LIDS));
                let hurries = step.blinks && moment.blink_in <= hurry;
                prop_assert_eq!(hurries || moment.blink_in == 0.0, theirs.face.get::<f32>(Original::BLINK_TIME) == 0.0);
            }
        }
        set_global(&game, COUNT, 0u32);
    }
}

/// The game copies back the states of only half of its 30 pairs of eyes. The others never dart away from their target.
/// Here everybody's eyes do.
#[test]
#[ignore = "needs the game's executable"]
fn eyes_of_the_sixteenth_person_dart_too() {
    const PEOPLE: usize = 16;
    const ON_TARGET: u16 = 0x10;

    let game = game();
    let settings = settings(&game, 0);
    let mut random = Random::new(1);
    // Somebody who stands upright.
    let head = Mat3::from_cols(Vec3::Z, Vec3::Y, Vec3::NEG_X);
    let view = EyeView { middle: Vec3::ZERO, origin: Vec3::ZERO, head, target: None };
    let mut ours = Eyes::new(Vec2::ZERO);
    let theirs: Vec<_> = (0..PEOPLE).map(|_| Original::new(Vec2::ZERO, false)).collect();
    for (index, theirs) in theirs.iter().enumerate() {
        theirs.add(&game, index);
        theirs.set_view(view);
    }
    set_global(&game, COUNT, PEOPLE as u32);
    let mut darted = false;
    let mut states = [0u16; PEOPLE];
    let mut moved = [false; PEOPLE];
    for _ in 0..100 {
        // SAFETY: as in the other test, and the list of states has 30 numbers.
        unsafe {
            game.function::<unsafe extern "win64" fn(f32)>(0x1409c0410)(0.1);
            states = *game.global(STATES);
        }
        for (moved, state) in moved.iter_mut().zip(states) {
            *moved |= state & 0xf0 != ON_TARGET;
        }
        ours.update(view, 0.1, &settings, &mut random);
        darted |= ours.offset() != Vec2::ZERO;
    }
    set_global(&game, COUNT, 0u32);
    assert_eq!(moved.iter().filter(|&&moved| moved).count(), 15);
    assert_eq!(states[15] & 0xf0, ON_TARGET);
    assert!(darted);
}
