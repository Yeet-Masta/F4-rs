//! Each view of the player, and going from one to another.

use super::*;

#[test]
#[ignore = "needs the game's executable"]
fn out_of_ones_own_eyes() {
    compare(100, 300, 1e-4, |both, walk, _| {
        both.now.drawn = Drawn::Gun;
        walk.animate_arms(&mut both.now);
        shake(both, walk);
        both.now.holds_pitch ^= walk.chance(2);
        if walk.chance(5) {
            // Faster than the arms can follow.
            both.now.people[0].pitch = walk.random.between(LOOKING[0], LOOKING[1]);
        }
        if walk.chance(3) {
            let is_led = walk.chance(50);
            both.both(change::LEAD, [usize::from(is_led), 0], |ours, _, _| ours.lead_first_person(is_led));
        }
        if walk.chance(3) {
            let is_led = walk.chance(50);
            both.both(change::LEAD_ARMS, [usize::from(is_led), 0], |ours, _, _| ours.lead_arms(is_led));
        }
    });
}

/// The view that looks exactly out of the camera of the arms, which the game has but never uses.
#[test]
#[ignore = "needs the game's executable"]
fn through_iron_sights() {
    compare(20, 60, 1e-4, |both, walk, frame| {
        walk.animate_arms(&mut both.now);
        if frame == 5 {
            both.both(change::SIGHTS, [0; 2], |ours, settings, around| ours.push(settings, around, View::Sights));
        }
    });
}

/// Goes from view to view at random, with all that the game does then.
#[test]
#[ignore = "needs the game's executable"]
fn from_one_view_to_another() {
    let mut seen = [0; 13];
    compare(200, 400, 1e-3, |both, walk, frame| {
        if frame % 40 == 0 {
            walk.build(&mut both.now);
        }
        walk.animate(&mut both.now);
        let draws = walk.chance(3);
        if draws {
            both.now.drawn = [Drawn::Nothing, Drawn::Gun, Drawn::Other][walk.random.below(3) as usize];
        }
        walk.animate_arms(&mut both.now);
        if draws {
            let (riding, drawn) = (both.now.riding, both.now.drawn);
            both.both(change::HOLD, [usize::from(drawn != Drawn::Nothing), 0], |ours, settings, _| {
                ours.hold(settings, riding, drawn);
            });
        }
        walk.act(&mut both.now);
        both.now.can_change_view = true;
        both.now.middle = Some(both.now.people[0].position + Vec3::Z * 40.0);
        both.now.free = FreeInput {
            movement: walk.vector(1.0).truncate(),
            rise: walk.random.between(-1.0, 1.0),
            lift: walk.random.integer_between(-1, 1) as i8,
            runs: walk.chance(50),
        };
        shake(both, walk);
        if walk.chance(12) {
            go_elsewhere(both, walk);
        }
        if walk.chance(3) {
            let looking = walk.chance(80).then(|| both.followed().looking());
            both.both(change::LEVEL, [usize::from(looking.is_some()), 0], |ours, _, _| ours.look_level(looking));
        }
        seen[both.ours.view() as usize] += 1;
    });
    // V.A.T.S., dialogues and the way of the original to have iron sights are not among them.
    for view in [0, 1, 3, 5, 6, 7, 8, 9, 11] {
        assert!(seen[view] > 500, "{:?} was seen in {} frames", View::ALL[view], seen[view]);
    }
}

