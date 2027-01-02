//! How two people get to where their animation wants them.

use std::ptr;

use f4_animation::library::partners::{Body, draw_together, seen_from_leader};
use f4_core::{maths::Transform, random::Random};
use f4_oracle::{game::game, shading::Memory};
use glam::{EulerRot, Mat3, Vec3, Vec4};

use crate::original::{Address, Replaced, field, functions, object};

/// The bytes that a `CharacterData` takes, and where it has what.
const SIZE: usize = 0x150;
const START: usize = 0;
const WANTED: usize = 0x40;
const PLACE: usize = 0x80;
const PERSON: usize = 0x108;
const RISE: usize = 0x134;
const IS_IN_SCENE: usize = 0x142;
/// Where a `BGSSynchronizedAnimationInstance` has its people, the one who leads, and for how long it has played.
const PEOPLE: usize = 0x10;
const LEADER: usize = 0x48;
const TIME: usize = 0x94;

/// A scene with people, of whom the first one leads.
struct Scene {
    people: Box<Memory>,
    scene: Box<Memory>,
}

impl Scene {
    fn new(count: usize, time: f32) -> Self {
        let mut people = Memory::new();
        (0..count).for_each(|index| people.set(index * SIZE + IS_IN_SCENE, true));
        let mut scene = Memory::new();
        scene.set(PEOPLE, people.address());
        scene.set(PEOPLE + 8, count as u32);
        scene.set(PEOPLE + 0x10, count as u32);
        scene.set(LEADER, people.address());
        scene.set(TIME, time);
        Self { people, scene }
    }

    /// Runs a function of the game that changes places in the scene.
    fn run(&mut self, game: &f4_oracle::game::Game, function: Address) {
        // SAFETY: the signature of `UpdateModelSpace` and `CalcDesiredWorldSpacePosition`.
        unsafe { game.function::<unsafe extern "win64" fn(*mut Memory)>(function)(&raw mut *self.scene) };
    }

    fn transform(&self, index: usize, offset: usize) -> Transform {
        // The game writes there through the address that the scene has.
        // SAFETY: the people are in the scene's memory, which stays for as long as this.
        let [x, y, z, place]: [Vec4; 4] =
            unsafe { ptr::with_exposed_provenance::<[Vec4; 4]>(self.people.address() + index * SIZE + offset).read() };
        let rotation = Mat3::from_cols(x.truncate(), y.truncate(), z.truncate());
        Transform { rotation, translation: place.truncate(), scale: place.w }
    }
}

fn number(random: &mut Random, most: f32) -> f32 {
    random.between(-most, most)
}

fn upright(random: &mut Random, far: f32) -> Transform {
    let translation = Vec3::new(number(random, far), number(random, far), number(random, far * 0.1));
    Transform { rotation: Mat3::from_rotation_z(number(random, 3.1)), translation, scale: 1.0 }
}

/// Like [`upright`], but sometimes leaning.
fn anyhow(random: &mut Random, far: f32) -> Transform {
    let mut transform = upright(random, far);
    if random.below(4) == 0 {
        let [x, y, z] = [1.2, 1.2, 3.1].map(|most| number(random, most));
        transform.rotation = Mat3::from_euler(EulerRot::XYZ, x, y, z);
    }
    transform
}

fn is_near(one: &Transform, other: &Transform, places: f32, turns: f32) -> bool {
    one.translation.abs_diff_eq(other.translation, places) && one.rotation.abs_diff_eq(other.rotation, turns)
}

