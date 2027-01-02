//! Random commands for things of the owner's meshes.

use std::{array, collections::BTreeMap, fmt::Debug};

use f4_core::{maths::Transform, random::Random};
use f4_formats::nif::{Block, Nif};
use f4_oracle::game::{Game, game};
use f4_physics::{
    BodyKey, Change, Engine, Filter, Layers, METER, Motion, Physics, Velocity,
    engine::{Space, Start},
};
use f4_scene::collision;
use f4_world::body::{self, Blueprint, Bodies, BodyWorld, JoinedMass, TieFlags, Times, Velocities};
use glam::{Mat3, Quat, Vec3};
use slotmap::Key;

use super::{
    havok::{Number, bits},
    original::{self, LOCAL, Stage, Thing, WORLD, meshes, place, tie},
};

/// A mesh for both worlds.
struct Sample {
    name: String,
    file: Vec<u8>,
    blueprint: Blueprint,
    /// Those of its objects that the game loads. Shapes and lamps have a place too, and it leaves them out here.
    nodes: Vec<usize>,
}

fn samples(every: usize) -> Vec<Sample> {
    // Nodes of other kinds are not loaded, and so what is below them would be missing.
    let is_plain = |mesh: &Nif| {
        let is_known = |block: &Block| block.node().is_none() || matches!(block, Block::NiNode(_));
        mesh.blocks.iter().all(is_known)
    };
    let sample = |(name, file, mesh): (String, Vec<u8>, Nif)| {
        let blueprint = collision::blueprint(&mesh).unwrap();
        let can_move =
            blueprint.systems.iter().flat_map(|system| &system.bodies).any(|body| body.motion != Motion::Fixed);
        let nodes = blueprint.nodes.iter().enumerate().filter(|(_, node)| mesh.blocks[node.block].node().is_some());
        let nodes = nodes.map(|(index, _)| index).collect();
        can_move.then_some(Sample { name, file, blueprint, nodes })
    };
    meshes(every, is_plain).into_iter().filter_map(sample).collect()
}

/// The same thing in both worlds.
struct Pair<'a> {
    ours: Bodies,
    theirs: Thing<'a>,
    /// Our number of each of their objects.
    parts: Vec<usize>,
}

struct Both<'a> {
    physics: Engine,
    stage: Stage<'a>,
    things: Vec<Pair<'a>>,
    times: Times,
    done: Vec<String>,
    /// Whether bodies were put together, whose centers come from masses with 8 bits then.
    is_weighed: bool,
}

fn number(key: BodyKey) -> Number {
    key.data().as_ffi() as u32
}

fn any_vector(random: &mut Random) -> Vec3 {
    Vec3::from_array(array::from_fn(|_| random.signed_unit()))
}

fn any_place(random: &mut Random, scale: f32) -> Transform {
    let rotation = Mat3::from_quat(Quat::from_scaled_axis(any_vector(random) * 3.0));
    Transform { rotation, translation: any_vector(random) * 20.0 * METER, scale }
}

impl<'a> Both<'a> {
    fn new(game: &'a Game) -> Self {
        let space = Space { size: 2000.0 * METER, ..Space::EXTERIOR };
        let layers = Layers { collides: [u64::MAX; 64], triggers: 0 };
        Self {
            physics: Engine::new(layers, space),
            stage: Stage::new(game),
            things: Vec::new(),
            times: Times::default(),
            done: Vec::new(),
            is_weighed: false,
        }
    }

    fn add(&mut self, sample: &Sample, place: Transform, goes_along: bool) {
        self.done.push(format!("add {} in size {}, goes along: {goes_along}", sample.name, place.scale));
        let mut ours = Bodies::new(&sample.blueprint, place.scale);
        ours.set_place(0, place);
        ours.enter(&mut self.physics, Start::Awake);
        let theirs = Thing::load(self.stage.physics.game, &sample.file);
        if place.scale != 1.0 {
            theirs.scale(place.scale);
        }
        theirs.root.place(&place);
        theirs.root.update(None);
        if goes_along {
            ours.go_along(&self.physics);
            self.stage.add_and_go_along(theirs.root);
        } else {
            self.stage.add(theirs.root);
        }
        let parts = sample.nodes.clone();
        self.same("objects", parts.len(), theirs.objects.len());
        self.things.push(Pair { ours, theirs, parts });
    }

    #[track_caller]
    fn same<T: PartialEq + Debug>(&self, what: &str, ours: T, theirs: T) {
        assert!(ours == theirs, "{what}: ours {ours:?}, theirs {theirs:?}\nafter {:#?}", self.done);
    }

    #[track_caller]
    fn close(&self, what: &str, ours: Vec3, theirs: Vec3, tolerance: f32) {
        let is_close = ours.abs_diff_eq(theirs, tolerance * theirs.length().max(1.0));
        assert!(is_close, "{what}: ours {ours:?}, theirs {theirs:?}\nafter {:#?}", self.done);
    }

