//! Where models are that stick to somebody.

use std::ffi::c_void;

use f4_core::{
    maths::{Transform, rotation},
    random::Random,
};
use f4_forms::{FormId, Link};
use f4_oracle::shading::Memory;
use f4_scene::effects::{
    lead::{Hold, Lead},
    model::{Aimed, Body, Flags, Model, Posture, Surroundings, aim_point},
};
use glam::{Mat3, Vec3};

use crate::{PEOPLE, Person, at, game, nothing, replace_all};

/// A `NiNode` of the game.
pub struct Node(pub Box<Memory>);

impl Node {
    const PARENT: usize = 0x28;
    const LOCAL: usize = 0x30;
    const WORLD: usize = 0x70;
    const MIDDLE: usize = 0xb0;
    const CHILDREN: usize = 0x128;
    /// How long the list of children is, and then how many there are.
    const COUNTS: usize = 0x132;

    pub fn new() -> Self {
        let mut functions = vec![nothing as *const () as usize; 0x80];
        functions[0x20 / 8] = itself as *const () as usize;
        let mut node = Memory::new();
        node.set(0, Box::leak(functions.into_boxed_slice()).as_ptr());
        node.set(8, 5u32);
        node.set_transform(Self::LOCAL, &Transform::IDENTITY);
        node.set_transform(Self::WORLD, &Transform::IDENTITY);
        Self(node)
    }

    /// Hangs another node on it, the only one.
    fn hang(&mut self, child: &Self) {
        self.0.set(0x1000, child.0.address());
        self.0.set(Self::CHILDREN, self.0.address() + 0x1000);
        self.0.set(Self::COUNTS, [1u16; 2]);
    }

    fn local_rotation(&self) -> Mat3 {
        Mat3::from_cols(self.0.get(0x30), self.0.get(0x40), self.0.get(0x50))
    }
}

/// Stands for `IsNode`.
unsafe extern "win64" fn itself(node: usize) -> usize {
    node
}

/// Behind what the class has, the answers of an actor that are no virtual functions.
const IS_KNOCKED_OUT: usize = 0x2010;
const HEIGHT: usize = 0x2014;
unsafe extern "win64" fn is_knocked_out(actor: usize) -> bool {
    at(actor, IS_KNOCKED_OUT)
}
unsafe extern "win64" fn height(actor: usize) -> f32 {
    at(actor, HEIGHT)
}

/// A controller, whose answers are behind it.
const HAS_ORIGIN: usize = 0x100;
const ORIGIN: usize = 0x110;
const IS_ON_CAMERA: usize = 0x120;
const TURNS: usize = 0x121;
unsafe extern "win64" fn has_origin(controller: usize) -> bool {
    at(controller, HAS_ORIGIN)
}
unsafe extern "win64" fn origin(controller: usize) -> usize {
    controller + ORIGIN
}
unsafe extern "win64" fn is_on_camera(controller: usize) -> bool {
    at(controller, IS_ON_CAMERA)
}
unsafe extern "win64" fn turns(controller: usize) -> bool {
    at(controller, TURNS)
}

fn vector(random: &mut Random, most: f32) -> Vec3 {
    Vec3::from_array([(); 3].map(|()| random.between(-most, most)))
}

pub fn place(random: &mut Random) -> Transform {
    Transform {
        rotation: rotation::from_angles(rotation::AngleOrder::Zxy, vector(random, 3.0)),
        translation: vector(random, 900.0),
        scale: 1.0,
    }
}

