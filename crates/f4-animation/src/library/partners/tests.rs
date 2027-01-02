use f4_core::{maths::Transform, name::Name};
use glam::{Mat3, Vec3};

use super::{Body, Partners, Reply, draw_together, seen_from_leader};
use crate::library::GraphId;

const PERSON: GraphId = GraphId(7);
const DOG: GraphId = GraphId(8);

fn at(x: f32, y: f32) -> Transform {
    Transform { translation: Vec3::new(x, y, 0.0), ..Transform::IDENTITY }
}

fn read(file: &str) -> Partners {
    let mut partners = Partners::default();
    partners.add(file.as_bytes()).unwrap();
    partners
}

fn mark(partners: &Partners, graph: GraphId, event: &str) -> Option<(u32, Vec3)> {
    partners.mark(graph, Name::new(event)).map(|mark| (mark.scene, mark.place.translation))
}

#[test]
fn each_version_has_its_lines() {
    let old = "3\nname\n1 2 3\n1 0 0 0\na\nb\nc\n";
    let short = "3\r\n1 2 3\r\n1 0 0 0\r\n";
    for file in [
        format!("V2\n2\n7\n1\nPet\n{old}8\n0\n"),
        format!("V3\n1\n1\nPet\n{old}1\n7\n"),
        format!("V4\r\n1\r\n1\r\nPet\r\n{short}2\r\n7\r\n9\r\n"),
    ] {
        let partners = read(&file);
        assert_eq!(mark(&partners, PERSON, "pet"), Some((3, Vec3::new(1.0, 2.0, 3.0))), "{file}");
        assert_eq!(mark(&partners, DOG, "pet"), None, "{file}");
    }
    assert_eq!(read(&format!("V1\n1\nPet\n{old}")), Partners::default(), "nobody knows for which graph it is");
}

#[test]
fn numbers_of_scenes_are_cut_to_32_bits() {
    let partners = read("V4\n1\n1\nPet\n4294967298\n0 0 0\n1 0 0 0\n1\n7\n");
    assert_eq!(mark(&partners, PERSON, "Pet"), Some((2, Vec3::ZERO)));
}

#[test]
fn files_can_have_fewer_lists_than_they_say() {
    let partners = read("V4\n4000000000\n1\nPet\n3\n1 0 0\n1 0 0 0\n1\n7\n");
    assert_eq!(mark(&partners, PERSON, "Pet"), Some((3, Vec3::X)));
}

#[test]
fn the_last_mark_of_an_event_takes_the_place_of_the_first() {
    let partners = read("V4\n1\n2\nPet\n3\n1 0 0\n1 0 0 0\npet\n4\n0 1 0\n1 0 0 0\n1\n7\n");
    assert_eq!(mark(&partners, PERSON, "Pet"), Some((4, Vec3::Y)));
    let scenes: Vec<u32> = partners.parts(PERSON).iter().map(|(_, mark)| mark.scene).collect();
    assert_eq!(scenes, [4, 4], "nothing is left of the first one");
}

#[test]
fn damaged_files_change_nothing() {
    for file in [
        "V4\n1\n4000000000\nPet\n3\n0 0 0\n1 0 0 0\n",
        "V4\n1\n1\nPet\n3\n0 0\n1 0 0 0\n1\n7\n",
        "V4\n1\n1\nPet\n3\n0 0 0\n1 0 0\n1\n7\n",
        "V4\n1\n0\n2\n7\n",
        "V4\n1\n0\n1\n7\nmore\n",
    ] {
        let mut partners = Partners::default();
        assert!(partners.add(file.as_bytes()).is_err(), "{file}");
        assert_eq!(partners, Partners::default());
    }
}

#[test]
fn the_farthest_one_replies() {
    let partners = read(
        "V4\n2\n2\nPet\n3\n0 0 0\n1 0 0 0\nWave\n5\n0 0 0\n1 0 0 0\n1\n7\n\
         4\nNear\n3\n0 1 0\n1 0 0 0\nBePetted\n3\n0 -9 0\n1 0 0 0\nSame\n3\n0 9 0\n1 0 0 0\nBark\n4\n0 99 0\n1 0 0 0\n1\n8\n",
    );
    let reply = |event: &str, other: &[GraphId]| partners.reply(&[GraphId(1), PERSON], Name::new(event), other);
    assert_eq!(reply("Pet", &[DOG]), Reply::With(Name::new("BePetted")));
    assert_eq!(reply("Pet", &[GraphId(1), DOG, PERSON]), Reply::With(Name::new("BePetted")));
    assert_eq!(reply("Wave", &[DOG]), Reply::Impossible);
    assert_eq!(reply("Jump", &[DOG]), Reply::Alone);
}

#[test]
fn places_are_seen_from_the_leader() {
    let quarter = Transform { rotation: Mat3::from_rotation_z(std::f32::consts::FRAC_PI_2), ..at(10.0, 0.0) };
    let seen = seen_from_leader([&quarter, &Transform::IDENTITY], [&at(10.0, 4.0), &at(0.0, 1.0)]);
    assert!(seen.translation.abs_diff_eq(Vec3::new(5.0, 0.0, 0.0), 1e-5), "{seen:?}");
}

#[test]
fn people_come_together() {
    let body = |place| Body { place, rise: 0.0 };
    let (mut leader, mut other) = (body(at(0.0, 0.0)), body(at(0.0, 100.0)));
    let wanted = at(0.0, 60.0);
    draw_together(&mut leader, &mut other, &wanted, 0.0, 0.0);
    assert_eq!((leader.place, other.place), (at(0.0, 0.0), at(0.0, 100.0)), "not at once");
    draw_together(&mut leader, &mut other, &wanted, 1.0, 0.0);
    assert!(leader.place.translation.abs_diff_eq(Vec3::Y * 8.0, 1e-4), "a fifth of 40 units for each: {leader:?}");
    assert!(other.place.translation.abs_diff_eq(Vec3::Y * 92.0, 1e-4), "{other:?}");
    for _ in 0..50 {
        draw_together(&mut leader, &mut other, &wanted, 1.0, 0.0);
    }
    let between = other.place.translation - leader.place.translation;
    assert!(between.abs_diff_eq(Vec3::Y * 60.0, 1e-3), "{between}");
}

#[test]
fn both_go_down_together() {
    let body = |rise| Body { place: at(0.0, 0.0), rise };
    let heights = |rises: [f32; 2], fall| {
        let [mut leader, mut other] = rises.map(body);
        draw_together(&mut leader, &mut other, &Transform::IDENTITY, 1.0, fall);
        [leader.place.translation.z, other.place.translation.z]
    };
    assert_eq!(heights([-3.0, 1.0], 0.0), [-1.0; 2]);
    assert_eq!(heights([3.0, 1.0], 0.0), [0.0; 2], "never up");
    assert_eq!(heights([3.0, 1.0], -2.0), [-2.0; 2]);
}
