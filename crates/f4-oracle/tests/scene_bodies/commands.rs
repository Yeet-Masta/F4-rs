//! Random commands for things of the owner's meshes.

use std::{array, collections::BTreeMap, fmt::Debug};

use f4_core::{maths::Transform, random::Random};
use f4_formats::nif::{Block, Nif};
use f4_oracle::game::{Game, game};
use f4_physics::{
    BodyKey, Change, Engine, Filter, Layers, METER, Motion, Physics, Shape,
    body::Mass,
    engine::{Space, Start},
};
use f4_scene::collision;
use f4_world::body::{self, Blueprint, Bodies, BodyWorld, JoinedMass, Leader, TieFlags, Times, Velocities};
use glam::{Mat3, Quat, Vec3};
use slotmap::Key;

use super::{
    havok::{Number, bits},
    original::{self, LOCAL, Stage, Thing, WORLD, meshes, place, tie},
};

/// A mesh for both worlds.
pub struct Sample {
    pub name: String,
    file: Vec<u8>,
    pub blueprint: Blueprint,
    /// Those of its objects that the game loads. Shapes and lamps have a place too, and it leaves them out here.
    pub nodes: Vec<usize>,
}

pub fn samples(every: usize) -> Vec<Sample> {
    // Nodes of other kinds are not loaded, and so what is below them would be missing.
    let is_plain = |mesh: &Nif| {
        let is_known = |block: &Block| block.node().is_none() || matches!(block, Block::NiNode(_));
        mesh.blocks.iter().all(is_known)
    };
    let sample = |(name, file, mesh): (String, Vec<u8>, Nif)| {
        let blueprint = collision::blueprint(&mesh).unwrap();
        let bodies = || blueprint.systems.iter().flat_map(|system| &system.bodies);
        // The game weighs flat shapes in another way, which the tests of solids list.
        let is_flat =
            |body: &f4_physics::Body| body.shape_mass.is_none() && matches!(*body.shape, Shape::Convex { .. });
        let can_move = bodies().any(|body| body.motion != Motion::Fixed) && !bodies().any(is_flat);
        let nodes = blueprint.nodes.iter().enumerate().filter(|(_, node)| mesh.blocks[node.block].node().is_some());
        let nodes = nodes.map(|(index, _)| index).collect();
        can_move.then_some(Sample { name, file, blueprint, nodes })
    };
    meshes(every, is_plain).into_iter().filter_map(sample).collect()
}

impl Sample {
    /// The thing for both worlds, in a size.
    pub fn load<'a>(&self, game: &'a Game, size: f32) -> Pair<'a> {
        let theirs = Thing::load(game, &self.file);
        if size != 1.0 {
            theirs.scale(size);
        }
        Pair { ours: Bodies::new(&self.blueprint, size), theirs, parts: self.nodes.clone() }
    }
}

/// Whether all of some bodies are as dense by their files.
pub fn is_alike(thing: &Bodies, physics: &Engine, bodies: &[BodyKey]) -> bool {
    let density = |&body: &BodyKey| {
        let described = thing.described(thing.part_of(physics, body).unwrap()).unwrap();
        let shape = described.shape_mass.or_else(|| Mass::of(&described.shape)).unwrap();
        described.mass.kilograms / shape.kilograms
    };
    let densities: Vec<_> = bodies.iter().map(density).collect();
    densities.iter().all(|one| one == &densities[0] || (one / densities[0] - 1.0).abs() < 1e-3)
}

/// The same thing in both worlds.
pub struct Pair<'a> {
    pub ours: Bodies,
    pub theirs: Thing<'a>,
    /// Our number of each of their objects.
    pub parts: Vec<usize>,
}

pub struct Both<'a> {
    pub physics: Engine,
    pub stage: Stage<'a>,
    pub things: Vec<Pair<'a>>,
    times: Times,
    pub done: Vec<String>,
    /// Whether bodies were put together, whose centers come from masses with 8 bits then.
    pub is_weighed: bool,
    /// How often bodies were joined.
    joined: usize,
    /// Whether a part has come off something.
    pub came_off: bool,
    /// Whether the last command put bodies to their objects.
    pub was_put: bool,
}

pub fn number(key: BodyKey) -> Number {
    key.data().as_ffi() as u32
}