#[test]
#[ignore = "needs the game's executable"]
#[expect(clippy::too_many_lines, reason = "most of it sets up what the game reads")]
fn models_are_where_the_game_has_them() {
    /// The table of virtual functions of a `ModelReferenceEffect`, and its `UpdatePosition`.
    const TABLE: usize = 0x1_42d3_06f8;
    const UPDATE_POSITION: usize = 0x1_40c7_4e90;
    /// `Main::spWorldRoot`, whose first child is the camera.
    const WORLD: usize = 0x1_45aa_4358;
    const DOOR: u8 = 0x20;
    const THING: u8 = 0x24;
    let mut game = game();
    let functions = [(0x1_40d8_9d90, is_knocked_out as *const c_void), (0x1_40d8_66a0, height as *const c_void)];
    // SAFETY: the signatures are the same.
    unsafe { replace_all(&mut game, &functions) };
    let mut random = Random::new(7);
    let mut counts = [0; 6];
    for step in 0..20_000 {
        let mut maybe = |odds: u32| random.below(odds) == 0;
        let [is_actor, is_door, is_dead, is_out, has_moved, has_bones] = [2, 2, 3, 3, 2, 2].map(&mut maybe);
        let [is_attached, faces, has_lead, comes_from, is_on_camera, turns_with_it] =
            [2, 2, 2, 2, 2, 2].map(&mut maybe);
        let has_model = !maybe(5);
        let other_is = [Some(true), Some(false), None][random.below(3) as usize];
        let [mut body, mut hip, mut middle, mut art, mut parent, mut world, mut camera] = [(); 7].map(|()| Node::new());

        // Somebody with three nodes, one in the other.
        let (place_of_body, turn) = (place(&mut random), place(&mut random).rotation);
        body.0.set_transform(Node::WORLD, &place_of_body);
        body.0.set_transform(Node::LOCAL, &Transform { rotation: turn, ..Transform::IDENTITY });
        let bound = vector(&mut random, 900.0);
        body.0.set(Node::MIDDLE, bound);
        if has_bones {
            hip.hang(&middle);
            body.hang(&hip);
        }
        if has_moved {
            middle.0.set(Node::LOCAL + 0x30, Vec3::X);
        }
        let mut person = Person::new();
        person.0.set(Person::KIND, if is_actor { Person::ACTOR } else { 0x40 });
        let mut base = Memory::new();
        base.set(Person::KIND, if is_door && !is_actor { DOOR } else { THING });
        person.0.set(Person::BASE, base.address());
        person.0.set(Person::MODEL, if has_model { body.0.address() } else { 0 });
        person.0.set(Person::IS_DEAD, is_dead && is_actor);
        person.0.set(IS_KNOCKED_OUT, is_out);
        let (from, size) = (vector(&mut random, 900.0), random.between(50.0, 200.0));
        person.0.set(Person::PLACE, from);
        person.0.set(HEIGHT, size);

        // Whom it faces.
        let (mut other, mut model_of_other) = (Person::new(), Node::new());
        let (to, middle_of_other) = (vector(&mut random, 900.0), vector(&mut random, 900.0));
        other.0.set(Person::PLACE, to);
        other.0.set(HEIGHT, 128.0f32);
        model_of_other.0.set(Node::MIDDLE, middle_of_other);
        match other_is {
            Some(true) => other.0.set(Person::KIND, Person::ACTOR),
            Some(false) => other.0.set(Person::MODEL, model_of_other.0.address()),
            None => {}
        }
        *PEOPLE.lock().unwrap() = vec![person.0.address(), other.0.address()];

        let (place_of_parent, place_of_camera, before) = (place(&mut random), place(&mut random), place(&mut random));
        parent.0.set_transform(Node::WORLD, &place_of_parent);
        camera.0.set_transform(Node::WORLD, &place_of_camera);
        world.hang(&camera);
        art.0.set_transform(Node::LOCAL, &before);
        art.0.set(Node::PARENT, parent.0.address());

        let mut functions = [nothing as *const () as usize; 0x40];
        functions[5] = origin as *const () as usize;
        functions[6] = has_origin as *const () as usize;
        functions[26] = self::is_on_camera as *const () as usize;
        functions[27] = turns as *const () as usize;
        let mut controller = Memory::new();
        controller.set(0, functions.as_ptr());
        let place_of_lead = vector(&mut random, 900.0);
        controller.set(HAS_ORIGIN, comes_from);
        controller.set(ORIGIN, place_of_lead);
        controller.set(IS_ON_CAMERA, is_on_camera);
        controller.set(TURNS, turns_with_it);

        let mut theirs = Memory::new();
        theirs.set(0, TABLE);
        theirs.set(0x30, if has_lead { controller.address() } else { 0 });
        theirs.set(0x38, 1u32);
        theirs.set(0x3c, if faces { 2u32 } else { 0 });
        theirs.set(0xc8, art.0.address());
        theirs.set(0xd0, u32::from(is_attached));
        // SAFETY: the signature of `UpdatePosition`, for an object with all that it reads.
        unsafe {
            game.global::<usize>(WORLD).write(world.0.address());
            game.function::<unsafe extern "win64" fn(usize)>(UPDATE_POSITION)(theirs.address());
            game.global::<usize>(WORLD).write(0);
        }

        let mut lead = Lead::on_camera(0u8, Link::new(FormId(1)), turns_with_it);
        lead.place = comes_from.then_some(place_of_lead);
        if !is_on_camera {
            lead.hold = Hold::Body;
        }
        let mut ours = Model::new(lead, None, false);
        ours.lead = ours.lead.filter(|_| has_lead);
        ours.flags.set(Flags::ATTACHED, is_attached);
        let posture = match (is_actor, is_door) {
            (true, _) if is_dead || is_out => Posture::Lying { has_moved: has_moved && has_bones },
            (false, true) => Posture::Door(bound),
            _ => Posture::Upright,
        };
        let aimed = match (is_actor, is_dead) {
            (true, true) => Aimed::Dead,
            (true, false) => Aimed::Alive(size),
            (false, _) => Aimed::Thing(has_model.then_some(bound)),
        };
        let aimed_at = match other_is {
            Some(true) => Aimed::Alive(128.0),
            Some(false) => Aimed::Thing(Some(middle_of_other)),
            None => Aimed::Thing(None),
        };
        let surroundings = Surroundings {
            body: has_model.then_some(Body { place: place_of_body.translation, rotation: turn, posture }),
            aim: faces.then(|| [aim_point(from, aimed), aim_point(to, aimed_at)]),
            camera: place_of_camera,
        };
        let mut root = before;
        ours.place(&mut root, &place_of_parent, &surroundings);

        let their_place: Vec3 = art.0.get(Node::LOCAL + 0x30);
        // Only what is on the camera goes through a rotation, of numbers up to 1800.
        let goes_back = has_lead && is_on_camera && !faces;
        let most = if goes_back { 1e-3 } else { 0.0 };
        assert!(
            root.translation.abs_diff_eq(their_place, most),
            "{} and {their_place} in step {step}",
            root.translation
        );
        let their_rotation = art.local_rotation();
        assert!(
            root.rotation.abs_diff_eq(their_rotation, 1e-5),
            "{} instead of {their_rotation} in step {step}",
            root.rotation
        );
        // What is on the camera is drawn whatever the camera sees.
        assert_eq!(art.0.get::<u64>(0x108) & 0x800 != 0, goes_back);
        let kinds = [is_attached, faces, goes_back, posture == Posture::Door(bound), comes_from && has_lead];
        kinds.iter().zip(&mut counts).for_each(|(&is, count)| *count += u32::from(is));
        counts[5] += u32::from(matches!(posture, Posture::Lying { has_moved: false }));
    }
    println!("{counts:?}");
    assert!(counts.iter().all(|&count| count > 1000));
}