/// Changes the view in one of the ways that fit to what goes on.
fn go_elsewhere(both: &mut Both<'_>, walk: &mut Walk) {
    match (both.ours.view(), walk.random.below(11)) {
        (View::Vanity, _) => both.both(change::STOP_VANITY, [0; 2], Camera::stop_vanity),
        (View::Free, _) => both.both(change::FREE, [0; 2], Camera::toggle_free),
        (View::Menu, choice @ 0..6) => {
            let (number, direction) = [
                (0, Direction::None),
                (1, Direction::Up),
                (2, Direction::Left),
                (3, Direction::Right),
                (4, Direction::Down),
                (5, Direction::Sky),
            ][choice as usize];
            let state = both.state(6);
            both.ours.choose_in_menu(&both.settings, direction);
            // SAFETY: the signature of `TweenMenuCameraState::SetCameraPosition`.
            unsafe { both.game.function::<unsafe extern "win64" fn(*mut Memory, i32)>(0x1_4125_5fc0)(state, number) };
        }
        (View::Menu, _) => {
            both.ours.close_menu();
            // SAFETY: the signature of `TweenMenuCameraState::ZoomInAndCloseCamera`.
            unsafe { both.game.function::<unsafe extern "win64" fn(*mut Memory)>(0x1_4125_60f0)(both.state(6)) };
        }
        (View::Bleedout, choice) => {
            let at_once = choice < 3;
            both.both(change::STOP_BLEEDOUT, [usize::from(at_once), 0], |ours, settings, around| {
                ours.stop_bleedout(settings, around, at_once);
            });
        }
        (View::Transition, _) => {}
        (View::Animated, _) => both.both(change::STOP_ANIMATION, [0; 2], Camera::stop_animation),
        (View::Mounted, 0..3) => {
            both.now.is_knocked_down = walk.chance(30);
            both.both(change::DISMOUNT, [0; 2], Camera::dismount);
            both.now.is_knocked_down = false;
            both.now.riding = None;
        }
        (View::Seated, 0..5) => get_up(both, walk.chance(20)),
        (_, 0) => both.show_third_person(),
        (_, 1) => both.show_first_person(),
        (_, 2) if both.ours.allows_vanity() => both.both(change::START_VANITY, [0; 2], Camera::start_vanity),
        (_, 3) => both.both(change::OPEN_MENU, [0; 2], Camera::open_menu),
        (_, 4) => both.both(change::FREE, [0; 2], Camera::toggle_free),
        (_, 5) => both.both(change::START_BLEEDOUT, [0; 2], Camera::start_bleedout),
        (_, 6) if both.now.riding.is_none() => {
            let seats =
                [Seat::Chair, Seat::ThirdPerson, Seat::FirstPerson { is_used: walk.chance(50) }, Seat::Workbench];
            let seat = seats[walk.random.below(4) as usize];
            both.now.seat = Some(seat);
            let furniture = both.people[FURNITURE as usize].address();
            both.both(change::SIT, [furniture, 0], |ours, settings, around| ours.sit_down(settings, around, seat));
            let is_there = walk.chance(50);
            both.now.people.iter_mut().for_each(|person| person.is_in_furniture = true);
            (both.now.sit_state, both.now.doing.is_seated) = if is_there { (3, true) } else { (1, false) };
        }
        (_, 7) => start_animation(both, walk.chance(60)),
        (_, 8) => get_up(both, false),
        (_, 9) if both.now.riding.is_none() => {
            if walk.chance(50) {
                let insists = walk.chance(50);
                both.both(change::OPEN_PIP_BOY, [usize::from(insists), 0], |ours, settings, around| {
                    ours.open_pip_boy(settings, around, insists);
                });
            } else {
                both.both(change::CLOSE_PIP_BOY, [0; 2], Camera::close_pip_boy);
            }
        }
        (view, 10) if both.now.riding.is_none() => {
            if view == View::ThirdPerson && walk.chance(50) {
                both.both(change::LEAVE_THIRD_PERSON, [0; 2], Camera::leave_third_person);
            } else {
                both.both(change::PUSH_THIRD_PERSON, [0; 2], |ours, settings, around| {
                    ours.push(settings, around, View::ThirdPerson);
                });
            }
        }
        _ => {}
    }
}

fn get_up(both: &mut Both<'_>, goes_on: bool) {
    let seat = both.now.seat.filter(|_| both.followed().is_in_furniture && both.now.sit_state != 0);
    both.both(change::GET_UP, [usize::from(goes_on), 0], |ours, settings, around| {
        ours.get_up(settings, around, seat, goes_on);
    });
    both.now.seat = None;
    both.now.people.iter_mut().for_each(|person| person.is_in_furniture = false);
    (both.now.sit_state, both.now.doing.is_seated) = (0, false);
}