    #[track_caller]
    fn same_place(&self, what: &str, ours: &Transform, theirs: &Transform) {
        // Bodies keep their rotation in steps of 1/30,000.
        self.close(&format!("position of {what}"), ours.translation, theirs.translation, 0.08);
        for axis in 0..3 {
            self.close(&format!("rotation of {what}"), ours.rotation.col(axis), theirs.rotation.col(axis), 1e-3);
        }
        self.close(&format!("size of {what}"), Vec3::splat(ours.scale), Vec3::splat(theirs.scale), 1e-6);
    }

    /// Compares where all objects and bodies are, and what those weigh.
    fn compare(&mut self) {
        let mut tied = Vec::new();
        for (index, Pair { ours, theirs, parts }) in self.things.iter().enumerate() {
            for (&part, &object) in parts.iter().zip(&theirs.objects) {
                let known = &ours.parts()[part];
                let what = format!("object {part} ({}) of thing {index}", &*known.name);
                self.same(&what, known.name.to_ascii_lowercase(), object.name().to_ascii_lowercase());
                self.same_place(&format!("{what} in its parent"), known.place(), &place(object, LOCAL));
                self.same_place(&what, known.world(), &place(object, WORLD));
                let sides = [ours.looks_up(part), ours.left_is_up(part)];
                let [_, y, z] = known.world().rotation.transpose().z_axis.to_array();
                if y.abs().min(z.abs()) > 1e-3 {
                    self.same("sides that look up", sides, original::sides_up(theirs.game, object));
                }
                let their_tie = tie(theirs.game, object);
                self.same(&format!("tie of {what}"), ours.tie(part).is_some(), their_tie.is_some());
                let Some(their_tie) = their_tie else { continue };
                self.same(&format!("flags of {what}"), known.flags(), TieFlags::from_bits_retain(their_tie.flags()));
                let key = ours.body(&self.physics, part).unwrap();
                self.same(&format!("body of {what}"), Some(number(key)), their_tie.body());
                self.close(
                    &format!("mass of {what}"),
                    Vec3::splat(ours.mass(&self.physics, part)),
                    Vec3::splat(their_tie.number(0x1_41d8_03e0)),
                    0.01,
                );
                let asked = [0x1_41d8_0920, 0x1_41d8_09c0, 0x1_41d8_0a50].map(|address| their_tie.is(address));
                self.same("joints", [ours.is_anchored(part), ours.is_jointed(part), ours.hangs(part)], asked);
                tied.push((key, what));
            }
        }
        for (key, what) in tied {
            self.compare_body(key, &what);
        }
    }

    fn compare_body(&mut self, key: BodyKey, what: &str) {
        let theirs = self.stage.state(number(key));
        let ours = self.physics.body(key).unwrap();
        let place =
            Transform { rotation: Mat3::from_quat(ours.pose.rotation), translation: ours.pose.position, scale: 1.0 };
        self.same_place(&format!("the body of {what}"), &place, &theirs.place);
        self.same(&format!("motion of {what}"), ours.motion, theirs.motion);
        self.same(&format!("filter of {what}"), bits(ours.filter), theirs.filter);
        self.same(&format!("whether {what} is awake"), ours.is_awake, theirs.is_awake);
        if theirs.motion == Motion::Fixed {
            return;
        }
        let tolerance = if self.is_weighed { 0.3 } else { 0.08 };
        self.close(&format!("center of {what}"), ours.center, theirs.center, tolerance);
        self.close(&format!("velocity of {what}"), ours.velocity.linear, theirs.velocity, 0.02);
        self.close(&format!("spin of {what}"), ours.velocity.angular, theirs.spin, 0.02);
        let motion = self.physics.motion(key).unwrap();
        let axes = Mat3::from_quat(motion.axes);
        let inertia = axes * Mat3::from_diagonal(motion.inverse_inertia) * axes.transpose();
        let size = theirs.inertia.to_cols_array().into_iter().fold(1e-9, |size: f32, part| size.max(part.abs()));
        for axis in 0..3 {
            let (ours, theirs) = (inertia.col(axis) / size, theirs.inertia.col(axis) / size);
            self.close(&format!("inertia of {what}"), ours, theirs, if self.is_weighed { 0.04 } else { 0.015 });
        }
        let ring = self.physics.held_with(key).into_iter().map(number).collect::<Vec<_>>();
        self.same(&format!("what is held with {what}"), ring, self.stage.ring(number(key)));
        let others = body::connected(&self.physics, key).into_iter().map(number).collect::<Vec<_>>();
        self.same(&format!("what is connected to {what}"), others, self.stage.connected(number(key)));
    }

    /// Lets both update, with a step that is as long and a frame that is shown as late.
    fn update(&mut self) {
        self.stage.set_times(self.times.step, self.times.ahead);
        for Pair { ours, theirs, .. } in &mut self.things {
            ours.update(&mut self.physics, self.times);
            theirs.root.update(None);
        }
    }

