//! What can be tested without the game.

use std::f32::consts::{FRAC_PI_2, PI};

use f4_core::{maths::Transform, random::Random};
use f4_world::ReferenceKey;
use glam::{Vec2, Vec3};

use super::{
    Camera, CameraSettings, Effect, Followed, Frame, Surroundings, View,
    bones::Bones,
    dialogue::{DialogueSettings, StepBack, step_back},
    first_person::Doing,
    free::FreeInput,
    solid::{Ignored, Met, Near, Owner, SolidSettings},
    talking::{TalkingSettings, Turning, looks_beside},
    third_person::Drawn,
    walls::{Sweep, Visibility, Walls},
};

/// A wall that one cannot go through to the east, if there is one.
struct East(Option<f32>);

impl Walls for East {
    fn sweep(&self, from: Vec3, to: Vec3, radius: f32) -> Sweep {
        let stop = self.0.map(|wall| wall - radius).filter(|&wall| from.x <= wall && to.x > wall);
        Sweep { stop: stop.map(|wall| from.lerp(to, (wall - from.x) / (to.x - from.x))), person: None }
    }

    fn ray(&self, from: Vec3, to: Vec3) -> Option<Vec3> {
        self.sweep(from, to, 0.0).stop
    }

    fn is_way_free(&self, from: Vec3, to: Vec3, radius: f32, _: Option<ReferenceKey>) -> bool {
        self.sweep(from, to, radius).stop.is_none()
    }

    fn touches_followed(&self, _: Vec3, _: f32) -> bool {
        false
    }

    fn visibility(&self, _: ReferenceKey) -> Visibility {
        Visibility::Visible
    }
}

/// Somebody at the origin who looks north.
fn player() -> Followed {
    Followed {
        is_player: true,
        position: Vec3::ZERO,
        root: Some(Transform::IDENTITY),
        heading: 0.0,
        body_heading: 0.0,
        pitch: 0.0,
        pitch_limits: [-1.3, 1.3],
        slope: 0.0,
        eye_height: 120.0,
        head_without_body: None,
        pivots_to_face_camera: false,
        is_screen_space: false,
        desired_speed: 0.0,
        is_bleeding_out: false,
        is_in_power_armor: false,
        is_in_furniture: false,
        is_getting_into_furniture: false,
        has_special_seat: false,
    }
}

/// A frame in which nothing happens.
fn frame() -> Frame<'static> {
    Frame {
        seconds: 0.02,
        real_seconds: 0.02,
        player_time: 1.0,
        clock: 0,
        holds_pitch: false,
        look: Vec2::ZERO,
        free: FreeInput::default(),
        uses_gamepad: false,
        is_toggle_held: false,
        is_vanity_allowed: true,
        can_change_view: true,
        is_vats_on: false,
        is_aiming: false,
        drawn: Drawn::Nothing,
        is_player_knocked_down: false,
        player_position: Vec3::ZERO,
        doing: Doing::default(),
        arms: None,
        bones: Bones::default(),
        middle: None,
        riding: None,
        player: ReferenceKey::default(),
        mount: None,
        talking: [None; 2],
        shot: None,
        turned_aside: 0.0,
        watched: Vec3::ZERO,
        shaking: None,
    }
}