/// An animation begins to move the camera, alone or not.
fn start_animation(both: &mut Both<'_>, alone: bool) {
    both.now.bone = Some(Transform { translation: Vec3::new(2.0, 30.0, 90.0), ..Transform::IDENTITY });
    both.show();
    both.with_ours(|ours, settings, around| ours.start_animation(settings, around, alone));
    let bone = both.nodes[BONE].address();
    // The game looks for the bone by its name, and the stand-in knows only one.
    let before = stage(|stage| std::mem::replace(&mut stage.target, bone));
    let name = 0usize;
    // SAFETY: the signature of `PlayerCamera::StartAnimatedMode`. Nothing looks into the name.
    unsafe {
        let start: unsafe extern "win64" fn(*mut Memory, &usize, bool) = both.game.function(0x1_4124_bc70);
        start(&raw mut *both.theirs, &name, !alone);
    }
    stage(|stage| stage.target = before);
}

/// Rides from view to view.
#[test]
#[ignore = "needs the game's executable"]
fn on_a_mount() {
    let mut is_steered = true;
    let mut seen = 0;
    compare(100, 400, 1e-3, |both, walk, frame| {
        if frame % 60 == 0 {
            walk.build(&mut both.now);
        }
        walk.animate(&mut both.now);
        walk.act(&mut both.now);
        shake(both, walk);
        is_steered ^= walk.chance(3);
        if let Some(mount) = &mut both.now.riding {
            // One that stands still does not go anywhere.
            mount.is_steered = is_steered && both.now.people[1].desired_speed != 0.0;
            mount.heading = both.now.people[1].heading;
        }
        both.now.middle = Some(both.now.people[1].position + Vec3::Z * 40.0);
        both.now.can_change_view = true;
        if both.now.riding.is_some() && walk.chance(5) {
            go_elsewhere(both, walk);
        }
        if both.ours.view() == View::Mounted {
            seen += 1;
            if walk.chance(5) {
                let button = Button { is_down: walk.chance(50), held: walk.random.between(0.0, 0.6) };
                buttons::press(both, if walk.chance(70) { Press::Toggle(button) } else { Press::ZoomOut });
            }
        }
        if frame % 100 == 20 && both.now.riding.is_none() {
            both.now.riding = Some(Mount {
                heading: both.now.people[1].heading,
                is_steered: false,
                camera: Some(Vec3::new(10.0, -200.0, 30.0)),
            });
            both.show();
            let mount = both.people[MOUNT as usize].address();
            both.both(change::MOUNT, [ptr::from_ref(&mount).addr(), 0], Camera::mount);
        } else if frame % 100 == 90 && both.ours.view() == View::Mounted {
            both.both(change::DISMOUNT, [0; 2], Camera::dismount);
            both.now.riding = None;
        }
    });
    assert!(seen > 5000, "{seen} frames on a mount");
}

#[test]
#[ignore = "needs the game's executable"]
fn from_behind() {
    compare(40, 300, 1e-4, |both, _, frame| {
        if frame == 3 {
            both.show_third_person();
        }
    });
}

#[test]
#[ignore = "needs the game's executable"]
fn from_behind_with_all_that_one_does() {
    compare(60, 300, 1e-4, |both, walk, frame| {
        if frame == 3 {
            both.show_third_person();
        }
        walk.act(&mut both.now);
    });
}

/// The player can also look at somebody else, if a script wants it.
#[test]
#[ignore = "needs the game's executable"]
fn from_behind_somebody_else() {
    compare(60, 300, 1e-4, |both, walk, frame| {
        if frame == 3 {
            both.show_third_person();
            both.now.follows_other = true;
            both.theirs.set(0x64, MOUNT);
        }
        walk.act(&mut both.now);
    });
}

#[test]
#[ignore = "needs the game's executable"]
fn from_behind_between_walls() {
    compare(60, 300, 1e-4, |both, walk, frame| {
        if frame == 3 {
            both.show_third_person();
        }
        if frame % 40 == 0 {
            walk.build(&mut both.now);
        }
        if frame > 150 {
            walk.act(&mut both.now);
            shake(both, walk);
        }
    });
}

#[test]
#[ignore = "needs the game's executable"]
fn from_behind_by_bones() {
    // The game measures how much of the way is free only from west to east. If the camera looks almost exactly north,
    // rounding is a large part of this, and shows for one frame.
    compare(100, 300, 1e-3, |both, walk, frame| {
        if frame == 3 {
            both.show_third_person();
        }
        if frame % 40 == 0 {
            walk.build(&mut both.now);
        }
        walk.animate(&mut both.now);
        if frame > 100 {
            walk.act(&mut both.now);
            shake(both, walk);
        }
    });
}