fn any_vector(random: &mut Random) -> Vec3 {
    Vec3::from_array(array::from_fn(|_| random.signed_unit()))
}

/// Random numbers that are the same in each run, or others with each number in `F4_SEED`.
pub fn any(usual: u32) -> Random {
    Random::new(std::env::var("F4_SEED").map_or(usual, |seed| seed.parse().expect("a number")))
}

pub fn any_place(random: &mut Random, scale: f32) -> Transform {
    let rotation = Mat3::from_quat(Quat::from_scaled_axis(any_vector(random) * 3.0));
    Transform { rotation, translation: any_vector(random) * 20.0 * METER, scale }
}

impl<'a> Both<'a> {
    pub fn new(game: &'a Game) -> Self {
        let space = Space { size: 2000.0 * METER, ..Space::EXTERIOR };
        let layers = Layers { collides: [u64::MAX; 64], triggers: 0 };
        Self {
            physics: Engine::new(layers, space),
            stage: Stage::new(game),
            things: Vec::new(),
            times: Times::default(),
            done: Vec::new(),
            is_weighed: false,
            joined: 0,
            came_off: false,
            was_put: false,
        }
    }

    pub fn add(&mut self, sample: &Sample, place: Transform, goes_along: bool) {
        self.done.push(format!("add {} in size {}, goes along: {goes_along}", sample.name, place.scale));
        let Pair { mut ours, theirs, parts } = sample.load(self.stage.physics.game, place.scale);
        ours.set_place(0, place);
        theirs.root.place(&place);
        theirs.root.update(None);
        self.enter(Pair { ours, theirs, parts }, goes_along);
    }

    /// Puts something into both worlds, where its objects are.
    pub fn enter(&mut self, Pair { mut ours, theirs, parts }: Pair<'a>, goes_along: bool) {
        if goes_along {
            self.stage.add_and_go_along(theirs.root);
        } else {
            // This puts the bodies to where they are as seen from the first one. So whoever calls it lets them go to their
            // objects after that.
            self.stage.add(theirs.root);
            self.stage.set_times(0.0, 0.0);
            self.stage.with_object(0x1_41d8_1150, theirs.root);
            theirs.root.update(None);
            self.was_put = true;
        }
        // The game takes the next number.
        let first = theirs.ties().first().and_then(|(_, tie)| tie.body()).unwrap();
        let group = (self.stage.physics.body(first).filter >> 16) as u16;
        let leader = if goes_along { Leader::FirstBody } else { Leader::Place };
        ours.enter(&mut self.physics, Start::Resting, leader, group);
        if !goes_along {
            // Here the game adds the bodies first, and then wakes those that come into another group.
            for part in (0..ours.parts().len()).rev() {
                if ours.described(part).is_some_and(|body| body.filter.group != group) {
                    let body = ours.body(&self.physics, part).unwrap();
                    self.physics.change(body, Change::Wake);
                }
            }
        }
        // Boxes around shapes of several pieces are larger in the game than ours, so that more bodies rest beside them.
        for (_, tie) in theirs.ties() {
            self.stage.physics.wake(tie.body().unwrap());
        }
        for body in ours.bodies_below(&self.physics, 0) {
            self.physics.change(body, Change::Wake);
        }
        self.same("objects", parts.len(), theirs.objects.len());
        self.things.push(Pair { ours, theirs, parts });
    }

    #[track_caller]
    fn same<T: PartialEq + Debug>(&self, what: &str, ours: T, theirs: T) {
        assert!(ours == theirs, "{what}: ours {ours:?}, theirs {theirs:?}\nafter {:#?}", self.done);
    }

    #[track_caller]
    fn close(&self, what: &str, ours: Vec3, theirs: Vec3, tolerance: f32) {
        let is_close = ours.abs_diff_eq(theirs, tolerance);
        assert!(is_close, "{what}: ours {ours:?}, theirs {theirs:?}\nafter {:#?}", self.done);
    }

    #[track_caller]
    fn same_place(&self, what: &str, ours: &Transform, theirs: &Transform, root: Vec3) {
        // Bodies keep their rotation in steps of 1/30,000, which moves what is far from their centers.
        let tolerance = 0.15 + theirs.translation.distance(root) * 1e-3;
        self.close(&format!("position of {what}"), ours.translation, theirs.translation, tolerance);
        for axis in 0..3 {
            self.close(&format!("rotation of {what}"), ours.rotation.col(axis), theirs.rotation.col(axis), 1e-3);
        }
        self.close(&format!("size of {what}"), Vec3::splat(ours.scale), Vec3::splat(theirs.scale), 1e-6);
    }