/// Runs something with a camera and everything around it, and gives what others have to do.
fn with(walls: &dyn Walls, action: impl FnOnce(&mut Camera, &CameraSettings, &mut Surroundings<'_>)) -> Vec<Effect> {
    let settings = CameraSettings::default();
    let mut camera = Camera::new(&settings);
    let (frame, mut followed, mut random, mut effects) = (frame(), player(), Random::new(1), Vec::new());
    let mut around =
        Surroundings { frame: &frame, followed: &mut followed, walls, random: &mut random, effects: &mut effects };
    action(&mut camera, &settings, &mut around);
    effects
}

#[test]
fn views_come_back_to_the_one_before() {
    with(&East(None), |camera, settings, around| {
        assert_eq!((camera.view(), camera.returns()), (View::FirstPerson, &[][..]));
        camera.show_third_person(settings, around, false);
        camera.start_vanity(settings, around);
        assert_eq!((camera.view(), camera.returns()), (View::Vanity, &[View::ThirdPerson][..]));
        camera.open_menu(settings, around);
        // What begins while the menu is open waits below it.
        camera.start_bleedout(settings, around);
        assert_eq!(camera.view(), View::Menu);
        assert_eq!(camera.returns(), [View::ThirdPerson, View::Vanity, View::Bleedout]);
        camera.come_back(settings, around);
        camera.come_back(settings, around);
        camera.come_back(settings, around);
        assert_eq!((camera.view(), camera.returns()), (View::ThirdPerson, &[][..]));
    });
}

#[test]
fn the_first_person_shows_arms() {
    let effects = with(&East(None), |camera, settings, around| {
        camera.show_third_person(settings, around, false);
        camera.show_first_person(settings, around);
        // Nothing changes if it is already there.
        camera.show_first_person(settings, around);
    });
    assert_eq!(effects.iter().filter(|&&effect| effect == Effect::ShowArms(true)).count(), 1);
}

#[test]
fn the_camera_turns_around_the_player_in_front_of_a_wall() {
    // Of the 300 units that the camera wants to be away, a wall leaves 50, and the camera needs 15 of these.
    with(&East(Some(50.0)), |camera, settings, around| {
        camera.start_vanity(settings, around);
        let mut farthest = Vec2::ZERO;
        for _ in 0..1100 {
            let eye = camera.update(settings, around);
            assert!(eye.position.x < 35.01 && eye.position.z == 120.0, "{}", eye.position);
            farthest = farthest.max(Vec2::new(eye.position.x, -eye.position.x));
        }
        assert!((farthest - Vec2::new(35.0, 300.0)).abs().max_element() < 0.5, "{farthest}");
    });
}

#[test]
fn people_do_not_stop_the_camera_but_things_do() {
    let (settings, person) = (SolidSettings::default(), ReferenceKey::default());
    let owner = Owner { reference: Some(person), is_actor: true, ball: (Vec3::ZERO, 60.0), ..Owner::default() };
    let met = Met { layer: 8, point: Vec3::X * 100.0, is_back: false, owner: Some(owner) };
    let mut near = None;
    assert!(!Ignored::default().is_in_way(&settings, &met, &mut near));
    // Somebody of this size is made invisible from 60 units and 30 more on.
    let near: Near = near.unwrap();
    assert!(near.is_close(&settings, Vec3::X * 189.0) && !near.is_close(&settings, Vec3::X * 191.0));

    let wall = Met { layer: 1, owner: Some(Owner { is_actor: false, ..owner }), ..met };
    assert!(Ignored::default().is_in_way(&settings, &wall, &mut None));
    assert!(!Ignored::default().is_in_way(&settings, &Met { is_back: true, ..wall }, &mut None));
    assert!(!Ignored { seat: Some(person), ..Ignored::default() }.is_in_way(&settings, &wall, &mut None));
}

#[test]
fn the_player_steps_back_from_somebody_if_there_is_room() {
    let settings = DialogueSettings::default();
    let step = |walls: East, is_good| step_back(&settings, Vec3::ZERO, 120.0, Vec3::X * -30.0, &walls, |_| is_good);
    // They should be 80 units apart.
    assert_eq!(step(East(None), true), Some(StepBack::To(Vec3::X * 50.0)));
    assert_eq!(step(East(Some(54.0)), true), Some(StepBack::Walk(50.0)));
    assert_eq!(step(East(None), false), Some(StepBack::Walk(50.0)));
}

#[test]
fn the_player_turns_the_short_way() {
    let settings = TalkingSettings::default();
    let mut turning = Turning::default();
    // From north-west to somebody in the east, a bit past north.
    turning.begin(&settings, 1000, [2.0 * PI - 0.5, 0.0], Vec3::ZERO, Vec3::X * 100.0, false);
    let start = turning.update(1000).unwrap();
    assert!((start.x - (2.0 * PI - 0.5)).abs() < 1e-5);
    let end = turning.update(1000 + 1850).unwrap();
    assert!((end - Vec2::new(2.0 * PI + FRAC_PI_2, 0.2)).abs().max_element() < 1e-5, "{end}");
    assert_eq!(turning.update(3000), None);
}

#[test]
fn looking_beside_somebody_has_a_side() {
    let beside = |heading| looks_beside(Vec3::ZERO, Vec3::X, heading).unwrap();
    assert!((beside(0.0) - FRAC_PI_2).abs() < 1e-6);
    assert!((beside(PI) + FRAC_PI_2).abs() < 1e-6);
    assert!((beside(-PI) + FRAC_PI_2).abs() < 1e-5);
    assert_eq!(looks_beside(Vec3::ZERO, Vec3::Z, 0.0), None);
}
