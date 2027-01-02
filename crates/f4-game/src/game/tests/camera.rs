//! What the player sees the small game through. There are no bodies, so the camera looks at a head of its own.

use std::f32::consts::PI;

use f4_physics::{Layers, World};
use glam::Vec3;

use crate::footing::tests::add;

use super::{D, FLOOR, FRAC_PI_2, Pace, Play, S, SPACE, V, Viewpoint, W};

const FRAME: f32 = 1.0 / 60.0;
const EYES: f32 = FLOOR + Viewpoint::HEIGHT;

impl Play {
    /// Begins at 2,000 to the east, seen from behind.
    fn from_behind() -> Self {
        let mut play = Self::at(2000.0);
        play.pass(&[V], 1);
        play.pass(&[], 60);
        assert!(play.game.camera.is_behind());
        play
    }

    /// Lets short frames pass in which these keys are down.
    fn pass(&mut self, keys: &[i32], frames: u32) {
        self.keys.down = keys.to_vec();
        for _ in 0..frames {
            self.game.frame(FRAME, &mut self.keys, &mut self.seen).unwrap();
        }
    }

    /// How far to the east the player is.
    fn east(&self) -> f32 {
        self.game.viewpoint.place.x
    }
}

#[test]
fn the_eye_comes_after_who_walks_and_is_there_at_once_with_who_is_put() {
    let mut play = Play::at(2000.0);
    play.pass(&[], 1);
    assert!(play.seen.eye.position.abs_diff_eq(Vec3::new(2000.0, 2000.0, EYES), 0.1), "{:?}", play.seen.eye);
    play.pass(&[W], 60);
    let behind = play.east() - play.seen.eye.position.x;
    assert!(behind > 5.0 && behind < 60.0, "{behind} behind");
    play.pass(&[], 60);
    assert!((play.east() - play.seen.eye.position.x).abs() < 0.1);

    let there = Viewpoint { place: Vec3::new(2200.0, 2000.0, EYES), heading: 0.0, pitch: 0.0 };
    play.game.put(there);
    play.pass(&[], 1);
    assert!(play.seen.eye.position.abs_diff_eq(there.place, 0.1), "{:?}", play.seen.eye);
    assert!((play.seen.eye.turn * Vec3::Y).abs_diff_eq(Vec3::Y, 1e-4), "{:?}", play.seen.eye);
}

#[test]
fn a_menu_stops_the_camera() {
    let mut play = Play::at(2000.0);
    play.pass(&[W], 30);
    let eye = play.seen.eye;
    play.game.pace = Pace::Paused;
    play.pass(&[W, V], 1);
    play.pass(&[], 30);
    assert_eq!(play.seen.eye, eye);
    assert!(!play.game.camera.is_behind());
}

#[test]
fn a_button_changes_the_view_and_back() {
    let mut play = Play::at(2000.0);
    play.pass(&[], 1);
    assert!(!play.game.camera.shows_player());
    play.pass(&[V], 1);
    assert!(!play.game.camera.is_behind(), "it is not let go yet");
    play.pass(&[], 1);
    assert!(play.game.camera.is_behind());
    play.pass(&[], 60);
    play.pass(&[V], 1);
    play.pass(&[], 60);
    assert!(!play.game.camera.is_behind() && !play.game.camera.shows_player());
}

#[test]
fn who_is_seen_from_behind_walks_in_the_directions_of_the_picture() {
    let mut play = Play::from_behind();
    // Back is towards the camera, which still looks to the east. So the player turns around first.
    play.pass(&[S], 120);
    let Viewpoint { heading, place, .. } = play.game.viewpoint;
    assert!((heading - 1.5 * PI).abs() < 0.05, "{heading}");
    assert!(place.x < 1400.0, "{place}");
    assert!((play.game.camera.heading() - FRAC_PI_2).abs() < 0.01, "{}", play.game.camera.heading());
    assert!((play.seen.eye.turn * Vec3::Y).x > 0.99, "{:?}", play.seen.eye);
}

#[test]
fn who_flies_goes_where_they_look() {
    let mut play = Play::from_behind();
    play.game.footing.fly();
    let place = play.game.viewpoint.place;
    play.pass(&[S, SPACE], 60);
    let way = play.game.viewpoint.place - place;
    assert!(way.x < -100.0 && way.z > 100.0, "{way}");
    assert!((play.game.viewpoint.heading - FRAC_PI_2).abs() < 0.01);

    // The mouse turns both of them together.
    play.keys.mouse = 10;
    play.pass(&[W], 30);
    let (player, camera) = (play.game.viewpoint.heading, play.game.camera.heading());
    assert!(player > FRAC_PI_2 + 0.1 && (player - camera).abs() < 0.01, "{player} {camera}");
}

#[test]
fn the_mouse_only_turns_the_camera_around_who_stands() {
    let mut play = Play::from_behind();
    play.keys.mouse = 10;
    play.pass(&[], 30);
    let (player, camera) = (play.game.viewpoint.heading, play.game.camera.heading());
    assert!((player - FRAC_PI_2).abs() < 0.01 && camera > FRAC_PI_2 + 0.1, "{player} {camera}");
}

#[test]
fn the_wheel_brings_the_camera_away_and_closer() {
    /// How far one step of the wheel goes, of the 150 that there are.
    const STEP: f32 = 0.075 * 150.0;

    let mut play = Play::from_behind();
    let mut away = |wheel| {
        play.keys.wheel = wheel;
        play.pass(&[], 1);
        play.keys.wheel = 0;
        play.pass(&[], 60);
        play.game.viewpoint.place.distance(play.seen.eye.position)
    };
    // A new game has the camera at the head until somebody zooms out.
    let found = [away(0), away(-120), away(-120), away(120)];
    let wanted = [0.0, STEP, 2.0 * STEP, STEP];
    assert!(found.iter().zip(wanted).all(|(found, wanted)| (found - wanted).abs() < 0.1), "{found:?}");
}

#[test]
fn only_ways_over_the_ground_move_the_legs() {
    let mut play = Play::at(2000.0);
    let mut speed = |keys: &[i32]| {
        play.pass(keys, 1);
        play.game.wishes.speed()
    };
    assert_eq!([speed(&[SPACE]), speed(&[W, SPACE]), speed(&[W, D])], [0.0, 400.0, 400.0]);
}

#[test]
fn a_wall_stops_the_camera() {
    /// The layer of the ground. The camera goes through other things that belong to nothing, as these would.
    const GROUND: u8 = 17;
    /// How far behind the player it is.
    const WALL: f32 = 30.0;

    let mut play = Play::from_behind();
    // The small game says of no layer what stops it. So there is a world for this test, in which all do.
    play.game.solids.world = World::new(Layers { collides: [u64::MAX; 64], triggers: 0 });
    add(&mut play.game.solids.world, GROUND, [1000.0, 1000.0, FLOOR - 10.0], [3000.0, 3000.0, FLOOR]);
    let behind = |play: &Play| play.east() - play.seen.eye.position.x;
    play.keys.wheel = -120;
    play.pass(&[], 6);
    play.keys.wheel = 0;
    play.pass(&[], 60);
    assert!(behind(&play) > 2.0 * WALL, "{}", behind(&play));

    let [near, far] = [play.east() - WALL, play.east() - WALL - 10.0];
    add(&mut play.game.solids.world, GROUND, [far, 1000.0, FLOOR - 100.0], [near, 3000.0, FLOOR + 400.0]);
    play.pass(&[], 60);
    assert!((1.0..WALL).contains(&behind(&play)), "{}", behind(&play));
}