#[test]
#[ignore = "needs the game's executable"]
fn people_come_together_in_the_same_way() {
    let game = game();
    let random = &mut Random::new(33);
    let (mut near, mut far) = (0, 0);
    for round in 0..40_000 {
        let count = 2 + random.below(5) as usize / 4;
        let time = [0.0, -1.0, 0.25, 10.0, random.unit()][random.below(5) as usize];
        let mut scene = Scene::new(count, time);
        let mut bodies = Vec::new();
        let mut wanted = Vec::new();
        for index in 0..count {
            // Some are where they should be, and some nearly in the same place.
            let reach = [2.0, 60.0, 400.0][random.below(3) as usize];
            let body = Body { place: anyhow(random, reach), rise: number(random, 3.0) };
            let place = if random.below(10) == 0 { Transform::IDENTITY } else { anyhow(random, reach) };
            scene.people.set_transform(index * SIZE + PLACE, &body.place);
            scene.people.set_transform(index * SIZE + WANTED, &place);
            scene.people.set(index * SIZE + RISE, body.rise);
            bodies.push(body);
            wanted.push(place);
        }
        scene.run(&game, 0x1_4080_ec30);
        let (leader, others) = bodies.split_first_mut().unwrap();
        for (other, wanted) in others.iter_mut().zip(&wanted[1..]) {
            let between = (other.place.translation - leader.place.translation).truncate().length();
            *if between > 5.0 { &mut far } else { &mut near } += 1;
            draw_together(leader, other, wanted, time, 0.0);
        }
        for (index, body) in bodies.iter().enumerate() {
            let theirs = scene.transform(index, PLACE);
            assert!(is_near(&body.place, &theirs, 0.002, 0.002), "{round} {index} {time}: {body:?}, {theirs:?}");
        }
    }
    println!("{near} near each other, {far} farther apart");
    assert!(near > 2_000 && far > 20_000);
}

/// Stands for `GetAnimTransformForCharacter`.
unsafe extern "win64" fn way_of(_: Address, person: Address, way: *mut [Vec4; 4], time: *mut f32) -> bool {
    // SAFETY: the game passes places for both. The test has written the way behind the handle's place, as nothing else
    // there is used.
    unsafe {
        way.write(*ptr::with_exposed_provenance::<[Vec4; 4]>(field::<Address>(person, 0xc0)));
        time.write(1.0);
    }
    true
}

#[test]
#[ignore = "needs the game's executable"]
fn places_are_seen_from_the_same_leader() {
    /// The list of everybody in the world that has a handle: 16 bytes each.
    const HANDLES: Address = 0x1_438c_d030;
    /// The handle of the one who leads, which says at which place they are in the list.
    const HANDLE: u32 = 5;
    const IS_USED: u32 = 1 << 26;
    /// Where somebody has the number of users, behind which is the place in the list.
    const COUNTED: usize = 0x20;

    let mut game = game();
    // SAFETY: the stand-in has the signature of `GetAnimTransformForCharacter`.
    let _replaced = unsafe { Replaced::new(&mut game, &[(0x1_4080_e450, way_of as *const _)]) };
    let mut leader = object(0x40, functions(&[]));
    leader.set(COUNTED + 8, HANDLE << 11 | 100);
    let entry = game.global::<(u32, Address)>(HANDLES + HANDLE as usize * 16);
    // SAFETY: nobody is in the list, as no world was loaded.
    let old = unsafe { entry.replace((IS_USED | HANDLE, leader.address() + COUNTED)) };
    let random = &mut Random::new(34);
    for round in 0..5_000 {
        let mut scene = Scene::new(3, 1.0);
        let mut ways = Memory::new();
        let mut all = Vec::new();
        for index in 0..3 {
            let (start, way) = (anyhow(random, 100.0), anyhow(random, 100.0));
            scene.people.set_transform(index * SIZE + START, &start);
            scene.people.set(index * SIZE + PERSON, if index == 0 { HANDLE } else { 0 });
            ways.set_transform(index * 0x40, &way);
            scene.people.set(index * SIZE + 0xc0, ways.address() + index * 0x40);
            all.push((start, way));
        }
        scene.run(&game, 0x1_4080_e860);
        let (lead, lead_way) = &all[0];
        for (index, (start, way)) in all.iter().enumerate().skip(1) {
            let (ours, theirs) = (seen_from_leader([lead, lead_way], [start, way]), scene.transform(index, WANTED));
            assert!(is_near(&ours, &theirs, 0.001, 1e-5), "{round}: {ours:?}, {theirs:?}");
        }
    }
    // SAFETY: as above.
    unsafe { entry.write(old) };
}