    /// Gives a random command for an object to both.
    fn command(&mut self, random: &mut Random) {
        /// How many kinds of commands there are.
        const KINDS: u32 = 18;
        let kind = random.below(KINDS);
        let index = random.below(self.things.len() as u32) as usize;
        let count = self.things[index].parts.len() as u32;
        // Mostly all of a thing, and otherwise a part of it.
        let chosen = if random.below(3) > 0 { 0 } else { random.below(count) as usize };
        let way = any_vector(random) * 300.0;
        let spin = any_vector(random) * 5.0;
        let Self { physics, stage, things, .. } = self;
        let Pair { ours, theirs, parts } = &mut things[index];
        let (part, object) = (parts[chosen], theirs.objects[chosen]);
        self.done.push(format!("command {kind} for object {part} of thing {index}"));
        let replaces = random.below(2) == 0;
        let how = if replaces { Velocities::Replace } else { Velocities::Add };
        match kind {
            0 | 1 => {
                let scale = ours.parts()[part].place().scale;
                let to = any_place(random, scale);
                ours.set_place(part, to);
                object.place(&to);
            }
            2 => {
                ours.set_velocity(physics, part, way, how);
                stage.with_vector(0x1_41d8_ceb0, object, way / METER, replaces);
            }
            3 => {
                ours.set_spin(physics, part, spin, how);
                stage.with_vector(0x1_41d8_cf50, object, spin, replaces);
            }
            4 => {
                let layer = random.below(40);
                ours.change_filter(physics, part, |filter| Filter { layer: layer as u8, ..filter });
                stage.with_numbers(0x1_41d8_da30, object, layer, 0);
            }
            5 => {
                let [layer, group] = [random.below(3) * 10, random.below(3) * 500];
                ours.change_filter(physics, part, |filter| Filter {
                    layer: if layer > 0 { layer as u8 } else { filter.layer },
                    group: if group > 0 { group as u16 } else { filter.group },
                    ..filter
                });
                stage.with_numbers(0x1_41d8_da50, object, layer, group);
            }
            6 => {
                ours.set_following(part, replaces);
                stage.with_numbers(0x1_41d8_da80, object, 0, replaces.into());
            }
            7 | 8 => {
                let motion = [Motion::Fixed, Motion::Keyframed, Motion::Dynamic][random.below(3) as usize];
                self.done.push(format!("{motion:?}"));
                for &part in parts.iter().filter(|&&part| ours.tie(part).is_some()) {
                    let object = theirs.objects[parts.iter().position(|other| *other == part).unwrap()];
                    ours.set_motion(physics, part, motion);
                    tie(theirs.game, object).unwrap().set_motion(motion);
                }
            }
            9 | 10 => {
                let (mass, mode) =
                    [(JoinedMass::Anew, 0), (JoinedMass::Sum, 1), (JoinedMass::First, 2)][random.below(3) as usize];
                self.done.push(format!("{mass:?}"));
                ours.join(physics, part, mass);
                stage.with_numbers(0x1_41d8_dca0, object, mode, 0);
                self.is_weighed = true;
            }
            11 => {
                ours.take_apart(physics, part, replaces);
                stage.with_numbers(0x1_41d8_e160, object, (!replaces).into(), 0);
            }
            12 => {
                let factor = 0.5 + random.below(4) as f32 * 0.5;
                ours.scale_mass(physics, part, factor);
                stage.with_real(0x1_41d8_dab0, object, factor);
            }
            13 => {
                ours.put(physics, part);
                stage.put(object);
            }
            14 => {
                ours.jump(physics, part);
                stage.with_object(0x1_41d8_1150, object);
            }
            15 => {
                ours.lead(physics, part, self.times.step);
                stage.set_times(self.times.step, self.times.ahead);
                stage.lead(object);
            }
            16 => {
                let step = [0.0, 1.0 / 60.0, 1.0 / 30.0][random.below(3) as usize];
                self.times = Times { step, ahead: random.below(3) as f32 * 0.01 };
                self.done.push(format!("{:?}", self.times));
            }
            _ => {
                let (center, mass) = ours.center_of_mass(physics, part);
                let (their_center, their_mass) = stage.center_of_mass(object);
                self.close("center of all", center, their_center * METER, 0.3);
                self.close("mass of all", Vec3::splat(mass), Vec3::splat(their_mass), 0.01);
            }
        }
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn objects_and_bodies_follow_each_other_as_in_the_game() {
    let game = game();
    let samples = samples(23);
    println!("{} meshes", samples.len());
    let seed = std::env::var("F4_SEED").map_or(1, |seed| seed.parse().expect("a number"));
    let mut random = Random::new(seed);
    let mut kinds = BTreeMap::<String, usize>::new();
    for _ in 0..150 {
        let mut both = Both::new(&game);
        for _ in 0..1 + random.below(2) {
            let sample = &samples[random.below(samples.len() as u32) as usize];
            let scale = [1.0, 1.0, 0.5, 2.0][random.below(4) as usize];
            let to = any_place(&mut random, scale);
            both.add(sample, to, random.below(2) == 0);
            both.compare();
        }
        for _ in 0..25 {
            both.command(&mut random);
            both.compare();
            if random.below(2) == 0 {
                both.done.push("update".into());
                both.update();
                both.compare();
            }
        }
        for done in &both.done {
            let kind = done.split(" for ").next().unwrap().split(' ').take(2).collect::<Vec<_>>().join(" ");
            *kinds.entry(kind).or_default() += 1;
        }
    }
    println!("{kinds:#?}");
}