    /// Compares where all objects and bodies are, and what those weigh.
    pub fn compare(&mut self) {
        let mut tied = Vec::new();
        for (index, Pair { ours, theirs, parts }) in self.things.iter().enumerate() {
            let root = ours.parts()[0].world().translation;
            for (&part, &object) in parts.iter().zip(&theirs.objects) {
                let known = &ours.parts()[part];
                let what = format!("object {part} ({}) of thing {index}", &*known.name);
                self.same(&what, known.name.to_ascii_lowercase(), object.name().to_ascii_lowercase());
                self.same_place(&format!("{what} in its parent"), known.place(), &place(object, LOCAL), Vec3::ZERO);
                self.same_place(&what, known.world(), &place(object, WORLD), root);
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
                let mass = their_tie.number(0x1_41d8_03e0);
                // Both keep masses with 8 bits.
                self.close(
                    &format!("mass of {what}"),
                    Vec3::splat(ours.mass(&self.physics, part)),
                    Vec3::splat(mass),
                    mass * 0.01,
                );
                let asked = [0x1_41d8_0920, 0x1_41d8_09c0, 0x1_41d8_0a50].map(|address| their_tie.is(address));
                self.same("joints", [ours.is_anchored(part), ours.is_jointed(part), ours.hangs(part)], asked);
                tied.push((key, what, root));
            }
        }
        for (key, what, root) in tied {
            self.compare_body(key, &what, root);
        }
    }

    fn compare_body(&mut self, key: BodyKey, what: &str, root: Vec3) {
        let theirs = self.stage.state(number(key));
        let ours = self.physics.body(key).unwrap();
        let place =
            Transform { rotation: Mat3::from_quat(ours.pose.rotation), translation: ours.pose.position, scale: 1.0 };
        self.same_place(&format!("the body of {what}"), &place, &theirs.place, root);
        self.same(&format!("motion of {what}"), ours.motion, theirs.motion);
        /// Bits that files have and nobody reads.
        const UNREAD: u32 = 0x2080;
        self.same(&format!("filter of {what}"), bits(ours.filter), theirs.filter & !UNREAD);
        // If something is put to where it is already, rounding decides whether that is another place.
        if self.was_put && ours.is_awake != theirs.is_awake {
            self.physics.change(key, Change::Wake);
            self.stage.physics.wake(number(key));
        } else {
            self.same(&format!("whether {what} is awake"), ours.is_awake, theirs.is_awake);
        }
        if theirs.motion == Motion::Fixed {
            return;
        }
        if theirs.motion == Motion::Dynamic {
            let [ours, theirs] = [ours.kilograms, theirs.kilograms].map(Vec3::splat);
            self.close(&format!("mass of the body of {what}"), ours, theirs, theirs.x * 0.01);
        }
        let tolerance = if self.is_weighed { 0.3 } else { 0.2 };
        self.close(&format!("center of {what}"), ours.center, theirs.center, tolerance);
        // What goes to its object in a step of 1/60 s gets sixty times the error of where it is.
        let [linear, angular] = if theirs.motion == Motion::Keyframed { [3.0, 0.05] } else { [0.1, 0.01] };
        // How fast something turns is kept along axes that have 16 bits for each number.
        let part = 1e-3;
        let (speed, turn) = (theirs.velocity.length() * part, theirs.spin.length() * part);
        self.close(&format!("velocity of {what}"), ours.velocity.linear, theirs.velocity, linear + speed);
        self.close(&format!("spin of {what}"), ours.velocity.angular, theirs.spin, angular + turn);
        let last = BodyWorld::last_velocity(&self.physics, key).unwrap().linear;
        self.close(&format!("last velocity of {what}"), last, theirs.last_velocity, linear + speed);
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
        let mut connected = self.stage.connected(number(key));
        // The game counts the first place of the world, which stands for everything that never moves.
        // It also goes on to what came off, with which a joint is off but still known.
        connected.retain(|other| *other != 0 && (!self.came_off || others.contains(other)));
        self.same(&format!("what is connected to {what}"), others, connected);
    }

