use std::f32::consts::{FRAC_PI_2, PI};

use f4_core::maths::Transform;
use f4_forms::{
    FormId, Link,
    activator::{Furniture, Marker},
};
use glam::{Mat3, Quat, Vec3};

use super::{Passage, Place, Site, Steps, Sweep, Use, Way, end_from, nearest_exit};

fn way(idle: char, end: Vec3) -> Way<char> {
    Way { idle, end, turn: Quat::IDENTITY, steps: Steps::default() }
}

fn with_steps(idle: char, end: Vec3) -> Way<char> {
    Way { steps: Steps { left: Some(0.5), right: None }, ..way(idle, end) }
}

/// A chair at 100, 0, 0 that looks along x, whose place is 10 units in front of it.
fn chair(markers: &[Marker]) -> Furniture {
    Furniture { flags: (1 << markers.len()) - 1, markers: markers.to_vec(), ..Furniture::default() }
}

fn site(furniture: &Furniture) -> Site<'_> {
    Site { furniture, position: Vec3::X * 100.0, heading: FRAC_PI_2, user_scale: 1.0 }
}

const IN_FRONT: Marker = Marker { position: [0.0, 10.0, 0.0], heading: 0.0, keyword: None, entries: u32::MAX };

#[test]
fn ways_lead_to_the_place_and_away_from_it() {
    let chair = chair(&[IN_FRONT]);
    let site = site(&chair);
    let step = |_: usize, _: &Marker| vec![way('a', Vec3::Y * 50.0)];
    // To the east, as headings go clockwise.
    let exits = site.exits(|_| false, step, |_| false);
    assert!(exits[0].entries[0].position.abs_diff_eq(Vec3::X * 160.0, 1e-3), "{exits:?}");
    let mut seen = Vec::new();
    let entries = site.entries(
        |_| false,
        step,
        |passage| {
            seen.push(*passage);
            false
        },
    );
    assert!(entries[0].entries[0].position.abs_diff_eq(Vec3::X * 60.0, 1e-3), "{entries:?}");
    assert!((entries[0].entries[0].heading - FRAC_PI_2).abs() < 1e-3);
    assert!(seen[0].is_entry && seen[0].to.abs_diff_eq(Vec3::X * 110.0, 1e-3));
    assert!(site.exits(|_| false, step, |_| true).is_empty());
}

#[test]
fn who_has_a_label_gets_the_place_for_it() {
    let label = |id| Some(Link::new(FormId(id)));
    let chair = chair(&[IN_FRONT, Marker { keyword: label(1), ..IN_FRONT }, Marker { keyword: label(2), ..IN_FRONT }]);
    let site = site(&chair);
    let markers = |labels: &[u32]| -> Vec<usize> {
        site.markers_for(|label| labels.contains(&label.id.0)).map(|(index, _)| index).collect()
    };
    assert_eq!(markers(&[]), [0]);
    assert_eq!(markers(&[2]), [2]);
    assert_eq!(markers(&[1, 2]), [1]);
}

#[test]
fn somebody_gets_up_where_they_can_walk() {
    let chair = chair(&[IN_FRONT]);
    let site = site(&chair);
    // One can walk from 140 on.
    let ground = |point: Vec3| Some(point.with_x(point.x.max(140.0)));
    let up = |ways: &[Way<char>]| site.way_up(&IN_FRONT, ways.iter().copied(), ground, |_| false);
    let (short, far) = (way('s', Vec3::Y * 10.0), way('f', Vec3::Y * 40.0));
    assert_eq!(up(&[short, far]), Some('f'));
    assert_eq!(up(&[with_steps('w', Vec3::Y * 40.0), short]), Some('w'));
    assert_eq!(up(&[with_steps('w', Vec3::Y * 40.0), short, far]), Some('f'), "without steps is best");
    assert_eq!(up(&[]), None);
    let nowhere = site.way_up(&IN_FRONT, [with_steps('w', Vec3::Y), short], |_| None, |_| false);
    assert_eq!(nowhere, Some('s'));
}

#[test]
fn the_nearest_exit_is_taken() {
    let chair = chair(&[IN_FRONT, Marker { position: [0.0, 90.0, 0.0], ..IN_FRONT }]);
    let exits = site(&chair).exits(|_| false, |_, _| vec![way('a', Vec3::ZERO)], |_| false);
    let user = Transform { rotation: Mat3::IDENTITY, translation: Vec3::X * 120.0, scale: 2.0 };
    let exit = |exits: &[Place<char>], marker| nearest_exit(exits, marker, &user, || Some(way('b', Vec3::Y * 3.0)));
    assert!(exit(&exits, None).unwrap().abs_diff_eq(Vec3::X * 110.0, 1e-3));
    assert!(exit(&exits, Some(1)).unwrap().abs_diff_eq(Vec3::X * 190.0, 1e-3));
    assert_eq!(exit(&exits, Some(2)), Some(Vec3::new(120.0, 12.0, 0.0)), "none is free");
    assert_eq!(end_from(&user, &way('b', Vec3::Y * 3.0)), Vec3::new(120.0, 12.0, 0.0));
}

#[test]
fn nobody_looks_right_at_the_furniture() {
    let passage = Passage { from: Vec3::ZERO, to: Vec3::X * 100.0, is_entry: true };
    let sweep = |is_entry| Use::default().sweep(&Passage { is_entry, ..passage }, 20.0, 100.0);
    let height = Vec3::Z * 30.0;
    assert_eq!(sweep(true), Some(Sweep { from: height, to: Vec3::X * 80.0 + height, radius: 10.0 }));
    assert_eq!(sweep(false), Some(Sweep { from: Vec3::X * 20.0 + height, to: Vec3::X * 100.0 + height, radius: 10.0 }));
    assert_eq!(Use::default().sweep(&passage, 100.0, 100.0), None);
}

#[test]
fn turning_around_changes_where_one_looks() {
    let chair = chair(&[IN_FRONT]);
    let turn = Way { turn: Quat::from_rotation_z(PI), ..way('a', Vec3::ZERO) };
    let exits = site(&chair).exits(|_| false, |_, _| vec![turn], |_| false);
    assert!((exits[0].entries[0].heading + FRAC_PI_2).abs() < 1e-3, "{exits:?}");
}
