//! Numbers worked out by hand.

use f4_world::ActorKey;
use glam::Vec3;
use slotmap::SlotMap;

use super::{Nearby, closest, within};

#[test]
fn the_nearest_come_first() {
    let mut made = SlotMap::<ActorKey, ()>::with_key();
    let keys: Vec<ActorKey> = (0..70).map(|_| made.insert(())).collect();
    let near = Nearby::new([(keys[0], 9.0), (keys[1], 4.0), (keys[2], 9.0), (keys[3], 1.0)]);
    assert_eq!(near.actors().iter().map(|(actor, _)| *actor).collect::<Vec<_>>(), [3, 1, 0, 2].map(|it| keys[it]));
    // The 65th is the nearest, and comes too late.
    let near = Nearby::new(keys.iter().enumerate().map(|(place, key)| (*key, 100.0 - place as f32)));
    assert_eq!((near.actors().len(), near.actors()[0]), (Nearby::MOST, (keys[63], 37.0)));
}

#[test]
fn the_edge_is_outside() {
    let mut made = SlotMap::<ActorKey, ()>::with_key();
    let people = [2.0, 1.0, -1.0].map(|x| (made.insert(()), Vec3::new(x, 0.0, 0.0)));
    let near: Vec<_> = within(people, Vec3::ZERO, 2.0).collect();
    assert_eq!(near, [(people[1].0, 1.0), (people[2].0, 1.0)]);
    assert_eq!(closest(people, Vec3::ZERO, 2.0), Some(people[1].0));
    assert_eq!(closest(people, Vec3::ZERO, 1.0), None);
}