    /// Lets both update, with a step that is as long and a frame that is shown as late.
    pub fn update(&mut self) {
        self.was_put = true;
        self.stage.set_times(self.times.step, self.times.ahead);
        for Pair { ours, theirs, .. } in &mut self.things {
            ours.update(&mut self.physics, self.times);
            theirs.root.update(None);
        }
    }

    /// Lets both do what has to be done before a step, such as to wake what is about to.
    pub fn prepare(&mut self) {
        self.physics.prepare();
        self.stage.physics.prepare();
    }

    /// Compares in which order the solver has what is awake at the start of a step, which decides about results.
    ///
    /// What woke together can differ, as our engine does not look for neighbors in the same order yet.
    pub fn compare_order(&mut self) {
        self.prepare();
        let Self { physics, stage, .. } = self;
        let first =
            |motion| physics.awake().iter().find(|body| physics.details(**body).unwrap().motion == Some(motion));
        let ours: Vec<Vec<Number>> = physics
            .cells()
            .map(|(_, motions)| {
                let bodies = motions.iter().map(|&motion| physics.motion(*first(motion).unwrap()).unwrap().bodies[0]);
                bodies.map(number).collect()
            })
            .collect();
        let first = |motion: &Number| stage.physics.motion(*motion).first;
        let theirs: Vec<Vec<Number>> =
            (0..ours.len()).map(|cell| stage.physics.cell(cell)[1..].iter().map(first).collect()).collect();
        self.same("the first bodies of the motions in each cell", ours, theirs);
    }

    /// Lets animations move some objects in both, as those of somebody with a ragdoll.
    pub fn animate(&mut self, random: &mut Random) {
        for thing in 0..self.things.len() {
            for part in self.things[thing].parts.clone() {
                if random.below(3) == 0 {
                    self.set_animated(thing, part);
                }
            }
        }
    }

    /// Lets an animation move one of the objects, if it has a body.
    pub fn set_animated(&mut self, thing: usize, part: usize) {
        let Pair { ours, theirs, parts } = &mut self.things[thing];
        let object = theirs.objects[parts.iter().position(|other| *other == part).unwrap()];
        if let Some(their_tie) = tie(theirs.game, object) {
            ours.set_animated(part, true);
            their_tie.add_flag(TieFlags::ANIMATED.bits());
        }
    }

    /// Gives a random command for an object to both.
    pub fn command(&mut self, random: &mut Random) {
        /// How many kinds of commands there are.
        const KINDS: u32 = 19;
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
        self.was_put = matches!(kind, 13 | 15 | 17);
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
            7 | 8 => self.let_others_move(index, random),
            9 | 10 => self.join(index, chosen, random),
            11 => self.take_apart(index, chosen, replaces),
            12 => {
                let factor = 0.5 + random.below(4) as f32 * 0.5;
                // The game crashes if anything below has no body.
                if object.all().into_iter().any(|object| tie(theirs.game, object).is_none()) {
                    return;
                }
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
            17 => {
                if let Some(their_tie) = tie(theirs.game, object) {
                    ours.put_apart(physics, part);
                    their_tie.put_apart();
                }
            }
            _ => {
                let (center, mass) = ours.center_of_mass(physics, part);
                let (their_center, their_mass) = stage.center_of_mass(object);
                self.close("center of all", center, their_center * METER, 0.3);
                self.close("mass of all", Vec3::splat(mass), Vec3::splat(their_mass), their_mass * 0.01);
            }
        }
    }

    /// Whether the game weighs the shapes of a thing as we do. One in another size has no mass from its file, and the game
    /// takes the block around it then, where ours is exact.
    fn is_weighed_alike(&self, thing: usize) -> bool {
        self.things[thing].ours.parts()[0].world().scale == 1.0
    }

    /// Lets something else move the bodies of a thing.
    fn let_others_move(&mut self, index: usize, random: &mut Random) {
        let is_weighed_alike = self.is_weighed_alike(index);
        let Self { physics, stage, things, .. } = self;
        let Pair { ours, theirs, parts } = &mut things[index];
        let motion = [Motion::Fixed, Motion::Keyframed, Motion::Dynamic][random.below(3) as usize];
        self.done.push(format!("{motion:?}"));
        for &part in parts.iter().filter(|&&part| ours.tie(part).is_some()) {
            let object = theirs.objects[parts.iter().position(|other| *other == part).unwrap()];
            // The game gives what never moved the center of mass from the file, as if it was in the middle of the
            // world.
            let now = ours.motion(physics, part).unwrap();
            let ring = physics.held_with(ours.body(physics, part).unwrap());
            let is_known = (now, motion) != (Motion::Fixed, Motion::Dynamic) && is_alike(ours, physics, &ring);
            if motion != Motion::Fixed && !(is_known && is_weighed_alike) {
                continue;
            }
            ours.set_motion(physics, part, motion);
            let their_tie = tie(theirs.game, object).unwrap();
            their_tie.set_motion(motion);
            if (now, motion) == (Motion::Keyframed, Motion::Dynamic) {
                // The game forgets this, and the body jumps when it is moved next.
                stage.physics.renew_axes(their_tie.body().unwrap());
            }
        }
    }

    /// Joins the bodies of an object and of what is below it.
    fn join(&mut self, index: usize, chosen: usize, random: &mut Random) {
        if !self.is_weighed_alike(index) {
            return;
        }
        let Self { physics, stage, things, .. } = self;
        let Pair { ours, theirs, parts } = &mut things[index];
        let (part, object) = (parts[chosen], theirs.objects[chosen]);
        let (mass, mode) =
            [(JoinedMass::Anew, 0), (JoinedMass::Sum, 1), (JoinedMass::First, 2)][random.below(3) as usize];
        self.done.push(format!("{mass:?}"));
        let bodies = ours.bodies_below(physics, part);
        // The game takes what never moved for fixed still, and weighs all by the density of the first one.
        let is_fixed = |&body: &BodyKey| physics.body(body).unwrap().motion == Motion::Fixed;
        if bodies.iter().any(is_fixed) || !is_alike(ours, physics, &bodies) {
            return;
        }
        ours.join(physics, part, mass);
        stage.with_numbers(0x1_41d8_dca0, object, mode, 0);
        self.joined += usize::from(bodies.len() > 1);
        self.is_weighed = true;
    }

    /// Takes them apart.
    fn take_apart(&mut self, index: usize, chosen: usize, forgets: bool) {
        if !self.is_weighed_alike(index) {
            return;
        }
        let Self { physics, stage, things, .. } = self;
        let Pair { ours, theirs, parts } = &mut things[index];
        let (part, object) = (parts[chosen], theirs.objects[chosen]);
        let bodies = ours.bodies_below(physics, part);
        // The game crashes if one of them never moves. What only the game has moved weighs 1 kg for each cubic meter
        // then, and if that is to forget its mass, the game divides by 0.
        let can_fall =
            |&body: &BodyKey| physics.body(body).unwrap().motion == Motion::Dynamic && physics.own_mass(body) > 0.0;
        if !bodies.iter().all(can_fall) || !is_alike(ours, physics, &bodies) {
            return;
        }
        ours.take_apart(physics, part, forgets);
        stage.with_numbers(0x1_41d8_e160, object, (!forgets).into(), 0);
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn objects_and_bodies_follow_each_other_as_in_the_game() {
    let game = game();
    let samples = samples(23);
    let several = |sample: &&Sample| sample.blueprint.systems.iter().any(|system| system.bodies.len() > 1);
    let several: Vec<_> = samples.iter().filter(several).collect();
    println!("{} meshes, {} of them with several bodies", samples.len(), several.len());
    let samples: Vec<_> = samples.iter().collect();
    let mut random = any(1);
    let mut joined = 0;
    let mut kinds = BTreeMap::<String, usize>::new();
    for _ in 0..150 {
        let mut both = Both::new(&game);
        for _ in 0..1 + random.below(2) {
            // Most meshes have a single body, and those with several have more to do.
            let samples = if random.below(2) == 0 { &several } else { &samples };
            let sample = samples[random.below(samples.len() as u32) as usize];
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
        joined += both.joined;
        for done in &both.done {
            let kind = done.split(" for ").next().unwrap().split(' ').take(2).collect::<Vec<_>>().join(" ");
            *kinds.entry(kind).or_default() += 1;
        }
    }
    println!("{joined} times bodies were joined, {kinds:#?}");
}
